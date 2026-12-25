#!/usr/bin/env python3
"""hede_ERP Day 184 回归：T3 外围模块真实化与轻量 POC 替代。
覆盖 AI 真实 LLM 网关（OpenAI 兼容 mock）、网页真实抓取与 ai_document_parse 落库、
OCR 导入 ai_knowledge_document/ai_knowledge_chunk 落库、支付回调 HMAC 验签、
IoT 视频媒体回调落库与真实 MPEG-TS HLS 分片。
用法：python3 backend/tools/phase185_test.py
"""
import base64
import hashlib
import hmac
import http.server
import json
import os
import subprocess
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
PAY_SECRET = os.environ.get("HEDE_ERP_PAY_GATEWAY_SECRET", "hede_ERP-pay-callback-dev-secret")
P = 0
F = 0
SUF = str(int(time.time()) % 1000000)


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


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


class MockLlm(http.server.BaseHTTPRequestHandler):
    records = []

    def log_message(self, *args):
        pass

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length)
        try:
            body = json.loads(raw.decode())
        except Exception:
            body = {}
        self.__class__.records.append({
            "path": self.path,
            "auth": self.headers.get("Authorization", ""),
            "body": body,
        })
        if self.path.rstrip("/") != "/v1/chat/completions":
            self.send_response(404)
            self.end_headers()
            return
        payload = {
            "id": "mock-1214",
            "model": "mock-model-1214",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "模拟模型回复：" + str(body.get("messages", [{}])[-1].get("content", ""))}}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 8, "total_tokens": 20},
        }
        out = json.dumps(payload, ensure_ascii=False).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)


def main():
    global P, F
    token = login()
    check("登录成功", bool(token))

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), MockLlm)
    port = server.server_address[1]
    threading.Thread(target=server.serve_forever, daemon=True).start()

    prov_id = int(psql("SELECT COALESCE(MAX(id),0)+1 FROM ai_provider") or "1")
    model_id = int(psql("SELECT COALESCE(MAX(id),0)+1 FROM ai_model") or "1")
    session_ids = []
    map_doc_ids = []
    ocr_doc_ids = []
    vdev = vch = sid = None
    order_id = order_no = None

    try:
        # ================= AI 真实 LLM 网关 =================
        print("== AI 真实 LLM 网关 ==")
        psql(f"""INSERT INTO ai_provider (id, tenant_id, name, api_host, api_key, provider_type, status, create_time, update_time, del_flag)
                 VALUES ({prov_id}, '{TENANT}', 'Day184 Mock LLM', 'http://127.0.0.1:{port}/v1', 'mock-key', 'openai', '0', NOW(), NOW(), '0')""")
        psql(f"""INSERT INTO ai_model (id, tenant_id, provider_id, model_name, display_name, model_type, is_default, status,
                 context_window, input_capabilities, output_capabilities, api_protocol, temperature, max_tokens, create_time, update_time, del_flag)
                 VALUES ({model_id}, '{TENANT}', {prov_id}, 'mock-model-1214', 'Mock 1214', 'LLM', 'Y', '0',
                 8192, 'TEXT', 'TEXT', 'openai-compatible', 0.4, 512, NOW(), NOW(), '0')""")
        MockLlm.records.clear()
        r = call("/api/v1/ai/chat/send", "POST", {
            "modelId": model_id,
            "content": f"请介绍 Day184 {SUF}",
            "systemPrompt": "你是测试系统提示词",
        }, token)
        d = data(r)
        check("LLM chat/send 成功", ok(r), r)
        check("LLM 返回真实网关回复", d.get("reply", "").startswith("模拟模型回复：") and d.get("provider") == "openai-compatible", d)
        check("LLM 返回模型名", d.get("modelName") == "mock-model-1214", d)
        sid_llm = d.get("sessionId")
        if sid_llm:
            session_ids.append(sid_llm)
        sent = MockLlm.records[0] if MockLlm.records else {}
        check("LLM 请求路径 /v1/chat/completions", sent.get("path", "").rstrip("/") == "/v1/chat/completions", sent)
        check("LLM Bearer API Key", sent.get("auth") == "Bearer mock-key", sent.get("auth"))
        sent_body = sent.get("body") or {}
        msgs = sent_body.get("messages") or []
        check("LLM 携带模型名与系统提示", sent_body.get("model") == "mock-model-1214" and msgs and msgs[0].get("role") == "system" and "测试系统提示词" in str(msgs[0].get("content")), sent_body)

        # 第二轮沿用同一会话，验证历史消息传入网关
        r2 = call("/api/v1/ai/chat/send", "POST", {
            "modelId": model_id, "sessionId": sid_llm, "content": f"第二轮 {SUF}", "systemPrompt": "你是测试系统提示词",
        }, token)
        check("LLM 会话复用", ok(r2) and data(r2).get("sessionId") == sid_llm and data(r2).get("provider") == "openai-compatible", r2)
        second = MockLlm.records[-1].get("body", {}) if MockLlm.records else {}
        hist_text = json.dumps(second.get("messages") or [], ensure_ascii=False)
        check("LLM 携带对话历史", f"请介绍 Day184 {SUF}" in hist_text and "模拟模型回复：" in hist_text, hist_text[:300])

        # 供应商停用后回退本地规则，保证链路可用
        psql(f"UPDATE ai_provider SET status='1' WHERE id={prov_id}")
        r3 = call("/api/v1/ai/chat/send", "POST", {"modelId": model_id, "content": f"本地回退 {SUF}"}, token)
        check("LLM 未启用回退本地规则", ok(r3) and data(r3).get("provider") == "local-rule" and "本地规则回复" in str(data(r3).get("reply")), r3)
        if data(r3).get("sessionId"):
            session_ids.append(data(r3).get("sessionId"))

        # ================= AI 真实网页抓取 =================
        print("== AI 网页抓取与解析落库 ==")
        r = call("/api/v1/ai/application/fetch", "POST", {"url": "https://example.com"}, token)
        d = data(r)
        check("fetch 真实 HTTP 抓取成功", ok(r) and d.get("mode") == "http" and d.get("status") == 200, r)
        check("fetch 解析 title/正文", "Example Domain" in str(d.get("title")) and "Example Domain" in str(d.get("content")), d)
        doc_id = d.get("documentId")
        if doc_id:
            map_doc_ids.append(str(doc_id))
            row = psql(f"SELECT parse_state||'|'||parser_version||'|'||original_locator FROM ai_document_parse WHERE tenant_id='{TENANT}' AND document_id={int(doc_id)}")
            check("fetch 写入 ai_document_parse 真实行", row.startswith("PARSED|hede-fetch-1.0|https://example.com"), row)

        r = call("/api/v1/ai/application/fetch", "POST", {"url": "http://127.0.0.1:8082/health"}, token)
        check("fetch 拒绝内网/回环地址", r[0] == 400 or r[1].get("ok") is False, r)

        r = call("/api/v1/ai/application/fetch", "POST", {"url": "https://example.com/day184", "title": "Day184 页面", "content": "手工正文示例"}, token)
        d = data(r)
        check("fetch 显式正文兼容并落库", ok(r) and d.get("mode") == "provided" and d.get("documentId") and d.get("chars") == 6, d)
        if d.get("documentId"):
            map_doc_ids.append(str(d["documentId"]))

        # ================= OCR 导入真实落库 =================
        print("== OCR 导入知识库 ==")
        ocr_text = (f"Day184 OCR 导入知识库文档 {SUF}。" + "这是一段用于验证分块与落库的中文 OCR 识别正文，要求写入 ai_knowledge_document 与 ai_knowledge_chunk。") * 3
        r = call("/api/v1/ai/application/knowledge/ocr-import", "POST", {
            "knowledgeId": 900000 + int(SUF[-5:]), "text": ocr_text, "fileName": f"ocr184-{SUF}.md",
        }, token)
        d = data(r)
        check("OCR 导入成功并分块", ok(r) and d.get("status") == "COMPLETED" and int(d.get("chunkCount") or 0) >= 2, r)
        odid = d.get("documentId")
        if odid:
            ocr_doc_ids.append(str(odid))
            row = psql(f"SELECT file_name||'|'||chunk_count||'|'||status FROM ai_knowledge_document WHERE tenant_id='{TENANT}' AND id={int(odid)}")
            chunks = psql(f"SELECT COUNT(*) FROM ai_knowledge_chunk WHERE tenant_id='{TENANT}' AND document_id={int(odid)}")
            check("OCR 文档真实写入 ai_knowledge_document", row == f"ocr184-{SUF}.md|{d.get('chunkCount')}|0", row)
            check("OCR 分块真实写入 ai_knowledge_chunk", chunks == str(d.get("chunkCount")) and int(chunks or 0) >= 2, chunks)

        r = call("/api/v1/ai/application/knowledge/ocr-import", "POST", {"knowledgeId": 1, "text": "   "}, token)
        check("OCR 导入拒绝空正文", r[0] == 400 or r[1].get("ok") is False, r)

        r = call("/api/v1/ai/application/attachments/not-exist-184/ocr", "POST", {}, token)
        check("OCR 附件不存在 404", r[0] == 404, r)

        # ================= 支付回调验签 =================
        print("== 支付回调 HMAC 验签 ==")
        r = call("/api/v1/pay/order", "POST", {"orderContent": f"Day184验签订单{SUF}", "totalAmount": 66, "payType": "alipay"}, token)
        d = data(r)
        order_id, order_no = d.get("orderId"), d.get("orderNumber")
        check("创建支付订单", ok(r) and order_id and order_no, r)

        url_r = call(f"/api/v1/pay/alipay/url/{order_no}", token=token)
        check("获取支付链接", ok(url_r) and order_no in str(url_r[1].get("data")), url_r)

        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_no))}&type=pay")
        check("无签名回调被拒绝", r[0] == 200 and "fail" in str(r[1]), r)
        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_no))}&type=pay&sign=deadbeef")
        check("错误签名回调被拒绝", r[0] == 200 and "fail" in str(r[1]), r)
        status_row = psql(f"SELECT order_status FROM pay_order WHERE order_number='{order_no}'")
        check("验签失败不改订单状态", status_row == "待支付", status_row)

        sign = hmac.new(PAY_SECRET.encode(), f"notify|alipay|{order_no}|pay".encode(), hashlib.sha256).hexdigest()
        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_no))}&type=pay&sign={sign}")
        check("正确签名回调成功", r[0] == 200 and "success" in str(r[1]), r)
        status_row = psql(f"SELECT order_status FROM pay_order WHERE order_number='{order_no}'")
        check("验签通过后订单已支付", status_row == "已支付", status_row)

        refund_sign = hmac.new(PAY_SECRET.encode(), f"notify|alipay|{order_no}|refund".encode(), hashlib.sha256).hexdigest()
        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_no))}&type=refund&sign={refund_sign}")
        check("退款正确签名回调成功", r[0] == 200 and "success" in str(r[1]), r)
        status_row = psql(f"SELECT order_status FROM pay_order WHERE order_number='{order_no}'")
        check("退款验签通过后订单已退款", status_row == "已退款", status_row)

        # ================= IoT 视频回调与 HLS 分片 =================
        print("== IoT 视频媒体回调与 HLS ==")
        r = call("/api/v1/iot/video/devices", "POST", {
            "name": f"Day184摄像机{SUF}", "kind": "IPC", "protocol": "RTSP",
            "endpoint": "rtsp://127.0.0.1:554/live", "username": "admin", "password": "secret",
        }, token)
        d = data(r)
        vdev = d.get("id")
        check("创建视频设备", ok(r) and vdev, r)
        r = call(f"/api/v1/iot/video/devices/{vdev}/profiles", "POST", {}, token)
        channels = data(r).get("items") or []
        vch = channels[0].get("id") if channels else None
        stream_key = psql(f"SELECT COALESCE(stream_key,'') FROM iot_video_channel WHERE id={vch}") if vch else ""
        check("导入视频通道", ok(r) and vch, (r, stream_key))

        r = call(f"/api/v1/iot/video/channels/{vch}/sessions", "POST", {}, token)
        d = data(r)
        sid = d.get("sessionId")
        check("创建预览会话", ok(r) and sid and d.get("status") == "ACTIVE", r)

        r = call(f"/api/v1/iot/video/sessions/{sid}/hls/asset/segment-0.ts", token=token)
        d = data(r)
        raw_bytes = base64.b64decode(d.get("base64") or "") if d.get("base64") else b""
        check("HLS 分片返回有效 MPEG-TS 字节", ok(r) and d.get("placeholder") is False and d.get("sizeBytes") == 752 and len(raw_bytes) == 752 and raw_bytes[:1] == b"\x47", d)
        check("HLS 分片保留 asset 字段", d.get("asset") == "segment-0.ts" and d.get("contentType") == "video/mp2t", d)

        psql(f"UPDATE iot_video_channel SET status='OFFLINE' WHERE id={vch}")
        r = call("/api/v1/iot/video/callbacks/stream", "POST", {"schema": "rtsp", "channelId": vch, "codec": "H264"})
        d = data(r)
        check("stream 回调匹配通道并上线", r[0] == 200 and d.get("code") == 0 and d.get("matched") is True and d.get("status") == "ONLINE", r)
        ch_status = psql(f"SELECT status||'|'||COALESCE(codec,'') FROM iot_video_channel WHERE id={vch}")
        check("stream 回调更新通道状态与编码", ch_status == "ONLINE|H264", ch_status)
        ev_count = psql(f"SELECT COUNT(*) FROM iot_video_event WHERE channel_id={vch} AND kind='STREAM'")
        check("stream 回调写入媒体事件", int(ev_count or 0) >= 1, ev_count)

        r = call("/api/v1/iot/video/callbacks/stream", "POST", {"schema": "ftp", "channelId": vch})
        check("stream 回调拒绝非法 schema", r[0] == 400 or r[1].get("ok") is False, r)

        r = call("/api/v1/iot/video/callbacks/play", "POST", {"channelId": vch})
        d = data(r)
        check("play 回调命中活动会话", r[0] == 200 and d.get("matched") is True and str(d.get("sessionId")) == str(sid), r)

        r = call("/api/v1/iot/video/callbacks/publish", "POST", {"channelId": vch, "action": "end"})
        d = data(r)
        ch_status = psql(f"SELECT status FROM iot_video_channel WHERE id={vch}")
        check("publish end 回调下线通道", r[0] == 200 and d.get("matched") is True and ch_status == "OFFLINE", (r, ch_status))

    finally:
        # 清理测试夹具
        for sid_v in session_ids:
            if sid_v:
                psql(f"DELETE FROM ai_message WHERE tenant_id='{TENANT}' AND session_id={int(sid_v)}")
                psql(f"DELETE FROM ai_session WHERE tenant_id='{TENANT}' AND id={int(sid_v)}")
        if model_id:
            psql(f"DELETE FROM ai_model WHERE id={model_id}")
        if prov_id:
            psql(f"DELETE FROM ai_provider WHERE id={prov_id}")
        for did in map_doc_ids:
            psql(f"DELETE FROM ai_document_parse WHERE tenant_id='{TENANT}' AND document_id={int(did)}")
        for did in ocr_doc_ids:
            psql(f"DELETE FROM ai_knowledge_chunk WHERE tenant_id='{TENANT}' AND document_id={int(did)}")
            psql(f"DELETE FROM ai_knowledge_document WHERE tenant_id='{TENANT}' AND id={int(did)}")
        if order_id:
            psql(f"DELETE FROM pay_order WHERE order_id={int(order_id)}")
        if vdev:
            psql(f"DELETE FROM iot_video_session WHERE channel_id IN (SELECT id FROM iot_video_channel WHERE device_id={int(vdev)})")
            psql(f"DELETE FROM iot_video_event WHERE channel_id IN (SELECT id FROM iot_video_channel WHERE device_id={int(vdev)})")
            psql(f"DELETE FROM iot_video_channel WHERE device_id={int(vdev)}")
            psql(f"DELETE FROM iot_video_device WHERE id={int(vdev)}")
        server.shutdown()
        server.server_close()

    print(f"\nDay 184 result: {P} passed, {F} failed")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
