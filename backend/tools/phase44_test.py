#!/usr/bin/env python3
"""hede_ERP Day 44 回归：AI 平台动作接口（ai_core）。
覆盖对话、模型、Prompt 预览、AB Test、决策运行、知识库运维、Token 对账/回填、图像、配置选项。
用法：python3 backend/tools/phase44_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)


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
        print("  FAIL ", name, str(detail)[:340])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def next_id(table):
    return int(psql(f"SELECT COALESCE(MAX(id),0)+1 FROM {table}") or 1)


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

    # ---------------- fixtures ----------------
    PROV = next_id("ai_provider")
    MA = next_id("ai_model")
    MB = MA + 1
    KB = next_id("ai_knowledge")
    DOC = next_id("ai_knowledge_document")
    CHK = next_id("ai_knowledge_chunk")
    PT = next_id("ai_prompt_template")
    AB = next_id("ai_ab_test")
    CALL_ID = f"call-{SUF}"

    psql(f"""INSERT INTO ai_provider (id, tenant_id, name, api_host, api_key, provider_type, status, create_time, update_time, del_flag)
             VALUES ({PROV}, '000000', '测试供应商{SUF}', '127.0.0.1', 'test-key', 'openai', '0', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_model (id, tenant_id, provider_id, model_name, display_name, model_type, is_default, status, context_window,
             input_capabilities, output_capabilities, create_time, update_time, del_flag)
             VALUES ({MA}, '000000', {PROV}, 'test-model-a', '测试模型A', 'LLM', 'N', '0', 8192, 'TEXT', 'TEXT', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_model (id, tenant_id, provider_id, model_name, display_name, model_type, is_default, status, context_window,
             input_capabilities, output_capabilities, create_time, update_time, del_flag)
             VALUES ({MB}, '000000', {PROV}, 'test-model-b', '测试模型B', 'LLM', 'Y', '0', 8192, 'TEXT', 'TEXT', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_knowledge (id, tenant_id, knowledge_name, status, create_time, update_time, del_flag)
             VALUES ({KB}, '000000', '测试知识库{SUF}', '0', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_knowledge_document (id, tenant_id, knowledge_id, file_name, file_path, file_size, chunk_count, status, error_message, create_time, update_time, del_flag)
             VALUES ({DOC}, '000000', {KB}, '测试文档{SUF}.txt', '/tmp/test.txt', 100, 1, '2', 'ocr failed', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_knowledge_chunk (id, tenant_id, document_id, knowledge_id, content, chunk_index, create_time, update_time, del_flag)
             VALUES ({CHK}, '000000', {DOC}, {KB}, '测试切片内容', 0, NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_prompt_template (id, tenant_id, template_name, template_key, content, version, status, create_time, update_time, del_flag)
             VALUES ({PT}, '000000', '测试模板{SUF}', 'tpl-{SUF}', '你好 {{{{name}}}}，欢迎来到 {{{{city}}}}', 1, '0', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_ab_test (id, tenant_id, test_name, description, model_a_id, model_b_id, test_questions, status, create_time, update_time)
             VALUES ({AB}, '000000', 'AB-{SUF}', '测试', {MA}, {MB}, '问题一|问题二', 'PENDING', NOW(), NOW())""")
    psql(f"""INSERT INTO ai_model_call (call_id, tenant_id, user_id, user_name, source, model_id, model_name, status, usage_date, started_at,
             input_tokens, output_tokens, cost)
             VALUES ('{CALL_ID}', '000000', {ADMIN}, 'admin', 'TEST', {MA}, 'test-model-a', 'SUCCESS', CURRENT_DATE, NOW(), 100, 50, 0.01)""")

    # ================= Chat =================
    r = call("/api/v1/ai/chat/send", "POST", {"content": f"聊天测试{SUF} 你好"}, token)
    d = data(r)
    check("chat/send 新建会话", ok(r) and d.get("sessionId", 0) > 0 and bool(d.get("reply")), r)
    SID = d.get("sessionId", 0)
    U_MID = d.get("userMessageId", 0)
    A_MID = d.get("messageId", 0)

    r = call("/api/v1/ai/chat/sessions", "GET", None, token)
    check("chat/sessions 含新会话", ok(r) and any(x.get("id") == SID for x in data(r).get("items", [])), r)

    r = call("/api/v1/ai/chat/send", "POST", {"sessionId": SID, "content": "继续聊"}, token)
    check("chat/send 复用会话", ok(r) and data(r).get("sessionId") == SID, r)

    r = call(f"/api/v1/ai/chat/history/{SID}", "GET", None, token)
    check("chat/history 4条消息", ok(r) and data(r).get("total") == 4, r)

    r = call("/api/v1/ai/chat/session", "PUT", {"id": SID, "title": f"改名{SUF}"}, token)
    check("chat/session 更新标题", ok(r) and data(r).get("saved") is True, r)

    r = call(f"/api/v1/ai/chat/message/{A_MID}/feedback", "PUT", {"feedback": "up", "feedbackContent": "有帮助"}, token)
    check("chat/message 反馈", ok(r) and data(r).get("saved") is True, r)

    r = call(f"/api/v1/ai/chat/token-usage/{SID}", "GET", None, token)
    check("chat/token-usage 统计", ok(r) and data(r).get("totalTokens", 0) > 0, r)

    r = call(f"/api/v1/ai/chat/export/{SID}", "GET", None, token)
    check("chat/export 导出会话", ok(r) and len(data(r).get("messages") or []) == 4, r)

    r = call("/api/v1/ai/chat/capabilities", "GET", None, token)
    check("chat/capabilities 含模型", ok(r) and any(m.get("id") == MB for m in data(r).get("models") or []), r)

    REQ1 = f"req-{SUF}-1"
    r = call("/api/v1/ai/chat/requests", "POST", {"requestId": REQ1, "content": "幂等请求测试"}, token)
    check("chat/requests 创建", ok(r) and data(r).get("status") == "COMPLETED", r)
    r = call("/api/v1/ai/chat/requests", "POST", {"requestId": REQ1, "content": "幂等请求测试"}, token)
    check("chat/requests 幂等命中", ok(r) and data(r).get("existing") is True, r)
    r = call(f"/api/v1/ai/chat/requests/lookup?requestId={REQ1}", "GET", None, token)
    check("chat/requests/lookup 查询", ok(r) and data(r).get("found") is True, r)
    r = call(f"/api/v1/ai/chat/requests/{REQ1}", "GET", None, token)
    check("chat/requests/{id} 查询", ok(r) and data(r).get("found") is True, r)
    r = call(f"/api/v1/ai/chat/requests/{REQ1}/cancel", "POST", {}, token)
    check("chat/requests/cancel", ok(r) and data(r).get("status") == "CANCELLED", r)

    r = call(f"/api/v1/ai/chat/message/{U_MID}", "DELETE", None, token)
    check("chat/message 删除", ok(r) and data(r).get("deleted", 0) >= 1, r)
    r = call(f"/api/v1/ai/chat/session/{SID}", "DELETE", None, token)
    check("chat/session 删除", ok(r) and data(r).get("deleted", 0) >= 1, r)
    r = call(f"/api/v1/ai/chat/history/{SID}", "GET", None, token)
    check("删除后 history 404", r[0] == 404, r)

    # ================= Model =================
    r = call("/api/v1/ai/model/options", "GET", None, token)
    check("model/options 含模型", ok(r) and len(data(r).get("items") or []) >= 2, r)
    r = call(f"/api/v1/ai/model/setDefault/{MA}", "PUT", {}, token)
    check("model/setDefault", ok(r) and data(r).get("isDefault") == "Y", r)
    check("setDefault 落库", psql(f"SELECT is_default FROM ai_model WHERE id={MA}") == "Y"
          and psql(f"SELECT is_default FROM ai_model WHERE id={MB}") == "N")
    r = call("/api/v1/ai/model/test", "POST", {"modelId": MA}, token)
    check("model/test", ok(r) and data(r).get("ok") is True, r)
    r = call(f"/api/v1/ai/model/policy/{PROV}", "GET", None, token)
    check("model/policy", ok(r) and len(data(r).get("models") or []) == 2, r)

    # ================= Prompt preview =================
    qs = urllib.parse.urlencode({"name": "张三", "city": "郴州"})
    r = call(f"/api/v1/ai/prompt/preview/tpl-{SUF}?{qs}", "GET", None, token)
    d = data(r)
    check("prompt/preview 变量替换", ok(r) and "张三" in d.get("content", "") and "郴州" in d.get("content", ""), r)
    check("prompt/preview variables", "name" in (d.get("variables") or []) and "city" in (d.get("variables") or []), d)

    # ================= AB Test =================
    r = call("/api/v1/ai/ab-test/capabilities", "GET", None, token)
    check("ab-test/capabilities", ok(r) and data(r).get("supportsScoring") is True, r)
    r = call(f"/api/v1/ai/ab-test/execute/{AB}", "POST", {}, token)
    d = data(r)
    check("ab-test/execute", ok(r) and d.get("itemCount") == 4, r)
    RUN_ID = d.get("runId", "")
    r = call("/api/v1/ai/ab-test/runs", "GET", None, token)
    check("ab-test/runs 列表", ok(r) and any(x.get("runId") == RUN_ID for x in data(r).get("items", [])), r)
    r = call(f"/api/v1/ai/ab-test/runs/{RUN_ID}", "GET", None, token)
    check("ab-test/runs 详情", ok(r) and data(r).get("testName") == f"AB-{SUF}", r)
    r = call(f"/api/v1/ai/ab-test/runs/{RUN_ID}/items", "GET", None, token)
    d = data(r)
    check("ab-test/runs/items", ok(r) and d.get("total") == 4, r)
    ITEM_ID = (d.get("items") or [{}])[0].get("itemId", "")
    r = call(f"/api/v1/ai/ab-test/runs/{RUN_ID}/report", "GET", None, token)
    check("ab-test/runs/report", ok(r) and len(data(r).get("models") or []) == 2, r)
    r = call(f"/api/v1/ai/ab-test/runs/{RUN_ID}/items/{urllib.parse.quote(ITEM_ID)}/score", "PUT", {"score": 5}, token)
    check("ab-test 条目打分", ok(r) and data(r).get("score") == 5, r)
    r = call(f"/api/v1/ai/ab-test/runs/{RUN_ID}/cancel", "POST", {}, token)
    check("ab-test run cancel", ok(r) and data(r).get("status") == "CANCELLED", r)
    r = call(f"/api/v1/ai/ab-test/runs/{RUN_ID}/resume", "POST", {}, token)
    check("ab-test run resume", ok(r) and data(r).get("status") == "COMPLETED", r)
    r = call(f"/api/v1/ai/ab-test/result/{AB}", "GET", None, token)
    d = data(r)
    check("ab-test/result 列表", ok(r) and d.get("total") == 4, r)
    RES_ID = (d.get("items") or [{}])[0].get("id", 0)
    r = call(f"/api/v1/ai/ab-test/result/{RES_ID}/score", "PUT", {"score": 4}, token)
    check("ab-test 结果打分", ok(r) and data(r).get("score") == 4, r)
    r = call(f"/api/v1/ai/ab-test/report/{AB}", "GET", None, token)
    check("ab-test/report 聚合", ok(r) and len(data(r).get("models") or []) == 2, r)

    # ================= Decision =================
    r = call("/api/v1/ai/decision/delivery-risk/run", "POST",
             {"bizType": "SALES_ORDER", "bizId": 1, "bizCode": f"SO-{SUF}", "orderCount": 9}, token)
    d = data(r)
    check("decision delivery-risk 运行", ok(r) and d.get("riskLevel") == "HIGH" and d.get("runId", 0) > 0, r)
    RUN_ID2 = d.get("runId", 0)
    ACT_ID = (d.get("actionIds") or [0])[0]
    r = call(f"/api/v1/ai/decision/run/{RUN_ID2}", "GET", None, token)
    check("decision run 详情", ok(r) and data(r).get("run", {}).get("riskLevel") == "HIGH", r)
    r = call(f"/api/v1/ai/decision/run/{RUN_ID2}/evidence", "GET", None, token)
    check("decision run evidence", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/ai/decision/run/{RUN_ID2}/timeline", "GET", None, token)
    check("decision run timeline", ok(r) and data(r).get("total", 0) >= 3, r)
    r = call(f"/api/v1/ai/decision/run/{RUN_ID2}/export", "GET", None, token)
    check("decision run export", ok(r) and data(r).get("run") is not None and len(data(r).get("actions") or []) == 1, r)
    r = call(f"/api/v1/ai/decision/run/{RUN_ID2}/approve", "POST", {"actionId": ACT_ID, "comment": "同意"}, token)
    check("decision approve", ok(r) and data(r).get("status") == "APPROVED", r)
    check("decision approve 落库", psql(f"SELECT approval_status FROM ai_decision_action WHERE id={ACT_ID}") == "APPROVED")
    r = call(f"/api/v1/ai/decision/run/{RUN_ID2}/reject", "POST", {"actionId": ACT_ID, "comment": "拒绝"}, token)
    check("decision reject", ok(r) and data(r).get("status") == "REJECTED", r)
    r = call(f"/api/v1/ai/decision/action/{ACT_ID}/retry", "POST", {}, token)
    check("decision action retry", ok(r) and data(r).get("retryCount") == 1, r)
    r = call(f"/api/v1/ai/decision/run/{RUN_ID2}/recalculate", "POST", {"riskScore": 55}, token)
    check("decision recalculate", ok(r) and data(r).get("riskLevel") == "LOW", r)

    # ================= Knowledge =================
    r = call(f"/api/v1/ai/knowledge/{KB}/rebuild-index", "POST", {}, token)
    check("knowledge rebuild-index", ok(r) and data(r).get("chunkCount") == 1 and data(r).get("status") == "COMPLETED", r)
    r = call(f"/api/v1/ai/knowledge/document/retry/{DOC}", "POST", {}, token)
    check("knowledge document retry", ok(r) and data(r).get("status") == "0", r)
    r = call(f"/api/v1/ai/knowledge/document/upload/{KB}", "POST", {"fileName": "上传文档.txt", "fileSize": 123}, token)
    check("knowledge document upload", ok(r) and data(r).get("documentId", 0) > 0, r)
    r = call(f"/api/v1/ai/knowledge/{KB}/ocr-recovery", "GET", None, token)
    check("knowledge ocr-recovery", ok(r) and len(data(r).get("statusCounts") or []) >= 1, r)

    # ================= Token =================
    SCOPE = f"scope-{SUF}"
    r = call("/api/v1/ai/token-usage/budgets", "PUT",
             {"scopeType": "TENANT", "scopeId": SCOPE, "currency": "CNY", "limitAmount": 100}, token)
    check("token-usage budgets 新建", ok(r) and data(r).get("budgetId", "").startswith("bud-"), r)
    r = call("/api/v1/ai/token-usage/budgets", "PUT",
             {"scopeType": "TENANT", "scopeId": SCOPE, "currency": "CNY", "limitAmount": 200}, token)
    check("token-usage budgets 更新", ok(r) and data(r).get("limitAmount") == 200, r)
    check("budget 落库 200", psql(f"SELECT limit_amount::int FROM ai_budget WHERE scope_id='{SCOPE}'") == "200")
    r = call(f"/api/v1/ai/token-usage/calls/{CALL_ID}/reconcile", "POST",
             {"inputTokens": 150, "outputTokens": 70, "cost": 0.02}, token)
    check("token-usage call reconcile", ok(r) and data(r).get("usageSource") == "RECONCILED", r)
    check("call reconcile 落库", psql(f"SELECT usage_source||','||input_tokens||','||output_tokens FROM ai_model_call WHERE call_id='{CALL_ID}'") == "RECONCILED,150,70")
    r = call(f"/api/v1/ai/token-usage/calls/not-exist-{SUF}/reconcile", "POST", {}, token)
    check("token-usage 不存在 call 404", r[0] == 404, r)
    r = call("/api/v1/ai/token-usage/backfill", "POST", {}, token)
    check("token-usage backfill", ok(r) and data(r).get("backfilled", 0) >= 1, r)
    check("token_usage 回填 220", psql(f"SELECT total_tokens FROM ai_token_usage WHERE tenant_id='000000' AND model_id={MA} AND usage_date=CURRENT_DATE") == "220")
    r = call("/api/v1/ai/token-usage/summary", "GET", None, token)
    check("token-usage/summary 回归仍可用", ok(r), r)

    # ================= Image =================
    r = call("/api/v1/ai/image/generate", "POST", {"prompt": f"夯土小屋 {SUF}", "size": "512x512"}, token)
    d = data(r)
    check("image/generate", ok(r) and d.get("id", 0) > 0 and data(r).get("imageUrl", "").startswith("/api/v1/ai/image/"), r)
    IMG = d.get("id", 0)
    r = call(f"/api/v1/ai/image/{IMG}/content", "GET", None, token)
    check("image/content 返回 svg", ok(r) and data(r).get("mime") == "image/svg+xml" and "<svg" in data(r).get("content", ""), r)
    r = call(f"/api/v1/ai/image/{IMG}", "DELETE", None, token)
    check("image 删除", ok(r) and data(r).get("deleted", 0) >= 1, r)
    r = call(f"/api/v1/ai/image/{IMG}/content", "GET", None, token)
    check("删除后 image/content 404", r[0] == 404, r)

    # ================= Config =================
    r = call("/api/v1/ai/config/options", "GET", None, token)
    check("config/options", ok(r) and data(r).get("models") is not None and len(data(r).get("providers") or []) >= 1, r)
    r = call("/api/v1/ai/config/neo4j/test", "POST", {}, token)
    check("config/neo4j/test", ok(r) and data(r).get("connected") is False, r)

    # ---------------- cleanup ----------------
    psql(f"""DELETE FROM ai_message WHERE session_id IN (SELECT id FROM ai_session WHERE tenant_id='000000' AND title LIKE '%聊天测试{SUF}%' OR title = '改名{SUF}');
             DELETE FROM ai_session WHERE tenant_id='000000' AND (title LIKE '%聊天测试{SUF}%' OR title = '改名{SUF}');
             DELETE FROM ai_chat_request_idempotency WHERE tenant_id='000000' AND request_id LIKE 'req-{SUF}%';
             DELETE FROM ai_ab_run_item WHERE run_id IN (SELECT run_id FROM ai_ab_run WHERE test_name='AB-{SUF}');
             DELETE FROM ai_ab_run WHERE test_name='AB-{SUF}';
             DELETE FROM ai_ab_test_result WHERE test_id={AB};
             DELETE FROM ai_ab_test WHERE id={AB};
             DELETE FROM ai_decision_action WHERE run_id IN (SELECT id FROM ai_decision_run WHERE biz_code='SO-{SUF}');
             DELETE FROM ai_decision_evidence WHERE run_id IN (SELECT id FROM ai_decision_run WHERE biz_code='SO-{SUF}');
             DELETE FROM ai_decision_run WHERE biz_code='SO-{SUF}';
             DELETE FROM ai_knowledge_chunk WHERE knowledge_id={KB};
             DELETE FROM ai_knowledge_document WHERE knowledge_id={KB};
             DELETE FROM ai_knowledge WHERE id={KB};
             DELETE FROM ai_prompt_template WHERE id={PT};
             DELETE FROM ai_budget WHERE scope_id='{SCOPE}';
             DELETE FROM ai_budget_policy WHERE scope_id='{SCOPE}';
             DELETE FROM ai_token_usage WHERE tenant_id='000000' AND model_id={MA} AND usage_date=CURRENT_DATE;
             DELETE FROM ai_model_call WHERE call_id='{CALL_ID}';
             DELETE FROM ai_image_record WHERE prompt LIKE '%{SUF}%';
             DELETE FROM ai_model WHERE id IN ({MA},{MB});
             DELETE FROM ai_provider WHERE id={PROV};""")

    print(f"\n=== Day 44 AI core: {P} passed, {F} failed ===")
    raise SystemExit(1 if F else 0)


if __name__ == "__main__":
    main()