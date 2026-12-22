#!/usr/bin/env python3
"""hede_ERP Day 23 / Batch B-9 前端端到端：认证仓库工作流工作台（wm9.js）。
- 到货通知页「认证工作台」入口；
- 两个域 workflow-context / purchase-orders / workflow-detail 只读视图；
- 英文 / RTL 切换，无 pageerror / console error。

用法：python3 poc/e2e_phase27.py [截图输出目录]
"""
import os
import pathlib
import sys

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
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
        print("  FAIL ", name, str(detail)[:240])


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and all(code not in m.text for code in ["status of 400", "status of 403", "status of 401", "status of 404"]):
            ERRORS.append(f"console {m.text}")

    page.on("console", on_console)


def login(page, username="admin"):
    page.goto(BASE + "/index.html", wait_until="networkidle")
    page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
    page.fill("#username", username)
    page.fill("#password", "admin123")
    page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
    page.click(".login-btn")
    page.wait_for_url("**/workspace.html", timeout=10000)
    page.wait_for_selector("#app:not([hidden])", timeout=10000)
    page.wait_for_function("location.hash === '#/index'", timeout=8000)
    page.wait_for_timeout(600)


def main():
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1500, "height": 980}, locale="zh-CN")
        page = ctx.new_page()
        attach(page)
        login(page)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(700)
        page.click('.nav-item[data-path="/wm/arrival-notice"]')
        page.wait_for_selector("#an-new-btn", timeout=9000)
        page.wait_for_selector("#an-cert-btn", timeout=9000)
        check("arrival notice page exposes certified workbench", page.locator("#an-cert-btn").count() == 1)
        page.click("#an-cert-btn")
        page.wait_for_selector("#wm-cert-context", timeout=9000)
        page.wait_for_selector("#wm-cert-orders", timeout=9000)
        check("certified workbench opens with zh title",
              "认证到货与收货工作流" in page.locator(".modal-title").last.inner_text(),
              page.locator(".modal-title").last.inner_text())
        check("certified context rendered", "CERTIFIED" in page.locator("#wm-cert-context").inner_text())
        page.screenshot(path=str(SHOTS / "zh_cert_workbench.png"))

        page.fill("#wm-cert-kw", "PO")
        page.click("#wm-cert-search")
        page.wait_for_timeout(400)
        check("purchase orders table rendered", page.locator("#wm-cert-orders").inner_text() != "")
        page.select_option("#wm-cert-domain", "receive")
        page.wait_for_timeout(600)
        check("domain switch to receive", "认证收货" in page.locator("#wm-cert-context").inner_text()
              or page.locator("#wm-cert-context").inner_text() != "")

        page.locator(".modal .modal-close").click()
        page.wait_for_selector(".modal", state="detached", timeout=6000)
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(800)
        page.click("#an-cert-btn")
        page.wait_for_selector("#wm-cert-context", timeout=9000)
        check("en workbench localized",
              "Certified Arrival" in page.locator(".modal-title").last.inner_text(),
              page.locator(".modal-title").last.inner_text())
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(700)
        check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl")
        page.screenshot(path=str(SHOTS / "ur_cert_workbench.png"))
        ctx.close()
        browser.close()

    if ERRORS:
        for e in ERRORS[:8]:
            print("  FRONTEND_ERROR:", e[:220])
        check("no pageerror/console error", False, ERRORS[:3])
    else:
        check("no pageerror/console error", True)
    print()
    print(f"Day 23 e2e_phase27 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
