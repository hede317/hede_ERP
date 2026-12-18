#!/usr/bin/env python3
"""hede_ERP Wave 1 采购单据 + 仓储单据前端端到端：合同/发票/评价/其他入库/调拨/盘点/预警/批次页面与操作、角色裁剪、英文与 RTL。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~011）、前端 127.0.0.1:8100（dist）。
用法：python3 poc/e2e_phase6.py [截图输出目录]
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


def login(page, username="admin", password="admin123"):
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


def reset_lang(users=("admin", "buyer", "keeper")):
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

        # ---------------- buyer：采购合同 / 发票 / 评价 ----------------
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "buyer")
        login(page, "buyer", "admin123")
        buyer_nav = page.inner_text("#nav")
        check("buyer nav has 采购合同/采购发票/供应商评价 and no 其他入库", "采购合同" in buyer_nav and "采购发票" in buyer_nav and "供应商评价" in buyer_nav and "其他入库" not in buyer_nav, buyer_nav[:160])

        print("== 采购合同页 ==")
        nav(page, "/pu/contract", "#doc-new-btn")
        page.screenshot(path=str(SHOTS / "zh_contract_list.png"))
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="contract_name"]', "UI采购合同")
        page.select_option('.doc-field[data-col="vendor_id"]', index=1)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="quantity"]').fill("2")
        row.locator('.doc-line-field[data-col="unit_price"]').fill("15")
        page.screenshot(path=str(SHOTS / "zh_contract_editor.png"))
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        first = page.locator(".page tbody tr").first.inner_text()
        check("contract created at top (PUC no, draft, 30.00)", ("PUC" + TODAY) in first and "草稿" in first and "UI采购合同" in first and "30" in first, first[:160])
        contract_no = first.split("\t")[0].strip()
        row = page.locator('.page tbody tr:has-text("%s")' % contract_no)
        row.locator('[data-act="action"][data-action="activate"]').click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("生效中")' % contract_no, timeout=7000)
        active_actions = page.locator('.page tbody tr:has-text("%s") .actions-cell' % contract_no).inner_text()
        check("contract activated; edit/delete hidden when ACTIVE", "编辑" not in active_actions and "删除" not in active_actions and "完成" in active_actions, active_actions[:120])
        page.screenshot(path=str(SHOTS / "zh_contract_list.png"))
        row = page.locator('.page tbody tr:has-text("%s")' % contract_no)
        row.locator('[data-act="detail"]').click()
        page.wait_for_selector(".modal .detail-grid")
        modal_text = page.inner_text(".modal")
        check("contract detail shows vendor, lines & amount 30", "UI采购合同" in modal_text and "30" in modal_text and "数量" in modal_text, modal_text[:180])
        page.screenshot(path=str(SHOTS / "zh_contract_detail.png"))
        close_modal(page)

        print("== 采购发票页 ==")
        nav(page, "/pu/invoice", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="supplier_invoice_no"]', "UI-INV-001")
        page.select_option('.doc-field[data-col="vendor_id"]', index=1)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="quantity"]').fill("2")
        row.locator('.doc-line-field[data-col="unit_price"]').fill("100")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        inv_row = page.locator('.page tbody tr:has-text("UI-INV-001")').first.inner_text()
        check("invoice created with tax 26 & total 226", ("PIV" + TODAY) in inv_row and "226" in inv_row, inv_row[:180])

        print("== 供应商评价页 ==")
        nav(page, "/pu/evaluation", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.select_option('.doc-field[data-col="vendor_id"]', index=1)
        page.fill('.doc-field[data-col="eval_period"]', "UI-2026-11-" + str(int(time.time()) % 100000))
        page.fill('.doc-field[data-col="total_score"]', "90")
        page.fill('.doc-field[data-col="eval_level"]', "A")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        ev_row = page.locator('.page tbody tr:has-text("UI-2026-11")').first.inner_text()
        check("evaluation created & listed", "90" in ev_row and "A" in ev_row, ev_row[:160])
        page.screenshot(path=str(SHOTS / "zh_evaluation_list.png"))

        print("== 英文切换 ==")
        nav(page, "/pu/contract", "#doc-new-btn")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1100)
        en_text = page.inner_text(".page")
        check("en contract page localized", "Purchase Contracts" in en_text and "New Contract" in en_text or "New Contract" in page.inner_text(".page-head"), en_text[:140])
        page.screenshot(path=str(SHOTS / "en_contract.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(900)
        ctx.close()

        # ---------------- keeper：仓储单据 ----------------
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "keeper")
        login(page, "keeper", "admin123")
        keeper_nav = page.inner_text("#nav")
        check("keeper nav has 其他入库/调拨/盘点/预警/批次 and no 采购合同", all(x in keeper_nav for x in ["其他入库", "其他出库", "库存调拨", "库存盘点", "库存预警", "批次管理"]) and "采购合同" not in keeper_nav, keeper_nav[:200])

        print("== 其他入库页 ==")
        nav(page, "/wm/misc_recpt", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.select_option('.doc-field[data-col="warehouse_id"]', index=1)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="quantity"]').fill("5")
        row.locator('.doc-line-field[data-col="unit_price"]').fill("2")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        mr_row = page.locator(".page tbody tr").first.inner_text()
        check("misc recpt created at top (MR no, draft)", ("MR" + TODAY) in mr_row and "草稿" in mr_row, mr_row[:160])
        mr_no = mr_row.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="confirm"]' % mr_no).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已入库")' % mr_no, timeout=7000)
        check("misc recpt confirmed (stock posted)", True)
        page.screenshot(path=str(SHOTS / "zh_misc_recpt_list.png"))

        print("== 调拨页 ==")
        nav(page, "/wm/transfer", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.select_option('.doc-field[data-col="from_warehouse_id"]', index=1)
        page.select_option('.doc-field[data-col="to_warehouse_id"]', index=2)
        row = page.locator("#doc-lines-body tr").nth(0)
        row.locator('.doc-line-field[data-col="material_id"]').select_option(index=1)
        row.locator('.doc-line-field[data-col="quantity"]').fill("1")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        tr_row = page.locator(".page tbody tr").first.inner_text()
        check("transfer created at top (TR no, draft)", ("TR" + TODAY) in tr_row and "草稿" in tr_row, tr_row[:160])
        tr_no = tr_row.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="execute"]' % tr_no).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已执行")' % tr_no, timeout=7000)
        check("transfer executed", True)

        print("== 盘点页 ==")
        nav(page, "/wm/count", "#cnt-new-btn")
        page.click("#cnt-new-btn")
        page.wait_for_selector("#cnt-save")
        page.fill("#cnt-name", "UI盘点计划")
        page.select_option("#cnt-wh", index=1)
        page.click("#cnt-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        cnt_row = page.locator(".page tbody tr").first.inner_text()
        check("count plan created at top (ST no, draft)", ("ST" + TODAY) in cnt_row and "草稿" in cnt_row and "UI盘点计划" in cnt_row, cnt_row[:160])
        page.locator(".page tbody tr").first.locator('[data-act="detail"]').click()
        page.wait_for_selector("#cnt-load")
        page.click("#cnt-load")
        wait_toast(page, "操作成功")
        page.wait_for_timeout(1000)
        page.wait_for_selector(".cnt-actual", timeout=8000)
        line_count = page.locator(".cnt-actual").count()
        check("count load generated editable actual-qty lines", line_count > 0, line_count)
        first_input = page.locator(".cnt-actual").first
        book_val = float(first_input.input_value())
        first_input.fill(str(book_val + 1))
        page.screenshot(path=str(SHOTS / "zh_count_detail.png"))
        page.click("#cnt-save-lines")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(1000)
        page.wait_for_selector("#cnt-post", timeout=8000)
        page.click("#cnt-post")
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(1000)
        page.wait_for_selector('.page tbody tr:has-text("UI盘点计划") .tag:has-text("已过账")', timeout=8000)
        check("count saved actuals and posted (COMPLETED)", True)

        print("== 预警与批次页 ==")
        nav(page, "/wm/alert", "#alt-new-btn")
        page.click("#alt-new-btn")
        page.wait_for_selector("#alt-save")
        page.select_option("#alt-material", index=1)
        page.select_option("#alt-wh", index=1)
        page.fill("#alt-safety", "100")
        page.click("#alt-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        alt_text = page.locator(".page tbody tr").first.inner_text()
        check("alert created with current stock & unhandled", "100" in alt_text and "否" in alt_text, alt_text[:160])
        page.locator('.page tbody tr:has-text("100") [data-act="handle"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("100") .tag:has-text("是")', timeout=7000)
        check("alert handled (handled flag yes)", True)
        page.screenshot(path=str(SHOTS / "zh_alert_list.png"))

        nav(page, "/wm/batch", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        batch_code = "UI-BATCH-" + str(int(time.time()) % 1000000)
        page.fill('.doc-field[data-col="batch_code"]', batch_code)
        page.select_option('.doc-field[data-col="material_id"]', index=1)
        page.select_option('.doc-field[data-col="warehouse_id"]', index=1)
        page.fill('.doc-field[data-col="quantity"]', "10")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        bt_row = page.locator('.page tbody tr:has-text("%s")' % batch_code).first.inner_text()
        check("batch created & listed", batch_code in bt_row and "10" in bt_row, bt_row[:160])

        print("== 乌尔都语 RTL ==")
        nav(page, "/wm/count", "#cnt-new-btn")
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1100)
        box = page.locator(".sidebar").bounding_box()
        check("ur count page RTL", page.evaluate("document.documentElement.dir") == "rtl" and box["x"] > 700, box)
        page.screenshot(path=str(SHOTS / "ur_count_rtl.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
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
