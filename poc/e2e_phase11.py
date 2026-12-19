#!/usr/bin/env python3
"""hede_ERP Day 6 前端端到端：报表中心（新建 SQL 报表 → 运行 → 导出 CSV → 删除）。

用法：python3 poc/e2e_phase11.py [截图输出目录]
"""
import json
import os
import pathlib
import sys
import time
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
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


def wait_toast(page, text, timeout=7000):
    page.wait_for_function("(t) => { const el = document.getElementById('toast'); return el && el.textContent.includes(t) && el.classList.contains('show'); }", arg=text, timeout=timeout)


def main():
    def pub(path, method="GET", body=None, token=None):
        h = {"Content-Type": "application/json"}
        if token:
            h["Authorization"] = "Bearer " + token
        req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    try:
        c = pub("/auth/code")["data"]
        tok = pub("/auth/login", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
        pub("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
    except Exception:
        pass

    code = "UI-RPT-" + str(int(time.time()) % 100000)
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN", accept_downloads=True)
        page = ctx.new_page()
        page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))
        page.on("console", lambda m: ERRORS.append(f"console {m.text}") if m.type == "error" and "status of 400" not in m.text and "status of 403" not in m.text else None)
        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector("#app:not([hidden])", timeout=10000)
        page.wait_for_timeout(900)
        check("admin nav has 报表中心", "报表中心" in page.inner_text("#nav"), page.inner_text("#nav")[:120])

        page.click('.nav-item[data-path="/system/reports"]')
        page.wait_for_selector("#rpt-new-btn", timeout=8000)
        page.wait_for_timeout(350)
        page.click("#rpt-new-btn")
        page.wait_for_selector("#rpt-save")
        page.fill("#rpt-code", code)
        page.fill("#rpt-name", "UI销售发票报表")
        page.fill("#rpt-sql", "SELECT invoice_no, client_name, total_amount FROM so_invoice WHERE status <> 'CANCELLED' ORDER BY invoice_id LIMIT 5")
        page.click("#rpt-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        row = page.locator('.page tbody tr:has-text("%s")' % code).first.inner_text()
        check("report created & listed", "UI销售发票报表" in row and code in row, row[:140])
        page.screenshot(path=str(SHOTS / "zh_report_list.png"))

        page.locator('.page tbody tr:has-text("%s") [data-act="run"]' % code).first.click()
        page.wait_for_selector("#rpt-export", timeout=8000)
        modal = page.inner_text(".modal")
        check("report run shows result table (invoice_no rows)", "invoice_no" in modal and "FP" in modal or "SO" in modal or "total_amount" in modal, modal[:160])
        page.screenshot(path=str(SHOTS / "zh_report_result.png"))
        with page.expect_download(timeout=8000) as dl:
            page.click("#rpt-export")
        download = dl.value
        check("csv exported with suggested filename", download.suggested_filename == code + ".csv", download.suggested_filename)
        wait_toast(page, "CSV 已导出")
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=5000)

        page.locator('.page tbody tr:has-text("%s") [data-act="delete"]' % code).first.click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        check("report deleted from list", page.locator('.page tbody tr:has-text("%s")' % code).count() == 0, code)
        ctx.close()
        browser.close()

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
