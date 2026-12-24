#!/usr/bin/env python3
"""Day 61 / Batch INT-ES：签章与集成目录 + 16 个真实表页面端到端。"""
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
    ("/integration/seal", "电子签章印章", "es_seal", "Electronic Seals"),
    ("/integration/seal-grant", "电子签章印章授权", "es_seal_grant", "ES Seal Grant"),
    ("/integration/sign-document", "电子签章签署文档", "es_sign_document", "ES Sign Document"),
    ("/integration/signature", "电子签章签名", "es_signature", "ES Signature"),
    ("/integration/iot-telemetry", "集成IoT遥测", "int_iot_telemetry", "INT IOT Telemetry"),
    ("/integration/knowledge-document", "集成知识文档", "int_knowledge_document", "INT Knowledge Document"),
    ("/integration/mcp-tool", "集成MCP工具", "int_mcp_tool", "INT MCP Tool"),
    ("/integration/webhook-delivery", "集成Webhook投递", "int_webhook_delivery", "INT Webhook Delivery"),
    ("/integration/webhook-subscription", "集成Webhook订阅", "int_webhook_subscription", "INT Webhook Subscription"),
    ("/integration/compensation-record", "消息队列补偿记录", "mq_compensation_record", "MQ Compensation Record"),
    ("/integration/dead-letter-record", "消息队列死信信记录", "mq_dead_letter_record", "MQ Dead Letter Record"),
    ("/integration/message-record", "消息队列消息记录", "mq_message_record", "MQ Message Record"),
    ("/integration/collection-point", "数据采集采集点", "dc_collection_point", "DC Collection Point"),
    ("/integration/data-record", "数据采集数据记录", "dc_data_record", "DC Data Record"),
    ("/integration/execution-context", "数据采集执行上下文", "dc_execution_context", "DC Execution Context"),
    ("/integration/execution-context-close", "数据采集执行上下文关账", "dc_execution_context_close", "DC Execution Context Close"),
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
        check("左侧菜单出现 签章与集成", "签章与集成" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="签章与集成").first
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
        page.evaluate("() => { location.hash = '#/integration/seal'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Electronic Seals') >= 0; }", timeout=8000)
        check("English 标题 Electronic Seals", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/integration/seal'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('الیکٹرانک مہریں') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase38-integration.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 61 phase38 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
