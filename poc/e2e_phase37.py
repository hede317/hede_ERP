#!/usr/bin/env python3
"""Day 60 / Batch GL-FA：总账与资产目录 + 15 个真实表页面端到端。"""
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
    ("/ledger/account", "会计科目", "gl_account", "Chart of Accounts"),
    ("/ledger/account-balance", "科目余额", "gl_account_balance", "Account Balances"),
    ("/ledger/currency-rate", "汇率", "gl_currency_rate", "Exchange Rates"),
    ("/ledger/currency-rate-snapshot", "总账币种汇率快照", "gl_currency_rate_snapshot", "GL Currency Rate Snapshot"),
    ("/ledger/period", "会计期间", "gl_period", "Accounting Periods"),
    ("/ledger/voucher", "记账凭证", "gl_voucher", "Vouchers"),
    ("/ledger/voucher-line", "凭证分录", "gl_voucher_line", "Voucher Lines"),
    ("/ledger/asset", "固定资产", "fa_asset", "Fixed Assets"),
    ("/ledger/asset-category", "固定资产分类", "fa_asset_category", "FA Asset Category"),
    ("/ledger/depreciation", "资产折旧", "fa_depreciation", "Asset Depreciation"),
    ("/ledger/disposal", "固定资产处置", "fa_disposal", "FA Disposal"),
    ("/ledger/close-log", "关账日志", "fin_close_log", "Close Logs"),
    ("/ledger/gl-posting-intent", "财务总账过账意图", "fin_gl_posting_intent", "FIN GL Posting Intent"),
    ("/ledger/receipt", "收款单", "fin_receipt", "Receipts"),
    ("/ledger/settlement", "核销记录", "fin_settlement", "Settlements"),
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
        check("左侧菜单出现 总账与资产", "总账与资产" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="总账与资产").first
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
        page.evaluate("() => { location.hash = '#/ledger/account'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Chart of Accounts') >= 0; }", timeout=8000)
        check("English 标题 Chart of Accounts", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/ledger/account'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('اکاؤنٹس کا چارٹ') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase37-ledger.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 60 phase37 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
