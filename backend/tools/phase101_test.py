#!/usr/bin/env python3
"""hede_ERP Day 100 深化验证：
事件 handler 插件化 + HTTP_WEBHOOK：
- 订阅直接配 handler=HTTP_WEBHOOK + config{url,headers}，worker 投递 POST {topic,payload}，2xx SUCCESS / 非 2xx FAILED；
- HTTP_WEBHOOK 失败后改配置重放投递成功并自动补偿消息 CONSUMED；缺 config 报错；
- 插件表 ext_event_handler_plugin CRUD（注册/upsert/列表/删除/校验），订阅按自定义 handler_code 引用插件；
- 订阅 config 覆盖插件 config、插件禁用/删除后失败、AUDIT 内置回归。

前置：后端 127.0.0.1:8082（迁移 001~081）。
用法：python3 backend/tools/phase101_test.py
"""
import json
import os
import shutil
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)

RECEIVED = []


class HookHandler(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length).decode("utf-8", "replace")
        RECEIVED.append({"path": self.path, "body": body, "header": self.headers.get("X-P101")})
        if self.path.startswith("/ok"):
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b"OK")
        else:
            self.send_response(500)
            self.end_headers()
            self.wfile.write(b"ERR")

    def log_message(self, *args):
        pass


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def call(path, method="GET", body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=headers,
        method=method,
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, json.loads(resp.read().decode())
    except urllib.error.HTTPError as err:
        raw = err.read().decode()
        try:
            return err.code, json.loads(raw)
        except Exception:
            return err.code, {"error": raw}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def err(r):
    return r.get("error") or r.get("msg") or ""


def login(username, password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call(
        "/auth/login?lang=zh-CN",
        "POST",
        {"tenantId": "000000", "username": username, "password": password,
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase101-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def msg_state(message_id):
    raw = psql(f"SELECT status||'|'||COALESCE(retry_count,0)::text FROM ext_event_message WHERE message_id={int(message_id or 0)}")
    return raw.split("|") if raw else []


def wait_state(message_id, predicate, timeout=25):
    deadline = time.time() + timeout
    state = msg_state(message_id)
    while time.time() < deadline:
        if predicate(state):
            return state
        time.sleep(0.5)
        state = msg_state(message_id)
    return state


def deliveries(message_id):
    raw = psql(
        f"SELECT delivery_id::text || '|' || handler || '|' || status || '|' || COALESCE(result,'') || '|' || COALESCE(error,'') "
        f"FROM ext_event_delivery WHERE message_id={int(message_id or 0)} ORDER BY delivery_id"
    )
    return [line.split("|") for line in raw.splitlines() if line.strip()]


admin = login("admin")
check("admin login", bool(admin))

server = ThreadingHTTPServer(("127.0.0.1", 0), HookHandler)
PORT = server.server_address[1]
threading.Thread(target=server.serve_forever, daemon=True).start()
OK_URL = f"http://127.0.0.1:{PORT}/ok"
FAIL_URL = f"http://127.0.0.1:{PORT}/fail"
HOOK_CODE = f"P101HOOK{SUF}"
sub_ids = []
msg_ids = []
plugin_ids = []


def publish(topic, payload=None, max_retry=None):
    body = {"topic": topic, "payload": payload if payload is not None else {"ok": True}}
    if max_retry is not None:
        body["maxRetry"] = str(max_retry)
    st, r = call("/api/v1/erp/events/publish", "POST", body, token=admin)
    mid = (r.get("data") or {}).get("message_id")
    if mid:
        msg_ids.append(int(mid))
    return st, mid, r


def create_sub(name, topic, handler, config=None):
    body = {"name": name, "topic": topic, "handler": handler}
    if config is not None:
        body["config"] = config
    st, r = call("/api/v1/erp/events/subscriptions", "POST", body, token=admin)
    row = r.get("data") or {}
    if row.get("subscription_id"):
        sub_ids.append(int(row["subscription_id"]))
    return st, row, r


def upsert_plugin(code, url=None, htype="HTTP_WEBHOOK", enabled=True):
    body = {"handlerCode": code, "handlerType": htype, "enabled": enabled, "remark": "phase101 plugin"}
    if url is not None:
        body["config"] = {"url": url, "timeoutSec": 5}
    st, r = call("/api/v1/erp/events/handlers", "POST", body, token=admin)
    row = r.get("data") or {}
    if row.get("plugin_id"):
        plugin_ids.append(int(row["plugin_id"]))
    return st, row, r


try:
    print("== ① HTTP_WEBHOOK 直接订阅（订阅 config） ==")
    T1 = f"P101.OK.{SUF}"
    st, sub1, raw = create_sub(f"P101-HOOK-{SUF}", T1, "HTTP_WEBHOOK", {"url": OK_URL, "headers": {"X-P101": "yes"}})
    check("create HTTP_WEBHOOK subscription with config", st == 200 and sub1.get("handler") == "HTTP_WEBHOOK" and bool(sub1.get("config_json")), raw)
    st, m1, raw = publish(T1, payload={"n": 1})
    parts = wait_state(m1, lambda p: len(p) == 2 and p[0] == "CONSUMED")
    d1 = deliveries(m1)
    rec = RECEIVED[-1] if RECEIVED else {}
    body_ok = False
    try:
        jb = json.loads(rec.get("body") or "{}")
        body_ok = jb.get("topic") == T1 and jb.get("payload") == {"n": 1}
    except Exception:
        pass
    check("webhook 200 -> delivery SUCCESS webhook:200 & message CONSUMED",
          len(parts) == 2 and parts[0] == "CONSUMED" and len(d1) == 1 and d1[0][2] == "SUCCESS" and d1[0][3] == "webhook:200", (parts, d1))
    check("local webhook received POST /ok with {topic,payload} and custom header",
          rec.get("path") == "/ok" and body_ok and rec.get("header") == "yes", rec)

    print("== ② HTTP_WEBHOOK 非 2xx 失败 -> 改配置重放 -> 自动补偿 CONSUMED ==")
    T2 = f"P101.FAIL.{SUF}"
    st, sub2, raw = create_sub(f"P101-FAIL-{SUF}", T2, "HTTP_WEBHOOK", {"url": FAIL_URL, "timeoutSec": 3})
    st, m2, raw = publish(T2, payload={"n": 2}, max_retry=1)
    parts = wait_state(m2, lambda p: len(p) == 2 and p[0] == "FAILED")
    d2 = deliveries(m2)
    check("webhook 500 -> delivery FAILED (HTTP 500) & message FAILED",
          len(parts) == 2 and parts[0] == "FAILED" and len(d2) == 1 and d2[0][2] == "FAILED" and "HTTP 500" in d2[0][4], (parts, d2))
    psql(f"UPDATE ext_event_subscription SET config_json='{{\"url\":\"{OK_URL}\"}}' WHERE subscription_id={int(sub2['subscription_id'])}")
    st, r = call(f"/api/v1/erp/events/deliveries/{d2[0][0]}/replay", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("after config fixed, replay FAILED delivery -> SUCCESS webhook:200, messageStatus CONSUMED",
          st == 200 and (d.get("delivery") or {}).get("status") == "SUCCESS"
          and (d.get("delivery") or {}).get("result") == "webhook:200" and d.get("messageStatus") == "CONSUMED", (st, r))

    print("== ③ HTTP_WEBHOOK 缺 config -> FAILED 明确报错 ==")
    T3 = f"P101.NOCFG.{SUF}"
    st, sub3, raw = create_sub(f"P101-NOCFG-{SUF}", T3, "HTTP_WEBHOOK")
    st, m3, raw = publish(T3, payload={"n": 3}, max_retry=1)
    parts = wait_state(m3, lambda p: len(p) == 2 and p[0] == "FAILED")
    d3 = deliveries(m3)
    check("HTTP_WEBHOOK without config -> delivery FAILED 'webhook config missing'",
          len(parts) == 2 and parts[0] == "FAILED" and len(d3) == 1 and "webhook config missing" in d3[0][4], (parts, d3))

    print("== ④ handler 插件注册/校验/列表/upsert ==")
    st, pl, raw = upsert_plugin(HOOK_CODE, FAIL_URL)
    pid = pl.get("plugin_id")
    check("register plugin HTTP_WEBHOOK -> 200 (code uppercase, enabled true)",
          st == 200 and pid and pl.get("handler_code") == HOOK_CODE and pl.get("handler_type") == "HTTP_WEBHOOK" and pl.get("enabled") is True, raw)
    st, _, r = upsert_plugin(f"P101X{SUF}", htype="BOGUS")
    check("invalid handlerType -> 400", st == 400 and "handler" in err(r), (st, err(r)))
    st, _, r = upsert_plugin(f"P101Y{SUF}", url=None, htype="HTTP_WEBHOOK")
    check("HTTP_WEBHOOK plugin without url -> 400", st == 400 and "handler" in err(r), (st, err(r)))
    st, _, r = upsert_plugin("AUDIT", OK_URL)
    check("reserved built-in code AUDIT -> 400", st == 400 and "handler" in err(r), (st, err(r)))
    st, _, r = upsert_plugin(f"BAD-CODE-{SUF}", OK_URL)
    check("invalid code chars (dash) -> 400", st == 400 and "handler" in err(r), (st, err(r)))
    st, r = call(f"/api/v1/erp/events/handlers?keyword={HOOK_CODE}&page_size=20", token=admin)
    data = r.get("data") or {}
    check("list plugins keyword hits registered plugin",
          st == 200 and data.get("total", 0) >= 1 and any(x.get("handler_code") == HOOK_CODE for x in (data.get("items") or [])), r)
    st, pl2, raw = upsert_plugin(HOOK_CODE, OK_URL)
    cnt = psql(f"SELECT count(*) FROM ext_event_handler_plugin WHERE tenant_id='000000' AND handler_code='{HOOK_CODE}'")
    check("upsert same code updates config & keeps single row",
          st == 200 and int(pl2.get("plugin_id") or 0) == int(pid) and OK_URL in str(pl2.get("config_json") or "") and cnt == "1", (raw, cnt))

    print("== ⑤ 订阅引用插件 handler（插件配置 / 订阅覆盖 / 禁用） ==")
    T4 = f"P101.PLUGIN.{SUF}"
    st, sub4, raw = create_sub(f"P101-PLUGIN-{SUF}", T4, HOOK_CODE)
    st, m4, raw = publish(T4, payload={"n": 4})
    parts = wait_state(m4, lambda p: len(p) == 2 and p[0] == "CONSUMED")
    d4 = deliveries(m4)
    check("subscription handler=custom code -> resolved via plugin (OK_URL) SUCCESS webhook:200",
          len(parts) == 2 and parts[0] == "CONSUMED" and len(d4) == 1 and d4[0][1] == HOOK_CODE
          and d4[0][2] == "SUCCESS" and d4[0][3] == "webhook:200", (parts, d4))
    T5 = f"P101.OVERRIDE.{SUF}"
    st, sub5, raw = create_sub(f"P101-OVERRIDE-{SUF}", T5, HOOK_CODE, {"url": FAIL_URL})
    st, m5, raw = publish(T5, payload={"n": 5}, max_retry=1)
    parts = wait_state(m5, lambda p: len(p) == 2 and p[0] == "FAILED")
    d5 = deliveries(m5)
    check("subscription config url overrides plugin config -> HTTP 500 FAILED",
          len(parts) == 2 and parts[0] == "FAILED" and len(d5) == 1 and "HTTP 500" in d5[0][4], (parts, d5))
    st, _, raw = upsert_plugin(HOOK_CODE, OK_URL, enabled=False)
    T6 = f"P101.DISABLED.{SUF}"
    st, sub6, raw = create_sub(f"P101-DISABLED-{SUF}", T6, HOOK_CODE)
    st, m6, raw = publish(T6, payload={"n": 6}, max_retry=1)
    parts = wait_state(m6, lambda p: len(p) == 2 and p[0] == "FAILED")
    d6 = deliveries(m6)
    check("disabled plugin -> delivery FAILED 'handler disabled'",
          len(parts) == 2 and parts[0] == "FAILED" and len(d6) == 1 and "handler disabled" in d6[0][4], (parts, d6))
    st, r = call(f"/api/v1/erp/events/handlers/{pid}", "DELETE", token=admin)
    st_del2, r_del2 = call(f"/api/v1/erp/events/handlers/{pid}", "DELETE", token=admin)
    check("delete plugin -> 200 deleted=1; delete again -> 404",
          st == 200 and (r.get("data") or {}).get("deleted") == 1 and st_del2 == 404, (st, r, st_del2, r_del2))
    T7 = f"P101.GONE.{SUF}"
    st, sub7, raw = create_sub(f"P101-GONE-{SUF}", T7, HOOK_CODE)
    st, m7, raw = publish(T7, payload={"n": 7}, max_retry=1)
    parts = wait_state(m7, lambda p: len(p) == 2 and p[0] == "FAILED")
    d7 = deliveries(m7)
    check("deleted plugin -> delivery FAILED 'unknown handler'",
          len(parts) == 2 and parts[0] == "FAILED" and len(d7) == 1 and "unknown handler" in d7[0][4], (parts, d7))

    print("== ⑥ 内置 handler 回归 ==")
    T8 = f"P101.AUDIT.{SUF}"
    st, sub8, raw = create_sub(f"P101-AUDIT-{SUF}", T8, "AUDIT")
    st, m8, raw = publish(T8, payload={"n": 8})
    parts = wait_state(m8, lambda p: len(p) == 2 and p[0] == "CONSUMED")
    d8 = deliveries(m8)
    check("built-in AUDIT still works -> SUCCESS audited",
          len(parts) == 2 and parts[0] == "CONSUMED" and len(d8) == 1 and d8[0][3] == "audited", (parts, d8))
finally:
    server.shutdown()
    if msg_ids:
        mid_csv = ",".join(str(x) for x in msg_ids)
        psql(
            f"DELETE FROM ext_event_delivery WHERE message_id IN ({mid_csv});"
            f"DELETE FROM ext_event_message WHERE message_id IN ({mid_csv});"
        )
    if sub_ids:
        sid_csv = ",".join(str(x) for x in sub_ids)
        psql(
            f"DELETE FROM ext_event_delivery WHERE subscription_id IN ({sid_csv});"
            f"DELETE FROM ext_event_subscription WHERE subscription_id IN ({sid_csv});"
        )
    psql(f"DELETE FROM ext_event_handler_plugin WHERE tenant_id='000000' AND handler_code LIKE 'P101%{SUF}%' OR handler_code = '{HOOK_CODE}' OR handler_code LIKE 'P101%'")
    psql("DELETE FROM sys_notice WHERE tenant_id='000000' AND notice_title LIKE '事件通知: P101%'")
    left_plugins = psql(f"SELECT count(*) FROM ext_event_handler_plugin WHERE tenant_id='000000' AND handler_code LIKE 'P101%'")
    left_subs = psql(f"SELECT count(*) FROM ext_event_subscription WHERE name LIKE 'P101-%-{SUF}'")
    check("phase101 fixture cleanup", left_plugins == "0" and left_subs == "0", (left_plugins, left_subs))
    print(f"\nDay 100 phase101 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
