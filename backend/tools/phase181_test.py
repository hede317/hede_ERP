#!/usr/bin/env python3
"""hede_ERP Day 180 回归：IoT OTA 安全深化。
覆盖 UNKNOWN 人工核验（字段校验、绑定校验、幂等、证据摘要、互锁释放）、
UNKNOWN 任务重试互锁，以及工业 OTA 回执受控重排与证据追加。
用法：python3 backend/tools/phase181_test.py
"""
import hashlib
import json
import subprocess
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
P = 0
F = 0
SUF = str(int(time.time() * 1000) % 1000000000)
NOW = int(time.time() * 1000)
TASK1 = 880000000000 + int(SUF[-6:])
TASK2 = TASK1 + 1
CMD1 = 770000000000 + int(SUF[-6:])
CMD2 = CMD1 + 1
DEV = 660000000000 + int(SUF[-6:])
PROD = 550000000000 + int(SUF[-6:])
FW = 440000000000 + int(SUF[-6:])
RECEIPT = f"rc181{SUF}"
EVENT = f"ev181{SUF}"
IND_TASK = f"ind181{SUF}"


def call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read().decode() or "{}")
    except urllib.error.HTTPError as e:
        text = e.read().decode()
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


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {"tenantId": TENANT, "username": "admin", "password": "admin123", "code": d.get("debugCode"), "uuid": d.get("uuid")})
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def ok(r):
    return r[0] == 200 and isinstance(r[1], dict) and r[1].get("ok") is True


def data(r):
    return r[1].get("data") if isinstance(r[1], dict) else None


def msg(r):
    return (r[1].get("error") or r[1].get("msg") or r[1].get("message") or "") if isinstance(r[1], dict) else ""


def q(v):
    return "'" + str(v).replace("'", "''") + "'"


def sha_of(task, device, command, version, obs_sha, slot, note, ref, operator):
    # 只用于预测 evidence 摘要不依赖；真实摘要由服务端生成后直接查库核对。
    return hashlib.sha256(f"{task}:{device}:{command}".encode()).hexdigest()


def cleanup():
    psql(f"DELETE FROM iot_ota_execution_evidence WHERE task_id IN ({TASK1},{TASK2})")
    psql(f"DELETE FROM iot_ota_execution WHERE task_id IN ({TASK1},{TASK2})")
    psql(f"DELETE FROM iot_control_operation WHERE operation_kind='OTA' AND operation_id IN ({TASK1},{TASK2})")
    psql(f"DELETE FROM iot_ota_task WHERE task_id IN ({TASK1},{TASK2})")
    psql(f"DELETE FROM iot_industrial_evidence WHERE receipt_id={q(RECEIPT)}")
    psql(f"DELETE FROM iot_industrial_task WHERE task_id={q(IND_TASK)}")
    psql(f"DELETE FROM iot_industrial_event WHERE receipt_id={q(RECEIPT)}")
    psql(f"DELETE FROM iot_ingress_receipt WHERE receipt_id={q(RECEIPT)}")
    psql(f"DELETE FROM iot_firmware WHERE firmware_id={FW}")
    psql(f"DELETE FROM iot_device WHERE device_id={DEV}")
    psql(f"DELETE FROM iot_product WHERE product_id={PROD}")


def setup():
    psql(f"INSERT INTO iot_product (product_id, tenant_id, product_code, product_name, protocol_type, status) VALUES ({PROD}, {q(TENANT)}, {q('P181' + SUF[-6:])}, 'OTA测试产品', 'MQTT', 'ACTIVE')")
    psql(f"INSERT INTO iot_firmware (firmware_id, tenant_id, firmware_name, product_key, hardware_model, version, status) VALUES ({FW}, {q(TENANT)}, 'OTA测试固件', {q('P181' + SUF[-6:])}, 'H1', 'v2.0.0', 'RELEASED')")
    psql(f"INSERT INTO iot_device (device_id, tenant_id, device_code, device_name, product_id, product_name, protocol_type, connection_status, status) VALUES ({DEV}, {q(TENANT)}, {q('DEV181' + SUF[-6:])}, 'OTA测试设备', {PROD}, 'OTA测试产品', 'MQTT', 'ONLINE', 'ACTIVE')")
    # UNKNOWN 任务与完整绑定
    psql(f"INSERT INTO iot_ota_task (task_id, tenant_id, firmware_id, target_version, current_version, device_id, device_code, command_id, status, progress, retry_count, operator_id, operator_name) VALUES ({TASK1}, {q(TENANT)}, {FW}, 'v2.0.0', 'v1.0.0', {DEV}, {q('DEV181' + SUF[-6:])}, {CMD1}, 'UNKNOWN', 40, 0, 1, 'admin')")
    psql(f"INSERT INTO iot_ota_execution (tenant_id, task_id, device_id, device_code, firmware_id, command_id, phase, attempt, total_bytes, sha256, authorization_hash, issued_at_ms, expires_at_ms, updated_at_ms) VALUES ({q(TENANT)}, {TASK1}, {DEV}, {q('DEV181' + SUF[-6:])}, {FW}, {CMD1}, 'UNKNOWN', 1, 2048, {q('a' * 64)}, {q(hashlib.md5(('auth1' + SUF).encode()).hexdigest())}, {NOW - 1000}, {NOW + 3600000}, {NOW})")
    psql(f"INSERT INTO iot_control_operation (tenant_id, operation_kind, operation_id, device_id, command_id, phase, expires_at_ms, confirmed_at_ms, operator_id, operator_name, updated_at_ms) VALUES ({q(TENANT)}, 'OTA', {TASK1}, {DEV}, {CMD1}, 'UNKNOWN', {NOW + 3600000}, {NOW - 1000}, 1, 'admin', {NOW})")
    # 工业 OTA 回执任务：完整收据、事件、升级任务、控制期限
    psql(f"INSERT INTO iot_ota_task (task_id, tenant_id, firmware_id, target_version, current_version, device_id, device_code, command_id, status, progress, retry_count, operator_id, operator_name) VALUES ({TASK2}, {q(TENANT)}, {FW}, 'v2.0.0', 'v1.0.0', {DEV}, {q('DEV181' + SUF[-6:])}, {CMD2}, 'SUCCESS', 100, 0, 1, 'admin')")
    psql(f"INSERT INTO iot_ota_execution (tenant_id, task_id, device_id, device_code, firmware_id, command_id, phase, attempt, total_bytes, sha256, authorization_hash, issued_at_ms, expires_at_ms, updated_at_ms) VALUES ({q(TENANT)}, {TASK2}, {DEV}, {q('DEV181' + SUF[-6:])}, {FW}, {CMD2}, 'COMPLETED', 1, 2048, {q('b' * 64)}, {q(hashlib.md5(('auth2' + SUF).encode()).hexdigest())}, {NOW - 5000}, {NOW + 3600000}, {NOW - 1000})")
    psql(f"INSERT INTO iot_control_operation (tenant_id, operation_kind, operation_id, device_id, command_id, phase, expires_at_ms, confirmed_at_ms, operator_id, operator_name, updated_at_ms) VALUES ({q(TENANT)}, 'OTA', {TASK2}, {DEV}, {CMD2}, 'CONFIRMED', {NOW + 3600000}, {NOW - 4000}, 1, 'admin', {NOW - 1000})")
    psql(f"INSERT INTO iot_ingress_receipt (receipt_id, tenant_id, device_id, message_id, payload_hash, model_version, raw_payload, source_protocol, ingest_mode, committed_at_ms, receive_day) VALUES ({q(RECEIPT)}, {q(TENANT)}, {DEV}, {q('m181' + SUF)}, {q('c' * 64)}, 'sim-v1', '{{}}', 'HTTP', 'LIVE', {NOW - 2000}, {int(time.time() // 86400)})")
    raw = json.dumps({"otaTaskId": TASK2, "commandId": CMD2}, separators=(",", ":"))
    psql(f"INSERT INTO iot_industrial_event (event_id, tenant_id, receipt_id, event_index, device_id, device_code, product_id, event_code, event_name, event_type, alarm_flag, event_level, alert_type, model_version, model_snapshot, definition_snapshot, event_hash, raw_payload, quality, source_protocol, ingest_mode, collect_time_ms, receive_time_ms, retain_until_ms, process_status) VALUES ({q(EVENT)}, {q(TENANT)}, {q(RECEIPT)}, 0, {DEV}, {q('DEV181' + SUF[-6:])}, {PROD}, 'OTA_RESULT', 'OTA结果', 'INFO', 0, 'LOW', 'OTA', 'sim-v1', '{{}}', '{{}}', {q(hashlib.md5(raw.encode()).hexdigest())}, {q(raw)}, 'GOOD', 'HTTP', 'LIVE', {NOW - 2000}, {NOW - 2000}, {NOW + 86400000}, 'PENDING')")
    payload = json.dumps({"receiptId": RECEIPT, "mode": "LIVE", "replay": False, "eventCount": 1}, separators=(",", ":"))
    psql(f"INSERT INTO iot_industrial_task (task_id, tenant_id, receipt_id, task_type, business_key, payload, status, attempts, due_at_ms, created_at_ms) VALUES ({q(IND_TASK)}, {q(TENANT)}, {q(RECEIPT)}, 'EVENT_EVALUATE', {q(RECEIPT)}, {q(payload)}, 'DEAD', 3, {NOW - 1000}, {NOW - 1000})")


def main():
    token = login()
    try:
        cleanup()
        setup()
        # ---------------- UNKNOWN 人工核验 ----------------
        r = call(f"/api/v1/iot/ota/{TASK1}/unknown-verification", token=token)
        check("UNKNOWN核验初始查询", ok(r) and data(r).get("taskId") == TASK1 and data(r).get("verified") is False and data(r).get("interlockReleased") is False, r)

        r = call(f"/api/v1/iot/ota/{TASK1}/retry", "PUT", {}, token=token)
        check("未核验UNKNOWN拒绝重试", not ok(r) and "人工核验" in msg(r), r)
        check("拒绝后任务仍为UNKNOWN", psql(f"SELECT status FROM iot_ota_task WHERE task_id={TASK1}") == "UNKNOWN", "")

        base = {"deviceId": DEV, "commandId": CMD1, "confirmed": True, "notExecuted": True, "observedVersion": "v1.0.0", "observedSha256": "d" * 64, "activeSlot": "A", "evidenceNote": "现场核对设备仍运行旧版本，活动槽文件摘要与目标包不同", "evidenceReference": "photo-181"}
        for label, patch in [
            ("缺notExecuted确认", {"notExecuted": False}),
            ("核验说明过短", {"evidenceNote": "太短"}),
            ("摘要非64位十六进制", {"observedSha256": "xyz"}),
            ("槽位非法", {"activeSlot": "C"}),
            ("设备编号不匹配", {"deviceId": DEV + 1}),
            ("指令编号不匹配", {"commandId": CMD1 + 1}),
            ("现场版本非原版本", {"observedVersion": "v2.0.0"}),
            ("现场摘要等于目标摘要", {"observedSha256": "a" * 64}),
        ]:
            b = dict(base); b.update(patch)
            r = call(f"/api/v1/iot/ota/{TASK1}/unknown-verification", "POST", b, token=token)
            check(f"UNKNOWN核验拒绝-{label}", not ok(r), r)

        r = call(f"/api/v1/iot/ota/{TASK1}/unknown-verification", "POST", base, token=token)
        check("UNKNOWN人工核验成功", ok(r) and data(r).get("verified") is True and data(r).get("interlockReleased") is True and data(r).get("outcome") == "MANUAL_NOT_EXECUTED" and data(r).get("serverVerified") is False and data(r).get("observedVersion") == "v1.0.0" and data(r).get("observedSha256") == "d" * 64, r)
        eid = (data(r) or {}).get("evidenceId")
        check("UNKNOWN核验证据已追加", bool(eid) and psql(f"SELECT count(*) FROM iot_ota_execution_evidence WHERE task_id={TASK1} AND outcome='MANUAL_NOT_EXECUTED'") == "1", eid)
        row = psql(f"SELECT payload_sha256||'|'||payload_snapshot FROM iot_ota_execution_evidence WHERE evidence_id={q(eid)}")
        stored_sha, stored_payload = (row.split("|", 1) + [""])[:2]
        check("UNKNOWN核验证据摘要完整", len(stored_sha.strip()) == 64 and hashlib.sha256(stored_payload.encode()).hexdigest() == stored_sha.strip(), stored_sha)
        r = call(f"/api/v1/iot/ota/{TASK1}/unknown-verification", "POST", base, token=token)
        check("UNKNOWN核验幂等返回原证据", ok(r) and data(r).get("evidenceId") == eid and psql(f"SELECT count(*) FROM iot_ota_execution_evidence WHERE task_id={TASK1} AND outcome='MANUAL_NOT_EXECUTED'") == "1", r)
        changed = dict(base); changed["evidenceNote"] = "现场核对发现设备仍运行旧版本，但补充了第二份不同说明"
        r = call(f"/api/v1/iot/ota/{TASK1}/unknown-verification", "POST", changed, token=token)
        check("UNKNOWN核验拒绝覆盖已有记录", not ok(r), r)
        r = call(f"/api/v1/iot/ota/{TASK1}/unknown-verification", token=token)
        check("UNKNOWN核验结果可回读", ok(r) and data(r).get("verified") is True and (data(r).get("verification") or {}).get("evidenceId") == eid and (data(r).get("verification") or {}).get("evidenceNote") == base["evidenceNote"], r)
        r = call(f"/api/v1/iot/ota/{TASK1}/retry", "PUT", {}, token=token)
        check("人工核验后可重试UNKNOWN", ok(r) and (data(r) or {}).get("status") == "PENDING", r)

        # ---------------- 工业 OTA 回执受控重排 ----------------
        r = call("/api/v1/iot/industrial/otaEvents/not-exist-181/retry", "POST", {}, token=token)
        check("工业OTA回执拒绝不存在任务", not ok(r), r)
        r = call(f"/api/v1/iot/industrial/otaEvents/{IND_TASK}/retry", "POST", {}, token=token)
        check("工业OTA回执受控重排成功", ok(r) and data(r).get("retried") is True and data(r).get("status") == "PENDING" and (data(r).get("evidence") or {}).get("operation") == "OTA_EVENT_TASK_RETRY", r)
        check("工业任务状态已重置PENDING", psql(f"SELECT status||':'||attempts||':'||COALESCE(last_error,'') FROM iot_industrial_task WHERE task_id={q(IND_TASK)}") == "PENDING:0:", "")
        check("工业重排证据已追加", psql(f"SELECT count(*) FROM iot_industrial_evidence WHERE receipt_id={q(RECEIPT)} AND evidence_json LIKE '%OTA_EVENT_TASK_RETRY%'") == "1", "")
        r = call(f"/api/v1/iot/industrial/otaEvents/{IND_TASK}/retry", "POST", {}, token=token)
        check("工业OTA回执不重复重排", not ok(r), r)

        # 事件载荷指令与升级任务不一致时必须拒绝
        bad_raw = json.dumps({"otaTaskId": TASK2, "commandId": CMD2 + 99}, separators=(",", ":"))
        psql(f"UPDATE iot_industrial_event SET raw_payload={q(bad_raw)} WHERE event_id={q(EVENT)}")
        psql(f"UPDATE iot_industrial_task SET status='DEAD' WHERE task_id={q(IND_TASK)}")
        r = call(f"/api/v1/iot/industrial/otaEvents/{IND_TASK}/retry", "POST", {}, token=token)
        check("工业OTA回执拒绝错绑指令", not ok(r), r)
        # replay / 过期任务也必须拒绝
        psql(f"UPDATE iot_industrial_event SET raw_payload={q(json.dumps({'otaTaskId': TASK2, 'commandId': CMD2}, separators=(',', ':')))} WHERE event_id={q(EVENT)}")
        repl = json.dumps({"receiptId": RECEIPT, "mode": "LIVE", "replay": True, "eventCount": 1}, separators=(",", ":"))
        psql(f"UPDATE iot_industrial_task SET payload={q(repl)} WHERE task_id={q(IND_TASK)}")
        r = call(f"/api/v1/iot/industrial/otaEvents/{IND_TASK}/retry", "POST", {}, token=token)
        check("工业OTA回执拒绝重放任务", not ok(r), r)
        psql(f"UPDATE iot_industrial_task SET payload={q(json.dumps({'receiptId': RECEIPT, 'mode': 'LIVE', 'replay': False, 'eventCount': 1}, separators=(',', ':')))}, created_at_ms={NOW - 90000000} WHERE task_id={q(IND_TASK)}")
        r = call(f"/api/v1/iot/industrial/otaEvents/{IND_TASK}/retry", "POST", {}, token=token)
        check("工业OTA回执拒绝超24小时任务", not ok(r), r)
    finally:
        cleanup()
    print(f"RESULT passed={P} failed={F}")
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()
