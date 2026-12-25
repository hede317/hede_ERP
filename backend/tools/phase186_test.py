#!/usr/bin/env python3
"""hede_ERP Day 185 回归：IM SSE 跨实例推送兜底。
验证 /api/v1/erp/im/chat/stream 除本进程广播外，还能通过数据库轮询收到
另一实例（直接写入 ext_chat_message、不经过本进程 broadcast）的新消息。
用法：python3 backend/tools/phase186_test.py
"""
import json
import subprocess
import threading
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
P = 0
F = 0
SUF = str(int(time.time() * 1000) % 1000000000)


def call(path, method="GET", body=None, token=None, raw=False):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            text = r.read().decode()
            if raw:
                return r.status, text, dict(r.headers)
            try:
                return r.status, json.loads(text or "{}")
            except Exception:
                return r.status, {"raw": text[:400]}
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        if raw:
            return e.code, text, dict(e.headers)
        try:
            return e.code, json.loads(text)
        except Exception:
            return e.code, {"raw": text[:400]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": TENANT, "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def main():
    token = login()
    check("admin login", bool(token))
    st, r = call("/api/v1/erp/im/chat/groups", "POST", {"groupName": "P186-SSE-" + SUF}, token=token)
    group = r.get("data") or {}
    gid = group.get("group_id") or group.get("groupId")
    check("create chat group", st == 200 and gid is not None, r)

    received_event = {"connected": False, "messages": [], "error": None}
    stop = threading.Event()

    def reader():
        req = urllib.request.Request(
            f"{BASE}/api/v1/erp/im/chat/stream?groupId={gid}",
            headers={"Authorization": "Bearer " + token, "Accept": "text/event-stream"},
            method="GET",
        )
        try:
            with urllib.request.urlopen(req, timeout=40) as resp:
                event = ""
                while not stop.is_set():
                    raw = resp.readline()
                    if not raw:
                        break
                    line = raw.decode("utf-8", "replace").strip()
                    if line.startswith("event:"):
                        event = line[6:].strip()
                        if event == "connected":
                            received_event["connected"] = True
                    elif line.startswith("data:"):
                        data = line[5:].strip()
                        if event == "message":
                            received_event["messages"].append(data)
        except Exception as exc:  # noqa: BLE001
            received_event["error"] = str(exc)

    t = threading.Thread(target=reader, daemon=True)
    t.start()
    deadline = time.time() + 4
    while time.time() < deadline and not received_event["connected"] and not received_event["error"]:
        time.sleep(0.05)
    check("SSE connected event", received_event["connected"], received_event)

    mid = int(psql("SELECT COALESCE(MAX(message_id), 0) + 1000 FROM ext_chat_message") or "0")
    marker = "cross-instance-" + SUF
    sql = (
        "INSERT INTO ext_chat_message (message_id, tenant_id, group_id, sender_id, sender_name, content, msg_type, create_time, del_flag) "
        f"VALUES ({mid}, '{TENANT}', {int(gid)}, 1, 'other-node', '{marker}', 'TEXT', now(), '0')"
    )
    psql(sql)
    deadline = time.time() + 6
    got = False
    while time.time() < deadline:
        if any(marker in m for m in received_event["messages"]):
            got = True
            break
        time.sleep(0.1)
    check("SSE receives cross-instance DB message within 6s", got, received_event)
    if got:
        payload = next(m for m in received_event["messages"] if marker in m)
        try:
            obj = json.loads(payload)
            check("cross-instance message has message_id/group_id/content",
                  int(obj.get("message_id", 0)) == mid and int(obj.get("group_id", 0)) == int(gid) and obj.get("content") == marker, obj)
        except Exception as exc:  # noqa: BLE001
            check("cross-instance message JSON parse", False, exc)

    # 本进程广播消息仍应立即送达
    marker2 = "local-broadcast-" + SUF
    st, sent = call(f"/api/v1/erp/im/chat/groups/{gid}/messages", "POST",
                    {"content": marker2, "msg_type": "TEXT"}, token=token)
    check("send chat message via API", st == 200 and (sent.get("ok") is True), sent)
    deadline = time.time() + 4
    got2 = False
    while time.time() < deadline:
        if any(marker2 in m for m in received_event["messages"]):
            got2 = True
            break
        time.sleep(0.05)
    check("SSE receives local broadcast message quickly", got2, received_event)

    stop.set()
    psql(f"DELETE FROM ext_chat_message WHERE message_id = {mid};")
    psql(f"DELETE FROM ext_chat_message WHERE group_id = {int(gid)};")
    psql(f"DELETE FROM ext_chat_member WHERE group_id = {int(gid)};")
    psql(f"DELETE FROM ext_chat_group WHERE group_id = {int(gid)};")
    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())