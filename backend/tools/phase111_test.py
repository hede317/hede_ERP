#!/usr/bin/env python3
"""hede_ERP Day 110 验证：事件投递失败批量重试/统计（phase111）
- GET /api/v1/erp/events/deliveries/stats：投递总数/成功/失败/待处理、成功率、仍失败的最新投递数、
  失败消息数、最近失败时间、byStatus / byHandler / byTopic；支持 messageId / subscriptionId / handler / topic 过滤；
- POST /api/v1/erp/events/deliveries/retry-failed：只重试每个 (message_id, subscription_id) 最新仍 FAILED 的投递，
  支持 messageId / subscriptionId / handler / topic / limit / dryRun；逐条追加新投递记录保留历史，
  handler 修复后自动成功并把消息补偿为 CONSUMED；已成功的最新投递不会被历史失败记录再次触发；
- 批量 limit 分批、remaining 统计、不存在的消息/订阅过滤返回空结果且不报错。

用法：python3 backend/tools/phase111_test.py
"""
import json, os, shutil, subprocess, time, urllib.error, urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = F = 0
SUF = "11101"


def psql(sql):
    b = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    p = subprocess.run([b, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if p.returncode != 0:
        print("  PSQL_ERR", p.stderr.strip()[:300])
    return p.stdout.strip()


def call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    data = None if body is None else json.dumps(body).encode()
    if data is None and method in ("POST", "PUT"):
        data = b""
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, json.loads(r.read().decode("utf-8", "replace"))
    except urllib.error.HTTPError as e:
        try:
            return e.code, json.loads(e.read().decode("utf-8", "replace"))
        except Exception:
            return e.code, {"error": str(e.reason)}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1; print("  PASS ", name)
    else:
        F += 1; print("  FAIL ", name, str(detail)[:650])


def login():
    _, c = call("/auth/code?lang=zh-CN")
    _, r = call("/auth/login?lang=zh-CN", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123",
        "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"], "clientId": "phase111-test"})
    return ((r or {}).get("data") or {}).get("access_token")


def msg_state(mid):
    raw = psql(f"SELECT status||'|'||COALESCE(retry_count,0)::text FROM ext_event_message WHERE message_id={int(mid or 0)}")
    return raw.split("|") if raw else []


def wait_failed(mid, timeout=20):
    deadline = time.time() + timeout
    st = msg_state(mid)
    while time.time() < deadline:
        if st and st[0] == "FAILED":
            return st
        time.sleep(0.5)
        st = msg_state(mid)
    return st


def msg_state_after(mid, want, timeout=8):
    deadline = time.time() + timeout
    st = msg_state(mid)
    while time.time() < deadline:
        if st and st[0] == want:
            return st
        time.sleep(0.3)
        st = msg_state(mid)
    return st


def deliveries(mid):
    raw = psql(f"SELECT delivery_id::text||'|'||subscription_id::text||'|'||handler||'|'||status||'|'||COALESCE(error,'') "
               f"FROM ext_event_delivery WHERE message_id={int(mid)} ORDER BY delivery_id")
    return [x.split("|") for x in raw.splitlines() if x.strip()]


def cleanup():
    ids = psql("SELECT string_agg(message_id::text, ',') FROM ext_event_message WHERE tenant_id='000000' AND topic LIKE 'P111.%'")
    if ids and ids != "":
        psql(f"DELETE FROM ext_event_delivery WHERE tenant_id='000000' AND message_id IN ({ids})")
    psql("DELETE FROM ext_event_message WHERE tenant_id='000000' AND topic LIKE 'P111.%'")
    sids = psql("SELECT string_agg(subscription_id::text, ',') FROM ext_event_subscription WHERE tenant_id='000000' AND name LIKE 'P111-%'")
    if sids and sids != "":
        psql(f"DELETE FROM ext_event_delivery WHERE tenant_id='000000' AND subscription_id IN ({sids})")
    psql("DELETE FROM ext_event_subscription WHERE tenant_id='000000' AND name LIKE 'P111-%'")
    psql("DELETE FROM sys_notice WHERE tenant_id='000000' AND (notice_title LIKE '%P111%' OR notice_content LIKE '%P111%')")


def publish(topic, payload, max_retry=1):
    st, r = call("/api/v1/erp/events/publish", "POST", {"topic": topic, "tag": topic, "payload": payload, "maxRetry": str(max_retry)}, token=admin)
    return st, ((r.get("data") or {}).get("message_id")), r


def create_sub(name, topic, handler):
    st, r = call("/api/v1/erp/events/subscriptions", "POST", {"name": name, "topic": topic, "tag": topic, "handler": handler}, token=admin)
    return st, (r.get("data") or {}).get("subscription_id"), r


admin = login()
check("admin login", bool(admin), admin)
cleanup()

T1 = f"P111.A.{SUF}"
T2 = f"P111.B.{SUF}"
try:
    # 场景 A：一个成功 NOTICE + 一个失败 BOGUS
    st1, sub_a, _ = create_sub(f"P111-NOTICE-{SUF}", T1, "NOTICE")
    st2, sub_b, _ = create_sub(f"P111-BOGUS-{SUF}", T1, "BOGUS")
    check("create NOTICE + BOGUS subscriptions", st1 == 200 and st2 == 200 and bool(sub_a) and bool(sub_b), (st1, st2, sub_a, sub_b))
    st, m1, r = publish(T1, {"hello": "p111-a"})
    parts = wait_failed(m1)
    d1 = deliveries(m1)
    check("message m1 FAILED with 1 SUCCESS + 1 FAILED delivery",
          st == 200 and parts and parts[0] == "FAILED" and len(d1) == 2 and sorted(x[3] for x in d1) == ["FAILED", "SUCCESS"], (st, parts, d1))
    bad1 = next(x for x in d1 if x[3] == "FAILED")
    good1 = next(x for x in d1 if x[3] == "SUCCESS")

    # 统计：按消息过滤
    st, r = call(f"/api/v1/erp/events/deliveries/stats?messageId={m1}", token=admin)
    s = r.get("data") or {}
    bh = {x.get("handler"): x for x in (s.get("byHandler") or [])}
    bt = {x.get("topic"): x for x in (s.get("byTopic") or [])}
    check("stats by message: total/success/failed/rate/failedMessages/retryable",
          st == 200 and s.get("total") == 2 and s.get("success") == 1 and s.get("failed") == 1 and s.get("pending") == 0
          and s.get("successRate") == "0.5000" and s.get("failedMessages") == 1 and s.get("retryableDeliveries") == 1
          and (s.get("byStatus") or {}).get("SUCCESS") == 1 and (s.get("byStatus") or {}).get("FAILED") == 1
          and bool(s.get("latestFailureTime")), (st, s))
    check("stats byHandler NOTICE/BOGUS and byTopic T1",
          bh.get("NOTICE", {}).get("success") == 1 and bh.get("NOTICE", {}).get("successRate") == "1.0000"
          and bh.get("BOGUS", {}).get("failed") == 1 and bh.get("BOGUS", {}).get("successRate") == "0.0000"
          and bt.get(T1, {}).get("total") == 2 and bt.get(T1, {}).get("failedMessages") == 1, (bh, bt))
    st, r = call(f"/api/v1/erp/events/deliveries/stats?topic={T1}&subscriptionId={sub_b}", token=admin)
    s = r.get("data") or {}
    check("stats filter topic+subscription exact", st == 200 and s.get("total") == 1 and s.get("failed") == 1 and s.get("failedMessages") == 1 and s.get("retryableDeliveries") == 1, (st, s))
    st, r = call("/api/v1/erp/events/deliveries/stats?messageId=999999999999", token=admin)
    s = r.get("data") or {}
    check("stats nonexistent message returns zeros", st == 200 and s.get("total") == 0 and s.get("successRate") == "0.0000" and s.get("byHandler") == [], (st, s))

    # dryRun 不执行
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"messageId": m1, "dryRun": True}, token=admin)
    d = r.get("data") or {}
    cand = (d.get("candidates") or [{}])[0]
    check("retry-failed dryRun: matched 1, no new delivery",
          st == 200 and d.get("dryRun") is True and d.get("matched") == 1 and d.get("candidateCount") == 1 and d.get("retried") == 0
          and d.get("succeeded") == 0 and d.get("remaining") == 1 and str(cand.get("failedDeliveryId")) == bad1[0]
          and cand.get("handler") == "BOGUS" and len(deliveries(m1)) == 2, (st, d, deliveries(m1)))

    # 未修复 handler：批量重试仍失败，追加新 FAILED 记录
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"messageId": m1}, token=admin)
    d = r.get("data") or {}
    it = (d.get("items") or [{}])[0]
    d_after = deliveries(m1)
    check("retry-failed still-broken: retried 1 failed 1, append delivery, message stays FAILED",
          st == 200 and d.get("matched") == 1 and d.get("retried") == 1 and d.get("succeeded") == 0 and d.get("failed") == 1
          and d.get("remaining") == 0 and it.get("status") == "FAILED" and str(it.get("failedDeliveryId")) == bad1[0]
          and int(str(it.get("deliveryId"))) > int(bad1[0]) and it.get("messageStatus") == "FAILED"
          and len(d_after) == 3 and sorted(x[3] for x in d_after) == ["FAILED", "FAILED", "SUCCESS"], (st, d, d_after))
    new_bad = [x for x in d_after if x[2] == "BOGUS"][-1]

    # 修复订阅 handler => NOTICE，批量重试成功并消息 CONSUMED
    psql(f"UPDATE ext_event_subscription SET handler='NOTICE' WHERE subscription_id={int(sub_b)}")
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"messageId": m1}, token=admin)
    d = r.get("data") or {}
    it = (d.get("items") or [{}])[0]
    d_after = deliveries(m1)
    m1_state = msg_state(m1)
    check("retry-failed fixed handler: succeeded 1, new SUCCESS, message CONSUMED",
          st == 200 and d.get("matched") == 1 and d.get("retried") == 1 and d.get("succeeded") == 1 and d.get("failed") == 0
          and it.get("status") == "SUCCESS" and str(it.get("failedDeliveryId")) == new_bad[0] and it.get("handler") == "NOTICE"
          and it.get("messageStatus") == "CONSUMED" and len(d_after) == 4 and d_after[-1][3] == "SUCCESS"
          and m1_state and m1_state[0] == "CONSUMED", (st, d, d_after, m1_state))
    # 再重试：最新投递已成功，不应重试历史 FAILED
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"messageId": m1}, token=admin)
    d = r.get("data") or {}
    check("retry-failed skips historical failures when latest SUCCESS",
          st == 200 and d.get("matched") == 0 and d.get("retried") == 0 and len(deliveries(m1)) == 4, (st, d, deliveries(m1)))
    st, r = call(f"/api/v1/erp/events/deliveries/stats?messageId={m1}", token=admin)
    s = r.get("data") or {}
    check("stats after compensation: history retained (2 success 2 failed), no retryable/failedMessages",
          st == 200 and s.get("total") == 4 and s.get("success") == 2 and s.get("failed") == 2 and s.get("successRate") == "0.5000"
          and s.get("failedMessages") == 0 and s.get("retryableDeliveries") == 0, (st, s))

    # 场景 B：两个失败 handler + 两条消息，limit 分批与 topic/handler 过滤
    st3, sub_c, _ = create_sub(f"P111-C-{SUF}", T2, "BOGUS")
    st4, sub_d, _ = create_sub(f"P111-D-{SUF}", T2, "BOGUS")
    st5, m2, _ = publish(T2, {"hello": "p111-b2"})
    st6, m3, _ = publish(T2, {"hello": "p111-b3"})
    wait_failed(m2); wait_failed(m3)
    check("m2/m3 FAILED each with 2 FAILED deliveries",
          len(deliveries(m2)) == 2 and all(x[3] == "FAILED" for x in deliveries(m2))
          and len(deliveries(m3)) == 2 and all(x[3] == "FAILED" for x in deliveries(m3)), (deliveries(m2), deliveries(m3)))
    st, r = call(f"/api/v1/erp/events/deliveries/stats?topic={T2}", token=admin)
    s = r.get("data") or {}
    bh2 = {x.get("handler"): x for x in (s.get("byHandler") or [])}
    check("stats T2: 4 failed, 2 failed messages, 4 retryable, BOGUS 4 failed",
          st == 200 and s.get("total") == 4 and s.get("failed") == 4 and s.get("success") == 0 and s.get("successRate") == "0.0000"
          and s.get("failedMessages") == 2 and s.get("retryableDeliveries") == 4
          and bh2.get("BOGUS", {}).get("total") == 4 and bh2.get("BOGUS", {}).get("failed") == 4, (st, s))
    st, r = call(f"/api/v1/erp/events/deliveries/stats?topic={T2}&subscriptionId={sub_c}", token=admin)
    s = r.get("data") or {}
    check("stats T2+sub_c: 2 failed, 2 failed messages", st == 200 and s.get("total") == 2 and s.get("failed") == 2 and s.get("failedMessages") == 2 and s.get("retryableDeliveries") == 2, (st, s))

    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"topic": T2, "limit": 2, "dryRun": True}, token=admin)
    d = r.get("data") or {}
    check("dryRun topic T2 limit 2: matched 4 candidateCount 2 remaining 4",
          st == 200 and d.get("matched") == 4 and d.get("candidateCount") == 2 and d.get("limit") == 2 and d.get("remaining") == 4, (st, d))
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"topic": T2, "limit": 2, "dryRun": True, "handler": "BOGUS"}, token=admin)
    d = r.get("data") or {}
    check("dryRun handler=BOGUS filter matches 4", st == 200 and d.get("matched") == 4 and d.get("candidateCount") == 2, (st, d))
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"topic": T2, "limit": 0, "dryRun": True}, token=admin)
    d = r.get("data") or {}
    check("limit=0 clamped to 1", st == 200 and d.get("limit") == 1 and d.get("candidateCount") == 1 and d.get("remaining") == 4, (st, d))

    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"topic": T2, "limit": 2}, token=admin)
    d = r.get("data") or {}
    check("batch retry limit 2: retried 2 failed 2 remaining 2 (new attempts appended)",
          st == 200 and d.get("matched") == 4 and d.get("retried") == 2 and d.get("failed") == 2 and d.get("remaining") == 2
          and len(d.get("items") or []) == 2 and len(deliveries(m2)) + len(deliveries(m3)) == 6, (st, d))

    psql(f"UPDATE ext_event_subscription SET handler='NOTICE' WHERE subscription_id IN ({int(sub_c)}, {int(sub_d)})")
    # 此时 4 条最新失败：首次未重试的 2 条 + 刚才重试仍失败的 2 条
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"topic": T2}, token=admin)
    d = r.get("data") or {}
    check("batch retry after fix: matched 4 retried 4 succeeded 4 failed 0 remaining 0",
          st == 200 and d.get("matched") == 4 and d.get("retried") == 4 and d.get("succeeded") == 4 and d.get("failed") == 0 and d.get("remaining") == 0,
          (st, d))
    m2s, m3s = msg_state_after(m2, "CONSUMED"), msg_state_after(m3, "CONSUMED")
    check("m2/m3 auto compensated to CONSUMED", m2s and m2s[0] == "CONSUMED" and m3s and m3s[0] == "CONSUMED", (m2s, m3s))
    st, r = call(f"/api/v1/erp/events/deliveries/stats?topic={T2}", token=admin)
    s = r.get("data") or {}
    check("stats T2 after fix: failedMessages 0 retryable 0, historical failed attempts retained (4 success/6 failed)",
          st == 200 and s.get("failedMessages") == 0 and s.get("retryableDeliveries") == 0 and s.get("successRate") == "0.4000"
          and s.get("success") == 4 and s.get("failed") == 6 and s.get("total") == 10, (st, s))

    # 边界：空 body / 不存在消息 / 不存在订阅
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", None, token=admin)
    d = r.get("data") or {}
    check("empty body retry-failed returns zero matched without error", st == 200 and d.get("matched") == 0 and d.get("retried") == 0, (st, d))
    st, r = call("/api/v1/erp/events/deliveries/retry-failed", "POST", {"messageId": 999999999999}, token=admin)
    d = r.get("data") or {}
    check("nonexistent messageId retry returns zero matched", st == 200 and d.get("matched") == 0 and d.get("retried") == 0, (st, d))
    st, r = call("/api/v1/erp/events/deliveries/stats?subscriptionId=999999999999", token=admin)
    s = r.get("data") or {}
    check("stats nonexistent subscription returns zeros", st == 200 and s.get("total") == 0 and s.get("byHandler") == [], (st, s))
finally:
    cleanup()
print(f"\nphase111: {P} passed, {F} failed")
raise SystemExit(0 if F == 0 else 1)
