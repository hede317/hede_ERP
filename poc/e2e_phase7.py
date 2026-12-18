#!/usr/bin/env python3
"""hede_ERP Wave 1-3 销售完整版前端端到端：报价单/销售合同/价格表/信用额度/销售退货/销售发票核销页面与操作、角色裁剪、英文与 RTL。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~012）、前端 127.0.0.1:8100（dist）。
用法：python3 poc/e2e_phase7.py [截图输出目录]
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
TODAY = time.strftime("%Y%m%d", time.gmtime())
PL_CODE = "UI-PL-" + time.strftime("%H%M%S")
SO_REF = str(int(time.time()) % 1000000)
SO_REF2 = str(int(SO_REF) + 7919)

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
        print("  FAIL ", name, str(detail)[:280])


def attach(page, tag):
    page.on("pageerror", lambda e: ERRORS.append(f"[{tag}] pageerror {e}"))

    def on_console(m):
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text:
            ERRORS.append(f"[{tag}] console {m.text}")

    page.on("console", on_console)


def wait_toast(page, text, timeout=7000):
    page.wait_for_function(
        "(t) => { const el = document.getElementById('toast'); return el && el.textContent.includes(t) && el.classList.contains('show'); }",
        arg=text, timeout=timeout,
    )


def login(page, username, password="admin123"):
    page.goto(BASE + "/index.html", wait_until="networkidle")
    page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
    page.fill("#username", username)
    page.fill("#password", password)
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


def close_modal(page):
    page.wait_for_selector(".modal .modal-close")
    page.click(".modal .modal-close")
    page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=5000)


def reset_lang(users=("admin", "finance", "keeper")):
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


def main():
    reset_lang()
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "finance")
        login(page, "finance")
        fin_nav = page.inner_text("#nav")
        check("finance nav has all sales pages", all(x in fin_nav for x in ["销售报价单", "销售合同", "价格表", "信用额度", "销售退货", "销售发票核销"]), fin_nav[:200])

        print("== 销售报价单 ==")
        nav(page, "/so/quotation", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.select_option('.doc-field[data-col="client_id"]', index=1)
        page.fill('.doc-field[data-col="sales_rep_name"]', "UI销售")
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="quantity"]').fill("4")
        row.locator('.doc-line-field[data-col="unit_price"]').fill("50")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        first = page.locator(".page tbody tr").first.inner_text()
        check("quotation created at top (SQ no, draft, net 200)", ("SQ" + TODAY) in first and "草稿" in first and "200" in first, first[:160])
        qno = first.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="send"]' % qno).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已发送")' % qno, timeout=7000)
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="accept"]' % qno).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已接受")' % qno, timeout=7000)
        check("quotation sent then accepted", True)
        page.screenshot(path=str(SHOTS / "zh_quotation_list.png"))

        print("== 销售合同 ==")
        nav(page, "/so/contract", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="contract_name"]', "UI销售合同")
        page.select_option('.doc-field[data-col="client_id"]', index=1)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="quantity"]').fill("2")
        row.locator('.doc-line-field[data-col="unit_price"]').fill("100")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        sc_row = page.locator(".page tbody tr").first.inner_text()
        check("sales contract created at top (SC no, total 200)", ("SC" + TODAY) in sc_row and "UI销售合同" in sc_row and "200" in sc_row, sc_row[:160])
        scno = sc_row.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="activate"]' % scno).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("生效中")' % scno, timeout=7000)
        check("sales contract activated", True)

        print("== 价格表 ==")
        nav(page, "/so/price-list", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="list_code"]', PL_CODE)
        page.fill('.doc-field[data-col="list_name"]', "UI价格表")
        page.select_option('.doc-field[data-col="client_id"]', index=1)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="unit_price"]').fill("88")
        row.locator('.doc-line-field[data-col="min_qty"]').fill("1")
        row.locator('.doc-line-field[data-col="max_qty"]').fill("10")
        row.locator('.doc-line-field[data-col="discount_rate"]').fill("5")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        pl_row = page.locator('.page tbody tr:has-text("%s")' % PL_CODE).first.inner_text()
        check("price list created with manual code", "UI价格表" in pl_row and "GENERAL" in pl_row and PL_CODE in pl_row, pl_row[:160])
        page.locator('.page tbody tr:has-text("%s") [data-act="detail"]' % PL_CODE).first.click()
        page.wait_for_selector(".modal .detail-grid")
        pl_detail = page.inner_text(".modal")
        check("price list detail shows material name & tier price", "88" in pl_detail and "10" in pl_detail and "数量" in pl_detail, pl_detail[:200])
        close_modal(page)
        page.screenshot(path=str(SHOTS / "zh_pricelist_list.png"))

        print("== 信用额度 ==")
        nav(page, "/so/credit", "#crd-new-btn")
        page.click("#crd-new-btn")
        page.wait_for_selector("#crd-save")
        page.select_option("#crd-client", index=1)
        page.fill("#crd-amount", "5000")
        page.fill("#crd-so", SO_REF)
        page.click("#crd-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        cr_row = page.locator(".page tbody tr").first.inner_text()
        check("credit created frozen (5,000, 已冻结)", "5,000" in cr_row and "已冻结" in cr_row, cr_row[:160])
        page.locator('.page tbody tr:has-text("5,000") [data-act="use"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("5,000") .tag:has-text("已使用")', timeout=7000)
        check("credit used (USED)", True)
        page.click("#crd-new-btn")
        page.wait_for_selector("#crd-save")
        page.select_option("#crd-client", index=1)
        page.fill("#crd-amount", "900")
        page.fill("#crd-so", SO_REF2)
        page.click("#crd-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        page.locator('.page tbody tr:has-text("900") [data-act="release"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("900") .tag:has-text("已释放")', timeout=7000)
        check("credit released (RELEASED)", True)
        page.screenshot(path=str(SHOTS / "zh_credit_list.png"))

        print("== 销售退货 ==")
        nav(page, "/so/return", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.select_option('.doc-field[data-col="client_id"]', index=1)
        page.select_option('.doc-field[data-col="warehouse_id"]', index=1)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="return_quantity"]').fill("2")
        row.locator('.doc-line-field[data-col="unit_price"]').fill("80")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        sr_row = page.locator(".page tbody tr").first.inner_text()
        check("sales return created at top (SRT no, 160)", ("SRT" + TODAY) in sr_row and "160" in sr_row, sr_row[:160])
        srno = sr_row.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="confirm"]' % srno).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已确认")' % srno, timeout=7000)
        check("sales return confirmed", True)

        print("== 销售发票核销 ==")
        nav(page, "/so/invoice-manage", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.select_option('.doc-field[data-col="client_id"]', index=1)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="quantity"]').fill("3")
        row.locator('.doc-line-field[data-col="unit_price"]').fill("100")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        si_row = page.locator(".page tbody tr").first.inner_text()
        check("sales invoice created at top (SIV no, total 339)", ("SIV" + TODAY) in si_row and "339" in si_row, si_row[:180])
        sino = si_row.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="verify"]' % sino).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已核销")' % sino, timeout=7000)
        check("sales invoice verified", True)
        page.screenshot(path=str(SHOTS / "zh_sales_invoice_list.png"))

        print("== 英文 / 乌尔都语 RTL ==")
        nav(page, "/so/quotation", "#doc-new-btn")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1100)
        en_text = page.inner_text(".page")
        check("en quotation page localized", "Sales Quotations" in en_text and "New Quotation" in page.inner_text(".page-head"), en_text[:140])
        page.screenshot(path=str(SHOTS / "en_quotation.png"))
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1100)
        box = page.locator(".sidebar").bounding_box()
        check("ur quotation page RTL", page.evaluate("document.documentElement.dir") == "rtl" and box["x"] > 700, box)
        page.screenshot(path=str(SHOTS / "ur_quotation_rtl.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()

        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "keeper")
        login(page, "keeper")
        keeper_nav = page.inner_text("#nav")
        check("keeper nav has 销售退货 but not 销售报价单", "销售退货" in keeper_nav and "销售报价单" not in keeper_nav, keeper_nav[:160])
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
