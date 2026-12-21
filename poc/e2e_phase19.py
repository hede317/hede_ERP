#!/usr/bin/env python3
"""hede_ERP Day 17 / Batch B-2 前端端到端（erp/wm 仓储第二批 6 个页面）：
盘点计划（新建/生成账面/录入实盘/提交审批）、库存对账（执行全量校验/详情）、
库存估值（筛选/详情/导出）、退料管理（从真实生产发料创建退料/详情）、
上料交接（新建/详情）、追溯审计（发起审计/查看报告），以及英文与 RTL 切换。

用法：python3 poc/e2e_phase19.py [截图输出目录]
"""
import json
import os
import pathlib
import subprocess
import sys
import time
import urllib.error
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
SUF = str(int(time.time()) % 100000)
M_ID = "9900000901"
M_CODE = "UI19MAT-" + SUF
ST_ID = "9900000911"
ISSUE_ID = "9900000931"
TX_ID = "9900000921"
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


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=20)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:200])
    return proc.stdout.strip()


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and all(code not in m.text for code in ["status of 400", "status of 403", "status of 401"]):
            ERRORS.append(f"console {m.text}")

    page.on("console", on_console)


def wait_toast(page, text, timeout=9000):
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
    page.wait_for_selector(wait_selector, timeout=9000)
    page.wait_for_timeout(550)
    page.evaluate("window.scrollTo(0, 0)")
    page.wait_for_timeout(150)


def close_modals(page):
    for _ in range(4):
        loc = page.locator(".modal .modal-close")
        if loc.count() == 0:
            break
        try:
            loc.last.click(timeout=2000)
        except Exception:
            break
        page.wait_for_timeout(350)


def confirm_ok(page):
    page.wait_for_selector("#modal-confirm-ok")
    page.click("#modal-confirm-ok")


def api_call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return json.loads(raw)
        except Exception:
            return {"raw": raw}


def login_token(username, tenant="000000", password="admin123"):
    c = api_call("/auth/code")["data"]
    return api_call("/auth/login", "POST", {"tenantId": tenant, "username": username, "password": password, "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]


def cleanup_fixture(wh_id, area_id, locs):
    psql(
        f"DELETE FROM wm_material_return_line WHERE return_id IN (SELECT return_id FROM wm_material_return WHERE warehouse_id = {wh_id});"
        f"DELETE FROM wm_material_return WHERE warehouse_id = {wh_id};"
        f"DELETE FROM wm_stock_reconciliation WHERE recon_code LIKE 'REC%';"
        "DELETE FROM wm_stock_reconciliation_run WHERE tenant_id = '000000';"
        "DELETE FROM wm_stock_alert_run WHERE tenant_id = '000000';"
        f"DELETE FROM wm_stock_taking_audit WHERE plan_id IN (SELECT plan_id FROM wm_stock_taking_plan WHERE warehouse_id = {wh_id});"
        f"DELETE FROM wm_stock_taking_line WHERE plan_id IN (SELECT plan_id FROM wm_stock_taking_plan WHERE warehouse_id = {wh_id});"
        f"DELETE FROM wm_stock_taking_plan WHERE warehouse_id = {wh_id};"
        f"DELETE FROM wm_material_handover_line WHERE handover_id IN (SELECT handover_id FROM wm_material_handover WHERE warehouse_id = {wh_id});"
        f"DELETE FROM wm_material_handover WHERE warehouse_id = {wh_id};"
        "DELETE FROM wm_trace_audit_run WHERE tenant_id = '000000';"
        f"DELETE FROM wm_material_stock_tx WHERE material_stock_id = {ST_ID} OR tx_id = {TX_ID};"
        f"DELETE FROM wm_material_stock WHERE stock_id = {ST_ID};"
        f"DELETE FROM wm_production_issue WHERE issue_id = {ISSUE_ID};"
        f"DELETE FROM bd_material WHERE material_id = {M_ID};"
    )


def main():
    admin_tok = login_token("admin")
    # 预置夹具：仓/区/库位 + 物料 + 库存 + 生产发料事实
    wh_res = api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "UI19仓-" + SUF}, admin_tok)
    wh = wh_res.get("data") or {}
    wh_id = str(wh.get("warehouse_id") or "")
    wh_code = wh.get("warehouse_code") or ""
    ar_res = api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "UI19A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok)
    area = ar_res.get("data") or {}
    area_id = str(area.get("area_id") or "")
    area_code = area.get("area_code") or ""
    locs = []
    for name, ltype in [("UI19L1", None), ("UI19L2", None), ("UI19隔离", "QUARANTINE")]:
        body = {"areaId": area_id, "locationName": name, "enableFlag": 1}
        if ltype:
            body["locationType"] = ltype
        r = api_call("/api/v1/erp/wm/storagelocation", "POST", body, admin_tok)
        locs.append(r.get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    check("setup warehouse/area/locations", bool(wh_id and area_id and loc1.get("location_id") and loc2.get("location_id")), (wh_id, area_id))
    psql(
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES ({M_ID}, '{M_CODE}', 'UI19测试物料', 'UI19SPEC', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, create_time, del_flag) VALUES ({ST_ID}, '000000', {M_ID}, '{M_CODE}', 'UI19测试物料', 'UI19SPEC', '26', '件', {wh_id}, '{wh_code}', 'UI19仓', {area_id}, '{area_code}', 'UI19A区', {loc1.get('location_id')}, '{loc1.get('location_code')}', 'UI19L1', 10, 0, 10, 100, 0, 1, 1, now(), '0');"
        f"INSERT INTO wm_production_issue (issue_id, issue_code, wo_no, warehouse_id, warehouse_code, warehouse_name, issue_date, status, tenant_id, del_flag, create_time) VALUES ({ISSUE_ID}, 'PI-UI19-{SUF}', 'WO-UI19-{SUF}', {wh_id}, '{wh_code}', 'UI19仓', now(), 'COMPLETED', '000000', '0', now());"
        f"INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, location_id, location_code, location_name, source_doc_type, source_doc_id, source_doc_line_id, material_stock_id, tx_flag, tx_quantity, tracking_version, tx_date, erp_date, unit_cost, tx_amount, tenant_id, create_time, del_flag) VALUES ({TX_ID}, 'PRODUCTION_ISSUE', {M_ID}, '{M_CODE}', 'UI19测试物料', 'UI19SPEC', '26', '件', {wh_id}, '{wh_code}', 'UI19仓', {loc1.get('location_id')}, '{loc1.get('location_code')}', 'UI19L1', 'WM_PRODUCTION_ISSUE', {ISSUE_ID}, 1, {ST_ID}, -1, 5.000000, 1, now(), now(), 10, 50, '000000', now(), '0');"
    )
    check("setup material/stock/production issue fixture", psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id={ST_ID}") == "1")

    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=CHROME, headless=True)
            ctx = browser.new_context(viewport={"width": 1440, "height": 950})
            page = ctx.new_page()
            attach(page)
            login(page, "admin")

            # ==================== 盘点计划 ====================
            print("== 盘点计划 ==")
            nav(page, "/wm/stocktaking", "#sp-new-btn")
            check("stocktaking page title localized", "盘点计划" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#sp-new-btn")
            page.wait_for_selector("#sp2-save", timeout=6000)
            page.fill("#sp2-name", "UI19盘点-" + SUF)
            page.select_option("#sp2-wh", wh_id)
            page.fill("#sp2-flow", "5")
            page.click("#sp2-save")
            wait_toast(page, "保存成功")
            page.wait_for_timeout(700)
            row = page.locator(f'.page tbody tr:has-text("UI19盘点-{SUF}")').first
            check("plan created & listed DRAFT", row.count() == 1 and "DRAFT" in row.inner_text(), row.inner_text()[:120] if row.count() else "missing")
            row.locator('[data-act="generate"]').click()
            wait_toast(page, "保存成功")
            page.wait_for_timeout(800)
            row = page.locator(f'.page tbody tr:has-text("UI19盘点-{SUF}")').first
            check("generate lines -> GENERATED with 0/1 counted", "GENERATED" in row.inner_text() and "0 / 1" in row.inner_text(), row.inner_text()[:140])
            row.locator('[data-act="detail"]').click()
            page.wait_for_selector(".sp-actual", timeout=7000)
            modal_text = page.inner_text(".modal")
            check("plan detail shows line book qty 10", M_CODE in modal_text and "10" in modal_text, modal_text[:160])
            page.fill(".sp-actual", "12")
            page.click("#sp2d-save")
            wait_toast(page, "保存成功")
            page.wait_for_timeout(800)
            page.wait_for_selector(".sp-actual", timeout=7000)
            check("saved actual 12 & detail reopened with diff 2", page.input_value(".sp-actual") == "12" and "2" in page.inner_text(".modal"), page.input_value(".sp-actual"))
            close_modals(page)
            close_modals(page)
            page.wait_for_timeout(500)
            row = page.locator(f'.page tbody tr:has-text("UI19盘点-{SUF}")').first
            check("list shows counted 1 / 1", "1 / 1" in row.inner_text(), row.inner_text()[:120])
            row.locator('[data-act="submit"]').click()
            page.wait_for_selector("#sp2s-run", timeout=6000)
            page.click("#sp2s-run")
            wait_toast(page, "保存成功")
            page.wait_for_timeout(900)
            row = page.locator(f'.page tbody tr:has-text("UI19盘点-{SUF}")').first
            check("submit with flow -> COMPLETED", "COMPLETED" in row.inner_text(), row.inner_text()[:140])
            check("stock adjusted to 12 by submit", psql(f"SELECT (stock_quantity = 12)::text FROM wm_material_stock WHERE stock_id={ST_ID}") == "true", psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={ST_ID}"))
            page.screenshot(path=str(SHOTS / "zh_wm_stocktaking.png"))

            # ==================== 库存对账 ====================
            print("== 库存对账 ==")
            nav(page, "/wm/reconciliation", "#rc-run-btn")
            check("reconciliation page title localized", "库存对账" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#rc-run-btn")
            wait_toast(page, "校验完成")
            page.wait_for_timeout(900)
            check("latest run panel shows recon code", "REC" in page.inner_text(".page"), page.inner_text(".page")[:160])
            rc_rows = page.locator(".page tbody tr").count()
            check("reconciliation list has rows", rc_rows >= 1, rc_rows)
            page.locator(".page tbody tr [data-act='detail']").first.click()
            page.wait_for_selector(".modal", timeout=6000)
            check("reconciliation detail modal opens", "材料" in page.inner_text(".modal") or "物料" in page.inner_text(".modal") or "差异" in page.inner_text(".modal"), page.inner_text(".modal")[:120])
            page.screenshot(path=str(SHOTS / "zh_wm_reconciliation.png"))
            close_modals(page)

            # ==================== 库存估值 ====================
            print("== 库存估值 ==")
            nav(page, "/wm/valuation", "#vl-search")
            check("valuation page title localized", "库存估值" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.fill("#vl-search", M_CODE)
            page.click("#vl-search-btn")
            page.wait_for_timeout(800)
            vrow = page.locator(f'.page tbody tr:has-text("{M_CODE}")').first
            vtext = vrow.inner_text() if vrow.count() else ""
            check("valuation row shows qty 12 and total 120", vrow.count() == 1 and "12" in vtext and "120" in vtext, vtext[:140])
            vrow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=6000)
            check("valuation detail modal opens", "单位成本" in page.inner_text(".modal") and M_CODE in page.inner_text(".modal"), page.inner_text(".modal")[:140])
            close_modals(page)
            with page.expect_download(timeout=8000) as dl_info:
                page.click("#vl-export-btn")
            check("valuation export downloads xlsx", dl_info.value.suggested_filename == "valuation.xlsx", dl_info.value.suggested_filename)
            wait_toast(page, "保存成功")
            page.screenshot(path=str(SHOTS / "zh_wm_valuation.png"))

            # ==================== 退料管理 ====================
            print("== 退料管理 ==")
            nav(page, "/wm/material-return", "#rt-new-btn")
            check("material return page title localized", "退料管理" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#rt-new-btn")
            page.wait_for_selector("#rt2-save", timeout=6000)
            page.select_option("#rt2-wh", wh_id)
            page.wait_for_function("() => document.querySelectorAll('#rt2-source option').length >= 1 && document.querySelectorAll('#rt2-loc option').length >= 1", timeout=8000)
            page.wait_for_timeout(500)
            page.fill("#rt2-qty", "2")
            page.click("#rt2-add-line")
            page.wait_for_selector("#rt2-lines table", timeout=5000)
            page.click("#rt2-save")
            try:
                page.wait_for_selector("#rt2-save", state="detached", timeout=7000)
            except Exception:
                err_text = page.inner_text("#rt2-error") if page.locator("#rt2-error").count() else "modal not closed"
                check("return create modal submit error", False, err_text)
                close_modals(page)
            wait_toast(page, "保存成功")
            page.wait_for_timeout(900)
            rrow = page.locator(".page tbody tr:has-text('良品退料'):has-text('UI19仓')").first
            rtext = rrow.inner_text() if rrow.count() else ""
            check("return created & listed with type", rrow.count() == 1 and "RT" in rtext and "DRAFT" in rtext, rtext[:140])
            rrow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=6000)
            dtext = page.inner_text(".modal")
            check("return detail shows BOUND source and line", "退料明细" in dtext and "BOUND" in dtext and M_CODE in dtext, dtext[:180])
            page.screenshot(path=str(SHOTS / "zh_wm_return.png"))
            close_modals(page)

            # ==================== 上料交接 ====================
            print("== 上料交接 ==")
            nav(page, "/wm/handover", "#ho-new-btn")
            check("handover page title localized", "上料交接" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#ho-new-btn")
            page.wait_for_selector("#ho2-save", timeout=6000)
            page.select_option("#ho2-wh", wh_id)
            page.wait_for_function("() => document.querySelectorAll('#ho2-from option').length >= 2", timeout=8000)
            page.wait_for_timeout(400)
            page.fill("#ho2-wo", "WO-UI19-" + SUF)
            page.select_option("#ho2-material", M_ID)
            page.fill("#ho2-qty", "3")
            page.select_option("#ho2-from", index=0)
            page.select_option("#ho2-to", index=1)
            page.click("#ho2-add-line")
            page.wait_for_selector("#ho2-lines table", timeout=5000)
            page.click("#ho2-save")
            try:
                page.wait_for_selector("#ho2-save", state="detached", timeout=7000)
            except Exception:
                err_text = page.inner_text("#ho2-error") if page.locator("#ho2-error").count() else "modal not closed"
                check("handover create modal submit error", False, err_text)
                close_modals(page)
            wait_toast(page, "保存成功")
            page.wait_for_timeout(900)
            hrow = page.locator(f'.page tbody tr:has-text("WO-UI19-{SUF}")').first
            htext = hrow.inner_text() if hrow.count() else ""
            check("handover created & listed (auto HD code, 3 qty)", hrow.count() == 1 and "HD" in htext and "DRAFT" in htext, htext[:140])
            hrow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=6000)
            hm = page.inner_text(".modal")
            check("handover detail modal shows line", "交接明细" in hm and M_CODE in hm, hm[:160])
            page.screenshot(path=str(SHOTS / "zh_wm_handover.png"))
            close_modals(page)

            # ==================== 追溯审计 ====================
            print("== 追溯审计 ==")
            nav(page, "/wm/trace-audit", "#tr-run-btn")
            check("trace audit page title localized", "追溯审计" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#tr-run-btn")
            wait_toast(page, "审计已生成")
            page.wait_for_timeout(900)
            trow = page.locator(".page tbody tr:has-text('AUDIT_')").first
            check("audit run created & listed", trow.count() == 1 and "REVIEW_REQUIRED" in trow.inner_text(), trow.inner_text()[:120] if trow.count() else "missing")
            trow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=7000)
            tm = page.inner_text(".modal")
            check("audit report modal shows findings/totals/gaps", "差异项" in tm and "库存汇总维度" in tm and "未纳入范围" in tm, tm[:200])
            page.screenshot(path=str(SHOTS / "zh_wm_trace_audit.png"))
            close_modals(page)

            # ==================== 英文 / RTL ====================
            print("== 英文 / RTL ==")
            page.select_option("#lang-select", "en")
            page.wait_for_timeout(1200)
            nav(page, "/wm/stocktaking", "#sp-new-btn")
            en_st = page.inner_text(".page")
            check("en stocktaking page localized", "Stocktaking Plans" in en_st and "New plan" in en_st, en_st[:200])
            page.screenshot(path=str(SHOTS / "en_wm_stocktaking.png"))
            nav(page, "/wm/reconciliation", "#rc-run-btn")
            en_rc = page.inner_text(".page")
            check("en reconciliation page localized", "Stock Reconciliation" in en_rc and "Run full check" in en_rc, en_rc[:200])
            nav(page, "/wm/trace-audit", "#tr-run-btn")
            en_tr = page.inner_text(".page")
            check("en trace audit page localized", "Trace Audit" in en_tr and "Run audit" in en_tr, en_tr[:200])
            page.select_option("#lang-select", "ur")
            page.wait_for_timeout(1000)
            check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.dir"))
            page.select_option("#lang-select", "zh")
            page.wait_for_timeout(700)
            ctx.close()
            browser.close()
    finally:
        cleanup_fixture(wh_id, area_id, locs)
        try:
            if wh_id:
                for loc in locs:
                    if loc.get("location_id"):
                        api_call(f"/api/v1/erp/wm/storagelocation/{loc.get('location_id')}", "DELETE", token=admin_tok)
                if area_id:
                    api_call(f"/api/v1/erp/wm/storagearea/{area_id}", "DELETE", token=admin_tok)
                api_call(f"/api/v1/erp/wm/warehouse/{wh_id}", "DELETE", token=admin_tok)
        except Exception as exc:
            print("  CLEANUP_WARN", exc)

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
