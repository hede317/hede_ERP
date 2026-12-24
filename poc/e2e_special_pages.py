#!/usr/bin/env python3
"""专用页面 e2e：系统信息 / AI 对话 / AI 工作流 / 流程任务 / 报表中心 / SN 追溯。"""
import os
import sys
from playwright.sync_api import sync_playwright

BASE = "http://127.0.0.1:8100"
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
PAGES = [
    ("/system/info", "系统信息", ".stat"),
    ("/ai/session", "AI 智能对话", ".ai-shell"),
    ("/ai/flow", "AI 工作流", ".flow-shell"),
    ("/workflow/task", "流程任务", ".kanban, .flow-shell, .page-head"),
    ("/report/center", "报表中心", ".report-shell, .page-head"),
    ("/production-execution/sn", "生产序列号追溯", ".trace-timeline, .empty, .page-head"),
]


def main():
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        page = browser.new_page(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector(".nav-item", timeout=10000)
        passed = failed = 0
        for path, title, selector in PAGES:
            before = len(errors)
            page.evaluate("async (p) => { location.hash = '#' + p; await window.hede_ERP._render(); }", path)
            page.wait_for_timeout(80)
            try:
                page.wait_for_function(
                    "(title) => { const h = document.querySelector('.page-head h1'); return h && h.textContent.trim() === title; }",
                    title, timeout=10000,
                )
            except Exception:
                pass
            if page.locator(".placeholder").count() > 0:
                page.evaluate("async () => { await window.hede_ERP._render(); }")
                page.wait_for_timeout(300)
            ok = (
                page.locator(".placeholder").count() == 0
                and page.locator(".page-head h1").first.inner_text(timeout=5000) == title
                and page.locator(selector).count() > 0
                and len(errors) == before
            )
            print(("PASS" if ok else "FAIL"), path, title,
                  "h1=", page.locator(".page-head h1").first.inner_text(timeout=3000) if page.locator(".page-head h1").count() else "-",
                  "marker=", page.locator(selector).count(), "errors=", errors[before:])
            passed += 1 if ok else 0
            failed += 0 if ok else 1
        print(f"RESULT: {passed} passed, {failed} failed")
        browser.close()
        return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())