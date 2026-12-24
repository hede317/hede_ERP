#!/usr/bin/env python3
"""原版 NexusERP 路径兼容别名 e2e：访问原版路径应打开对应复刻页面。"""
import os
import pathlib
import sys

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
PASSED = 0
FAILED = 0
ERRORS = []


def check(name, cond, detail=""):
    global PASSED, FAILED
    if cond:
        PASSED += 1
        print("  PASS ", name)
    else:
        FAILED += 1
        print("  FAIL ", name, str(detail)[:300])


def main():
    cases = [
        ("system/user", "用户"),
        ("system/role-auth/user/1", "角色"),
        ("erp/outbound/miscissue", "wm_misc_issue"),
        ("ai/chat/assistant", "AI"),
        ("report/designer", "报表中心"),
        ("mes/pro/sn/sn/trace/1", "pro_sn"),
    ]
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = context.new_page()
        page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))
        page.on("console", lambda m: ERRORS.append(f"console {m.text}") if m.type == "error" and "Failed to load resource" not in m.text else None)
        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector(".nav-item", timeout=10000)
        page.wait_for_timeout(500)
        check("加载原版兼容路由表", page.evaluate("Object.keys(window.hede_ERP_ORIGINAL_ROUTES || {}).length") >= 220)
        for old_path, expect in cases:
            page.evaluate("(p) => { location.hash = '#' + p; }", "/" + old_path)
            page.wait_for_timeout(900)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            ok = expect.lower() in h1.lower() and page.locator(".placeholder").count() == 0
            check(f"#/{old_path} -> {expect}", ok, h1)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nOriginal route alias e2e result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())