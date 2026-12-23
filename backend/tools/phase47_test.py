#!/usr/bin/env python3
"""hede_ERP Day 47 回归：IoT 视频监控动作层（iot_video）与 HTTP 入口（ingress/http）。
覆盖设备/通道 CRUD、发现/导入、连接、预览会话、HLS、录像/保护/下载、事件、设备联动、配额、回调与 HTTP 遥测入库。
用法：python3 backend/tools/phase47_test.py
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


def g(d, key):
    return d.get(key) if isinstance(d, dict) else None


def main():
    global P, F
    token = login()
    check("登录成功", bool(token))
    ADMIN = int(psql("SELECT user_id FROM sys_user WHERE tenant_id='000000' AND user_name='admin' LIMIT 1") or 1)

    # ---------------- fixtures ----------------
    PID = next_id("iot_product", "product_id")
    PCODE = "P47" + SUF
    psql(f"INSERT INTO iot_product (product_id, tenant_id, product_code, product_name, product_type, protocol_type, status, create_time, update_time) "
         f"VALUES ({PID}, '{TENANT}', '{PCODE}', '测试产品47', 'WORK', 'HTTP', '0', NOW(), NOW())")
    DID = next_id("iot_device", "device_id")
    DCODE = "D47" + SUF
    psql(f"INSERT INTO iot_device (device_id, tenant_id, device_code, device_name, product_id, product_name, protocol_type, connection_status, "
         f"device_secret, firmware_version, status, create_time, update_time, del_flag, mes_binding_version) "
         f"VALUES ({DID}, '{TENANT}', '{DCODE}', '测试设备47', {PID}, '测试产品47', 'HTTP', 'OFFLINE', 'sec47', 'v1.0.0', '0', NOW(), NOW(), '0', 0)")

    # ---------------- ingress/http ----------------
    r = call("/api/v1/iot/ingress/http", "POST", {
        "deviceCode": DCODE, "messageId": "msg47" + SUF, "modelVersion": "v1",
        "properties": {"temperature": {"value": 36.6, "unit": "℃"}, "doorOpen": True, "statusText": "ok"},
    }, token=token)
    check("HTTP 入口入库", ok(r) and data(r).get("accepted") == 3 and data(r).get("receiptId"), r)
    r = call(f"/api/v1/iot/device/{DID}/latest", token=token)
    items = data(r).get("items", [])
    check("HTTP 入库后最新遥测", ok(r) and len(items) == 3, r)
    check("HTTP 入库数值解析", any(i.get("propertyCode") == "temperature" and abs(float(i.get("numericValue") or 0) - 36.6) < 0.01 for i in items)
          and any(i.get("propertyCode") == "doorOpen" and i.get("boolValue") in (1, True) for i in items), items)
    r = call("/api/v1/iot/ingress/http", "POST", {
        "deviceId": DID, "properties": {"temperature": 38.2},
    }, token=token)
    check("HTTP 入口重复属性覆盖", ok(r) and data(r).get("accepted") == 1, r)
    r = call(f"/api/v1/iot/device/{DID}/latest", token=token)
    temp = [i for i in data(r).get("items", []) if i.get("propertyCode") == "temperature"]
    check("HTTP 覆盖后最新值", ok(r) and temp and abs(float(temp[0].get("numericValue") or 0) - 38.2) < 0.01, temp)
    r = call("/api/v1/iot/ingress/http", "POST", {"deviceId": DID, "payload": "{}"}, token=token)
    check("HTTP 入口空属性拒绝", r[0] == 400 or r[1].get("ok") is False, r)

    # ---------------- video devices ----------------
    r = call("/api/v1/iot/video/status", token=token)
    check("视频状态", ok(r) and data(r).get("enabled") is True, r)
    r = call("/api/v1/iot/video/devices", "POST", {
        "name": "测试摄像机47", "kind": "IPC", "protocol": "RTSP", "endpoint": "rtsp://127.0.0.1:554/live",
        "username": "admin", "password": "secret",
    }, token=token)
    check("视频设备创建", ok(r) and g(data(r), "id") and data(r).get("status") == "ONLINE", r)
    VDEV = data(r).get("id")
    r = call("/api/v1/iot/video/devices", token=token)
    check("视频设备列表", ok(r) and any(d.get("id") == VDEV for d in data(r).get("items", [])), r)
    r = call(f"/api/v1/iot/video/devices/{VDEV}", token=token)
    check("视频设备详情", ok(r) and data(r).get("name") == "测试摄像机47", r)
    r = call(f"/api/v1/iot/video/devices/{VDEV}", "PUT", {"name": "摄像机47改"}, token=token)
    check("视频设备更新", ok(r) and data(r).get("name") == "摄像机47改", r)
    r = call(f"/api/v1/iot/video/devices/{VDEV}/discover", "POST", {}, token=token)
    check("视频设备发现", ok(r) and data(r).get("discovered") is True and len(data(r).get("profiles", [])) == 2, r)
    r = call(f"/api/v1/iot/video/devices/{VDEV}/profiles", "POST", {}, token=token)
    check("视频通道导入", ok(r) and data(r).get("total") == 2, r)
    chans = data(r).get("items", [])
    VCH = g(chans[0], "id") if chans else 0
    check("导入通道字段", bool(VCH) and g(chans[0], "deviceId") == VDEV and g(chans[0], "profileToken") in ("main", "sub"), chans[:1])
    r = call(f"/api/v1/iot/video/devices/{VDEV}/profiles", "POST", {}, token=token)
    check("通道导入幂等", ok(r) and data(r).get("total") == 2, r)

    # ---------------- video channels ----------------
    r = call("/api/v1/iot/video/channels", token=token)
    check("视频通道列表", ok(r) and data(r).get("total") == 2, r)
    r = call("/api/v1/iot/video/channels", "POST", {"deviceId": VDEV, "name": "手动通道", "sourceUri": "rtsp://127.0.0.1/extra", "codec": "H264"}, token=token)
    check("视频通道创建", ok(r) and g(data(r), "name") == "手动通道" and data(r).get("status") == "OFFLINE", r)
    VCH2 = data(r).get("id")
    r = call(f"/api/v1/iot/video/channels/{VCH2}", token=token)
    check("视频通道详情", ok(r) and data(r).get("id") == VCH2, r)
    r = call(f"/api/v1/iot/video/channels/{VCH2}", "PUT", {"name": "手动通道改", "transcode": True}, token=token)
    check("视频通道更新", ok(r) and data(r).get("name") == "手动通道改" and int(data(r).get("transcode") or 0) == 1, r)
    r = call(f"/api/v1/iot/video/channels/{VCH}/connect", "POST", {}, token=token)
    check("视频通道连接", ok(r) and data(r).get("status") == "ONLINE", r)
    r = call(f"/api/v1/iot/video/channels/{VCH}/arm", "POST", {}, token=token)
    check("视频通道布防", ok(r) and data(r).get("armed") is True, r)
    r = call(f"/api/v1/iot/video/channels/{VCH}/arm", "DELETE", token=token)
    check("视频通道撤防", ok(r) and data(r).get("armed") is False, r)
    r = call(f"/api/v1/iot/video/channels/{VCH}/ptz", "POST", {"command": "right", "pan": 1}, token=token)
    check("视频云台控制", ok(r) and data(r).get("accepted") is True and data(r).get("command") == "right", r)
    r = call(f"/api/v1/iot/video/channels/{VCH}/snapshot", "POST", {}, token=token)
    check("视频抓拍", ok(r) and data(r).get("captured") is True and data(r).get("contentType") == "image/png", r)

    # ---------------- preview / HLS ----------------
    r = call(f"/api/v1/iot/video/channels/{VCH}/sessions", "POST", {}, token=token)
    check("视频预览会话", ok(r) and data(r).get("sessionId") and data(r).get("token") and data(r).get("status") == "ACTIVE", r)
    SID = data(r).get("sessionId")
    r = call(f"/api/v1/iot/video/sessions/{SID}/hls/index.m3u8", token=token)
    check("HLS 播放列表", ok(r) and "#EXTM3U" in str(data(r).get("playlist")), r)
    r = call(f"/api/v1/iot/video/sessions/{SID}/hls/asset/segment-0.ts", token=token)
    check("HLS 分片访问", ok(r) and data(r).get("asset") == "segment-0.ts", r)
    r = call(f"/api/v1/iot/video/sessions/{SID}", "DELETE", token=token)
    check("关闭预览会话", ok(r) and data(r).get("status") == "CLOSED", r)

    # ---------------- recordings ----------------
    r = call(f"/api/v1/iot/video/channels/{VCH}/recordings", "POST", {"seconds": 60}, token=token)
    check("录像开始", ok(r) and data(r).get("status") == "RECORDING" and data(r).get("channelId") == VCH, r)
    VREC = data(r).get("id")
    r = call(f"/api/v1/iot/video/recordings/{VREC}/stop", "POST", {}, token=token)
    check("录像停止", ok(r) and data(r).get("status") == "READY" and float(data(r).get("sizeBytes") or 0) >= 0, r)
    r = call(f"/api/v1/iot/video/recordings/{VREC}/protect", "POST", {}, token=token)
    check("录像证据保护", ok(r) and int(data(r).get("protectedEvidence") or 0) == 1, r)
    r = call("/api/v1/iot/video/recordings", token=token)
    check("录像列表", ok(r) and any(x.get("id") == VREC for x in data(r).get("items", [])), r)
    r = call(f"/api/v1/iot/video/recordings/{VREC}/sessions", "POST", {}, token=token)
    check("录像回放会话", ok(r) and data(r).get("recordingId") == VREC and data(r).get("sessionId"), r)
    r = call(f"/api/v1/iot/video/recordings/{VREC}/file", token=token)
    check("录像文件下载信息", ok(r) and data(r).get("contentType") == "video/mp4" and str(data(r).get("fileName", "")).endswith(".mp4"), r)
    r = call("/api/v1/iot/video/quota", token=token)
    check("视频配额", ok(r) and float(data(r).get("limitBytes") or 0) > 0 and "usedBytes" in data(r), r)

    # ---------------- events / links / callbacks ----------------
    r = call(f"/api/v1/iot/video/channels/{VCH}/events", "POST", {"kind": "MOTION", "summary": "移动侦测47"}, token=token)
    check("视频事件上报", ok(r) and g(data(r), "kind") == "MOTION" and data(r).get("id"), r)
    r = call("/api/v1/iot/video/events", token=token)
    check("视频事件列表", ok(r) and any(e.get("summary") == "移动侦测47" for e in data(r).get("items", [])), r)
    r = call(f"/api/v1/iot/video/channels/{VCH}/links/{DID}", "PUT", {}, token=token)
    check("视频通道联动设备", ok(r) and data(r).get("linked") is True, r)
    r = call("/api/v1/iot/video/links", token=token)
    check("联动列表", ok(r) and any(l.get("deviceId") == DID for l in data(r).get("items", [])), r)
    r = call(f"/api/v1/iot/video/channels/{VCH}/links/{DID}", "DELETE", token=token)
    check("取消联动", ok(r) and data(r).get("unlinked") is True and data(r).get("affected") == 1, r)
    r = call("/api/v1/iot/video/callbacks/stream", "POST", {"schema": "rtsp"})
    check("媒体回调 stream 合法", r[0] == 200 and data(r).get("code") == 0, r)
    r = call("/api/v1/iot/video/callbacks/stream", "POST", {"schema": "ftp"})
    check("媒体回调 stream 非法 schema 拒绝", r[0] == 400 or r[1].get("ok") is False, r)
    r = call("/api/v1/iot/video/callbacks/publish", "POST", {"stream": "s47"})
    check("媒体回调 publish", r[0] == 200 and data(r).get("code") == 0, r)
    r = call("/api/v1/iot/video/callbacks/play", "POST", {"stream": "s47"})
    check("媒体回调 play", r[0] == 200 and data(r).get("code") == 0, r)
    r = call("/api/v1/iot/video/callbacks/http-access", "POST", {"path": "/hls"})
    check("媒体回调 http-access", r[0] == 200 and data(r).get("code") == 0, r)

    r = call(f"/api/v1/iot/video/channels/{VCH2}", "DELETE", token=token)
    check("视频通道删除", ok(r) and data(r).get("deleted") is True, r)

    # ---------------- cleanup ----------------
    psql(f"DELETE FROM iot_video_event WHERE channel_id IN (SELECT id FROM iot_video_channel WHERE device_id={VDEV})")
    psql(f"DELETE FROM iot_video_session WHERE channel_id IN (SELECT id FROM iot_video_channel WHERE device_id={VDEV}) OR recording_id IN (SELECT id FROM iot_video_recording WHERE channel_id IN (SELECT id FROM iot_video_channel WHERE device_id={VDEV}))")
    psql(f"DELETE FROM iot_video_link WHERE channel_id IN (SELECT id FROM iot_video_channel WHERE device_id={VDEV}) OR device_id={DID}")
    psql(f"DELETE FROM iot_video_recording WHERE channel_id IN (SELECT id FROM iot_video_channel WHERE device_id={VDEV})")
    psql(f"DELETE FROM iot_video_channel WHERE device_id={VDEV}")
    psql(f"DELETE FROM iot_video_device WHERE id={VDEV}")
    psql(f"DELETE FROM iot_video_quota WHERE tenant_id='{TENANT}'")
    psql(f"DELETE FROM iot_ingress_receipt WHERE device_id={DID}")
    psql(f"DELETE FROM iot_telemetry_latest WHERE device_id={DID}")
    psql(f"DELETE FROM iot_telemetry_sample WHERE device_id={DID}")
    psql(f"DELETE FROM iot_device WHERE device_id={DID}")
    psql(f"DELETE FROM iot_product WHERE product_id={PID}")

    print(f"\nDay47 phase test: {P} passed, {F} failed")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()