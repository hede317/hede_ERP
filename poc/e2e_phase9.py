#!/usr/bin/env python3
"""hede_ERP Wave 1-5 财务深化前端端到端：汇率管理 / 固定资产 / 期间关账 / 账龄分析 / 现金流量表。

用法：python3 poc/e2e_phase9.py [截图输出目录]
"""
import json
import os
import pathlib
import subprocess
import sys
import time
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
TODAY = time.strftime("%Y%m%d", time.gmtime())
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


def attach(page, tag):
    page.on("pageerror", lambda e: ERRORS.append(f"[{tag}] pageerror {e}"))

    def on_console(m):
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text:
            ERRORS.append(f"[{tag}] console {m.text}")

    page.on("console", on_console)


def wait_toast(page, text, timeout=7000):
    page.wait_for_function("(t) => { const el = document.getElementById('toast'); return el && el.textContent.includes(t) && el.classList.contains('show'); }", arg=text, timeout=timeout)


def login(page, username):
    page.goto(BASE + "/index.html", wait_until="networkidle")
    page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
    page.fill("#username", username)
    page.fill("#password", "admin123")
    page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
    page.click(".login-btn")
    page.wait_for_url("**/workspace.html", timeout=10000)
    page.wait_for_selector("#app:not([hidden])", timeout=10000)
    page.wait_for_function("location.hash === '#/index'", timeout=8000)
    page.wait_for_timeout(800)


def nav(page, path, wait_selector):
    page.click(f'.nav-item[data-path="{path}"]')
    page.wait_for_selector(wait_selector, timeout=8000)
    page.wait_for_timeout(350)


def confirm_ok(page):
    page.wait_for_selector("#modal-confirm-ok")
    page.click("#modal-confirm-ok")


def reset_lang(users=("admin", "finance")):
    def pub(path, method="GET", body=None, token=None):
        headers = {"Content-Type": "application/json"}
        if token:
            headers["Authorization"] = "Bearer " + token
        req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=headers, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    for user in users:
        try:
            c = pub("/auth/code")["data"]
            tok = pub("/auth/login", "POST", {"tenantId": "000000", "username": user, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
            pub("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
        except Exception:
            pass


def reset_fixtures():
    """清理本脚本上次运行残留（汇率按 币种+日期 唯一、资产编号固定），保证可重复执行。"""
    sql = (
        "DELETE FROM fa_disposal WHERE asset_id IN (SELECT asset_id FROM fa_asset WHERE asset_no='UI-FA-001');"
        "DELETE FROM fa_asset WHERE asset_no='UI-FA-001';"
        "DELETE FROM gl_currency_rate WHERE tenant_id='000000' AND currency='USD' AND rate_date=CURRENT_DATE;"
    )
    res = subprocess.run(["psql", DB, "-At", "-c", sql], capture_output=True, text=True, timeout=20)
    if res.returncode != 0:
        print("  PSQL_ERR", res.stderr.strip()[:200])


def main():
    reset_fixtures()
    reset_lang()
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "finance")
        login(page, "finance")
        nav_text = page.inner_text("#nav")
        check("finance nav has finance deepening pages", all(x in nav_text for x in ["汇率管理", "固定资产", "期间关账", "账龄分析", "现金流量表"]), nav_text[:160])

        print("== 汇率管理 ==")
        nav(page, "/fin/rates", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="currency"]', "USD")
        page.fill('.doc-field[data-col="rate"]', "7.3")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        first = page.locator(".page tbody tr").first.inner_text()
        check("rate created at top (USD 7.3 CNY)", "USD" in first and "7.3" in first and "CNY" in first, first[:140])
        page.screenshot(path=str(SHOTS / "zh_rate_list.png"))

        print("== 固定资产 ==")
        nav(page, "/fin/assets", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="asset_no"]', "UI-FA-001")
        page.fill('.doc-field[data-col="asset_name"]', "UI测试设备")
        page.fill('.doc-field[data-col="original_value"]', "50000")
        page.fill('.doc-field[data-col="net_book_value"]', "50000")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        first = page.locator(".page tbody tr").first.inner_text()
        check("asset created at top (UI-FA-001, 50,000, 在用)", "UI-FA-001" in first and "50,000" in first and "在用" in first, first[:160])
        page.locator('.page tbody tr:has-text("UI-FA-001") [data-act="action"][data-action="dispose"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("UI-FA-001") .tag:has-text("已处置")', timeout=7000)
        check("asset disposed -> 已处置", True)
        page.screenshot(path=str(SHOTS / "zh_asset_list.png"))

        print("== 期间关账 ==")
        nav(page, "/fin/period-close", ".page tbody tr")
        rows = page.locator(".page tbody tr").count()
        check("period table lists 12 periods", rows == 12, rows)
        first_row = page.locator('.page tbody tr:has([data-act="close"])').first
        pid = first_row.locator('[data-act="close"]').get_attribute("data-id")
        first_row.locator('[data-act="close"]').click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        closed_row = page.locator('.page tbody tr:has([data-act="open"][data-id="%s"])' % pid).first
        closed_row.locator('.tag:has-text("已关账")').wait_for(timeout=7000)
        check("first open period closed -> 已关账", True)
        closed_row.locator('[data-act="open"]').click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        reopened_row = page.locator('.page tbody tr:has([data-act="close"][data-id="%s"])' % pid).first
        reopened_row.locator('.tag:has-text("开放")').wait_for(timeout=7000)
        check("first open period reopened -> 开放", True)
        page.screenshot(path=str(SHOTS / "zh_period_list.png"))

        print("== 账龄分析 ==")
        nav(page, "/fin/aging", "#aging-load")
        page.wait_for_timeout(500)
        ar_rows = page.locator(".page tbody tr").count()
        buckets_text = page.inner_text("#aging-buckets")
        check("aging ar shows bucket cards & invoice rows", ar_rows > 0 and "0-30" in buckets_text and "90+" in buckets_text, (ar_rows, buckets_text[:100]))
        page.select_option("#aging-type", "ap")
        page.wait_for_timeout(700)
        ap_text = page.locator(".page tbody").inner_text()
        check("aging ap lists purchase invoice aging rows", ("华东" in ap_text) or ("PIV" in ap_text), ap_text[:140])
        page.screenshot(path=str(SHOTS / "zh_aging.png"))

        print("== 现金流量表 ==")
        nav(page, "/fin/cash-flow", ".page tbody tr")
        cf_text = page.locator(".page tbody").inner_text()
        check("cashflow shows operating category & total row", "经营活动" in cf_text and "合计" in cf_text, cf_text[:160])
        page.screenshot(path=str(SHOTS / "zh_cashflow.png"))

        print("== 英文切换 ==")
        nav(page, "/fin/rates", "#doc-new-btn")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1100)
        en_text = page.inner_text(".page")
        check("en rates page localized", "Exchange Rates" in en_text, en_text[:140])
        page.screenshot(path=str(SHOTS / "en_rates.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(700)
        ctx.close()
        browser.close()

    if ERRORS:
        for e in ERRORS[:10]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
