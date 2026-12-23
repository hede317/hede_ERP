#!/usr/bin/env python3
"""Day 51 / Batch AI-UI：AI 管理目录 + 18 个 AI 真实表页面端到端。
- 左侧菜单出现「AI 管理」及 18 个子菜单项；
- 18 个页面均渲染通用表页面（#table-search / #btn-add-record），标题为本地化表名，不再占位符；
- 英文 / 乌尔都语 RTL 标题本地化正常；无 console/pageerror。
用法：/Users/hedeyou/.workswarm-venv/bin/python poc/e2e_phase29.py
"""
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
    ("/ai/knowledge", "AI 知识库", "ai_knowledge"),
    ("/ai/model", "AI 模型", "ai_model"),
    ("/ai/provider", "AI 供应商", "ai_provider"),
    ("/ai/prompt", "提示词模板", "ai_prompt_template"),
    ("/ai/tool", "AI 工具", "ai_tool"),
    ("/ai/mcp", "MCP 市场", "ai_mcp_market"),
    ("/ai/token-usage", "Token 用量", "ai_token_usage"),
    ("/ai/config", "AI 配置", "ai_config"),
    ("/ai/decision", "AI 决策记录", "ai_decision_run"),
    ("/ai/ab-test", "AB 测试", "ai_ab_test"),
    ("/ai/image-gen", "图像生成记录", "ai_image_record"),
    ("/ai/flow", "AI 工作流", "ai_flow"),
    ("/ai/flow-monitor", "工作流实例", "ai_flow_instance"),
    ("/ai/engineering", "工程任务", "ai_engineering_task"),
    ("/ai/sql-example", "SQL 示例", "ai_sql_example"),
    ("/ai/knowledge-graph", "知识图谱", "ai_knowledge_graph"),
    ("/ai/budget", "AI 预算", "ai_budget"),
    ("/ai/session", "AI 会话", "ai_session"),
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
        check("左侧菜单出现 AI 管理", "AI 管理" in sidebar.inner_text())
        # 展开 AI 管理目录
        try:
            item = page.locator(".nav-group-title, .nav-item", has_text="AI 管理").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for title in ["知识库", "模型管理", "模型供应商", "提示词", "工具管理", "MCP 市场", "Token 用量", "AI 配置", "决策中心", "AB 测试", "图像生成", "AI 工作流", "工作流实例", "工程管理", "SQL 示例", "知识图谱", "预算管理", "会话管理"]:
            check("AI 子菜单 " + title, title in nav)

        for route, label, table in PAGES:
            page.evaluate("(h) => { location.hash = h; }", "#" + route)
            try:
                page.wait_for_function("(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf(t) >= 0; }", arg=label, timeout=8000)
            except Exception:
                pass
            page.wait_for_timeout(120)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            ok = (label in h1 and table in h1 and page.locator(".placeholder").count() == 0
                  and page.locator("#table-search").count() > 0 and page.locator("#btn-add-record").count() > 0)
            check(f"{route} 渲染 {label}", ok, h1)

        # 英文
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/ai/model'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('AI Models') >= 0; }", timeout=8000)
        check("English 标题 AI Models", page.locator(".placeholder").count() == 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/ai/token-usage'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('ٹوکن استعمال') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase29-ai.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 51 phase29 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
