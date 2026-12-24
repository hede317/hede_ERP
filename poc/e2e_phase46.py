#!/usr/bin/env python3
"""Day 69 / Batch AI-OPS：AI 运营目录 + 40 个真实表页面端到端。"""
import os
import pathlib
import sys

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
SHOTS = HERE / "intl-shots"
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
PASSED = 0
FAILED = 0
ERRORS = []

PAGES = [
    ("/ai-ops/ab-run", "AI AB 运行", "ai_ab_run", "AB Test Runs"),
    ("/ai-ops/ab-run-item", "AI AB 运行明细", "ai_ab_run_item", "AI AB Run Item"),
    ("/ai-ops/ab-test-result", "AI AB 测试结果", "ai_ab_test_result", "AI AB Test Result"),
    ("/ai-ops/assistant-eval-case", "AI助手评测案例", "ai_assistant_eval_case", "AI Assistant Eval Case"),
    ("/ai-ops/assistant-preset", "AI助手预设", "ai_assistant_preset", "AI Assistant Preset"),
    ("/ai-ops/assistant-preset-evaluation", "AI助手预设评价", "ai_assistant_preset_evaluation", "AI Assistant Preset Evaluation"),
    ("/ai-ops/assistant-preset-event", "AI助手预设事件", "ai_assistant_preset_event", "AI Assistant Preset Event"),
    ("/ai-ops/assistant-preset-session", "AI助手预设会话", "ai_assistant_preset_session", "AI Assistant Preset Session"),
    ("/ai-ops/assistant-preset-version", "AI助手预设版本", "ai_assistant_preset_version", "AI Assistant Preset Version"),
    ("/ai-ops/attachment-lock", "AI附件锁", "ai_attachment_lock", "AI Attachment Lock"),
    ("/ai-ops/budget-policy", "AI预算策略", "ai_budget_policy", "AI Budget Policy"),
    ("/ai-ops/budget-policy-audit", "AI预算策略审计", "ai_budget_policy_audit", "AI Budget Policy Audit"),
    ("/ai-ops/budget-reservation", "AI预算预留", "ai_budget_reservation", "AI Budget Reservation"),
    ("/ai-ops/call-usage-item", "AI调用使用明细", "ai_call_usage_item", "AI Call Usage Item"),
    ("/ai-ops/chat-attachment", "AI会话附件", "ai_chat_attachment", "AI Chat Attachment"),
    ("/ai-ops/chat-request-idempotency", "AI会话申请幂等", "ai_chat_request_idempotency", "AI Chat Request Idempotency"),
    ("/ai-ops/chunk-location", "AI分块库位", "ai_chunk_location", "AI Chunk Location"),
    ("/ai-ops/conversation-context", "AI对话上下文", "ai_conversation_context", "AI Conversation Context"),
    ("/ai-ops/decision-action", "AI决策动作", "ai_decision_action", "AI Decision Action"),
    ("/ai-ops/decision-evidence", "AI决策凭证", "ai_decision_evidence", "AI Decision Evidence"),
    ("/ai-ops/document-parse", "AI文档解析", "ai_document_parse", "AI Document Parse"),
    ("/ai-ops/engineering-artifact", "AI工程制品", "ai_engineering_artifact", "AI Engineering Artifact"),
    ("/ai-ops/engineering-device", "AI工程设备", "ai_engineering_device", "AI Engineering Device"),
    ("/ai-ops/execution", "AI执行", "ai_execution", "AI Execution"),
    ("/ai-ops/external-call-adjustment", "AI外部调用调整", "ai_external_call_adjustment", "AI External Call Adjustment"),
    ("/ai-ops/external-cancel-intent", "AI外部取消意图", "ai_external_cancel_intent", "AI External Cancel Intent"),
    ("/ai-ops/external-tool-call", "AI外部工具调用", "ai_external_tool_call", "AI External Tool Call"),
    ("/ai-ops/flow-attempt", "AI流程尝试", "ai_flow_attempt", "AI Flow Attempt"),
    ("/ai-ops/flow-node-run", "AI流程节点运行", "ai_flow_node_run", "AI Flow Node Run"),
    ("/ai-ops/flow-retry-link", "AI流程重试链接", "ai_flow_retry_link", "AI Flow Retry Link"),
    ("/ai-ops/flow-version", "AI流程版本", "ai_flow_version", "AI Flow Version"),
    ("/ai-ops/governance-lock", "AI治理锁", "ai_governance_lock", "AI Governance Lock"),
    ("/ai-ops/kg-community", "AI知识图谱社区", "ai_kg_community", "AI KG Community"),
    ("/ai-ops/kg-entity", "AI知识图谱实体", "ai_kg_entity", "AI KG Entity"),
    ("/ai-ops/kg-graph-head", "AI知识图谱图谱头", "ai_kg_graph_head", "AI KG Graph Head"),
    ("/ai-ops/kg-relation", "AI知识图谱关系", "ai_kg_relation", "AI KG Relation"),
    ("/ai-ops/kg-version", "AI知识图谱版本", "ai_kg_version", "AI KG Version"),
    ("/ai-ops/knowledge-block-location", "AI知识区块库位", "ai_knowledge_block_location", "AI Knowledge Block Location"),
    ("/ai-ops/knowledge-chunk", "AI知识分块", "ai_knowledge_chunk", "AI Knowledge Chunk"),
    ("/ai-ops/knowledge-content-assessment", "AI知识内容评估", "ai_knowledge_content_assessment", "AI Knowledge Content Assessment"),
]


def check(name, cond, detail=""):
    global PASSED, FAILED
    if cond:
        PASSED += 1
        print("  PASS ", name)
    else:
        FAILED += 1
        print("  FAIL ", name, str(detail)[:300])


def main():
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = context.new_page()
        page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

        def on_console(m):
            if m.type == "error" and not any(x in m.text for x in ["status of 400", "status of 403", "status of 401", "status of 404"]):
                ERRORS.append(f"console {m.text}")

        page.on("console", on_console)
        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector(".nav-item", timeout=10000)
        page.wait_for_timeout(1000)
        sidebar = page.locator(".sidebar")
        check("左侧菜单出现 AI 运营", "AI 运营" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="AI 运营").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for route, title, table, en in PAGES:
            check("子菜单 " + title, title in nav)

        for route, label, table, en in PAGES:
            page.evaluate("(h) => { location.hash = h; }", "#" + route)
            try:
                page.wait_for_function("(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf(t) >= 0; }", arg=label, timeout=8000)
            except Exception:
                pass
            page.wait_for_timeout(100)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            ok = (label in h1 and table in h1 and page.locator(".placeholder").count() == 0
                  and page.locator("#table-search").count() > 0 and page.locator("#btn-add-record").count() > 0)
            check(f"{route} 渲染 {label}", ok, h1)

        page.select_option("#lang-select", "en")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/ai-ops/ab-run'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('AB Test Runs') >= 0; }", timeout=8000)
        check("English 标题 AB Test Runs", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/ai-ops/ab-run'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('AB ٹیسٹ رنز') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase46-aiops.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 69 phase46 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
