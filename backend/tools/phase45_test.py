#!/usr/bin/env python3
"""hede_ERP Day 45 回归：AI 扩展动作层（ai_ops）。
覆盖 MCP 市场/工具、知识图谱、Prompt 发布、助手预设、记忆工作区、质量导入/试运行、应用附件/会话分支/搜索、外部调用对账、知识库导出。
用法：python3 backend/tools/phase45_test.py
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
        print("  FAIL ", name, str(detail)[:400])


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
    MARKET = next_id("ai_mcp_market")
    MTOOL1 = next_id("ai_mcp_market_tool")
    MTOOL2 = MTOOL1 + 1
    KB = next_id("ai_knowledge")
    DOC = next_id("ai_knowledge_document")
    CHK = next_id("ai_knowledge_chunk")
    E1 = next_id("ai_kg_entity")
    E2 = E1 + 1
    REL = next_id("ai_kg_relation")
    COMM = next_id("ai_kg_community")
    PT = next_id("ai_prompt_template")
    APP = f"app-{SUF}"[:36]
    VER1 = f"v1-{SUF}"[:36]
    VER2 = f"v2-{SUF}"[:36]
    EXT_CALL = f"ext-{SUF}"

    psql(f"""INSERT INTO ai_mcp_market (id, tenant_id, name, url, description, status, create_time, update_time, del_flag)
             VALUES ({MARKET}, '000000', '测试MCP市场{SUF}', 'http://127.0.0.1:9999/mcp', 'market', '0', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_mcp_market_tool (id, tenant_id, market_id, tool_name, tool_description, tool_metadata, is_loaded, create_time, update_time, del_flag)
             VALUES ({MTOOL1}, '000000', {MARKET}, 'weather_{SUF}', '天气查询', '{{}}', '0', NOW(), NOW(), '0'),
                    ({MTOOL2}, '000000', {MARKET}, 'calc_{SUF}', '计算器', '{{}}', '0', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_knowledge (id, tenant_id, knowledge_name, status, create_time, update_time, del_flag)
             VALUES ({KB}, '000000', '图谱知识库{SUF}', '0', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_knowledge_document (id, tenant_id, knowledge_id, file_name, file_path, file_size, chunk_count, status, error_message, create_time, update_time, del_flag)
             VALUES ({DOC}, '000000', {KB}, '图谱文档{SUF}.txt', '/tmp/g.txt', 100, 1, '1', '', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_knowledge_chunk (id, tenant_id, document_id, knowledge_id, content, chunk_index, create_time, update_time, del_flag)
             VALUES ({CHK}, '000000', {DOC}, {KB}, '订单交付流程包含出库、物流与签收。', 0, NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_kg_entity (id, tenant_id, graph_id, entity_name, entity_type, description, confidence, source_chunk_id, mention_count, create_time, update_time, del_flag)
             VALUES ({E1}, '000000', {KB}, '订单交付{SUF}', 'CONCEPT', '交付流程实体', 0.9, {CHK}, 3, NOW(), NOW(), '0'),
                    ({E2}, '000000', {KB}, '物流运输{SUF}', 'CONCEPT', '物流实体', 0.85, {CHK}, 1, NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_kg_relation (id, tenant_id, graph_id, source_entity_id, target_entity_id, relation_type, description, strength, confidence, source_chunk_id, create_time, update_time, del_flag)
             VALUES ({REL}, '000000', {KB}, {E1}, {E2}, 'INCLUDES', '交付包含物流', 0.8, 0.9, {CHK}, NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_kg_community (id, tenant_id, graph_id, community_level, community_index, summary, summary_status, entity_count, relation_count, create_time, update_time, del_flag)
             VALUES ({COMM}, '000000', {KB}, 0, 0, '交付社区', '0', 2, 1, NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_prompt_template (id, tenant_id, template_name, template_key, content, version, status, create_time, update_time, del_flag)
             VALUES ({PT}, '000000', '发布模板{SUF}', 'pub-{SUF}', '原始内容 v1', 1, '0', NOW(), NOW(), '0')""")
    psql(f"""INSERT INTO ai_assistant_preset_version (tenant_id, application_id, version_id, config_json, created_by, created_at)
             VALUES ('000000', '{APP}', '{VER1}', '{{"systemPrompt":"你是助手V1","tools":[{{"name":"time"}}]}}'::jsonb, {ADMIN}, NOW()),
                    ('000000', '{APP}', '{VER2}', '{{"systemPrompt":"你是助手V2","tools":[]}}'::jsonb, {ADMIN}, NOW())""")
    psql(f"""INSERT INTO ai_external_tool_call (call_id, tenant_id, user_id, provider_id, model_id, operation, status, cancel_requested, currency, prices_json, cost, usage_date, started_at, lease_until)
             VALUES ('{EXT_CALL}', '000000', {ADMIN}, 1, 1, 'tool_call', 'RUNNING', 0, 'CNY', '{{}}', 0.01, CURRENT_DATE, NOW(), NOW() - INTERVAL '1 hour')""")

    # ================= MCP =================
    r = call("/api/v1/ai/mcp/tool/presets", "GET", None, token)
    check("mcp/tool/presets 目录", ok(r) and data(r).get("total") == 4, r)
    r = call("/api/v1/ai/mcp/tool/presets/time", "POST", {}, token)
    d = data(r)
    check("mcp/tool/presets/{key} 创建", ok(r) and d.get("id", 0) > 0 and d.get("name") == "时间工具", r)
    PT_ID = d.get("id", 0)
    r = call("/api/v1/ai/mcp/tool/presets/time", "POST", {}, token)
    check("mcp 预设幂等", ok(r) and data(r).get("created") is False, r)
    r = call(f"/api/v1/ai/mcp/market/{MARKET}/refresh", "POST", {}, token)
    check("mcp/market refresh", ok(r) and data(r).get("refreshed") is True and data(r).get("toolCount") == 2, r)
    r = call(f"/api/v1/ai/mcp/market/tools/{MTOOL1}/load", "POST", {}, token)
    d = data(r)
    check("mcp/market tool load", ok(r) and d.get("loaded") is True and d.get("localToolId", 0) > 0, r)
    LOCAL1 = d.get("localToolId", 0)
    r = call(f"/api/v1/ai/mcp/market/tools/batch-load", "POST", {"toolIds": [MTOOL2]}, token)
    check("mcp/market batch-load", ok(r) and data(r).get("loaded") == 1, r)
    r = call("/api/v1/ai/mcp/tool/sync", "POST", {}, token)
    check("mcp/tool sync", ok(r) and data(r).get("synced", 0) >= 1, r)
    r = call(f"/api/v1/ai/mcp/tool/{LOCAL1}/test", "POST", {}, token)
    check("mcp/tool test", ok(r) and data(r).get("ok") is True, r)
    r = call("/api/v1/ai/mcp/tool/available", "GET", None, token)
    check("mcp/tool available", ok(r) and len(data(r).get("items") or []) >= 2, r)

    # ================= 知识图谱 =================
    r = call(f"/api/v1/ai/knowledge/graph/build/{KB}", "POST", {}, token)
    d = data(r)
    check("graph/build", ok(r) and d.get("nodeCount") == 2 and d.get("edgeCount") == 1 and d.get("communityCount") == 1, r)
    V1 = d.get("versionId", 0)
    r = call(f"/api/v1/ai/knowledge/graph/progress/{KB}", "GET", None, token)
    check("graph/progress", ok(r) and data(r).get("progress") == 100 and data(r).get("version", {}).get("state") == "COMPLETED", r)
    r = call(f"/api/v1/ai/knowledge/graph/neighbors/{E1}", "GET", None, token)
    check("graph/neighbors", ok(r) and data(r).get("total") == 1 and data(r).get("neighbors", [{}])[0].get("neighborId") == E2, r)
    r = call(f"/api/v1/ai/knowledge/graph/source/{KB}/{CHK}", "GET", None, token)
    check("graph/source", ok(r) and len(data(r).get("entities") or []) == 2 and len(data(r).get("relations") or []) == 1, r)
    r = call(f"/api/v1/ai/knowledge/graph/globalSearch/{KB}", "POST", {"query": f"订单交付{SUF}"}, token)
    check("graph/globalSearch", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/ai/knowledge/graph/reviewed/{KB}", "POST", {}, token)
    check("graph/reviewed", ok(r) and data(r).get("state") == "REVIEWED", r)
    r = call(f"/api/v1/ai/knowledge/graph/build/{KB}", "POST", {}, token)
    V2 = data(r).get("versionId", 0)
    check("graph 二次构建 new version", ok(r) and V2 != V1, r)
    r = call(f"/api/v1/ai/knowledge/graph/rollback/{KB}", "POST", {}, token)
    check("graph/rollback", ok(r) and data(r).get("activeVersion") == V1, r)

    # ================= Prompt 发布 =================
    r = call("/api/v1/ai/prompt/release/candidate", "POST", {"templateKey": f"pub-{SUF}", "content": "候选内容 v2"}, token)
    d = data(r)
    check("prompt candidate", ok(r) and bool(d.get("snapshotId")) and d.get("snapshotKind") == "CANDIDATE", r)
    SNAP1 = d.get("snapshotId", "")
    r = call(f"/api/v1/ai/prompt/release/snapshot/{SNAP1}", "GET", None, token)
    check("prompt snapshot 查询", ok(r) and data(r).get("content") == "候选内容 v2", r)
    r = call("/api/v1/ai/prompt/release/publish", "POST", {"templateKey": f"pub-{SUF}", "snapshotId": SNAP1, "reason": "首发"}, token)
    check("prompt publish", ok(r) and data(r).get("pointerRevision") == 1 and data(r).get("action") == "PUBLISH", r)
    r = call(f"/api/v1/ai/prompt/release/publication/pub-{SUF}", "GET", None, token)
    check("prompt publication 查询", ok(r) and data(r).get("snapshotId") == SNAP1, r)
    r = call("/api/v1/ai/prompt/release/candidate", "POST", {"templateKey": f"pub-{SUF}", "content": "候选内容 v3"}, token)
    SNAP2 = data(r).get("snapshotId", "")
    r = call("/api/v1/ai/prompt/release/publish", "POST", {"templateKey": f"pub-{SUF}", "snapshotId": SNAP2, "reason": "升级"}, token)
    check("prompt publish v3", ok(r) and data(r).get("pointerRevision") == 2, r)
    r = call("/api/v1/ai/prompt/release/rollback", "POST", {"templateKey": f"pub-{SUF}", "snapshotId": SNAP1, "reason": "回滚"}, token)
    check("prompt rollback", ok(r) and data(r).get("pointerRevision") == 3 and data(r).get("action") == "ROLLBACK", r)
    r = call(f"/api/v1/ai/prompt/release/publication/pub-{SUF}", "GET", None, token)
    check("prompt rollback 生效", ok(r) and data(r).get("snapshotId") == SNAP1, r)
    r = call(f"/api/v1/ai/prompt/release/audit/pub-{SUF}", "GET", None, token)
    check("prompt audit 3条", ok(r) and data(r).get("total") == 3, r)
    r = call(f"/api/v1/ai/prompt/release/{SNAP1}/evaluations", "GET", None, token)
    check("prompt evaluations 空列表", ok(r) and data(r).get("total") == 0, r)

    # ================= 助手预设 =================
    r = call(f"/api/v1/ai/assistant/presets/versions?applicationId={APP}", "GET", None, token)
    check("preset versions", ok(r) and data(r).get("total") == 2, r)
    r = call("/api/v1/ai/assistant/presets/preview", "POST", {"name": "预览预设", "config": {"systemPrompt": "你是测试助手", "tools": [{"name": "time"}]}}, token)
    check("preset preview", ok(r) and data(r).get("valid") is True and data(r).get("toolCount") == 1, r)
    r = call(f"/api/v1/ai/assistant/presets/{APP}/publish", "POST", {"versionId": VER1}, token)
    check("preset publish v1", ok(r) and data(r).get("activeVersionId") == VER1, r)
    r = call(f"/api/v1/ai/assistant/presets/{APP}/versions/{VER1}/evaluation", "POST", {"results": {"score": 0.9}}, token)
    check("preset evaluation 运行", ok(r) and data(r).get("status") == "COMPLETED", r)
    r = call(f"/api/v1/ai/assistant/presets/{APP}/versions/{VER1}/evaluation", "GET", None, token)
    check("preset evaluation 查询", ok(r) and data(r).get("status") == "COMPLETED", r)
    r = call(f"/api/v1/ai/assistant/presets/{APP}/rollback", "POST", {"versionId": VER2}, token)
    check("preset rollback v2", ok(r) and data(r).get("activeVersionId") == VER2, r)
    r = call(f"/api/v1/ai/assistant/presets/{APP}/disable", "POST", {}, token)
    check("preset disable", ok(r) and data(r).get("activeVersionId") is None, r)

    # ================= 对话会话 + 助手会话预设 + 应用 =================
    r = call("/api/v1/ai/chat/send", "POST", {"content": f"应用测试会话{SUF} 第一条"}, token)
    d = data(r)
    SID = d.get("sessionId", 0)
    MID1 = d.get("messageId", 0)
    call("/api/v1/ai/chat/send", "POST", {"sessionId": SID, "content": f"应用测试会话{SUF} 第二条"}, token)
    psql(f"""INSERT INTO ai_assistant_preset_session (tenant_id, session_id, user_id, application_id, version_id, created_at)
             VALUES ('000000', {SID}, {ADMIN}, '{APP}', '{VER1}', NOW())""")
    r = call(f"/api/v1/ai/assistant/presets/sessions/{SID}", "GET", None, token)
    check("preset session 查询", ok(r) and data(r).get("applicationId") == APP and data(r).get("config") is not None, r)
    r = call(f"/api/v1/ai/assistant/presets/feedback/{MID1}/cases", "POST", {"feedback": "DOWN", "scenario": "CHAT", "reasonCode": "WRONG"}, token)
    check("preset feedback case 创建", ok(r) and bool(data(r).get("caseId")), r)
    r = call("/api/v1/ai/assistant/presets/cases", "GET", None, token)
    check("preset cases 列表", ok(r) and data(r).get("total", 0) >= 1, r)

    r = call("/api/v1/ai/application/capabilities", "GET", None, token)
    check("application capabilities", ok(r) and data(r).get("supportsAttachments") is True, r)
    r = call("/api/v1/ai/application/attachments", "POST",
             {"sessionId": SID, "fileName": f"附件{SUF}.txt", "contentType": "text/plain", "sizeBytes": 42, "content": "附件内容"}, token)
    d = data(r)
    check("application attachment 上传", ok(r) and bool(d.get("attachmentId")) and d.get("state") == "ACTIVE", r)
    ATT = d.get("attachmentId", "")
    r = call(f"/api/v1/ai/application/attachments?sessionId={SID}", "GET", None, token)
    check("application attachment 列表", ok(r) and data(r).get("total") == 1, r)
    r = call(f"/api/v1/ai/application/attachments/{ATT}/preview", "GET", None, token)
    check("application attachment preview", ok(r) and "附件预览" in data(r).get("preview", ""), r)
    r = call(f"/api/v1/ai/application/session/{SID}", "GET", None, token)
    check("application session 详情", ok(r) and len(data(r).get("messages") or []) == 4 and len(data(r).get("attachments") or []) == 1, r)
    r = call("/api/v1/ai/application/branch", "POST", {"sessionId": SID, "messageId": MID1}, token)
    d = data(r)
    NEW_SID = d.get("sessionId", 0)
    check("application branch", ok(r) and NEW_SID > 0 and d.get("copiedMessages", 0) >= 1, r)
    r = call("/api/v1/ai/application/search", "POST", {"query": f"应用测试会话{SUF}"}, token)
    check("application search", ok(r) and data(r).get("total", 0) >= 1, r)
    r = call(f"/api/v1/ai/application/attachments/{ATT}", "DELETE", None, token)
    check("application attachment 删除", ok(r) and data(r).get("deleted", 0) >= 1, r)

    # ================= 记忆 =================
    r = call("/api/v1/ai/memory/me/settings", "PUT", {"enabled": True, "summaryEnabled": False, "suggestionsEnabled": True}, token)
    check("memory settings 保存", ok(r) and data(r).get("enabled") == 1 and data(r).get("summaryEnabled") == 0, r)
    r = call("/api/v1/ai/memory/me/preferences/lang", "PUT", {"scene": "chat", "value": "zh-CN"}, token)
    check("memory preference 保存", ok(r) and data(r).get("saved") is True, r)
    r = call("/api/v1/ai/memory/me/workspace/preferences/chat/tone", "PUT", {"value": "concise"}, token)
    check("memory workspace preference 保存", ok(r) and data(r).get("scene") == "chat", r)
    r = call("/api/v1/ai/memory/me/workspace/notes", "POST", {"scene": "workspace", "title": f"测试笔记{SUF}", "body": "第一版"}, token)
    d = data(r)
    check("memory note 创建", ok(r) and d.get("revision") == 1, r)
    NOTE = d.get("id", "")
    r = call(f"/api/v1/ai/memory/me/workspace/notes/{NOTE}", "PUT", {"title": f"测试笔记{SUF}", "body": "第二版"}, token)
    check("memory note 更新", ok(r) and data(r).get("revision") == 2, r)
    r = call(f"/api/v1/ai/memory/me/workspace/notes/{NOTE}/history", "GET", None, token)
    check("memory note 历史", ok(r) and data(r).get("total") == 2, r)
    r = call("/api/v1/ai/memory/me/workspace", "GET", None, token)
    check("memory workspace 汇总", ok(r) and len(data(r).get("notes") or []) >= 1 and len(data(r).get("preferences") or []) >= 2, r)
    psql(f"""INSERT INTO ai_memory_suggestion (tenant_id, user_id, id, memory_key, memory_value, previous_value)
             VALUES ('000000', {ADMIN}, 'sug-{SUF}', 'fmt', 'md', '')""")
    r = call(f"/api/v1/ai/memory/me/suggestions/sug-{SUF}", "DELETE", None, token)
    check("memory suggestion 忽略", ok(r) and data(r).get("deleted", 0) == 1, r)
    r = call(f"/api/v1/ai/memory/me/workspace/notes/{NOTE}", "DELETE", None, token)
    check("memory note 删除", ok(r) and data(r).get("deleted", 0) == 1, r)
    r = call("/api/v1/ai/memory/me/preferences/lang", "DELETE", {"scene": "chat"}, token)
    check("memory preference 删除", ok(r) and data(r).get("deleted", 0) == 1, r)
    r = call("/api/v1/ai/memory/me/workspace/preferences/chat/tone", "DELETE", None, token)
    check("memory workspace preference 删除", ok(r) and data(r).get("deleted", 0) == 1, r)

    # ================= 质量 =================
    r = call("/api/v1/ai/quality/capabilities", "GET", None, token)
    check("quality capabilities", ok(r) and data(r).get("supportsImport") is True, r)
    r = call("/api/v1/ai/quality/imports", "POST", {"datasetVersion": f"ds-{SUF}", "packageDigest": "digest", "knowledgeId": KB}, token)
    d = data(r)
    check("quality import 创建", ok(r) and bool(d.get("importId")) and d.get("status") == "COMPLETED", r)
    IMP = d.get("importId", "")
    r = call(f"/api/v1/ai/quality/imports/{IMP}", "GET", None, token)
    check("quality import 查询", ok(r) and data(r).get("import", {}).get("importId") == IMP, r)
    r = call("/api/v1/ai/quality/trials", "POST", {"importId": IMP, "textModelId": 101, "embeddingModelId": 102}, token)
    d = data(r)
    check("quality trial 创建", ok(r) and bool(d.get("runId")) and d.get("status") == "DRAFT", r)
    TRIAL = d.get("runId", "")
    r = call(f"/api/v1/ai/quality/trials/{TRIAL}/tariff-confirmation", "POST",
             {"textInputPrice": 0.5, "textOutputPrice": 1.5, "embeddingInputPrice": 0.1, "evidence": "厂商价目表"}, token)
    check("quality tariff-confirmation", ok(r) and data(r).get("tariffStatus") == "CONFIRMED", r)
    r = call(f"/api/v1/ai/quality/trials/{TRIAL}", "GET", None, token)
    check("quality trial 查询", ok(r) and data(r).get("tariffStatus") == "CONFIRMED", r)
    r = call(f"/api/v1/ai/quality/trials/{TRIAL}/report", "GET", None, token)
    check("quality trial report", ok(r) and data(r).get("stats", {}).get("total") == 0, r)

    # ================= Token 外部调用 =================
    r = call(f"/api/v1/ai/token-usage/external-calls/{EXT_CALL}/reconcile", "POST",
             {"confirmedAmount": 0.03, "reason": "账单差异"}, token)
    check("external-call reconcile", ok(r) and data(r).get("status") == "RECONCILED" and bool(data(r).get("adjustmentId")), r)
    check("external-call 调整落库", psql(f"SELECT (cost = 0.03)::text FROM ai_external_tool_call WHERE call_id='{EXT_CALL}'") == "true")
    r = call("/api/v1/ai/token-usage/external-calls/recover", "POST", {}, token)
    check("external-calls recover", ok(r) and "recovered" in data(r), r)

    # ================= 知识库导出 =================
    r = call("/api/v1/ai/knowledge/export", "POST", {"ids": [KB]}, token)
    check("knowledge export", ok(r) and data(r).get("count") == 1 and len(data(r).get("items", [{}])[0].get("documents") or []) >= 1, r)

    # ---------------- cleanup ----------------
    psql(f"""DELETE FROM ai_mcp_market_tool WHERE market_id={MARKET};
             DELETE FROM ai_mcp_market WHERE id={MARKET};
             DELETE FROM int_mcp_tool WHERE name IN ('时间工具', 'weather_{SUF}', 'calc_{SUF}');
             DELETE FROM ai_kg_relation WHERE graph_id={KB};
             DELETE FROM ai_kg_entity WHERE graph_id={KB};
             DELETE FROM ai_kg_community WHERE graph_id={KB};
             DELETE FROM ai_kg_version WHERE knowledge_id={KB};
             DELETE FROM ai_kg_graph_head WHERE knowledge_id={KB};
             DELETE FROM ai_knowledge_graph WHERE knowledge_id={KB};
             DELETE FROM ai_knowledge_chunk WHERE knowledge_id={KB};
             DELETE FROM ai_knowledge_document WHERE knowledge_id={KB};
             DELETE FROM ai_knowledge WHERE id={KB};
             DELETE FROM ai_prompt_publication_audit WHERE template_key='pub-{SUF}';
             DELETE FROM ai_prompt_publication WHERE template_key='pub-{SUF}';
             DELETE FROM ai_prompt_snapshot WHERE template_key='pub-{SUF}';
             DELETE FROM ai_prompt_template WHERE id={PT};
             DELETE FROM ai_assistant_preset_evaluation WHERE application_id='{APP}';
             DELETE FROM ai_assistant_preset_session WHERE application_id='{APP}';
             DELETE FROM ai_assistant_preset WHERE application_id='{APP}';
             DELETE FROM ai_assistant_preset_version WHERE application_id='{APP}';
             DELETE FROM ai_assistant_eval_case WHERE tenant_id='000000' AND case_id IN (SELECT case_id FROM ai_assistant_eval_case ORDER BY created_at DESC LIMIT 1);
             DELETE FROM ai_chat_attachment WHERE session_id IN ({SID}, {NEW_SID});
             DELETE FROM ai_message WHERE session_id IN ({SID}, {NEW_SID});
             DELETE FROM ai_session WHERE id IN ({SID}, {NEW_SID});
             DELETE FROM ai_memory_setting WHERE tenant_id='000000' AND user_id={ADMIN};
             DELETE FROM ai_memory_scene_preference WHERE tenant_id='000000' AND user_id={ADMIN};
             DELETE FROM ai_memory_note WHERE tenant_id='000000' AND user_id={ADMIN};
             DELETE FROM ai_memory_note_revision WHERE tenant_id='000000' AND user_id={ADMIN};
             DELETE FROM ai_memory_suggestion WHERE id='sug-{SUF}';
             DELETE FROM ai_quality_dataset_import WHERE import_id='{IMP}';
             DELETE FROM ai_quality_trial WHERE run_id='{TRIAL}';
             DELETE FROM ai_external_call_adjustment WHERE call_id='{EXT_CALL}';
             DELETE FROM ai_external_tool_call WHERE call_id='{EXT_CALL}';""")

    print(f"\n=== Day 45 AI ops: {P} passed, {F} failed ===")
    raise SystemExit(1 if F else 0)


if __name__ == "__main__":
    main()