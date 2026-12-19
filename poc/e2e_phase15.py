#!/usr/bin/env python3
"""hede_ERP Day 10 前端端到端：BOM 多版本设为当前 + 替代料弹窗（新增/删除）、
报表 Excel 导出下载、支付退款 + 对账汇总、物料专用接口字段权限联动、英文切换。

用法：python3 poc/e2e_phase15.py [截图输出目录]
"""
import json
import os
import pathlib
import sys
import time
import urllib.error
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
SUF = str(int(time.time()) % 100000)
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
        print("  FAIL ", name, str(detail)[:260])


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and all(code not in m.text for code in ["status of 400", "status of 403", "status of 401"]):
            ERRORS.append(f"console {m.text}")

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
    page.wait_for_timeout(400)
    page.evaluate("window.scrollTo(0, 0)")
    page.wait_for_timeout(150)


def confirm_ok(page):
    page.wait_for_selector("#modal-confirm-ok")
    page.click("#modal-confirm-ok")


def api_call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    with urllib.request.urlopen(req) as r:
        return json.loads(r.read().decode())


def login_token(username, tenant="000000", password="admin123"):
    c = api_call("/auth/code")["data"]
    return api_call("/auth/login", "POST", {"tenantId": tenant, "username": username, "password": password, "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]


def reset_lang(username="admin"):
    try:
        c = api_call("/auth/code")["data"]
        tok = api_call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
        api_call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
    except Exception:
        pass


def main():
    reset_lang()
    admin_tok = login_token("admin")
    buyer_tok = login_token("buyer")
    # ---- 预置：两个 BOM 版本 / 一张报表 / 一张支付订单 / 字段权限 ----
    b1 = api_call("/api/v1/erp/prd/boms", "POST", {"bomName": "UI-BOM-V1-" + SUF, "parentMaterialId": "241", "bomVersion": "UIV1-" + SUF, "bomType": "MBOM", "sourceType": "SELF",
                                                    "lines": [{"childMaterialId": "242", "quantityPerParent": "1", "lossRate": "0", "sourceType": "SELF"}]}, admin_tok)["data"]["bom_id"]
    b2 = api_call("/api/v1/erp/prd/boms", "POST", {"bomName": "UI-BOM-V2-" + SUF, "parentMaterialId": "241", "bomVersion": "UIV2-" + SUF, "bomType": "MBOM", "sourceType": "SELF",
                                                    "lines": [{"childMaterialId": "243", "quantityPerParent": "2", "lossRate": "0", "sourceType": "SELF"}]}, admin_tok)["data"]["bom_id"]
    rpt_code = "UI-RPT-" + SUF
    rpt_id = api_call("/api/v1/erp/rpt/definitions", "POST", {"code": rpt_code, "name": "UI报表导出", "kind": "SQL", "draftJson": "SELECT invoice_no, client_name FROM so_invoice WHERE status <> 'CANCELLED' ORDER BY invoice_id LIMIT 3"}, admin_tok)["data"]["report_id"]
    pay_content = "UI-PAY-" + SUF
    pay_created = api_call("/api/v1/erp/pay/orders", "POST", {"bizType": "ORDER", "totalAmount": "88", "actualAmount": "88", "orderContent": pay_content, "payType": "MOCK"}, admin_tok)["data"]
    pay_id = pay_created["order_id"]
    pay_no = pay_created["order_number"]
    # 清理历史残留的同名规则，避免唯一约束冲突
    existing_fp = api_call("/api/v1/system/field-perms?page=1&pageSize=50&keyword=standard_cost", token=admin_tok)["data"]["items"]
    for item in existing_fp:
        if item.get("role_key") == "buyer" and item.get("table_name") == "bd_material" and item.get("field_name") == "standard_cost":
            api_call(f"/api/v1/system/field-perms/{item['perm_id']}", "DELETE", token=admin_tok)
    fp = api_call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "standard_cost", "permType": "HIDDEN", "remark": "UI-T15"}, admin_tok)["data"]["perm_id"]

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN", accept_downloads=True)
        page = ctx.new_page()
        attach(page)
        login(page, "admin")

        # ==================== BOM 多版本 + 替代料 ====================
        print("== BOM 多版本生效 / 替代料 ==")
        nav(page, "/prd/bom-manage", "#doc-new-btn")
        page.fill("#doc-search", "UI-BOM")
        page.click("#doc-search-btn")
        page.wait_for_timeout(600)
        page.wait_for_selector(f'.page tbody tr:has-text("UI-BOM-V2-{SUF}")', timeout=6000)
        v2row = page.locator(f'.page tbody tr:has-text("UI-BOM-V2-{SUF}")').first.inner_text()
        check("BOM page lists V2 with is_current flag 否 & activate action", "否" in v2row and "设为当前版本" in v2row, v2row[:180])
        page.locator(f'.page tbody tr:has-text("UI-BOM-V2-{SUF}") [data-row-action="activate"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(700)
        v2row = page.locator(f'.page tbody tr:has-text("UI-BOM-V2-{SUF}")').first.inner_text()
        v1row = page.locator(f'.page tbody tr:has-text("UI-BOM-V1-{SUF}")').first.inner_text()
        check("after activate: V2 shows 是 & activate button hidden; V1 still 否 with button", "是" in v2row and "设为当前版本" not in v2row and "否" in v1row and "设为当前版本" in v1row, (v2row[:120], v1row[:120]))

        page.locator(f'.page tbody tr:has-text("UI-BOM-V2-{SUF}") [data-row-action="alternatives"]').first.click()
        page.wait_for_selector("#alt-add", timeout=6000)
        page.wait_for_function("document.querySelectorAll('#alt-detail option').length > 1", timeout=6000)
        detail_val = page.evaluate("() => { const opts = Array.from(document.querySelectorAll('#alt-detail option')).filter(o => o.value); return opts.length ? opts[0].value : ''; }")
        page.select_option("#alt-detail", detail_val)
        page.select_option("#alt-material", "242")
        page.fill("#alt-qty", "1")
        page.fill("#alt-remark", "UI替代")
        page.click("#alt-add")
        page.wait_for_timeout(900)
        page.wait_for_selector('#modal-root .modal-body:has-text("UI替代")', timeout=7000)
        check("BOM alternative added & listed in modal", page.locator('#modal-root [data-alt-del]').count() >= 1, page.inner_text("#modal-root")[:180])
        page.screenshot(path=str(SHOTS / "zh_bom_alternatives.png"))
        page.locator("#modal-root [data-alt-del]").first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(900)
        check("BOM alternative deleted (no delete buttons in reopened modal)", page.locator('#modal-root [data-alt-del]').count() == 0, page.inner_text("#modal-root")[:140])
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 报表 Excel 导出 ====================
        print("== 报表 Excel 导出 ==")
        nav(page, "/system/reports", "#rpt-new-btn")
        page.fill("#rpt-search", rpt_code)
        page.click("#rpt-search-btn")
        page.wait_for_timeout(700)
        page.wait_for_selector(f'.page tbody tr:has-text("{rpt_code}")', timeout=6000)
        page.locator(f'.page tbody tr:has-text("{rpt_code}") [data-act="run"]').first.click()
        page.wait_for_selector("#rpt-export-excel", timeout=7000)
        check("report result modal has export Excel button", "导出 Excel" in page.inner_text("#modal-root"), page.inner_text("#modal-root")[:120])
        with page.expect_download(timeout=8000) as dl_info:
            page.click("#rpt-export-excel")
        download = dl_info.value
        xls_path = SHOTS / ("dl_" + rpt_code + ".xls")
        download.save_as(str(xls_path))
        xls = pathlib.Path(xls_path).read_bytes().decode("utf-8", errors="ignore")
        check("Excel export downloads .xls workbook with header & invoice rows", (download.suggested_filename or "").endswith(".xls") and "<Workbook" in xls and ">invoice_no<" in xls and ">FP" in xls, xls[:120])
        try:
            xls_path.unlink()
        except Exception:
            pass
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 支付退款 + 对账汇总 ====================
        print("== 支付退款 / 对账汇总 ==")
        nav(page, "/system/pay-orders", "#doc-new-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{pay_no}")', timeout=6000)
        prow = page.locator(f'.page tbody tr:has-text("{pay_no}")').first
        prow.locator('[data-action="pay"]').click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector(f'.page tbody tr:has-text("{pay_no}") .tag:has-text("已支付")', timeout=7000)
        page.locator(f'.page tbody tr:has-text("{pay_no}") [data-action="refund"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector(f'.page tbody tr:has-text("{pay_no}") .tag:has-text("已退款")', timeout=7000)
        check("pay order paid then refunded -> tag 已退款 & refund action hidden", page.locator(f'.page tbody tr:has-text("{pay_no}") [data-action="refund"]').count() == 0, page.locator(f'.page tbody tr:has-text("{pay_no}")').first.inner_text()[:160])
        page.click("#pay-summary-btn")
        page.wait_for_selector("#pay-summary-panel", timeout=6000)
        stext = page.inner_text("#pay-summary-panel")
        check("pay summary modal shows statuses incl 已退款 and total row", "已退款" in stext and "合计" in stext and "¥" in stext, stext[:200])
        page.screenshot(path=str(SHOTS / "zh_pay_refund.png"))
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 物料专用接口字段权限联动 ====================
        print("== 物料专用接口字段权限 ==")
        a_mat = api_call("/api/v1/erp/bd/material/1", token=admin_tok)["data"]
        b_mat = api_call("/api/v1/erp/bd/material/1", token=buyer_tok)["data"]
        check("material API hides standardCost for buyer with HIDDEN rule; admin still sees it", "standardCost" in a_mat and "standardCost" not in b_mat and "materialName" in b_mat, (list(a_mat.keys())[:8], list(b_mat.keys())[:8]))

        # ==================== 英文切换 ====================
        print("== 英文切换 ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        nav(page, "/prd/bom-manage", "#doc-new-btn")
        page.fill("#doc-search", "UI-BOM")
        page.click("#doc-search-btn")
        page.wait_for_timeout(600)
        en_bom = page.inner_text(".page")
        check("en BOM page localized (Current Version / Substitutes / Set Current Version)", all(x in en_bom for x in ["Current Version", "Substitutes", "Set Current Version"]), en_bom[:220])
        page.screenshot(path=str(SHOTS / "en_bom_manage.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()
        browser.close()

    # 清理 API 测试数据
    try:
        api_call(f"/api/v1/system/field-perms/{fp}", "DELETE", token=admin_tok)
        api_call(f"/api/v1/erp/prd/boms/{b1}", "DELETE", token=admin_tok)
        api_call(f"/api/v1/erp/prd/boms/{b2}", "DELETE", token=admin_tok)
        api_call(f"/api/v1/erp/rpt/definitions/{rpt_id}", "DELETE", token=admin_tok)
    except Exception:
        pass

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
