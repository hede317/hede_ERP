#!/usr/bin/env python3
"""hede_ERP Day 19 / Batch B-4 前端端到端（erp/wm 第四批 3 个页面）：
生产发料（选择工单带出 BOM 领料行 → 填本次领料量保存 → 执行领料 → 详情）、
生产入库（完工工单创建草稿 → 执行入库自动生成成品批次 → 详情）、
批次台账（规则发号登记 → 状态变更 → 批次标签/详情 → 过期校验），以及英文与 RTL 切换。

用法：python3 poc/e2e_phase21.py [截图输出目录]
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
RULE = "9900001401"
M_ISSUE = "9900001402"
M_PROD = "9900001403"
M_BACK = "9900001404"
WO1, WO2 = "9900001411", "9900001412"
PLAN, REQ = "9900001420", "9900001421"
DETAIL, DETAIL_BACK = "9900001422", "9900001423"
ST_ISSUE = "9900001461"
CODE_RULE = "UI21BATCH-" + SUF
CODE_ISSUE = "UI21ISSUE-" + SUF
CODE_PROD = "UI21PROD-" + SUF
CODE_BACK = "UI21BACK-" + SUF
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


def cleanup_fixture(wh_id):
    wo_list = f"({WO1},{WO2})"
    issue_ids = f"SELECT issue_id FROM wm_production_issue WHERE tenant_id='000000' AND wo_id IN {wo_list}"
    psql(
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND ((source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id IN ({issue_ids})) OR (source_doc_type='PRD_WORK_ORDER' AND source_doc_id IN {wo_list}));"
        f"DELETE FROM wm_production_issue_line WHERE issue_id IN ({issue_ids});"
        f"DELETE FROM wm_production_issue WHERE wo_id IN {wo_list} OR tenant_id='000000' AND issue_code LIKE 'PI%';"
        f"DELETE FROM wm_production_recpt WHERE wo_id IN {wo_list};"
        "DELETE FROM wm_batch_number_receipt WHERE tenant_id='000000' AND command_id LIKE 'UI21-%';"
        "DELETE FROM wm_serial_sequence WHERE tenant_id='000000' AND namespace='BATCH';"
        f"DELETE FROM wm_material_stock_tx WHERE material_stock_id = {ST_ISSUE} OR material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id = {wh_id or 0});"
        f"DELETE FROM wm_material_stock WHERE stock_id = {ST_ISSUE} OR warehouse_id = {wh_id or 0};"
        f"DELETE FROM wm_batch WHERE warehouse_id = {wh_id or 0} OR tenant_id='000000' AND source_doc_type='PRD_WORK_ORDER';"
        f"DELETE FROM prd_material_requirement_detail WHERE detail_id IN ({DETAIL},{DETAIL_BACK});"
        f"DELETE FROM prd_material_requirement WHERE requirement_id = {REQ};"
        f"DELETE FROM prd_production_plan WHERE plan_id = {PLAN};"
        f"DELETE FROM prd_work_order WHERE wo_id IN {wo_list};"
        f"DELETE FROM bd_serial_number_rule WHERE rule_id = {RULE};"
        f"DELETE FROM bd_material WHERE material_id IN ({M_ISSUE},{M_PROD},{M_BACK});"
    )


def main():
    admin_tok = login_token("admin")
    wh_res = api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "UI21仓-" + SUF}, admin_tok)
    wh = wh_res.get("data") or {}
    wh_id = str(wh.get("warehouse_id") or "")
    wh_code = wh.get("warehouse_code") or ""
    ar_res = api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "UI21A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok)
    area = ar_res.get("data") or {}
    area_id = str(area.get("area_id") or "")
    area_code = area.get("area_code") or ""
    locs = []
    for name in ["UI21L1", "UI21L2"]:
        locs.append(api_call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, admin_tok).get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    check("setup warehouse/area/locations", bool(wh_id and area_id and loc1.get("location_id")), (wh_id, area_id))
    psql(
        f"INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version, create_time) VALUES ({RULE}, '000000', '{CODE_RULE}', 'UI21批次规则', 'BATCH_NO', 'UB', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now());"
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, batch_rule_id, standard_cost, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M_ISSUE}, '{CODE_ISSUE}', 'UI21领料物料', 'UI21-S', 1, 1, 0, 1, 26, 1, 0, 0, NULL, 10, 0, 0, 0, '000000', now(), '0'),"
        f"({M_PROD}, '{CODE_PROD}', 'UI21成品', 'UI21-P', 1, 1, 0, 1, 26, 1, 0, 1, {RULE}, 15, 0, 0, 0, '000000', now(), '0'),"
        f"({M_BACK}, '{CODE_BACK}', 'UI21倒冲物料', 'UI21-B', 1, 1, 0, 1, 26, 1, 0, 0, NULL, 1, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO prd_production_plan (plan_id, tenant_id, plan_no, plan_name, status, del_flag, create_time) VALUES ({PLAN}, '000000', 'PP-UI21-{SUF}', 'UI21计划', 'RELEASED', '0', now());"
        f"INSERT INTO prd_material_requirement (requirement_id, tenant_id, requirement_no, plan_id, plan_no, material_id, material_code, material_name, status, del_flag, create_time) VALUES ({REQ}, '000000', 'MRP-UI21-{SUF}', {PLAN}, 'PP-UI21-{SUF}', {M_PROD}, '{CODE_PROD}', 'UI21成品', 'CONFIRMED', '0', now());"
        f"INSERT INTO prd_material_requirement_detail (detail_id, requirement_id, tenant_id, material_id, material_code, material_name, material_spec, unit, required_quantity, issued_quantity, shortage_quantity, backflush_flag, del_flag, create_time) VALUES "
        f"({DETAIL}, {REQ}, '000000', {M_ISSUE}, '{CODE_ISSUE}', 'UI21领料物料', 'UI21-S', '26', 10, 0, 10, 0, '0', now()),"
        f"({DETAIL_BACK}, {REQ}, '000000', {M_BACK}, '{CODE_BACK}', 'UI21倒冲物料', 'UI21-B', '26', 5, 0, 5, 1, '0', now());"
        f"INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, wo_status, backflush_flag, unit_id, source_type, source_id, plan_id, actual_end_date, quality_status, del_flag, create_time) VALUES "
        f"({WO1}, '000000', 'WO-UI21-R-{SUF}', {M_PROD}, '{CODE_PROD}', 'UI21成品', 'UI21-P', 6, 6, 0, 'COMPLETED', 0, 26, 'MANUAL', NULL, NULL, now(), 'QUALIFIED', '0', now()),"
        f"({WO2}, '000000', 'WO-UI21-I-{SUF}', {M_PROD}, '{CODE_PROD}', 'UI21成品', 'UI21-P', 10, 0, 0, 'IN_PROGRESS', 0, 26, 'MATERIAL_REQUIREMENT', {REQ}, {PLAN}, NULL, NULL, '0', now());"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES ({ST_ISSUE}, '000000', {M_ISSUE}, '{CODE_ISSUE}', 'UI21领料物料', 'UI21-S', '26', '件', {wh_id}, '{wh_code}', 'UI21仓', {area_id}, '{area_code}', 'UI21A区', {loc1.get('location_id')}, '{loc1.get('location_code')}', 'UI21L1', 5, 0, 10, 50, 0, 1, 1, '2026-12-01', '0', now());"
    )
    check("setup rule/materials/plan/requirement/work orders/stock fixture",
          psql(f"SELECT COUNT(*) FROM bd_material WHERE material_id IN ({M_ISSUE},{M_PROD},{M_BACK})") == "3" and psql(f"SELECT COUNT(*) FROM prd_work_order WHERE wo_id IN ({WO1},{WO2})") == "2")

    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=CHROME, headless=True)
            ctx = browser.new_context(viewport={"width": 1440, "height": 950})
            page = ctx.new_page()
            attach(page)
            login(page, "admin")

            # ==================== 生产发料 ====================
            print("== 生产发料 ==")
            nav(page, "/wm/production-issue", "#pi-new-btn")
            check("production issue page title localized", "生产发料" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#pi-new-btn")
            page.wait_for_selector("#pi2-save", timeout=6000)
            page.fill("#pi2-wo", WO2)
            page.click("#pi2-load-wo")
            page.wait_for_selector("#pi2-lines .pi-line", timeout=8000)
            check("load WO BOM lines creates requirement line", page.locator("#pi2-lines .pi-line").count() == 1 and page.locator("#pi2-lines .pi-line").first.get_attribute("data-req-detail") == DETAIL, page.locator("#pi2-lines").inner_text()[:120])
            page.fill("#pi2-lines .pi-line-current", "2")
            page.fill("#pi2-issuer", "UI21发料员")
            page.select_option("#pi2-wh", wh_id)
            page.click("#pi2-save")
            try:
                page.wait_for_selector("#pi2-save", state="detached", timeout=8000)
            except Exception:
                err_text = page.inner_text("#pi2-error") if page.locator("#pi2-error").count() else "modal not closed"
                check("issue create modal submit error", False, err_text)
                close_modals(page)
            wait_toast(page, "保存成功")
            page.wait_for_timeout(900)
            irow = page.locator(f'.page tbody tr:has-text("WO-UI21-I-{SUF}")').first
            itext = irow.inner_text() if irow.count() else ""
            check("issue created & listed CREATED with PI code", irow.count() == 1 and "PI" in itext and "CREATED" in itext and "UI21发料员" in itext, itext[:160])
            page.screenshot(path=str(SHOTS / "zh_wm_prod_issue.png"))
            irow.locator('[data-act="execute"]').click()
            wait_toast(page, "领料过账完成")
            page.wait_for_timeout(900)
            irow = page.locator(f'.page tbody tr:has-text("WO-UI21-I-{SUF}")').first
            check("issue execute (2/10) -> PARTIAL with total 2", "PARTIAL" in irow.inner_text() and "2" in irow.inner_text(), irow.inner_text()[:160])
            irow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=7000)
            im = page.inner_text(".modal")
            check("issue detail shows line issued 2 / short 8 / PARTIAL", CODE_ISSUE in im and "2" in im and "8" in im and "PARTIAL" in im, im[:220])
            page.screenshot(path=str(SHOTS / "zh_wm_prod_issue_detail.png"))
            close_modals(page)

            # ==================== 生产入库 ====================
            print("== 生产入库 ==")
            nav(page, "/wm/production-receipt", "#pr-new-btn")
            check("production receipt page title localized", "生产入库" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#pr-new-btn")
            page.wait_for_selector("#pr2-save", timeout=6000)
            page.fill("#pr2-wo", WO1)
            page.fill("#pr2-qty", "6")
            page.select_option("#pr2-wh", wh_id)
            page.wait_for_function("() => document.querySelectorAll('#pr2-loc option').length >= 2", timeout=8000)
            page.wait_for_timeout(400)
            page.select_option("#pr2-loc", index=0)
            page.click("#pr2-save")
            try:
                page.wait_for_selector("#pr2-save", state="detached", timeout=8000)
            except Exception:
                err_text = page.inner_text("#pr2-error") if page.locator("#pr2-error").count() else "modal not closed"
                check("receipt create modal submit error", False, err_text)
                close_modals(page)
            wait_toast(page, "保存成功")
            page.wait_for_timeout(900)
            rrow = page.locator(f'.page tbody tr:has-text("WO-UI21-R-{SUF}")').first
            rtext = rrow.inner_text() if rrow.count() else ""
            check("receipt created & listed DRAFT with material from WO", rrow.count() == 1 and "PR" in rtext and "DRAFT" in rtext and CODE_PROD in rtext, rtext[:160])
            page.screenshot(path=str(SHOTS / "zh_wm_prod_recpt.png"))
            rrow.locator('[data-act="execute"]').click()
            wait_toast(page, "生产入库过账完成")
            page.wait_for_timeout(1000)
            rrow = page.locator(f'.page tbody tr:has-text("WO-UI21-R-{SUF}")').first
            rtext = rrow.inner_text() if rrow.count() else ""
            check("receipt execute -> EXECUTED with auto batch TB code", "EXECUTED" in rtext and "UB" in rtext, rtext[:180])
            check("production receipt stock posted +6 & batch created", psql(f"SELECT (stock_quantity = 6)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_PROD}") == "true" and psql(f"SELECT COUNT(*) FROM wm_batch WHERE warehouse_id={wh_id} AND material_id={M_PROD} AND source_doc_type='PRD_WORK_ORDER'") == "1", psql(f"SELECT stock_quantity FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_PROD}"))
            rrow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=7000)
            rm = page.inner_text(".modal")
            check("receipt detail shows material, qty 6 and batch code", CODE_PROD in rm and "6" in rm and "UB" in rm and "EXECUTED" in rm, rm[:220])
            page.screenshot(path=str(SHOTS / "zh_wm_prod_recpt_detail.png"))
            close_modals(page)

            # ==================== 批次台账 ====================
            print("== 批次台账 ==")
            nav(page, "/wm/batch-ledger", "#bt-new-btn")
            check("batch ledger page title localized", "批次台账" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#bt-new-btn")
            page.wait_for_selector("#bt2-save", timeout=6000)
            page.select_option("#bt2-material", M_PROD)
            page.select_option("#bt2-wh", wh_id)
            page.fill("#bt2-vbatch", "VB-UI21-" + SUF)
            page.fill("#bt2-qty", "10")
            page.fill("#bt2-edate", "2027-12-31")
            page.fill("#bt2-remark", "UI21批次登记")
            page.click("#bt2-save")
            try:
                page.wait_for_selector("#bt2-save", state="detached", timeout=8000)
            except Exception:
                err_text = page.inner_text("#bt2-error") if page.locator("#bt2-error").count() else "modal not closed"
                check("batch register modal submit error", False, err_text)
                close_modals(page)
            wait_toast(page, "批次登记成功")
            page.wait_for_timeout(900)
            brow = page.locator(f'.page tbody tr:has-text("VB-UI21-{SUF}")').first
            btext = brow.inner_text() if brow.count() else ""
            check("batch registered with rule code UB... and ACTIVE", brow.count() == 1 and "UB" in btext and "ACTIVE" in btext and CODE_PROD in btext, btext[:180])
            page.screenshot(path=str(SHOTS / "zh_wm_batch_ledger.png"))
            brow.locator('[data-act="status"]').click()
            page.wait_for_selector("#bt2-save", timeout=6000)
            page.select_option("#bt2-status", "LOCKED")
            page.click("#bt2-save")
            wait_toast(page, "批次状态已更新")
            page.wait_for_timeout(900)
            brow = page.locator(f'.page tbody tr:has-text("VB-UI21-{SUF}")').first
            check("batch status changed to LOCKED", "LOCKED" in brow.inner_text(), brow.inner_text()[:160])
            brow.locator('[data-act="label"]').click()
            page.wait_for_selector(".modal", timeout=7000)
            lb = page.inner_text(".modal")
            check("batch label modal shows code & QR layout", "UB" in lb and "QR" in lb, lb[:160])
            close_modals(page)
            brow = page.locator(f'.page tbody tr:has-text("VB-UI21-{SUF}")').first
            brow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=7000)
            bd = page.inner_text(".modal")
            check("batch detail modal shows qty/dates/vendor batch", "10" in bd and "2027-12-31" in bd and "VB-UI21-" + SUF in bd, bd[:220])
            close_modals(page)
            page.click("#bt-expire-btn")
            wait_toast(page, "过期批次已标记")
            page.wait_for_timeout(700)
            check("batch expiry check toast reports expired count", "过期批次已标记" in page.inner_text("#toast"), page.inner_text("#toast"))

            # ==================== 英文 / RTL ====================
            print("== 英文 / RTL ==")
            page.select_option("#lang-select", "en")
            page.wait_for_timeout(1200)
            nav(page, "/wm/production-issue", "#pi-new-btn")
            en_i = page.inner_text(".page")
            check("en production issue localized", "Production Issue" in en_i and "New issue" in en_i, en_i[:220])
            page.screenshot(path=str(SHOTS / "en_wm_prod_issue.png"))
            nav(page, "/wm/production-receipt", "#pr-new-btn")
            en_r = page.inner_text(".page")
            check("en production receipt localized", "Production Receipt" in en_r and "New receipt" in en_r, en_r[:220])
            page.screenshot(path=str(SHOTS / "en_wm_prod_recpt.png"))
            nav(page, "/wm/batch-ledger", "#bt-new-btn")
            en_b = page.inner_text(".page")
            check("en batch ledger localized", "Batch Ledger" in en_b and "Register batch" in en_b and "Check expiry" in en_b, en_b[:220])
            page.screenshot(path=str(SHOTS / "en_wm_batch_ledger.png"))
            page.select_option("#lang-select", "ur")
            page.wait_for_timeout(1000)
            check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.dir"))
            page.select_option("#lang-select", "zh")
            page.wait_for_timeout(700)
            ctx.close()
            browser.close()
    finally:
        cleanup_fixture(wh_id)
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
        print("  FRONTEND_ERRORS:", len(ERRORS))
        for e in ERRORS[:8]:
            print("   -", e[:220])
        check("no pageerror/console error", False, ERRORS[:3])
    else:
        check("no pageerror/console error", True)
    print()
    print(f"Day 19 e2e_phase21 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
