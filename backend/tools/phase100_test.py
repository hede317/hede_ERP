#!/usr/bin/env python3
"""hede_ERP Day 99 深化验证：
事件投递重放（POST /events/deliveries/{id}/replay：仅 FAILED 可重放、追加新尝试保留历史、全成功后消息自动 CONSUMED）
与消息级补偿（POST /events/{id}/compensate：按订阅重跑最新失败投递、部分成功保持 FAILED、全部成功置 CONSUMED）。

前置：后端 127.0.0.1:8082（迁移 001~080）。
用法：python3 backend/tools/phase100_test.py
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
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase100-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def msg_state(message_id):
    raw = psql(
        f"SELECT status||'|'||COALESCE(retry_count,0)::text||'|'||(consumed_at IS NOT NULL)::text "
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


def deliveries(message_id):
    raw = psql(
        f"SELECT delivery_id::text || '|' || subscription_id::text || '|' || handler || '|' || status || '|' || COALESCE(result,'') || '|' || COALESCE(error,'') "
        f"FROM ext_event_delivery WHERE message_id={int(message_id or 0)} ORDER BY delivery_id"
    )
    return [line.split("|") for line in raw.splitlines() if line.strip()]


def latest_states(message_id):
    raw = psql(
        f"SELECT COALESCE(string_agg(subscription_id::text || ':' || status, ',' ORDER BY subscription_id), '') FROM ( "
        f"SELECT DISTINCT ON (subscription_id) subscription_id, status FROM ext_event_delivery "
        f"WHERE message_id={int(message_id or 0)} ORDER BY subscription_id, delivery_id DESC) t"
    )
    return raw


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


def create_sub(name, topic, handler):
    st, r = call("/api/v1/erp/events/subscriptions", "POST",
                 {"name": name, "topic": topic, "handler": handler}, token=admin)
    row = r.get("data") or {}
    if row.get("subscription_id"):
        sub_ids.append(int(row["subscription_id"]))
    return st, row, r


def set_handler(sub_id, handler):
    psql(f"UPDATE ext_event_subscription SET handler='{handler}' WHERE subscription_id={int(sub_id)}")


try:
    T1 = f"P100.SO.{SUF}"
    T2 = f"P100.MULTI.{SUF}"
    T3 = f"P100.PENDING.{SUF}"

    print("== ① 准备：BOGUS 订阅失败 + NOTICE 订阅成功，消息 FAILED ==")
    st, sub_bad, raw = create_sub(f"P100-BAD-{SUF}", T1, "BOGUS")
    st2, sub_good, raw2 = create_sub(f"P100-NOTICE-{SUF}", T1, "NOTICE")
    sid_bad, sid_good = sub_bad.get("subscription_id"), sub_good.get("subscription_id")
    check("create BOGUS + NOTICE subscriptions", st == 200 and st2 == 200 and bool(sid_bad) and bool(sid_good), (raw, raw2))

    st, m1, raw = publish(T1, payload={"hello": "p100"}, max_retry=1)
    parts = wait_state(m1, lambda p: len(p) == 3 and p[0] == "FAILED")
    d1 = deliveries(m1)
    bad_del = next((x for x in d1 if x[2] == "BOGUS"), None)
    good_del = next((x for x in d1 if x[2] == "NOTICE"), None)
    check("message FAILED, 2 deliveries (NOTICE SUCCESS, BOGUS FAILED)",
          len(parts) == 3 and parts[0] == "FAILED" and len(d1) == 2 and good_del and good_del[3] == "SUCCESS"
          and good_del[4].startswith("noticed:") and bad_del and bad_del[3] == "FAILED" and "unknown handler" in bad_del[5],
          (parts, d1))

    print("== ② 单条投递重放（仍失败/非 FAILED/不存在） ==")
    st, r = call(f"/api/v1/erp/events/deliveries/{bad_del[0]}/replay", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("replay FAILED delivery with BOGUS -> 200 new FAILED attempt, message stays FAILED",
          st == 200 and d.get("replayed") == 1 and (d.get("delivery") or {}).get("status") == "FAILED"
          and "unknown handler" in str((d.get("delivery") or {}).get("error") or "")
          and d.get("messageStatus") == "FAILED" and len(deliveries(m1)) == 3,
          (st, r, deliveries(m1)))
    st, r = call(f"/api/v1/erp/events/deliveries/{good_del[0]}/replay", "POST", {}, token=admin)
    check("replay SUCCESS delivery -> 400 invalid status", st == 400 and bool(err(r)), (st, err(r)))
    st, r = call("/api/v1/erp/events/deliveries/999999999999/replay", "POST", {}, token=admin)
    check("replay nonexistent delivery -> 404", st == 404, st)

    print("== ③ 修复 handler 后重放 -> 全部成功消息自动补偿 CONSUMED ==")
    set_handler(sid_bad, "AUDIT")
    latest_bad = [x for x in deliveries(m1) if x[3] == "FAILED"][-1]
    st, r = call(f"/api/v1/erp/events/deliveries/{latest_bad[0]}/replay", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("replay latest FAILED after handler fixed -> SUCCESS audited, messageStatus CONSUMED",
          st == 200 and (d.get("delivery") or {}).get("status") == "SUCCESS"
          and (d.get("delivery") or {}).get("result") == "audited" and d.get("messageStatus") == "CONSUMED",
          (st, r))
    d4 = deliveries(m1)
    check("attempt history kept (4 rows, 2 old FAILED retained) & latest per sub all SUCCESS",
          len(d4) == 4 and sum(1 for x in d4 if x[3] == "FAILED") == 2
          and latest_states(m1) == f"{min(sid_bad, sid_good)}:SUCCESS,{max(sid_bad, sid_good)}:SUCCESS",
          (d4, latest_states(m1)))
    st, r = call(f"/api/v1/erp/events/{m1}/compensate", "POST", {}, token=admin)
    check("compensate already CONSUMED message -> 400 invalid status", st == 400 and bool(err(r)), (st, err(r)))

    print("== ④ 消息级补偿：两个失败订阅，逐个修复 ==")
    st, sb1, raw = create_sub(f"P100-MB1-{SUF}", T2, "BOGUS")
    st2, sb2, raw2 = create_sub(f"P100-MB2-{SUF}", T2, "BOGUS")
    sid_b1, sid_b2 = sb1.get("subscription_id"), sb2.get("subscription_id")
    st, m2, raw = publish(T2, payload={"multi": "comp"}, max_retry=1)
    parts = wait_state(m2, lambda p: len(p) == 3 and p[0] == "FAILED")
    dm2 = deliveries(m2)
    check("message m2 FAILED with 2 FAILED deliveries", len(parts) == 3 and parts[0] == "FAILED"
          and len(dm2) == 2 and all(x[3] == "FAILED" for x in dm2), (parts, dm2))
    set_handler(sid_b1, "AUDIT")
    st, r = call(f"/api/v1/erp/events/{m2}/compensate", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("compensate #1 after fixing 1 of 2 -> compensated=2 succeeded=1 failed=1, message stays FAILED",
          st == 200 and d.get("compensated") == 2 and d.get("succeeded") == 1 and d.get("failed") == 1
          and d.get("messageStatus") == "FAILED" and len(deliveries(m2)) == 4,
          (st, r, deliveries(m2)))
    set_handler(sid_b2, "NOTICE")
    st, r = call(f"/api/v1/erp/events/{m2}/compensate", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("compensate #2 after fixing remaining sub -> compensated=1 succeeded=1 failed=0, message CONSUMED",
          st == 200 and d.get("compensated") == 1 and d.get("succeeded") == 1 and d.get("failed") == 0
          and d.get("messageStatus") == "CONSUMED",
          (st, r, deliveries(m2)))
    dm2b = deliveries(m2)
    notice2 = psql(f"SELECT count(*) FROM sys_notice WHERE tenant_id='000000' AND notice_title='事件通知: {T2}'[:50]" if False else
                   f"SELECT count(*) FROM sys_notice WHERE tenant_id='000000' AND notice_title='{('事件通知: ' + T2)[:50]}'")
    check("m2 has 5 attempts, latest both SUCCESS, NOTICE wrote sys_notice",
          len(dm2b) == 5 and latest_states(m2) == f"{min(sid_b1, sid_b2)}:SUCCESS,{max(sid_b1, sid_b2)}:SUCCESS" and notice2 == "1",
          (len(dm2b), latest_states(m2), notice2))
    st, r = call("/api/v1/erp/events/999999999999/compensate", "POST", {}, token=admin)
    check("compensate nonexistent message -> 404", st == 404, st)

    print("== ⑤ PENDING（重试退避中）消息补偿 ==")
    st, sp, raw = create_sub(f"P100-PEND-{SUF}", T3, "BOGUS")
    sid_p = sp.get("subscription_id")
    st, m3, raw = publish(T3, payload={"pending": True}, max_retry=5)
    parts = wait_state(m3, lambda p: len(p) == 3 and p[0] == "PENDING" and p[1] == "1")
    check("m3 in PENDING retry_count=1 after BOGUS failure", len(parts) == 3 and parts[0] == "PENDING" and parts[1] == "1", parts)
    set_handler(sid_p, "AUDIT")
    st, r = call(f"/api/v1/erp/events/{m3}/compensate", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("compensate PENDING message -> succeeded=1, message CONSUMED (no longer retried)",
          st == 200 and d.get("compensated") == 1 and d.get("succeeded") == 1 and d.get("messageStatus") == "CONSUMED",
          (st, r))
    time.sleep(2)
    check("message remains CONSUMED afterwards", msg_state(m3)[:1] == ["CONSUMED"], msg_state(m3))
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
    psql("DELETE FROM sys_notice WHERE tenant_id='000000' AND notice_title LIKE '事件通知: P100%'")
    left = psql(f"SELECT count(*) FROM ext_event_subscription WHERE name LIKE 'P100-%-{SUF}'")
    check("phase100 fixture cleanup", left == "0", left)
    print(f"\nDay 99 phase100 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
