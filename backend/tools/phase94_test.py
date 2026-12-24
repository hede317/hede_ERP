#!/usr/bin/env python3
"""hede_ERP Day 93 深化验证：事件队列消费接入真实业务订阅分发。
1) 订阅 CRUD（创建 / 列表 / 启停切换 / 删除）；
2) topic 精确匹配与 * 通配、tag 匹配/不匹配；AUDIT 写 SUCCESS 投递回执，NOTICE 真写 sys_notice 站内通知；
3) 一条消息命中多个订阅时各自落投递回执，全部成功置 CONSUMED；
4) 未知 handler 订阅 -> 投递 FAILED，消息不 CONSUMED（重试 +1 / max_retry=1 置 FAILED）；
5) 无订阅匹配沿用 Day 92 行为（合法 JSON 即 CONSUMED），非法 JSON payload 走失败重试。

前置：后端 127.0.0.1:8082（迁移 001~078）。
用法：python3 backend/tools/phase94_test.py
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
        {
            "tenantId": "000000",
            "username": username,
            "password": password,
            "code": data["debugCode"],
            "uuid": data["uuid"],
            "clientId": "phase94-test",
        },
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


admin = login("admin")
check("admin login", bool(admin))

sub_ids = []
msg_ids = []


def publish(topic, tag=None, payload=None, max_retry=None):
    body = {"topic": topic, "payload": payload if payload is not None else {"ok": True}}
    if tag is not None:
        body["tag"] = tag
    if max_retry is not None:
        body["maxRetry"] = str(max_retry)
    st, r = call("/api/v1/erp/events/publish", "POST", body, token=admin)
    mid = (r.get("data") or {}).get("message_id")
    if mid:
        msg_ids.append(int(mid))
    return st, mid, r


def create_sub(name, topic, tag=None, handler=None, enabled=None):
    body = {"name": name, "topic": topic}
    if tag is not None:
        body["tag"] = tag
    if handler is not None:
        body["handler"] = handler
    if enabled is not None:
        body["enabled"] = enabled
    st, r = call("/api/v1/erp/events/subscriptions", "POST", body, token=admin)
    row = r.get("data") or {}
    sid = row.get("subscription_id")
    if sid:
        sub_ids.append(int(sid))
    return st, row, r


try:
    T_CRUD = f"P94-CRUD-{SUF}"
    T1 = f"P94-T1-{SUF}"
    T2 = f"P94-T2-{SUF}"
    T3 = f"P94-T3-{SUF}"
    T4 = f"P94-T4-{SUF}"
    T5 = f"P94-T5-{SUF}"
    T6 = f"P94-T6-{SUF}"

    print("== ① 订阅 CRUD =")
    st, crud, raw = create_sub(f"P94-CRUD-{SUF}", T_CRUD)
    crud_id = crud.get("subscription_id")
    check(
        "create subscription defaults (handler AUDIT, enabled true)",
        st == 200 and crud_id and crud.get("handler") == "AUDIT" and crud.get("enabled") is True,
        raw,
    )
    st, r = call(f"/api/v1/erp/events/subscriptions?keyword=P94-CRUD-{SUF}&page_size=50", token=admin)
    data = r.get("data") or {}
    items = data.get("items") or []
    check(
        "list subscriptions finds created item (items + total)",
        st == 200
        and isinstance(data.get("total"), int)
        and data.get("total", 0) >= 1
        and any(x.get("subscription_id") == crud_id for x in items),
        r,
    )
    st1, r1 = call(f"/api/v1/erp/events/subscriptions/{crud_id}/toggle", "POST", {}, token=admin)
    st2, r2 = call(f"/api/v1/erp/events/subscriptions/{crud_id}/toggle", "POST", {}, token=admin)
    check(
        "toggle flips enabled false -> true",
        st1 == 200
        and (r1.get("data") or {}).get("enabled") is False
        and st2 == 200
        and (r2.get("data") or {}).get("enabled") is True,
        (st1, r1, st2, r2),
    )
    st, r = call(f"/api/v1/erp/events/subscriptions/{crud_id}", "DELETE", token=admin)
    st2, r2 = call(f"/api/v1/erp/events/subscriptions?keyword=P94-CRUD-{SUF}&page_size=50", token=admin)
    items2 = (r2.get("data") or {}).get("items") or []
    check(
        "delete subscription removes it from list",
        st == 200
        and (r.get("data") or {}).get("deleted") == 1
        and all(x.get("subscription_id") != crud_id for x in items2),
        (st, r, items2),
    )

    print("== ② 精确 topic / * 通配 / tag 匹配，AUDIT 与 NOTICE 处理器 =")
    st, sub_a, raw = create_sub(f"P94-AUDIT-{SUF}", T1, tag="gold", handler="AUDIT")
    check("create AUDIT subscription (exact topic + tag)", st == 200 and sub_a.get("subscription_id"), raw)
    st, m1, raw = publish(T1, tag="gold", payload={"k": 1})
    check("publish message for AUDIT subscription", st == 200 and m1, raw)
    parts = wait_state(m1, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    check("exact topic+tag matched -> message CONSUMED", len(parts) == 4 and parts[0] == "CONSUMED" and parts[2] == "true", parts)
    dl = psql(
        f"SELECT count(*)||'|'||COALESCE(string_agg(DISTINCT status,';'),'')||'|'||"
        f"COALESCE(string_agg(DISTINCT handler,';'),'')||'|'||COALESCE(MAX(result),'') "
        f"FROM ext_event_delivery WHERE message_id={int(m1 or 0)}"
    )
    check("AUDIT delivery SUCCESS with result audited", dl.startswith("1|SUCCESS|AUDIT|audited"), dl)

    st, m2, raw = publish(T1, tag="silver", payload={"k": 2})
    parts = wait_state(m2, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    cnt2 = psql(f"SELECT count(*) FROM ext_event_delivery WHERE message_id={int(m2 or 0)}")
    check(
        "tag mismatch -> no delivery, still CONSUMED (legacy)",
        len(parts) == 4 and parts[0] == "CONSUMED" and cnt2 == "0",
        (parts, cnt2),
    )

    st, sub_off, raw = create_sub(f"P94-OFF-{SUF}", T4, handler="AUDIT", enabled=False)
    st, m_off, raw = publish(T4, tag="any", payload={"off": True})
    parts = wait_state(m_off, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    cnt_off = psql(f"SELECT count(*) FROM ext_event_delivery WHERE message_id={int(m_off or 0)}")
    check(
        "disabled subscription not dispatched -> CONSUMED, no delivery",
        st == 200 and (sub_off.get("enabled") is False) and len(parts) == 4 and parts[0] == "CONSUMED" and cnt_off == "0",
        (sub_off, parts, cnt_off),
    )

    print("== ③ 一条消息命中多个订阅（* 通配 NOTICE + 精确 AUDIT） =")
    st, sub_wild, raw = create_sub(f"P94-WILD-{SUF}", "*", handler="NOTICE")
    check("create NOTICE subscription (topic *)", st == 200 and sub_wild.get("subscription_id"), raw)
    st, sub_a2, raw = create_sub(f"P94-AUDIT2-{SUF}", T2, handler="AUDIT")
    check("create AUDIT subscription (exact T2)", st == 200 and sub_a2.get("subscription_id"), raw)
    st, m3, raw = publish(T2, tag="multi", payload={"multi": True})
    parts = wait_state(m3, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    dl3 = psql(
        f"SELECT count(*)||'|'||count(*) FILTER (WHERE status='SUCCESS')||'|'||"
        f"count(*) FILTER (WHERE handler='NOTICE' AND status='SUCCESS')||'|'||"
        f"count(*) FILTER (WHERE handler='AUDIT' AND status='SUCCESS') "
        f"FROM ext_event_delivery WHERE message_id={int(m3 or 0)}"
    )
    check(
        "multi-subscription message CONSUMED with 2 SUCCESS deliveries (NOTICE + AUDIT)",
        len(parts) == 4 and parts[0] == "CONSUMED" and dl3 == "2|2|1|1",
        (parts, dl3),
    )
    notice_title = f"事件通知: {T2}"[:50]
    notice = psql(
        f"SELECT count(*)||'|'||COALESCE(MAX(notice_type),'')||'|'||"
        f"COALESCE(MAX(convert_from(notice_content,'UTF8')),'') "
        f"FROM sys_notice WHERE tenant_id='000000' AND notice_title='{notice_title}'"
    )
    check(
        "NOTICE handler inserted sys_notice row (type EVENT, content=payload)",
        notice.startswith("1|EVENT|") and "multi" in notice,
        notice,
    )
    st, r = call(f"/api/v1/erp/events/deliveries?messageId={m3}&page_size=50", token=admin)
    data = r.get("data") or {}
    ditem = data.get("items") or []
    check(
        "GET /events/deliveries?messageId= returns the 2 deliveries",
        st == 200
        and data.get("total") == 2
        and len(ditem) == 2
        and all(x.get("message_id") == m3 for x in ditem)
        and any(x.get("handler") == "NOTICE" and str(x.get("result") or "").startswith("noticed:") for x in ditem),
        r,
    )
    # 通配订阅会影响后续消息，测完即删，保持后续用例隔离
    call(f"/api/v1/erp/events/subscriptions/{sub_wild.get('subscription_id')}", "DELETE", token=admin)

    print("== ④ 未知 handler -> FAILED 投递 + 消息重试/耗尽 =")
    st, sub_bad, raw = create_sub(f"P94-BAD-{SUF}", T3, handler="BOGUS")
    check("create subscription with unknown handler", st == 200 and sub_bad.get("subscription_id"), raw)
    st, m4, raw = publish(T3, payload={"bad": 1}, max_retry=3)
    parts = wait_state(m4, lambda p: len(p) == 4 and p[0] == "PENDING" and p[1] == "1")
    dl4 = psql(
        f"SELECT count(*)||'|'||COALESCE(string_agg(DISTINCT status,';'),'')||'|'||COALESCE(MAX(error),'') "
        f"FROM ext_event_delivery WHERE message_id={int(m4 or 0)}"
    )
    check(
        "unknown handler -> message PENDING retry_count=1 (not CONSUMED), delivery FAILED",
        len(parts) == 4 and parts[0] == "PENDING" and parts[1] == "1" and parts[2] == "false"
        and dl4.startswith("1|FAILED|") and "unknown handler" in dl4,
        (parts, dl4),
    )
    st, m5, raw = publish(T3, payload={"bad": 2}, max_retry=1)
    parts = wait_state(m5, lambda p: len(p) == 4 and p[0] == "FAILED")
    dl5 = psql(
        f"SELECT count(*)||'|'||COALESCE(string_agg(DISTINCT status,';'),'') "
        f"FROM ext_event_delivery WHERE message_id={int(m5 or 0)}"
    )
    check(
        "unknown handler with max_retry=1 -> message FAILED retry_count=1",
        len(parts) == 4 and parts[0] == "FAILED" and parts[1] == "1" and dl5 == "1|FAILED",
        (parts, dl5),
    )
    call(f"/api/v1/erp/events/subscriptions/{sub_bad.get('subscription_id')}", "DELETE", token=admin)

    print("== ⑤ 无订阅匹配沿用旧行为 & 非法 JSON 重试 =")
    st, m6, raw = publish(T5, tag="t", payload={"lonely": True})
    parts = wait_state(m6, lambda p: len(p) == 4 and p[0] == "CONSUMED")
    cnt6 = psql(f"SELECT count(*) FROM ext_event_delivery WHERE message_id={int(m6 or 0)}")
    check(
        "no matching subscription -> valid JSON consumed, no delivery",
        len(parts) == 4 and parts[0] == "CONSUMED" and parts[2] == "true" and cnt6 == "0",
        (parts, cnt6),
    )
    st, m7, raw = publish(T6, payload="P94-NOT-JSON", max_retry=1)
    parts = wait_state(m7, lambda p: len(p) == 4 and p[0] == "FAILED")
    cnt7 = psql(f"SELECT count(*) FROM ext_event_delivery WHERE message_id={int(m7 or 0)}")
    check(
        "invalid JSON payload -> FAILED retry_count=1, no delivery",
        len(parts) == 4 and parts[0] == "FAILED" and parts[1] == "1" and cnt7 == "0",
        (parts, cnt7),
    )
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
    psql(f"DELETE FROM sys_notice WHERE tenant_id='000000' AND notice_title LIKE '事件通知: P94-%'")

left_parts = [
    "SELECT count(*) FROM ext_event_subscription WHERE name LIKE 'P94-%-{0}'".format(SUF),
    "SELECT count(*) FROM sys_notice WHERE tenant_id='000000' AND notice_title LIKE '事件通知: P94-%'",
]
if msg_ids:
    left_parts.append("SELECT count(*) FROM ext_event_message WHERE message_id IN ({0})".format(",".join(str(x) for x in msg_ids)))
    left_parts.append("SELECT count(*) FROM ext_event_delivery WHERE message_id IN ({0})".format(",".join(str(x) for x in msg_ids)))
if sub_ids:
    left_parts.append("SELECT count(*) FROM ext_event_subscription WHERE subscription_id IN ({0})".format(",".join(str(x) for x in sub_ids)))
    left_parts.append("SELECT count(*) FROM ext_event_delivery WHERE subscription_id IN ({0})".format(",".join(str(x) for x in sub_ids)))
left = psql("SELECT (" + ") + (".join(left_parts) + ")")
check("phase94 fixture cleanup", left == "0", left)

print(f"\nDay 93 phase94 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
