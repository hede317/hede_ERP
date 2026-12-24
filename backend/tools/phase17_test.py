#!/usr/bin/env python3
"""hede_ERP Day 12 复核完善验证：
销售订单/金额/集成层错误文案六语言本地化、支付渠道与安全自检本地化、
支付网关回调 HMAC 验签（金额校验/幂等）、IoT 遥测上报规则引擎、IM SSE 实时推送、
AI Agent 可选 LLM 回退模式、静态/数据库词条与菜单复核。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，
HEDE_ERP_PAY_GATEWAY_SECRET=hede_ERP-pay-callback-dev-secret，迁移 001~021，已导入迁移数据）。
用法：python3 backend/tools/phase17_test.py
"""
import hashlib
import hmac
import http.client
import json
import socket
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
CALLBACK_SECRET = "hede_ERP-pay-callback-dev-secret"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
TODAY_ISO = time.strftime("%Y-%m-%dT00:00:00Z", time.gmtime())


def call(path, method="GET", body=None, token=None, lang=None, headers=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    if headers:
        h.update(headers)
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:260])


def err(r):
    return r.get("error") or r.get("msg") or ""


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return r["data"]["access_token"]


def cb_sign(order_number, channel, amount, status):
    payload = f"{order_number}|{channel}|{amount}|{status}"
    return hmac.new(CALLBACK_SECRET.encode(), payload.encode(), hashlib.sha256).hexdigest()


admin = login("admin")
finance = login("finance")

# ==================== ① 词条 / 菜单复核 ====================
print("== 词条与菜单复核 ==")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage unchanged: 1048 keys / 6288 entries x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and d.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
st, ra = call("/getRouters", token=admin)
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("routers still 41 groups / 725 pages", st == 200 and len(data) == 41 and leaf == 725, (len(data), leaf))

# ==================== ② 销售订单与金额错误文案本地化 ====================
print("== 销售订单 / 金额本地化 ==")
so_no = "T17-SO-" + SUF
so_body = {
    "soNo": so_no, "clientId": 1, "clientName": "北京北方机械制造有限公司", "orderDate": TODAY_ISO,
    "currency": "CNY", "exchangeRate": "1", "remark": "T17 本地化测试",
    "soSalesOrderLineList": [{"materialId": 1, "materialCode": "IF20260914001", "materialName": "T17物料", "orderedQty": "2", "unitPrice": "10", "taxRate": "13"}],
}
st, r = call("/api/v1/erp/so/orderheader", "POST", so_body, token=admin, lang="en")
so = r.get("data") or {}
so_id = (so.get("header") or {}).get("soId")
check("create sales order 200/201", st in (200, 201) and so_id, r)
st, r = call("/api/v1/erp/so/orderheader", "POST", so_body, token=admin, lang="en")
check("duplicate SO number localized en", st == 400 and "Sales order number already exists" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/so/orderheader", "POST", so_body, token=admin, lang="zh")
check("duplicate SO number localized zh", st == 400 and "销售订单编号已存在" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/so/orderheader/999999999", token=admin, lang="en")
check("sales order not found localized en", st == 404 and "Sales order not found" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/so/orderheader/999999999", token=admin, lang="zh")
check("sales order not found localized zh", st == 404 and "销售订单不存在" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/so/orderheader/listLine/NO-SUCH-" + SUF, token=admin, lang="en")
check("list lines unknown so_no localized en", st == 404 and "Sales order not found" in err(r), (st, err(r)))
# 金额错误本地化（负数单价）
neg_body = dict(so_body)
neg_body["soNo"] = "T17-SO-NEG-" + SUF
neg_body["soSalesOrderLineList"] = [{"materialId": 1, "orderedQty": "1", "unitPrice": "-5", "taxRate": "13"}]
st, r = call("/api/v1/erp/so/orderheader", "POST", neg_body, token=admin, lang="en")
check("amount negative quantity/price localized en", st == 400 and "cannot be negative" in err(r).lower(), (st, err(r)))
# 取消后不可修改（so.not_editable 本地化）
st, r = call(f"/api/v1/erp/so/orderheader/cancel/{so_id}", "PUT", {}, token=admin)
if st != 200:
    # 若订单已确认等状态无法取消，则直接切换为确认后验证 editable；此分支仅作兜底
    call(f"/api/v1/erp/so/orderheader/confirm/{so_id}", "PUT", {}, token=admin)
st2, r2 = call("/api/v1/erp/so/orderheader", "PUT", {"soId": so_id, "remark": "try edit"}, token=admin, lang="en")
check("sales order not editable localized en", st2 == 400 and "Only draft or rejected" in err(r2), (st2, err(r2)))
st3, r3 = call("/api/v1/erp/so/orderheader", "PUT", {"soId": so_id, "remark": "try edit"}, token=admin, lang="zh")
check("sales order not editable localized zh", st3 == 400 and "只有草稿或已驳回" in err(r3), (st3, err(r3)))
# 无效动作（确认不存在订单 / 状态动作）
st, r = call("/api/v1/erp/so/orderheader/confirm/999999999", "PUT", {}, token=admin, lang="en")
check("confirm unknown order localized en", st == 404 and "Sales order not found" in err(r), (st, err(r)))

# ==================== ③ 集成层错误文案本地化 ====================
print("== 集成层本地化 ==")
st, r = call("/api/v1/integration/ai/chat", "POST", {"message": ""}, token=admin, lang="en")
check("chat empty message localized en", st == 400 and "Message is required" in err(r), (st, err(r)))
st, r = call("/api/v1/integration/ai/chat", "POST", {"message": "你好"}, token=admin, lang="en")
check("chat without LLM env localized en LLM not configured", st != 200 and "LLM not configured" in err(r), (st, err(r)))
st, r = call("/api/v1/integration/ai/chat", "POST", {"message": ""}, token=admin, lang="zh")
check("chat empty message localized zh", st == 400 and "消息内容不能为空" in err(r), (st, err(r)))
st, r = call("/api/v1/integration/webhooks", "POST", {"name": "", "targetUrl": "https://example.com/hook"}, token=admin, lang="en")
check("webhook empty name localized en", st == 400 and "Webhook name is required" in err(r), (st, err(r)))
st, r = call("/api/v1/integration/webhooks", "POST", {"name": "T17-hook", "targetUrl": "ftp://example.com/hook"}, token=admin, lang="en")
check("webhook bad scheme localized en", st == 400 and ("Webhook URL is invalid" in err(r) or "must start with http:// or https://" in err(r)), (st, err(r)))
st, r = call("/api/v1/integration/iot/telemetry", "POST", {"deviceCode": "", "metric": "temp", "value": 1}, token=admin, lang="en")
check("telemetry missing deviceCode localized en", st in (400, 422) and "deviceCode is required" in err(r), (st, err(r)))
st, r = call("/api/v1/integration/ai/knowledge/documents", "POST", {"title": "", "content": ""}, token=admin, lang="en")
check("knowledge missing title/content localized en", st == 400 and "title and content are required" in err(r), (st, err(r)))
st, r = call("/api/v1/integration/mcp/tools", "POST", {"name": ""}, token=admin, lang="en")
check("mcp tool empty name localized en", st == 400 and "Tool name is required" in err(r), (st, err(r)))
tool_name = "T17-TOOL-" + SUF
st1, r1 = call("/api/v1/integration/mcp/tools", "POST", {"name": tool_name, "endpoint": "https://example.com/mcp", "description": "T17"}, token=admin)
st2, r2 = call("/api/v1/integration/mcp/tools", "POST", {"name": tool_name, "endpoint": "https://example.com/mcp"}, token=admin, lang="en")
check("mcp tool duplicate localized en", st1 in (200, 201) and st2 == 400 and "Tool name already exists" in err(r2), (st1, st2, err(r2)))
st, r = call("/api/v1/integration/mcp/rpc", "POST", {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "no-such-tool-" + SUF, "arguments": {}}}, token=admin, lang="en")
msg = (((r.get("error") or {}).get("message")) or "")
check("mcp unknown tool localized en", st == 200 and "Tool not found" in msg, (st, r))

# ==================== ④ 支付渠道 / 安全自检本地化 ====================
print("== 支付渠道 / 安全自检本地化 ==")
st, r = call("/api/v1/erp/pay/channels?lang=en", token=admin)
ch_en = {x.get("code"): x.get("name") for x in ((r.get("data") or {}).get("items") or [])}
st2, r2 = call("/api/v1/erp/pay/channels?lang=zh", token=admin)
ch_zh = {x.get("code"): x.get("name") for x in ((r2.get("data") or {}).get("items") or [])}
check("pay channels localized en/zh", st == 200 and st2 == 200 and ch_en.get("WECHAT") == "WeChat Pay" and ch_en.get("MOCK") == "Mock Payment" and ch_zh.get("WECHAT") == "微信支付", (ch_en, ch_zh.get("WECHAT")))
st, r = call("/api/v1/system/security/posture?lang=en", token=admin)
pos_en = r.get("data") or {}
titles_en = {x.get("key"): x.get("title") for x in (pos_en.get("checks") or [])}
st2, r2 = call("/api/v1/system/security/posture?lang=zh", token=admin)
pos_zh = r2.get("data") or {}
titles_zh = {x.get("key"): x.get("title") for x in (pos_zh.get("checks") or [])}
check("security posture checks localized en/zh", st == 200 and st2 == 200 and titles_en.get("captchaDebug") == "Disable captcha debug mode" and "关闭验证码调试模式" in titles_zh.get("captchaDebug", "") and titles_en.get("redis") == "Enable Redis cache and sessions", (titles_en.get("captchaDebug"), titles_zh.get("captchaDebug")))
check("security posture deploy notes localized en", any("HEDE_ERP_ENV=production" in note for note in (pos_en.get("deployNotes") or [])) and not any("生产部署" in note for note in (pos_en.get("deployNotes") or [])), pos_en.get("deployNotes"))

# ==================== ⑤ 支付网关回调 HMAC 验签 ====================
print("== 支付网关回调 HMAC ==")
st, r = call("/api/v1/erp/pay/orders", "POST", {"bizType": "ORDER", "totalAmount": "100", "actualAmount": "100", "orderContent": "T17回调-" + SUF, "payType": "MOCK"}, token=finance)
pay = r.get("data") or {}
pay_id, pay_no = pay.get("order_id"), pay.get("order_number")
check("create UNPAID order 100 for callback", st == 200 and pay_id and pay_no, r)
cb_body = {"orderNumber": pay_no, "channel": "WECHAT", "paidAmount": "100", "status": "SUCCESS", "gatewayNo": "GW-T17-" + SUF}
st, r = call("/api/v1/erp/pay/gateway/callback", "POST", cb_body, lang="en", headers={"X-Gateway-Signature": "deadbeef"})
check("callback invalid signature -> 400 localized en", st == 400 and "signature verification failed" in err(r).lower(), (st, err(r)))
bad_sig_body = dict(cb_body)
bad_sig_body["orderNumber"] = "NO-SUCH-" + SUF
st, r = call("/api/v1/erp/pay/gateway/callback", "POST", bad_sig_body, headers={"X-Gateway-Signature": cb_sign("NO-SUCH-" + SUF, "WECHAT", "100", "SUCCESS")})
check("callback valid signature but unknown order -> 404", st == 404, (st, r))
st, r = call("/api/v1/erp/pay/gateway/callback", "POST", cb_body, headers={"X-Gateway-Signature": cb_sign(pay_no, "WECHAT", "100", "SUCCESS")})
cb = r.get("data") or {}
check("callback valid signature (no JWT) -> PAID, idempotent false", st == 200 and cb.get("orderStatus") == "PAID" and cb.get("idempotent") is False and cb.get("gatewayNo") == "GW-T17-" + SUF, cb)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}", token=finance)
order = r.get("data") or {}
check("pay order updated: PAID, pay_type WECHAT, third_number gatewayNo", st == 200 and order.get("order_status") == "PAID" and order.get("pay_type") == "WECHAT" and order.get("third_number") == "GW-T17-" + SUF, {k: order.get(k) for k in ["order_status", "pay_type", "third_number"]})
st, r = call("/api/v1/erp/pay/gateway/callback", "POST", cb_body, headers={"X-Gateway-Signature": cb_sign(pay_no, "WECHAT", "100", "SUCCESS")})
check("callback repeat -> idempotent true & status PAID", st == 200 and (r.get("data") or {}).get("idempotent") is True and (r.get("data") or {}).get("orderStatus") == "PAID", r)
# 金额不一致回调（签名正确但金额不符）
st, r = call("/api/v1/erp/pay/orders", "POST", {"bizType": "ORDER", "totalAmount": "50", "actualAmount": "50", "orderContent": "T17回调金额-" + SUF, "payType": "MOCK"}, token=finance)
pay2 = r.get("data") or {}
pay2_no = pay2.get("order_number")
amt_body = {"orderNumber": pay2_no, "channel": "ALIPAY", "paidAmount": "40", "status": "SUCCESS", "gatewayNo": "GW-AMT-" + SUF}
st, r = call("/api/v1/erp/pay/gateway/callback", "POST", amt_body, headers={"X-Gateway-Signature": cb_sign(pay2_no, "ALIPAY", "40", "SUCCESS")})
check("callback amount mismatch -> 400", st == 400, (st, r))
# FAIL 状态回调保持 UNPAID
fail_body = {"orderNumber": pay2_no, "channel": "ALIPAY", "paidAmount": "50", "status": "FAIL", "gatewayNo": "GW-FAIL-" + SUF}
st, r = call("/api/v1/erp/pay/gateway/callback", "POST", fail_body, headers={"X-Gateway-Signature": cb_sign(pay2_no, "ALIPAY", "50", "FAIL")})
check("callback status FAIL -> ignored & order stays UNPAID", st == 200 and (r.get("data") or {}).get("ignored") is True, r)
st, r = call(f"/api/v1/erp/pay/orders/{pay2['order_id']}", token=finance)
check("order still UNPAID after FAIL callback", (r.get("data") or {}).get("order_status") == "UNPAID", (r.get("data") or {}).get("order_status"))

# ==================== ⑥ IoT 遥测上报 + 规则引擎 ====================
print("== IoT 遥测上报规则引擎 ==")
pkey = "T17-DEV-" + SUF
st, r = call("/api/v1/erp/iot/alert-rules", "POST", {"ruleName": "T17温控告警", "productKey": pkey, "metric": "temperature", "operator": ">", "threshold": "70", "level": "WARN", "notifyChannel": "IN_APP", "enabled": "1"}, token=admin)
rule_id = (r.get("data") or {}).get("rule_id")
check("create telemetry alert rule 200", st == 200 and rule_id, r)
st, r = call("/api/v1/erp/iot/telemetry/ingest", "POST", {"productKey": pkey, "deviceCode": "DEV-T17", "metrics": {"temperature": 75, "humidity": 50}}, token=admin)
ing = r.get("data") or {}
trig = ing.get("triggered") or []
check("telemetry ingest evaluates 2 metrics & triggers 1 alert", st == 200 and ing.get("evaluatedMetrics") == 2 and ing.get("triggeredCount") == 1 and len(trig) == 1 and trig[0].get("metric") == "temperature" and trig[0].get("level") == "WARN" and "DEV-T17" in str(trig[0].get("message")), ing)
st, r = call("/api/v1/erp/iot/telemetry/ingest", "POST", {"productKey": pkey, "deviceCode": "DEV-T17", "metrics": {"temperature": 60}}, token=admin)
check("telemetry ingest below threshold -> 0 triggered", st == 200 and (r.get("data") or {}).get("triggeredCount") == 0 and (r.get("data") or {}).get("evaluatedMetrics") == 1, r)
st, r = call("/api/v1/erp/iot/telemetry/ingest", "POST", {"productKey": "OTHER-" + SUF, "deviceCode": "DEV-OTHER", "metrics": {"temperature": 99}}, token=admin)
check("telemetry other product key -> rule not matched", st == 200 and (r.get("data") or {}).get("triggeredCount") == 0, r)
st, r = call("/api/v1/erp/iot/telemetry/ingest", "POST", {"productKey": pkey, "deviceCode": "DEV-T17"}, token=admin, lang="en")
check("telemetry ingest missing metrics -> 400 localized", st == 400, (st, r))
st, r = call("/api/v1/erp/iot/alert-records?page=1&pageSize=20&keyword=" + urllib.parse.quote("T17温控告警"), token=admin)
check("alert record from telemetry stored & searchable", st == 200 and (r.get("data") or {}).get("total", 0) >= 1, r)

# ==================== ⑦ IM SSE 实时推送 ====================
print("== IM SSE 实时推送 ==")
st, r = call("/api/v1/erp/im/chat/groups", "POST", {"groupName": "T17 SSE群-" + SUF}, token=admin)
gid = (r.get("data") or {}).get("group_id")
check("create chat group for SSE", st == 200 and gid, r)
conn = http.client.HTTPConnection("127.0.0.1", 8082, timeout=8)
conn.request("GET", f"/api/v1/erp/im/chat/stream?groupId={gid}", headers={"Authorization": "Bearer " + admin, "Accept": "text/event-stream"})
resp = conn.getresponse()
ctype = resp.getheader("Content-Type") or ""
ok_stream = resp.status == 200 and "text/event-stream" in ctype

def sse_push():
    time.sleep(0.6)
    call(f"/api/v1/erp/im/chat/groups/{gid}/messages", "POST", {"content": "T17 SSE 推送消息", "msgType": "TEXT"}, token=admin)

threading.Thread(target=sse_push, daemon=True).start()
collected = ""
deadline = time.time() + 6
try:
    sock = resp.fp.raw._sock
    sock.settimeout(5)
    while time.time() < deadline:
        line = resp.readline()
        if not line:
            break
        collected += line.decode("utf-8", errors="ignore")
        if "T17 SSE 推送消息" in collected:
            break
except (socket.timeout, TimeoutError, OSError):
    pass
conn.close()
check("SSE stream connected (text/event-stream) with connected event", ok_stream and ("event: connected" in collected or "connected" in collected), (resp.status, ctype, collected[:120]))
check("SSE pushes message event in real time", "event: message" in collected and "T17 SSE 推送消息" in collected, collected[:260])

# ==================== ⑧ AI Agent 可选 LLM 回退 ====================
print("== AI Agent LLM 回退 ==")
st, r = call("/api/v1/erp/ai/agents", "POST", {"agentName": "T17助手-" + SUF, "model": "default", "systemPrompt": "你是助手", "toolsJson": "[]"}, token=admin)
agent = r.get("data") or {}
aid = agent.get("agent_id")
st, r = call(f"/api/v1/erp/ai/agents/{aid}/run", "POST", {"input": "T17输入"}, token=admin)
run = r.get("data") or {}
check("agent run without LLM env falls back to lightweight mode", st == 200 and run.get("mode") == "lightweight" and "T17输入" in str(run.get("output", "")), run)
call(f"/api/v1/erp/ai/agents/{aid}", "DELETE", token=admin)

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
