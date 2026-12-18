#!/usr/bin/env python3
"""hede_ERP 国际版前端端到端验收（Playwright + 本机 Chrome，无头）。

前置：
  1. 后端运行在 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true）；
  2. 前端 dist 由静态服务提供（默认 http://127.0.0.1:8100，可传参覆盖）。
用法：python3 e2e_intl.py [base_url] [screenshot_dir]
"""
import os
import pathlib
import sys
import time

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8100"
SHOTS = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")

def _reset_admin_lang():
    """测试隔离：其他端到端脚本可能把 admin 的语言偏好改成 ur/en 等，这里先重置为 zh-CN。"""
    try:
        import json, urllib.request
        api = "http://127.0.0.1:8082"
        def _call(path, method="GET", body=None, token=None):
            h = {"Content-Type": "application/json"}
            if token:
                h["Authorization"] = "Bearer " + token
            data = json.dumps(body).encode() if body is not None else None
            req = urllib.request.Request(api + path, data=data, headers=h, method=method)
            with urllib.request.urlopen(req) as resp:
                return json.loads(resp.read().decode())
        c = _call("/auth/code")["data"]
        l = _call("/auth/login", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})
        _call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, l["data"]["access_token"])
    except Exception:
        pass


_reset_admin_lang()


PASSED = 0
FAILED = 0
ERRORS = []


def check(name, cond, detail=""):
    global PASSED, FAILED
    if cond:
        PASSED += 1
        print(f"  PASS  {name}")
    else:
        FAILED += 1
        print(f"  FAIL  {name}  {str(detail)[:240]}")


def attach_loggers(page, tag):
    def on_pageerror(err):
        ERRORS.append(f"[{tag}] pageerror: {err}")

    def on_console(msg):
        if msg.type == "error":
            ERRORS.append(f"[{tag}] console.error: {msg.text}")

    def on_response(resp):
        if resp.status >= 400 and "favicon" not in resp.url:
            ERRORS.append(f"[{tag}] HTTP {resp.status}: {resp.url}")

    page.on("pageerror", on_pageerror)
    page.on("console", on_console)
    page.on("response", on_response)


def wait_toast(page, text, timeout=6000):
    page.wait_for_function(
        "(t) => { const el = document.getElementById('toast'); return el && el.textContent.includes(t) && el.classList.contains('show'); }",
        arg=text,
        timeout=timeout,
    )


def login(page, code=None):
    page.goto(BASE + "/index.html", wait_until="networkidle")
    page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4 || (!document.getElementById('captcha-code').hidden)", timeout=8000)
    fill = code or page.evaluate("window.__hede_ERP_captchaDebug || document.getElementById('captcha-code').textContent")
    page.fill("#captcha", fill)
    page.click(".login-btn")
    page.wait_for_url("**/workspace.html", timeout=10000)
    page.wait_for_selector("#app:not([hidden])", timeout=10000)
    page.wait_for_function("location.hash === '#/index'", timeout=8000)
    page.wait_for_timeout(700)


def pick_option(locator, needle):
    value = locator.evaluate(
        "(el, needle) => { const o = Array.from(el.options).find(o => o.textContent.includes(needle)); return o ? o.value : ''; }",
        needle,
    )
    if value == "":
        raise RuntimeError(f"option not found: {needle}")
    locator.select_option(value)
    return value


def switch_lang(page, code):
    page.select_option("#lang-select", code)
    page.wait_for_timeout(900)


def main():
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach_loggers(page, "desktop")

        # ==================== 1. 登录页 ====================
        print("== 1. 登录页（六语言） ==")
        page.goto(BASE + "/index.html", wait_until="networkidle")
        check("login title hede_ERP", "hede_ERP" in page.title(), page.title())
        check("brand name", page.inner_text(".brand-name") == "hede_ERP", page.inner_text(".brand-name"))
        opts = page.eval_on_selector_all("#lang-select option", "els => els.map(e => e.value + ':' + e.textContent)")
        check("6 language options", len(opts) == 6 and opts[0].startswith("zh:") and opts[4].startswith("ur:") and opts[5].startswith("bn:"), opts)
        check("default zh html lang/dir", page.evaluate("document.documentElement.lang + '/' + document.documentElement.dir") == "zh-CN/ltr")
        page.screenshot(path=str(SHOTS / "zh_login.png"))

        switch_lang(page, "en")
        check("en login title attr", page.evaluate("document.documentElement.lang") == "en-US", page.evaluate("document.documentElement.lang"))
        en_btn = page.inner_text(".login-btn")
        check("en login button", en_btn.strip().lower().startswith("sign"), en_btn)
        check("en subtitle no Chinese", all(ord(c) < 0x4E00 for c in page.inner_text(".card-head p")), page.inner_text(".card-head p"))
        switch_lang(page, "ur")
        check("ur html dir=rtl", page.evaluate("document.documentElement.dir") == "rtl" and page.evaluate("document.documentElement.lang") == "ur-PK")
        ur_title = page.inner_text(".card-head h2")
        check("ur heading translated", ur_title != "欢迎登录" and len(ur_title) > 3, ur_title)
        page.screenshot(path=str(SHOTS / "ur_login.png"))
        switch_lang(page, "bn")
        check("bn html lang", page.evaluate("document.documentElement.lang") == "bn-BD")
        bn_btn = page.inner_text(".login-btn")
        check("bn login button", any(0x0980 <= ord(c) <= 0x09FF for c in bn_btn), bn_btn)
        switch_lang(page, "fr")
        check("fr login button", "connecter" in page.inner_text(".login-btn").lower() or "connexion" in page.inner_text(".login-btn").lower(), page.inner_text(".login-btn"))
        switch_lang(page, "pt")
        check("pt login button", "entrar" in page.inner_text(".login-btn").lower(), page.inner_text(".login-btn"))
        switch_lang(page, "zh")
        check("back to zh", page.evaluate("document.documentElement.lang") == "zh-CN")

        # ==================== 2. 中文登录 + 工作台 ====================
        print("== 2. 登录与工作台（zh） ==")
        login(page)
        check("workspace hash /index", page.evaluate("location.hash") == "#/index", page.evaluate("location.hash"))
        check("workspace title", page.title() == "hede_ERP 工作台", page.title())
        nav_text = page.inner_text("#nav")
        check("nav has finance group", "财务中心" in nav_text and "记账凭证" in nav_text and "数据表浏览器" in nav_text, nav_text[:80])
        check("stat material loaded", page.inner_text("#stat-material").isdigit() and int(page.inner_text("#stat-material")) > 0, page.inner_text("#stat-material"))
        check("stat voucher loaded", page.inner_text("#stat-voucher").isdigit(), page.inner_text("#stat-voucher"))
        page.screenshot(path=str(SHOTS / "zh_dashboard.png"))

        # ==================== 3. 会计科目 ====================
        print("== 3. 会计科目 CRUD ==")
        page.click('.nav-item[data-path="/fin/accounts"]')
        page.wait_for_selector("#btn-new-account")
        page.wait_for_selector(".page tbody tr td.mono")
        rows_before = page.locator(".page tbody tr").count()
        check("accounts >= 32", rows_before >= 32, rows_before)
        page.click("#btn-new-account")
        page.wait_for_selector("#acc-code")
        page.fill("#acc-code", "9901")
        page.fill("#acc-name", "E2E测试科目")
        page.select_option("#acc-type", "EXPENSE")
        page.select_option("#acc-dir", "DEBIT")
        page.click("#acc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=6000)
        page.wait_for_selector('.page tbody tr:has-text("9901")', timeout=6000)
        check("account created", page.locator(".page tbody tr").count() == rows_before + 1)
        row = page.locator('.page tbody tr:has-text("9901")')
        check("account type localized", "费用" in row.inner_text(), row.inner_text())

        row.locator('[data-act="edit"]').click()
        page.wait_for_selector("#acc-name")
        check("edit prefilled", page.input_value("#acc-name") == "E2E测试科目", page.input_value("#acc-name"))
        page.fill("#acc-name", "E2E测试科目改")
        page.click("#acc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=6000)
        page.wait_for_selector('.page tbody tr:has-text("E2E测试科目改")', timeout=6000)
        check("account updated", page.locator(".page tbody tr").count() == rows_before + 1)

        row = page.locator('.page tbody tr:has-text("9901")')
        row.locator('[data-act="delete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "删除成功")
        page.wait_for_function("document.querySelectorAll('.page tbody tr').length === %d" % rows_before, timeout=6000)
        check("account deleted", page.locator(".page tbody tr").count() == rows_before)
        page.screenshot(path=str(SHOTS / "zh_accounts.png"))

        # ==================== 4. 记账凭证生命周期 ====================
        print("== 4. 记账凭证 草稿→过账→详情→反过账→编辑→删除 ==")
        page.click('.nav-item[data-path="/fin/vouchers"]')
        page.wait_for_selector("#btn-new-voucher")
        page.wait_for_selector(".page tbody tr")
        page.screenshot(path=str(SHOTS / "zh_vouchers.png"))
        page.click("#btn-new-voucher")
        page.wait_for_selector("#v-lines-body tr")
        check("editor has 2 blank lines", page.locator("#v-lines-body tr").count() == 2)
        lines = page.locator("#v-lines-body tr")
        pick_option(lines.nth(0).locator(".v-line-account"), "1001")
        lines.nth(0).locator(".v-line-summary").fill("E2E 收款")
        lines.nth(0).locator(".v-line-debit").fill("123.45")
        pick_option(lines.nth(1).locator(".v-line-account"), "6001")
        lines.nth(1).locator(".v-line-summary").fill("E2E 收入")
        lines.nth(1).locator(".v-line-credit").fill("123.45")
        check("totals debit 123.45", page.inner_text("#v-total-debit") == "123.45", page.inner_text("#v-total-debit"))
        check("totals credit 123.45", page.inner_text("#v-total-credit") == "123.45", page.inner_text("#v-total-credit"))
        check("balance tag ok", "借贷平衡" in page.inner_text("#v-balance-tag") and "不平衡" not in page.inner_text("#v-balance-tag"), page.inner_text("#v-balance-tag"))
        page.fill("#v-remark", "E2E 自动化凭证")
        page.screenshot(path=str(SHOTS / "zh_voucher_editor.png"))

        page.click("#voucher-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=6000)
        wait_toast(page, "凭证已保存")
        page.wait_for_selector('.page tbody tr:has-text("E2E 自动化凭证")', timeout=6000)
        vrow = page.locator('.page tbody tr:has-text("E2E 自动化凭证")')
        check("voucher row draft", "草稿" in vrow.inner_text() and "123.45" in vrow.inner_text(), vrow.inner_text()[:160])

        vrow.locator('[data-act="post"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "凭证过账成功")
        page.wait_for_selector('.page tbody tr:has-text("E2E 自动化凭证") .tag:has-text("已过账")', timeout=6000)
        vrow = page.locator('.page tbody tr:has-text("E2E 自动化凭证")')
        check("voucher posted row", "已过账" in vrow.inner_text() and vrow.locator('[data-act="unpost"]').count() == 1, vrow.inner_text()[:160])

        vrow.locator('[data-act="detail"]').click()
        page.wait_for_selector(".modal .detail-grid")
        detail_text = page.inner_text(".modal")
        check("detail modal content", "凭证详情" in detail_text and "1001" in detail_text and "6001" in detail_text and "123.45" in detail_text, detail_text[:160])
        page.screenshot(path=str(SHOTS / "zh_voucher_detail.png"))
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=4000)

        vrow = page.locator('.page tbody tr:has-text("E2E 自动化凭证")')
        vrow.locator('[data-act="unpost"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "凭证已反过账")
        page.wait_for_selector('.page tbody tr:has-text("E2E 自动化凭证") .tag:has-text("草稿")', timeout=6000)

        vrow = page.locator('.page tbody tr:has-text("E2E 自动化凭证")')
        vrow.locator('[data-act="edit"]').click()
        page.wait_for_selector("#v-remark")
        check("editor prefilled remark", page.input_value("#v-remark") == "E2E 自动化凭证", page.input_value("#v-remark"))
        page.fill("#v-remark", "E2E 自动化凭证-改")
        page.click("#voucher-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=6000)
        page.wait_for_selector('.page tbody tr:has-text("E2E 自动化凭证-改")', timeout=6000)
        check("voucher updated", page.locator('.page tbody tr:has-text("E2E 自动化凭证-改")').count() == 1)

        vrow = page.locator('.page tbody tr:has-text("E2E 自动化凭证-改")')
        vrow.locator('[data-act="delete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "凭证已删除")
        page.wait_for_function("document.querySelectorAll('.page tbody tr').length >= 1 && !document.querySelector('.page tbody').innerText.includes('E2E 自动化凭证-改')", timeout=6000)
        check("voucher deleted", "E2E 自动化凭证-改" not in page.inner_text(".page tbody"))

        # 不平衡校验
        page.click("#btn-new-voucher")
        page.wait_for_selector("#v-lines-body tr")
        lines = page.locator("#v-lines-body tr")
        pick_option(lines.nth(0).locator(".v-line-account"), "1001")
        lines.nth(0).locator(".v-line-debit").fill("10")
        pick_option(lines.nth(1).locator(".v-line-account"), "6001")
        lines.nth(1).locator(".v-line-credit").fill("9")
        check("unbalanced tag shows", "不平衡" in page.inner_text("#v-balance-tag"), page.inner_text("#v-balance-tag"))
        page.click("#voucher-save")
        page.wait_for_timeout(300)
        check("unbalanced save rejected", "不平衡" in page.inner_text("#v-error"), page.inner_text("#v-error"))
        page.click(".modal .modal-close")

        # ==================== 5. 收付款单 ====================
        print("== 5. 收付款单（自动生成凭证） ==")
        page.click('.nav-item[data-path="/fin/receipts"]')
        page.wait_for_selector("#btn-new-receipt")
        page.wait_for_selector(".page tbody tr")
        receipts_before = page.locator(".page tbody tr").count()
        page.screenshot(path=str(SHOTS / "zh_receipts.png"))
        page.click("#btn-new-receipt")
        page.wait_for_selector("#r-direction")
        pick_option(page.locator("#r-client"), "C")
        page.fill("#r-amount", "77.70")
        page.fill("#r-remark", "E2E 收款单")
        page.screenshot(path=str(SHOTS / "zh_receipt_modal.png"))
        page.click("#receipt-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "单据已保存并生成凭证")
        page.wait_for_function("document.querySelector('.page tbody tr') && document.querySelector('.page tbody tr').innerText.includes('77.70')", timeout=6000)
        top_row = page.locator(".page tbody tr").first
        top_text = top_row.inner_text()
        check("receipt created with voucher no", "77.70" in top_text and "RC" in top_text, top_text[:160])
        check("receipt row has AR tag", "应收" in top_text, top_text[:120])
        check("receipt row has auto voucher", "R-" in top_text, top_text[:200])

        # 方向筛选
        page.select_option("#receipt-direction", "AP")
        page.click("#btn-receipt-search")
        page.wait_for_timeout(600)
        ap_rows = page.locator(".page tbody tr")
        ap_ok = ap_rows.count() > 0 and all("应付" in ap_rows.nth(i).inner_text() for i in range(ap_rows.count()))
        check("receipt direction filter AP", ap_ok, ap_rows.count())
        page.click("#btn-receipt-reset")
        page.wait_for_timeout(500)

        # ==================== 6. 三大报表 ====================
        print("== 6. 试算平衡 / 资产负债表 / 利润表 ==")
        page.click('.nav-item[data-path="/fin/trial-balance"]')
        page.wait_for_selector("#trial-banner")
        check("trial balanced banner", "试算平衡" in page.inner_text("#trial-banner"), page.inner_text("#trial-banner"))
        page.select_option("#period-select", "2026-11")
        page.wait_for_timeout(700)
        check("trial 2026-11 balanced", "试算平衡" in page.inner_text("#trial-banner") and page.locator(".page tbody tr").count() > 0)
        page.screenshot(path=str(SHOTS / "zh_trial_balance.png"))

        page.click('.nav-item[data-path="/fin/balance-sheet"]')
        page.wait_for_selector("#balance-banner")
        check("balance sheet banner ok", "平衡" in page.inner_text("#balance-banner") and "不平衡" not in page.inner_text("#balance-banner"), page.inner_text("#balance-banner"))
        page.select_option("#period-select", "2026-11")
        page.wait_for_timeout(700)
        bs_text = page.inner_text(".page")
        check("balance sheet 2026-11 has assets total", "资产总计" in bs_text and "负债和所有者权益总计" in bs_text and "本期利润" in bs_text)
        page.screenshot(path=str(SHOTS / "zh_balance_sheet.png"))

        page.click('.nav-item[data-path="/fin/income-statement"]')
        page.wait_for_selector("#net-profit")
        is_text = page.inner_text(".page")
        check("income statement content", "营业收入" in is_text and "净利润" in is_text and "892.50" in is_text, is_text[:160])
        page.screenshot(path=str(SHOTS / "zh_income_statement.png"))

        # ==================== 7. 数据表浏览器 ====================
        print("== 7. 数据表浏览器 ==")
        page.click('.nav-item[data-path="/system/tables"]')
        page.wait_for_selector("#tables-body tr")
        count_text = page.inner_text("#tables-count")
        check("tables count > 600", count_text.endswith("张表") and int("".join(ch for ch in count_text if ch.isdigit())) > 600, count_text)
        page.fill("#tables-search", "bd_client")
        page.wait_for_timeout(300)
        tbl_rows = page.locator("#tables-body tr")
        check("table search filters", tbl_rows.count() >= 1 and all("bd_client" in tbl_rows.nth(i).inner_text() for i in range(tbl_rows.count())), page.inner_text("#tables-body")[:120])
        page.screenshot(path=str(SHOTS / "zh_tables.png"))
        page.click('#tables-body [data-open="bd_client"]')
        page.wait_for_selector("#table-back", timeout=6000)
        page.wait_for_selector(".page tbody tr td", timeout=6000)
        check("table detail hash", page.evaluate("location.hash") == "#/system/tables/bd_client", page.evaluate("location.hash"))
        check("table detail title", "bd_client" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        check("table detail rows", page.locator(".page tbody tr").count() >= 1 and "C000" in page.inner_text(".page tbody"))
        page.screenshot(path=str(SHOTS / "zh_table_detail.png"))

        # 新增记录 → 搜索 → 编辑 → 软删除（bd_client 的 client_code 有唯一索引，每次运行用唯一编码）
        rec_code = "E2E" + str(int(time.time()))[-6:]
        page.click("#btn-add-record")
        page.wait_for_selector("#gf-client_code")
        page.fill("#gf-client_code", rec_code)
        page.fill("#gf-client_name", "E2E测试客户")
        page.screenshot(path=str(SHOTS / "zh_record_modal.png"))
        page.click("#gf-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=6000)
        wait_toast(page, "记录已保存")
        page.fill("#table-search", rec_code)
        page.click("#table-search-btn")
        page.wait_for_selector('.page tbody tr:has-text("%s")' % rec_code, timeout=6000)
        check("generic record created", "E2E测试客户" in page.inner_text(".page tbody"))
        row = page.locator('.page tbody tr:has-text("%s")' % rec_code)
        row.locator('[data-act="edit"]').click()
        page.wait_for_selector("#gf-client_name")
        check("record edit prefilled", page.input_value("#gf-client_name") == "E2E测试客户", page.input_value("#gf-client_name"))
        page.fill("#gf-client_name", "E2E测试客户改")
        page.click("#gf-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=6000)
        page.wait_for_selector('.page tbody tr:has-text("E2E测试客户改")', timeout=6000)
        check("generic record updated", page.locator('.page tbody tr:has-text("E2E测试客户改")').count() == 1)
        row = page.locator('.page tbody tr:has-text("%s")' % rec_code)
        row.locator('[data-act="delete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "记录已删除")
        page.wait_for_function("(c) => !document.querySelector('.page tbody').innerText.includes(c)", arg=rec_code, timeout=6000)
        check("generic record soft deleted", rec_code not in page.inner_text(".page tbody"))
        page.click("#table-back")
        page.wait_for_selector("#tables-body tr", timeout=6000)
        check("back to table list", page.evaluate("location.hash") == "#/system/tables", page.evaluate("location.hash"))

        # generic 菜单页（客户管理）
        page.click('.nav-item[data-path="/bd/client"]')
        page.wait_for_selector("#btn-add-record", timeout=6000)
        page.wait_for_selector(".page tbody tr td", timeout=6000)
        check("generic menu page bd_client", page.locator("#table-back").count() == 0 and "C000" in page.inner_text(".page tbody"), page.inner_text(".page-head h1"))
        check("generic page shows add button", page.locator("#btn-add-record").count() == 1)

        # 系统管理页
        page.click('.nav-item[data-path="/system/info"]')
        page.wait_for_selector(".page .kv dd.mono", timeout=6000)
        sys_text = page.inner_text(".page")
        check("system page content", "http://127.0.0.1:8082" in sys_text and "اردو" in sys_text and "ur-PK" in sys_text, sys_text[:120])

        # 物料 / 订单页
        page.click('.nav-item[data-path="/bd/material"]')
        page.wait_for_selector(".page tbody tr td.mono", timeout=6000)
        check("material page rows", page.locator(".page tbody tr").count() > 0 and "MAT" in page.inner_text(".page tbody") or page.locator(".page tbody tr").count() == 50)
        page.click('.nav-item[data-path="/so/orderheader"]')
        page.wait_for_selector(".page tbody tr td.mono", timeout=6000)
        check("order page rows", page.locator(".page tbody tr").count() > 0)
        page.screenshot(path=str(SHOTS / "zh_orders.png"))

        # ==================== 8. 工作台六语言切换 + RTL ====================
        print("== 8. 工作台六语言切换与 RTL ==")
        page.click('.nav-item[data-path="/index"]')
        page.wait_for_selector("#stat-material", timeout=6000)

        switch_lang(page, "en")
        page.wait_for_function("document.querySelector('#page-title').textContent.length > 0 && document.documentElement.lang === 'en-US'", timeout=6000)
        page.wait_for_timeout(500)
        en_nav = page.inner_text("#nav")
        en_page = page.inner_text(".page")
        check("en nav localized", "Finance" in en_nav and "Voucher" in en_nav or "Journal" in en_nav or "Vouchers" in en_nav, en_nav[:120])
        check("en dashboard greeting", "Hello" in en_page or "hello" in en_page.lower(), en_page[:80])
        chrome_text = page.inner_text(".page-head p") + page.inner_text(".side-foot") + page.inner_text("#logout-btn") + page.inner_text("#page-title")
        check("en dashboard chrome no CJK", all(ord(c) < 0x4E00 for c in chrome_text), chrome_text[:80])
        check("en greeting translated", page.inner_text(".page-head h1").startswith("Hello,"), page.inner_text(".page-head h1"))
        check("en html lang", page.evaluate("document.documentElement.lang + '/' + document.documentElement.dir") == "en-US/ltr")
        page.screenshot(path=str(SHOTS / "en_dashboard.png"))

        page.click('.nav-item[data-path="/fin/vouchers"]')
        page.wait_for_selector("#btn-new-voucher", timeout=6000)
        page.wait_for_selector(".page tbody tr", timeout=6000)
        en_v = page.inner_text(".page")
        check("en vouchers page", "Journal Vouchers" in en_v or "Vouchers" in en_v, en_v[:100])
        check("en voucher status localized", "Posted" in en_v or "Draft" in en_v, en_v[:200])
        page.screenshot(path=str(SHOTS / "en_vouchers.png"))

        page.click('.nav-item[data-path="/fin/balance-sheet"]')
        page.wait_for_selector("#balance-banner", timeout=6000)
        check("en balance sheet", "Assets" in page.inner_text(".page") and ("balanced" in page.inner_text("#balance-banner").lower() or "=" in page.inner_text("#balance-banner")), page.inner_text("#balance-banner"))
        page.screenshot(path=str(SHOTS / "en_balance_sheet.png"))

        page.click('.nav-item[data-path="/system/tables"]')
        page.wait_for_selector("#tables-body tr", timeout=6000)
        check("en tables page", "data tables" in page.inner_text("#tables-count").lower() or "tables" in page.inner_text("#tables-count").lower(), page.inner_text("#tables-count"))

        switch_lang(page, "fr")
        page.wait_for_timeout(600)
        fr_nav = page.inner_text("#nav")
        check("fr html lang", page.evaluate("document.documentElement.lang") == "fr-FR")
        check("fr nav localized", "Comptabilité" in fr_nav or "Finance" in fr_nav or "Grand livre" in fr_nav or "Journal" in fr_nav or "Plan comptable" in fr_nav, fr_nav[:160])
        page.screenshot(path=str(SHOTS / "fr_tables.png"))

        switch_lang(page, "pt")
        page.wait_for_timeout(600)
        check("pt html lang", page.evaluate("document.documentElement.lang") == "pt-BR")
        pt_nav = page.inner_text("#nav").lower()
        check("pt nav localized", "financeiro" in pt_nav and ("plano de contas" in pt_nav or "comprovantes" in pt_nav or "lançamentos" in pt_nav), pt_nav[:160])

        switch_lang(page, "bn")
        page.wait_for_timeout(600)
        check("bn html lang", page.evaluate("document.documentElement.lang") == "bn-BD")
        bn_nav = page.inner_text("#nav")
        check("bn nav localized", any(0x0980 <= ord(c) <= 0x09FF for c in bn_nav), bn_nav[:80])

        switch_lang(page, "ur")
        page.wait_for_timeout(800)
        check("ur html dir=rtl", page.evaluate("document.documentElement.dir") == "rtl" and page.evaluate("document.documentElement.lang") == "ur-PK")
        ur_nav = page.inner_text("#nav")
        check("ur nav localized", any(0x0600 <= ord(c) <= 0x06FF for c in ur_nav), ur_nav[:80])
        box = page.locator(".sidebar").bounding_box()
        check("ur sidebar on right (RTL)", box is not None and box["x"] > 700, box)
        page.screenshot(path=str(SHOTS / "ur_tables_rtl.png"))

        page.click('.nav-item[data-path="/index"]')
        page.wait_for_selector("#stat-material", timeout=6000)
        page.screenshot(path=str(SHOTS / "ur_dashboard_rtl.png"))
        page.click('.nav-item[data-path="/fin/vouchers"]')
        page.wait_for_selector("#btn-new-voucher", timeout=6000)
        page.wait_for_selector(".page tbody tr", timeout=6000)
        check("ur vouchers page RTL", page.evaluate("document.documentElement.dir") == "rtl" and page.locator(".page tbody tr").count() > 0)
        page.screenshot(path=str(SHOTS / "ur_vouchers_rtl.png"))

        # 退出登录 → ur 登录页
        page.click("#logout-btn")
        page.wait_for_url("**/index.html", timeout=6000)
        page.wait_for_timeout(500)
        check("ur login after logout dir=rtl", page.evaluate("document.documentElement.dir") == "rtl" and page.inner_text(".brand-name") == "hede_ERP")
        check("logout cleared token", page.evaluate("sessionStorage.getItem('hede_ERP_access_token')") is None)
        page.screenshot(path=str(SHOTS / "ur_login.png"))

        # 未登录访问工作台被拦回
        page.goto(BASE + "/workspace.html", wait_until="domcontentloaded")
        page.wait_for_url("**/index.html", timeout=6000)
        check("unauthenticated workspace redirects to login", page.url.endswith("index.html"), page.url)

        # ==================== 9. 移动端 390px ====================
        print("== 9. 移动端 390px 响应式 ==")
        mctx = browser.new_context(viewport={"width": 390, "height": 844}, locale="zh-CN")
        mpage = mctx.new_page()
        attach_loggers(mpage, "mobile")
        mpage.goto(BASE + "/index.html", wait_until="networkidle")
        mpage.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        overflow = mpage.evaluate("document.documentElement.scrollWidth - window.innerWidth")
        check("mobile login no horizontal overflow", overflow <= 1, overflow)
        mpage.screenshot(path=str(SHOTS / "mobile_login.png"))
        login(mpage)
        m_overflow = mpage.evaluate("document.documentElement.scrollWidth - window.innerWidth")
        check("mobile dashboard no horizontal overflow", m_overflow <= 1, m_overflow)
        mpage.screenshot(path=str(SHOTS / "mobile_dashboard.png"))
        mpage.click('.nav-item[data-path="/fin/vouchers"]')
        mpage.wait_for_selector("#btn-new-voucher", timeout=6000)
        mpage.wait_for_selector(".page tbody tr", timeout=6000)
        m_overflow2 = mpage.evaluate("document.documentElement.scrollWidth - window.innerWidth")
        check("mobile vouchers no horizontal overflow", m_overflow2 <= 1, m_overflow2)
        mpage.screenshot(path=str(SHOTS / "mobile_vouchers.png"))
        mctx.close()

        browser.close()

    print()
    if ERRORS:
        print("== 浏览器错误 ==")
        for e in ERRORS[:20]:
            print("  " + e)
    check("no browser console/page/network errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
