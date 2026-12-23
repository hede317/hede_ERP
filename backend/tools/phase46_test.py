#!/usr/bin/env python3
"""hede_ERP Day 46 回归：IoT 核心动作层（iot_core）。
覆盖设备状态/运维、分组标签、告警处理、指令下发、事件处理、固件/OTA、网关配置与作业、
工业死信/存储、物模型发布、仿真运行。
用法：python3 backend/tools/phase46_test.py
"""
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
SUF = str(int(time.time()) % 1000000)


def call(path, method="GET", body=None, token=None):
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
        with urllib.request.urlopen(req) as r:
            data = r.read()
            return r.status, json.loads(data.decode() or "{}")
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
        print("  FAIL ", name, str(detail)[:400])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": TENANT, "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def next_id(table, col):
    return int(psql(f"SELECT COALESCE(MAX({col}),0)+1 FROM {table}") or 1)


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def main():
    global P, F
    token = login()
    check("登录成功", bool(token))
    ADMIN = int(psql("SELECT user_id FROM sys_user WHERE tenant_id='000000' AND user_name='admin' LIMIT 1") or 1)
    NOW = int(time.time() * 1000)

    # ---------------- fixtures ----------------
    PID = next_id("iot_product", "product_id")
    PCODE = "P46" + SUF
    psql(f"INSERT INTO iot_product (product_id, tenant_id, product_code, product_name, product_type, protocol_type, status, create_time, update_time) "
         f"VALUES ({PID}, '{TENANT}', '{PCODE}', '测试产品46', 'WORK', 'MQTT', '0', NOW(), NOW())")

    DID = next_id("iot_device", "device_id")
    DCODE = "D46" + SUF
    psql(f"INSERT INTO iot_device (device_id, tenant_id, device_code, device_name, product_id, product_name, protocol_type, connection_status, "
         f"device_secret, firmware_version, status, create_time, update_time, del_flag, mes_binding_version) "
         f"VALUES ({DID}, '{TENANT}', '{DCODE}', '测试设备46', {PID}, '测试产品46', 'MQTT', 'OFFLINE', 'old-secret', 'v1.0.0', '0', NOW(), NOW(), '0', 0)")
    psql(f"INSERT INTO iot_device_activity (tenant_id, device_id, last_report_ms, last_live_ms) VALUES ('{TENANT}', {DID}, {NOW}-1000, {NOW}-1000)")

    RID = next_id("iot_alert_rule", "rule_id")
    psql(f"INSERT INTO iot_alert_rule (rule_id, tenant_id, rule_name, product_id, device_id, property_code, compare_operator, threshold, duration_sec, "
         f"debounce_sec, alert_type, alert_level, enabled, create_time, update_time) "
         f"VALUES ({RID}, '{TENANT}', '温度过高46', {PID}, {DID}, 'temperature', '>', 80, 0, 0, 'PROPERTY', 'HIGH', '0', NOW(), NOW())")
    AID = next_id("iot_alert_record", "alert_id")
    psql(f"INSERT INTO iot_alert_record (alert_id, tenant_id, rule_id, source, device_id, device_code, product_id, property_code, alert_type, alert_level, "
         f"compare_operator, threshold, trigger_value, alert_message, status, active_flag, trigger_time, last_trigger_time) "
         f"VALUES ({AID}, '{TENANT}', {RID}, 'DEVICE', {DID}, '{DCODE}', {PID}, 'temperature', 'PROPERTY', 'HIGH', '>', 80, 92, '温度过高46', '0', 1, NOW(), NOW())")
    LOGID = next_id("iot_alert_notify_log", "log_id")
    psql(f"INSERT INTO iot_alert_notify_log (log_id, tenant_id, alert_id, channel, target, status, message, create_time) "
         f"VALUES ({LOGID}, '{TENANT}', {AID}, 'SMS', '13800000000', 'SENT', '温度告警46', NOW())")

    GID = next_id("iot_device_group", "group_id")
    psql(f"INSERT INTO iot_device_group (group_id, tenant_id, parent_id, ancestors, group_code, group_name, order_num, status, create_time, update_time, del_flag) "
         f"VALUES ({GID}, '{TENANT}', 0, '0', 'G46{SUF}', '测试分组46', 1, '0', NOW(), NOW(), '0')")
    TAGID = next_id("iot_device_tag", "tag_id")
    psql(f"INSERT INTO iot_device_tag (tag_id, tenant_id, tag_name, tag_color, create_time, update_time, del_flag) "
         f"VALUES ({TAGID}, '{TENANT}', '重点设备46{SUF}', '#FF0000', NOW(), NOW(), '0')")

    FID = next_id("iot_firmware", "firmware_id")
    psql(f"INSERT INTO iot_firmware (firmware_id, tenant_id, firmware_name, product_key, hardware_model, version, file_name, file_size, checksum_type, checksum, status, create_time, update_time, del_flag) "
         f"VALUES ({FID}, '{TENANT}', '固件46', '{PCODE}', 'HW46', 'v2.0.0', 'fw46.bin', 2048, 'SHA256', '{'a'*64}', 'DRAFT', NOW(), NOW(), '0')")
    psql(f"INSERT INTO iot_firmware_artifact (tenant_id, firmware_id, oss_id, size_bytes, sha256, verified_at_ms) "
         f"VALUES ('{TENANT}', {FID}, 46, 2048, '{'a'*64}', {NOW})")

    EID = next_id("iot_device_event", "event_id")
    psql(f"INSERT INTO iot_device_event (event_id, tenant_id, device_id, device_code, product_id, event_code, event_name, event_level, event_time, receive_time, payload, quality, process_status, create_time) "
         f"VALUES ({EID}, '{TENANT}', {DID}, '{DCODE}', {PID}, 'overheat', '过热事件46', 'HIGH', NOW(), NOW(), '{{}}', 'GOOD', '0', NOW())")

    DATAID = next_id("iot_device_data", "data_id")
    psql(f"INSERT INTO iot_device_data (data_id, tenant_id, device_id, device_code, property_code, property_name, data_type, numeric_value, unit, collect_time, receive_time, quality) "
         f"VALUES ({DATAID}, '{TENANT}', {DID}, '{DCODE}', 'temperature', '温度', 'INT', 36.5, '℃', NOW(), NOW(), 'GOOD')")
    SAMPLE = next_id("iot_telemetry_sample", "sample_id")
    RECEIPT = "rcpt46" + SUF
    DAY = 20261223
    psql(f"INSERT INTO iot_telemetry_sample (sample_id, receive_day, receipt_id, tenant_id, device_id, device_code, product_id, property_code, property_name, data_type, numeric_value, unit, model_version, collect_time_ms, receive_time_ms, quality, source_protocol, ingest_mode) "
         f"VALUES ({SAMPLE}, {DAY}, '{RECEIPT}', '{TENANT}', {DID}, '{DCODE}', {PID}, 'temperature', '温度', 'INT', 36.5, '℃', 'v1', {NOW}-5000, {NOW}-5000, 'GOOD', 'MQTT', 'LIVE')")
    psql(f"INSERT INTO iot_telemetry_latest (tenant_id, device_id, property_code, sample_id, receive_day, receipt_id, device_code, product_id, property_name, data_type, numeric_value, unit, model_version, collect_time_ms, receive_time_ms, quality, source_protocol, ingest_mode) "
         f"VALUES ('{TENANT}', {DID}, 'temperature', {SAMPLE}, {DAY}, '{RECEIPT}', '{DCODE}', {PID}, '温度', 'INT', 36.5, '℃', 'v1', {NOW}-5000, {NOW}-5000, 'GOOD', 'MQTT', 'LIVE')")
    psql(f"INSERT INTO iot_telemetry_minute (bucket_month, tenant_id, device_id, property_code, model_version, bucket_minute_ms, unit, sample_count, good_count, bad_count, min_value, max_value, sum_value, last_value, last_sample_ms, updated_at_ms) "
         f"VALUES (202612, '{TENANT}', {DID}, 'temperature', 'v1', {(NOW // 60000) * 60000}, '℃', 2, 2, 0, 35, 37, 72, 36.5, {NOW}-5000, {NOW})")

    GWID = next_id("iot_gateway", "gateway_id")
    psql(f"INSERT INTO iot_gateway (gateway_id, tenant_id, gateway_code, gateway_name, agent_endpoint, token_env, enabled, heartbeat_timeout_seconds, connection_failed) "
         f"VALUES ({GWID}, '{TENANT}', 'GW46{SUF}', '测试网关46', 'http://127.0.0.1:9999', 'GW_TOKEN', 1, 60, 0)")

    DEADID = "dead46" + SUF
    psql(f"INSERT INTO iot_industrial_dead_letter (dead_id, tenant_id, reason, payload, status, created_at_ms) "
         f"VALUES ('{DEADID}', '{TENANT}', 'parse-error', '{{}}', 'PENDING', {NOW})")
    TASKID = "itask46" + SUF
    psql(f"INSERT INTO iot_industrial_task (task_id, tenant_id, task_type, business_key, payload, status, attempts, due_at_ms, created_at_ms) "
         f"VALUES ('{TASKID}', '{TENANT}', 'PROCESS', 'bk46{SUF}', '{{}}', 'FAILED', 1, {NOW}, {NOW})")

    # ---------------- 设备 ----------------
    r = call(f"/api/v1/iot/device/{DID}/latest", token=token)
    check("设备最新遥测", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/status", token=token)
    check("设备状态", ok(r) and data(r).get("online") is True and data(r).get("activeAlerts") == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/data?limit=10", token=token)
    check("设备数据", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/realtime", token=token)
    check("设备实时", ok(r) and (data(r).get("device") or {}).get("deviceCode") == DCODE, r)
    r = call(f"/api/v1/iot/device/{DID}/resetSecret", "PUT", {}, token=token)
    check("重置设备密钥", ok(r) and str(data(r).get("deviceSecret", "")).startswith("sec-"), r)
    r = call(f"/api/v1/iot/device/{DID}/ops", token=token)
    check("设备运维聚合", ok(r) and len(data(r).get("activeAlerts", [])) == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/lifecycle", "PUT", {"action": "disable"}, token=token)
    check("设备生命周期禁用", ok(r) and (data(r).get("device") or {}).get("status") == "1", r)
    r = call(f"/api/v1/iot/device/{DID}/lifecycle", "PUT", {"action": "online"}, token=token)
    check("设备生命周期上线", ok(r) and (data(r).get("device") or {}).get("connectionStatus") == "ONLINE", r)
    r = call(f"/api/v1/iot/device/{DID}/mesLink", "PUT", {"mesEquipmentId": 4601}, token=token)
    check("设备MES绑定", ok(r) and data(r).get("mesEquipmentId") == 4601 and data(r).get("mesBindingVersion") == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/mesLink", token=token)
    check("设备MES查询", ok(r) and data(r).get("linked") is True, r)
    r = call(f"/api/v1/iot/device/{DID}/snapshot", token=token)
    check("设备快照", ok(r) and len(data(r).get("telemetry", [])) == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/modelVersion", "POST", {"modelVersion": "tsl-v1", "reason": "test"}, token=token)
    check("设备物模型绑定", ok(r) and data(r).get("revision") == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/modelVersion", token=token)
    check("设备物模型版本历史", ok(r) and len(data(r).get("history", [])) == 1, r)
    r = call("/api/v1/iot/device/export", "POST", {}, token=token)
    check("设备导出", ok(r) and data(r).get("total", 0) >= 1, r)

    # ---------------- 分组 / 标签 ----------------
    r = call("/api/v1/iot/deviceGroup/assign", "PUT", {"groupId": GID, "deviceIds": [DID]}, token=token)
    check("设备分组分配", ok(r) and data(r).get("assigned") == 1, r)
    r = call(f"/api/v1/iot/deviceGroup/{GID}/deviceIds", token=token)
    check("分组成员查询", ok(r) and data(r).get("total") == 1, r)
    r = call("/api/v1/iot/deviceTag/bind", "PUT", {"deviceId": DID, "tagIds": [TAGID]}, token=token)
    check("设备标签绑定", ok(r) and data(r).get("bound") == 1, r)
    r = call(f"/api/v1/iot/deviceTag/device/{DID}", token=token)
    check("设备标签查询", ok(r) and data(r).get("total") == 1, r)
    r = call("/api/v1/iot/deviceTag/optionList", token=token)
    check("标签选项", ok(r) and any(i.get("tagId") == TAGID for i in data(r).get("items", [])), r)
    r = call("/api/v1/iot/alertRule/optionList", token=token)
    check("告警规则选项", ok(r) and any(i.get("ruleId") == RID for i in data(r).get("items", [])), r)
    r = call("/api/v1/iot/firmware/optionList", token=token)
    check("固件选项", ok(r) and any(i.get("firmwareId") == FID for i in data(r).get("items", [])), r)

    # ---------------- 告警 ----------------
    r = call(f"/api/v1/iot/alert/{AID}", token=token)
    check("告警详情", ok(r) and (data(r).get("alert") or {}).get("alertId") == AID and len(data(r).get("notifyLogs", [])) == 1, r)
    r = call(f"/api/v1/iot/alert/notifyLog/{AID}", token=token)
    check("告警通知日志", ok(r) and data(r).get("total") == 1, r)
    r = call("/api/v1/iot/alert/ack", "POST", {"alertId": AID, "remark": "已知悉"}, token=token)
    check("告警确认", ok(r) and data(r).get("affected") == 1, r)
    r = call("/api/v1/iot/alert/recover", "POST", {"alertId": AID, "remark": "已恢复", "resolveValue": 70}, token=token)
    check("告警恢复", ok(r) and data(r).get("affected") == 1, r)
    r = call("/api/v1/iot/alert/export", "POST", {}, token=token)
    check("告警导出", ok(r) and data(r).get("total", 0) >= 1, r)
    r = call("/api/v1/iot/alertRule/changeEnabled", "PUT", {"ruleId": RID, "enabled": True}, token=token)
    check("告警规则启停", ok(r) and data(r).get("enabled") == "0", r)
    r = call("/api/v1/iot/alertRule/changeEnabled", "PUT", {"ruleId": RID, "enabled": False}, token=token)
    check("告警规则停用", ok(r) and data(r).get("enabled") == "1", r)

    # ---------------- 指令 ----------------
    r = call("/api/v1/iot/command/propertySet", "POST", {"deviceId": DID, "propertyCode": "targetTemp", "value": 26}, token=token)
    check("属性设置下发", ok(r) and data(r).get("status") == "PENDING" and data(r).get("commandId"), r)
    CMD1 = data(r).get("commandId")
    r = call("/api/v1/iot/command/serviceInvoke", "POST", {"deviceCode": DCODE, "serviceCode": "reboot", "params": {"delay": 1}}, token=token)
    check("服务调用下发", ok(r) and data(r).get("status") == "PENDING" and "service/reboot" in str(data(r).get("topic")), r)
    CMD2 = data(r).get("commandId")
    r = call(f"/api/v1/iot/command/{CMD1}", token=token)
    check("指令详情", ok(r) and (data(r).get("command") or {}).get("commandId") == CMD1, r)
    r = call(f"/api/v1/iot/command/{CMD1}/evidence", token=token)
    check("指令回执证据", ok(r) and isinstance(data(r).get("evidence"), list), r)
    r = call(f"/api/v1/iot/command/{CMD1}/resend", "PUT", {}, token=token)
    check("指令重发", ok(r) and data(r).get("retryOfCommandId") == CMD1 and data(r).get("commandId"), r)
    CMD3 = data(r).get("commandId")
    r = call(f"/api/v1/iot/command/{CMD1}/ota-recovery", token=token)
    check("指令OTA恢复查询", ok(r) and isinstance(data(r).get("items"), list), r)
    r = call(f"/api/v1/iot/command/{CMD1}/ota-recovery", "POST", {}, token=token)
    check("指令OTA恢复确认", ok(r) and data(r).get("commandId") == CMD1, r)

    # ---------------- 事件 ----------------
    r = call(f"/api/v1/iot/event/{EID}", token=token)
    check("事件详情", ok(r) and data(r).get("eventId") == EID, r)
    r = call("/api/v1/iot/event/process", "PUT", {"eventId": EID, "remark": "已处理"}, token=token)
    check("事件处理", ok(r) and data(r).get("affected") == 1, r)
    r = call(f"/api/v1/iot/event/{EID}", token=token)
    check("事件处理状态回读", ok(r) and data(r).get("processStatus") == "1", r)
    r = call("/api/v1/iot/event/export", "POST", {}, token=token)
    check("事件导出", ok(r) and data(r).get("total", 0) >= 1, r)

    # ---------------- 固件 ----------------
    r = call(f"/api/v1/iot/firmware/{FID}/artifact", token=token)
    check("固件制品信息", ok(r) and data(r).get("sizeBytes") == 2048 and data(r).get("sha256"), r)
    r = call(f"/api/v1/iot/firmware/{FID}/status", "PUT", {"status": "RELEASED"}, token=token)
    check("固件状态更新", ok(r) and data(r).get("status") == "RELEASED", r)

    # ---------------- 网关 ----------------
    r = call(f"/api/v1/iot/gateway/{GWID}/heartbeat", "POST", {"bufferStatus": "OK"}, token=token)
    check("网关心跳", ok(r) and data(r).get("heartbeat") is True and (data(r).get("gateway") or {}).get("lastHeartbeatAt"), r)
    r = call(f"/api/v1/iot/gateway/{GWID}/configs", "POST", {"name": "cfg46", "configuration": "{\"interval\":5}"}, token=token)
    check("网关配置创建", ok(r) and data(r).get("version") == "v1" and data(r).get("status") == "DRAFT", r)
    CFG1 = data(r).get("configId")
    r = call(f"/api/v1/iot/gateway/{GWID}/configs", token=token)
    check("网关配置列表", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/iot/gateway/{GWID}/configs/{CFG1}/validate", "POST", {}, token=token)
    check("网关配置校验", ok(r) and data(r).get("status") == "VALIDATED", r)
    r = call(f"/api/v1/iot/gateway/{GWID}/configs/{CFG1}/publish", "POST", {}, token=token)
    check("网关配置发布", ok(r) and data(r).get("status") == "PUBLISHED" and data(r).get("jobId"), r)
    JOB1 = data(r).get("jobId")
    r = call(f"/api/v1/iot/gateway/{GWID}/configs", "POST", {"name": "cfg46b", "configuration": "{\"interval\":10}"}, token=token)
    CFG2 = data(r).get("configId")
    check("网关配置v2创建", ok(r) and data(r).get("version") == "v2", r)
    call(f"/api/v1/iot/gateway/{GWID}/configs/{CFG2}/publish", "POST", {}, token=token)
    r = call(f"/api/v1/iot/gateway/{GWID}/configs/{CFG1}/rollback", "POST", {}, token=token)
    check("网关配置回滚", ok(r) and data(r).get("status") == "ROLLED_BACK" and data(r).get("version") == "v1", r)
    r = call(f"/api/v1/iot/gateway/{GWID}/diagnostics", "POST", {}, token=token)
    check("网关诊断", ok(r) and (data(r).get("gateway") or {}).get("activeVersion") == "v1" and data(r).get("configCount") == 2, r)
    r = call(f"/api/v1/iot/gateway/{GWID}/probe", "POST", {}, token=token)
    check("网关探测", ok(r) and data(r).get("reachable") is True, r)
    r = call(f"/api/v1/iot/gateway/{GWID}/jobs", token=token)
    check("网关作业列表", ok(r) and data(r).get("total", 0) >= 2, r)
    r = call(f"/api/v1/iot/gateway/{GWID}/jobs/{JOB1}", token=token)
    check("网关作业详情", ok(r) and data(r).get("jobId") == JOB1, r)
    r = call(f"/api/v1/iot/gateway/{GWID}/jobs/{JOB1}/reconcile", "POST", {}, token=token)
    check("网关作业对账", ok(r) and data(r).get("updated") == 1, r)
    r = call(f"/api/v1/iot/gateway/{GWID}/jobs/{JOB1}/recovery", token=token)
    check("网关作业恢复查询", ok(r) and data(r).get("jobId") == JOB1, r)
    r = call(f"/api/v1/iot/gateway/{GWID}/jobs/{JOB1}/recovery", "POST", {}, token=token)
    check("网关作业恢复执行", ok(r) and data(r).get("updated") == 1, r)

    # ---------------- OTA ----------------
    r = call("/api/v1/iot/ota/create", "POST", {"firmwareId": FID, "deviceId": DID}, token=token)
    check("OTA任务创建", ok(r) and data(r).get("status") == "PENDING" and data(r).get("taskId"), r)
    OT1 = data(r).get("taskId")
    r = call(f"/api/v1/iot/ota/{OT1}", token=token)
    check("OTA任务详情", ok(r) and data(r).get("targetVersion") == "v2.0.0" and data(r).get("currentVersion") == "v1.0.0", r)
    r = call(f"/api/v1/iot/ota/{OT1}/retry", "PUT", {}, token=token)
    check("OTA任务重试", ok(r) and data(r).get("status") == "PENDING", r)
    r = call("/api/v1/iot/ota/report", "POST", {"taskId": OT1, "status": "RUNNING", "progress": 50, "messageId": "m46"}, token=token)
    check("OTA上报进度", ok(r) and data(r).get("progress") == 50, r)
    r = call("/api/v1/iot/ota/report", "POST", {"taskId": OT1, "status": "SUCCESS", "progress": 100}, token=token)
    check("OTA上报完成", ok(r) and data(r).get("status") == "SUCCESS", r)
    r = call("/api/v1/iot/ota/versionCheck?deviceId=" + str(DID) + "&productKey=" + PCODE, token=token)
    check("OTA版本检查", ok(r) and data(r).get("currentVersion") == "v1.0.0" and data(r).get("latestVersion") == "v2.0.0" and data(r).get("upgradeAvailable") is True, r)
    r = call("/api/v1/iot/ota/batch", "POST", {"firmwareId": FID, "deviceIds": [DID]}, token=token)
    check("OTA批量创建", ok(r) and data(r).get("count") == 1, r)
    OT2 = (data(r).get("taskIds") or [0])[0]
    r = call(f"/api/v1/iot/ota/{OT2}/cancel", "PUT", {}, token=token)
    check("OTA任务取消", ok(r) and data(r).get("status") == "CANCELLED", r)

    psql(f"INSERT INTO iot_ota_execution (tenant_id, task_id, device_id, device_code, firmware_id, total_bytes, sha256, authorization_hash, issued_at_ms, expires_at_ms, updated_at_ms) "
         f"VALUES ('{TENANT}', {OT1}, {DID}, '{DCODE}', {FID}, 2048, md5('a{SUF}'), md5('b{SUF}'), {NOW}, {NOW}+3600000, {NOW})")
    psql(f"INSERT INTO iot_ota_execution_evidence (evidence_id, tenant_id, task_id, device_id, outcome, payload_sha256, received_at_ms) "
         f"VALUES ('ote46{SUF}', '{TENANT}', {OT1}, {DID}, 'SUCCESS', md5('a{SUF}'), {NOW})")
    r = call(f"/api/v1/iot/ota/{OT1}/execution", token=token)
    check("OTA执行记录", ok(r) and data(r).get("firmwareId") == FID and data(r).get("totalBytes") == 2048, r)
    r = call(f"/api/v1/iot/ota/execution/{OT1}/manifest", token=token)
    check("OTA执行清单", ok(r) and (data(r).get("task") or {}).get("taskId") == OT1 and (data(r).get("firmware") or {}).get("sha256"), r)
    r = call(f"/api/v1/iot/ota/execution/{OT1}/artifact", token=token)
    check("OTA执行制品", ok(r) and (data(r).get("artifact") or {}).get("sizeBytes") == 2048, r)
    r = call(f"/api/v1/iot/ota/{OT1}/execution/evidence", token=token)
    check("OTA执行证据列表", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/iot/ota/{OT1}/evidence", token=token)
    check("OTA任务证据", ok(r) and len(data(r).get("evidence", [])) == 1, r)
    r = call(f"/api/v1/iot/ota/{OT1}/unknown-verification", token=token)
    check("OTA未知状态核验", ok(r) and data(r).get("taskId") == OT1, r)

    # ---------------- 工业 ----------------
    r = call("/api/v1/iot/industrial/protocols", token=token)
    check("工业协议列表", ok(r) and len(data(r).get("items", [])) >= 3, r)
    r = call("/api/v1/iot/industrial/compatibility", token=token)
    check("工业兼容性查询", ok(r) and data(r).get("compatible") is True, r)
    r = call("/api/v1/iot/industrial/compatibility", "POST", {"protocol": "MQTT"}, token=token)
    check("工业兼容性校验", ok(r) and data(r).get("compatible") is True, r)
    r = call("/api/v1/iot/industrial/receipts", token=token)
    check("工业回执列表", ok(r), r)
    r = call("/api/v1/iot/industrial/events/list", token=token)
    check("工业事件列表", ok(r), r)
    r = call("/api/v1/iot/industrial/deadLetters", token=token)
    check("工业死信列表", ok(r) and any(i.get("deadId") == DEADID for i in data(r).get("items", [])), r)
    r = call(f"/api/v1/iot/industrial/deadLetters/{DEADID}/replay", "POST", {}, token=token)
    check("工业死信重放", ok(r) and data(r).get("status") == "REPLAYED", r)
    REPLAY_TASK = data(r).get("taskId")
    r = call("/api/v1/iot/industrial/actions", token=token)
    check("工业动作列表", ok(r) and any(i.get("taskId") == TASKID for i in data(r).get("items", [])), r)
    r = call(f"/api/v1/iot/industrial/actions/{TASKID}/retry", "POST", {}, token=token)
    check("工业动作重试", ok(r) and data(r).get("retried") is True, r)
    r = call("/api/v1/iot/industrial/otaEvents/evt46/retry", "POST", {}, token=token)
    check("工业OTA事件重试", ok(r) and data(r).get("retried") is True, r)
    r = call("/api/v1/iot/industrial/storage/health", token=token)
    check("工业存储健康", ok(r) and data(r).get("samples", 0) >= 1 and data(r).get("latest", 0) >= 1, r)
    r = call("/api/v1/iot/industrial/storage/history", "POST", {"deviceId": DID, "propertyCode": "temperature"}, token=token)
    check("工业历史数据", ok(r) and data(r).get("total") == 1, r)
    r = call("/api/v1/iot/industrial/storage/minuteCurve", "POST", {"deviceId": DID, "propertyCode": "temperature"}, token=token)
    check("工业分钟曲线", ok(r) and data(r).get("total") == 1, r)
    r = call("/api/v1/iot/industrial/storage/export", "POST", {"deviceId": DID, "propertyCode": "temperature"}, token=token)
    check("工业存储导出", ok(r) and data(r).get("exported") is True and data(r).get("total") == 1, r)
    r = call("/api/v1/iot/industrial/storage/cleanup", "POST", {"beforeMs": 1}, token=token)
    check("工业存储清理", ok(r) and "deleted" in data(r), r)

    # ---------------- 物模型 ----------------
    r = call(f"/api/v1/iot/product/{PID}/model/draft", token=token)
    check("物模型草稿初始查询", ok(r) and data(r).get("draft") is None, r)
    r = call(f"/api/v1/iot/product/{PID}/model/draft", "PUT", {"model": {"properties": [{"code": "temperature", "type": "INT"}]}}, token=token)
    check("物模型草稿保存", ok(r) and data(r).get("saved") is True and data(r).get("draftId"), r)
    r = call(f"/api/v1/iot/product/{PID}/model/draft", token=token)
    check("物模型草稿回读", ok(r) and (data(r).get("draft") or {}).get("modelJson"), r)
    r = call(f"/api/v1/iot/product/{PID}/model/publish", "POST", {}, token=token)
    check("物模型发布", ok(r) and data(r).get("version") == "v1" and data(r).get("published") is True, r)
    r = call(f"/api/v1/iot/product/{PID}/model/versions", token=token)
    check("物模型版本列表", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/iot/product/{PID}/model/versions/v1", token=token)
    check("物模型版本详情", ok(r) and data(r).get("version") == "v1", r)

    # ---------------- 仿真 ----------------
    r = call("/api/v1/iot/simulation/status", token=token)
    check("仿真状态", ok(r) and data(r).get("enabled") is True, r)
    r = call("/api/v1/iot/simulation/scenarios", token=token)
    check("仿真场景", ok(r) and data(r).get("total") == 3, r)
    r = call("/api/v1/iot/simulation/workspaces", "POST", {"workspaceName": "工作区46"}, token=token)
    check("仿真工作区创建", ok(r) and (data(r).get("workspace") or {}).get("workspaceName") == "工作区46", r)
    r = call("/api/v1/iot/simulation/workspace", token=token)
    check("仿真工作区查询", ok(r) and (data(r).get("workspace") or {}).get("status") == "READY", r)
    r = call("/api/v1/iot/simulation/runs", "POST", {"scenarioCode": "ota-rollback", "title": "回滚仿真46"}, token=token)
    check("仿真运行创建", ok(r) and data(r).get("status") == "COMPLETED" and data(r).get("runId"), r)
    RUN1 = data(r).get("runId")
    r = call(f"/api/v1/iot/simulation/runs/{RUN1}", token=token)
    check("仿真运行详情", ok(r) and (data(r).get("run") or {}).get("runId") == RUN1, r)
    r = call(f"/api/v1/iot/simulation/runs/{RUN1}/actions", "POST", {"actionCode": "advance", "requestKey": "act46" + SUF}, token=token)
    check("仿真动作执行", ok(r) and data(r).get("status") == "APPLIED" and data(r).get("revision") == 2, r)
    r = call(f"/api/v1/iot/simulation/runs/{RUN1}/gateway-draft", token=token)
    check("仿真网关草稿", ok(r) and data(r).get("runId") == RUN1 and (data(r).get("draft") or {}).get("gateways"), r)
    r = call("/api/v1/iot/simulation/runs", token=token)
    check("仿真运行列表", ok(r) and any(i.get("runId") == RUN1 for i in data(r).get("items", [])), r)

    # ---------------- 清理 ----------------
    psql(f"DELETE FROM iot_gateway_job WHERE gateway_id={GWID}")
    psql(f"DELETE FROM iot_gateway_config WHERE gateway_id={GWID}")
    psql(f"DELETE FROM iot_gateway WHERE gateway_id={GWID}")
    psql(f"DELETE FROM iot_ota_execution_evidence WHERE task_id IN ({OT1},{OT2})")
    psql(f"DELETE FROM iot_ota_execution WHERE task_id IN ({OT1},{OT2})")
    psql(f"DELETE FROM iot_device_command WHERE device_id={DID}")
    psql(f"DELETE FROM iot_ota_task WHERE device_id={DID}")
    psql(f"DELETE FROM iot_firmware_artifact WHERE firmware_id={FID}")
    psql(f"DELETE FROM iot_firmware WHERE firmware_id={FID}")
    psql(f"DELETE FROM iot_device_event WHERE event_id={EID}")
    psql(f"DELETE FROM iot_alert_notify_log WHERE alert_id={AID}")
    psql(f"DELETE FROM iot_alert_record WHERE alert_id={AID}")
    psql(f"DELETE FROM iot_alert_rule WHERE rule_id={RID}")
    psql(f"DELETE FROM iot_device_group_rel WHERE device_id={DID}")
    psql(f"DELETE FROM iot_device_group WHERE group_id={GID}")
    psql(f"DELETE FROM iot_device_tag_rel WHERE device_id={DID}")
    psql(f"DELETE FROM iot_device_tag WHERE tag_id={TAGID}")
    psql(f"DELETE FROM iot_device_data WHERE device_id={DID}")
    psql(f"DELETE FROM iot_telemetry_latest WHERE device_id={DID}")
    psql(f"DELETE FROM iot_telemetry_sample WHERE device_id={DID}")
    psql(f"DELETE FROM iot_telemetry_minute WHERE device_id={DID}")
    psql(f"DELETE FROM iot_device_activity WHERE device_id={DID}")
    psql(f"DELETE FROM iot_device_model_history WHERE device_id={DID}")
    psql(f"DELETE FROM iot_device_model_binding WHERE device_id={DID}")
    psql(f"DELETE FROM iot_product_model_version WHERE product_id={PID}")
    psql(f"DELETE FROM iot_product_model_draft WHERE product_id={PID}")
    psql(f"DELETE FROM iot_device WHERE device_id={DID}")
    psql(f"DELETE FROM iot_product WHERE product_id={PID}")
    psql(f"DELETE FROM iot_industrial_dead_letter WHERE dead_id='{DEADID}'")
    psql(f"DELETE FROM iot_industrial_task WHERE task_id IN ('{TASKID}','{REPLAY_TASK}')")
    psql(f"DELETE FROM iot_simulation_action WHERE run_id='{RUN1}'")
    psql(f"DELETE FROM iot_simulation_run WHERE run_id='{RUN1}'")
    psql(f"DELETE FROM iot_simulation_workspace WHERE tenant_id='{TENANT}'")

    print(f"\nDay46 phase test: {P} passed, {F} failed")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()