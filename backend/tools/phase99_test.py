#!/usr/bin/env python3
"""hede_ERP Day 98 深化验证：
事件订阅 topic/tag 末尾 `*` 前缀通配（tag=`so.*` 命中 `so.confirmed` / `so.created`；
topic=`P99.WM.*` 命中 `P99.WM...`）、`*` 全通配、精确匹配混合命中、非法通配模式创建校验。

前置：后端 127.0.0.1:8082（迁移 001~080）。
用法：python3 backend/tools/phase99_test.py
"""
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)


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
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase99-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def msg_state(message_id):
    raw = psql(
        f"SELECT status||'|'||COALESCE(retry_count,0)::text||'|'||(consumed_at IS NOT NULL)::text||'|'||"
        f"(available_time IS NOT NULL AND available_time > now())::text "
        f"FROM ext_event_message WHERE message_id={int(message_id or 0)}"
    )
    return raw.split("|") if raw else []


def wait_state(message_id, predicate, timeout=20):
    deadline = time.time() + timeout
    state = msg_state(message_id)
    while time.time() < deadline:
        if predicate(state):
            return state
        time.sleep(0.5)
        state = msg_state(message_id)
    return state


def delivery_count(message_id):
    return psql(f"SELECT count(*) FROM ext_event_delivery WHERE message_id={int(message_id or 0)}")


def delivery_breakdown(message_id):
    return psql(
        f"SELECT count(*)||'|'||count(*) FILTER (WHERE status='SUCCESS')||'|'||"
        f"COALESCE(string_agg(subscription_id::text || ':' || handler || ':' || status, ',' ORDER BY subscription_id),'') "
        f"FROM ext_event_delivery WHERE message_id={int(message_id or 0)}"
    )


admin = login("admin")
check("admin login", bool(admin))

sub_ids = []
msg_ids = []


def publish(topic, tag=None, payload=None):
    body = {"topic": topic, "payload": payload if payload is not None else {"ok": True}}
    if tag is not None:
        body["tag"] = tag
    st, r = call("/api/v1/erp/events/publish", "POST", body, token=admin)
    mid = (r.get("data") or {}).get("message_id")
    if mid:
        msg_ids.append(int(mid))
    return st, mid, r


def create_sub(name, topic, tag=None, handler="AUDIT"):
    body = {"name": name, "topic": topic, "handler": handler}
    if tag is not None:
        body["tag"] = tag
    st, r = call("/api/v1/erp/events/subscriptions", "POST", body, token=admin)
    row = r.get("data") or {}
    if row.get("subscription_id"):
        sub_ids.append(int(row["subscription_id"]))
    return st, row, r


try:
    T = f"P99.SO.{SUF}"
    TW = f"P99.WM.STOCK-{SUF}"
    TX = f"P99.XX.STOCK-{SUF}"
    T2 = f"P99.REG.{SUF}"

    print("== ① 订阅模式校验（仅允许末尾单个 *） ==")
    st, s_pref, raw = create_sub(f"P99-PREF-{SUF}", T, tag="so.*", handler="AUDIT")
    sid_pref = s_pref.get("subscription_id")
    check("create subscription tag='so.*' -> 200 & stored", st == 200 and s_pref.get("tag") == "so.*", raw)
    st, _, r = create_sub(f"P99-BAD1-{SUF}", T, tag="so.*.x")
    check("tag 'so.*.x' (star not at end) -> 400 通配", st == 400 and "通配" in err(r), (st, err(r)))
    st, _, r = create_sub(f"P99-BAD2-{SUF}", T, tag="so*confirm")
    check("tag 'so*confirm' (inner star) -> 400 通配", st == 400 and "通配" in err(r), (st, err(r)))
    st, _, r = create_sub(f"P99-BAD3-{SUF}", f"P99.*.BAD-{SUF}")
    check("topic 'P99.*.BAD' (inner star) -> 400 通配", st == 400 and "通配" in err(r), (st, err(r)))

    print("== ② tag 前缀通配匹配/不匹配 ==")
    st, m1, raw = publish(T, tag="so.confirmed", payload={"k": 1})
    parts = wait_state(m1, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    db1 = delivery_breakdown(m1)
    check("tag 'so.confirmed' matched by tag='so.*' -> CONSUMED + AUDIT SUCCESS",
          len(parts) == 4 and parts[0] == "CONSUMED" and db1 == f"1|1|{sid_pref}:AUDIT:SUCCESS", (parts, db1))
    st, m2, raw = publish(T, tag="so.created", payload={"k": 2})
    wait_state(m2, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("tag 'so.created' also matched by 'so.*' -> 1 delivery", delivery_breakdown(m2) == f"1|1|{sid_pref}:AUDIT:SUCCESS", delivery_breakdown(m2))
    st, m3, raw = publish(T, tag="po.confirmed", payload={"k": 3})
    wait_state(m3, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("tag 'po.confirmed' not matched by 'so.*' -> CONSUMED, 0 delivery", delivery_count(m3) == "0", delivery_count(m3))
    st, m4, raw = publish(T, tag="sox.confirmed", payload={"k": 4})
    wait_state(m4, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("tag 'sox.confirmed' not prefix-matched (boundary '.') -> 0 delivery", delivery_count(m4) == "0", delivery_count(m4))
    st, m5, raw = publish(T, payload={"k": 5})
    wait_state(m5, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("message without tag not matched by 'so.*' -> 0 delivery", delivery_count(m5) == "0", delivery_count(m5))

    print("== ③ 一条消息命中前缀通配 + 精确 + 全通配 ==")
    st, s_exact, raw = create_sub(f"P99-EXACT-{SUF}", T, tag="so.confirmed", handler="NOTICE")
    sid_exact = s_exact.get("subscription_id")
    st, s_all, raw = create_sub(f"P99-ALL-{SUF}", T, tag="*", handler="AUDIT")
    sid_all = s_all.get("subscription_id")
    check("create exact NOTICE + tag='*' AUDIT subscriptions", bool(sid_exact) and bool(sid_all), raw)
    st, m6, raw = publish(T, tag="so.confirmed", payload={"k": 6})
    wait_state(m6, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    exp6 = f"3|3|{sid_pref}:AUDIT:SUCCESS,{sid_exact}:NOTICE:SUCCESS,{sid_all}:AUDIT:SUCCESS"
    check("tag 'so.confirmed' hits all 3 subscriptions (prefix+exact+all) -> 3 SUCCESS deliveries",
          delivery_breakdown(m6) == exp6, (delivery_breakdown(m6), exp6))
    notice_title = f"事件通知: {T}"[:50]
    notice_cnt = psql(f"SELECT count(*) FROM sys_notice WHERE tenant_id='000000' AND notice_title='{notice_title}'")
    check("exact NOTICE subscription wrote 1 sys_notice row", notice_cnt == "1", notice_cnt)
    st, m7, raw = publish(T, tag="so.shipped", payload={"k": 7})
    wait_state(m7, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    exp7 = f"2|2|{sid_pref}:AUDIT:SUCCESS,{sid_all}:AUDIT:SUCCESS"
    check("tag 'so.shipped' hits prefix + all only (not exact) -> 2 deliveries",
          delivery_breakdown(m7) == exp7, (delivery_breakdown(m7), exp7))

    print("== ④ topic 前缀通配 + tag 前缀通配组合 ==")
    st, s_wm, raw = create_sub(f"P99-WM-{SUF}", "P99.WM.*", tag="stock.*", handler="AUDIT")
    sid_wm = s_wm.get("subscription_id")
    check("create subscription topic='P99.WM.*' tag='stock.*'", st == 200 and sid_wm, raw)
    st, m8, raw = publish(TW, tag="stock.in", payload={"k": 8})
    wait_state(m8, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("topic/tag both prefix-matched -> 1 delivery", delivery_breakdown(m8) == f"1|1|{sid_wm}:AUDIT:SUCCESS", delivery_breakdown(m8))
    st, m9, raw = publish(TW, tag="order.in", payload={"k": 9})
    wait_state(m9, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("topic matched but tag 'order.in' not matched -> 0 delivery", delivery_count(m9) == "0", delivery_count(m9))
    st, m10, raw = publish(TX, tag="stock.in", payload={"k": 10})
    wait_state(m10, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("tag matched but topic not matched by 'P99.WM.*' -> 0 delivery", delivery_count(m10) == "0", delivery_count(m10))

    print("== ⑤ 无 tag 订阅（空模式=全匹配）回归 ==")
    st, s_reg, raw = create_sub(f"P99-REG-{SUF}", T2, handler="AUDIT")
    st, m11, raw = publish(T2, tag="anything.at.all", payload={"k": 11})
    wait_state(m11, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("subscription with empty tag matches any tag -> 1 delivery",
          delivery_breakdown(m11) == f"1|1|{s_reg.get('subscription_id')}:AUDIT:SUCCESS", delivery_breakdown(m11))
finally:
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
    psql(f"DELETE FROM sys_notice WHERE tenant_id='000000' AND notice_title LIKE '事件通知: P99%'")
    left = psql(f"SELECT count(*) FROM ext_event_subscription WHERE name LIKE 'P99-%-{SUF}'")
    check("phase99 fixture cleanup", left == "0", left)
    print(f"\nDay 98 phase99 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
