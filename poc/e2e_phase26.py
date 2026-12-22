#!/usr/bin/env python3
"""hede_ERP Day 23 / Batch B-8 前端端到端：
委外加工单列表行操作「委外收发」弹窗（wm8.js）：
- 按备料建议生成发料单（POST /erp/wm/sc-issue）→ 行内过账（PUT /sc-issue/post/{id}）→ 自动下达订单；
- 选择仓库库位新建收货单（POST /erp/wm/sc-receive）→ 行内过账（PUT /sc-receive/post/{id}）→ 订单实收累加；
- 英文 / RTL 切换、无 pageerror/console 错误。

用法：python3 poc/e2e_phase26.py [截图输出目录]
"""
import os
import pathlib
import subprocess
import sys
import time

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
SUF = str(int(time.time()) % 100000)
PASSED = 0
FAILED = 0
ERRORS = []

WH_ID, AREA_ID, LOC_ID = "9900003301", "9900003302", "9900003303"
R_BATCH = "9900003310"
M_OUT, M_PROD = "9900003311", "9900003312"
SC_E2E, BL_E2E, ST_E2E = "9900003321", "9900003322", "9900003323"
SC_NO = f"SC-E2E26-{SUF}"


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
        print("  PSQL_ERR", proc.stderr.strip()[:240])
    return proc.stdout.strip()


def cleanup():
    psql(
        f"DELETE FROM wm_document_sn WHERE tenant_id='000000' AND (source_doc_id IN (SELECT issue_id FROM wm_subcontract_issue WHERE subcontract_id={SC_E2E}) OR source_doc_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id={SC_E2E}));"
        f"DELETE FROM wm_trace_posting_group WHERE tenant_id='000000' AND (source_doc_id IN (SELECT issue_id FROM wm_subcontract_issue WHERE subcontract_id={SC_E2E}) OR source_doc_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id={SC_E2E}));"
        f"DELETE FROM wm_trace_outbox WHERE tenant_id='000000' AND aggregate_id={SC_E2E} AND aggregate_type='SUBCONTRACT_ORDER';"
        f"DELETE FROM qc_subcontract_iqc WHERE tenant_id='000000' AND receive_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id={SC_E2E});"
        f"DELETE FROM qc_iqc WHERE tenant_id='000000' AND material_id IN ({M_OUT},{M_PROD});"
        f"DELETE FROM wm_subcontract_receive WHERE tenant_id='000000' AND subcontract_id={SC_E2E};"
        f"DELETE FROM wm_subcontract_issue_line WHERE tenant_id='000000' AND subcontract_id={SC_E2E};"
        f"DELETE FROM wm_subcontract_issue WHERE tenant_id='000000' AND subcontract_id={SC_E2E};"
        f"DELETE FROM wm_batch_number_receipt WHERE tenant_id='000000' AND command_id LIKE 'SUBCONTRACT-RECEIVE%';"
        f"DELETE FROM wm_batch WHERE tenant_id='000000' AND material_id IN ({M_OUT},{M_PROD});"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND material_id IN ({M_OUT},{M_PROD});"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND (stock_id={ST_E2E} OR material_id IN ({M_OUT},{M_PROD}));"
        f"DELETE FROM wm_serial_sequence WHERE tenant_id='000000' AND namespace IN ('SERIAL','BATCH');"
        f"DELETE FROM prd_work_order WHERE tenant_id='000000' AND wo_no='WO-SC-{SC_NO}';"
        f"DELETE FROM prd_subcontract_bom_line WHERE tenant_id='000000' AND line_id={BL_E2E};"
        f"DELETE FROM prd_subcontract WHERE tenant_id='000000' AND subcontract_id={SC_E2E};"
        f"DELETE FROM bd_serial_number_rule WHERE tenant_id='000000' AND rule_id={R_BATCH};"
        f"DELETE FROM bd_material WHERE tenant_id='000000' AND material_id IN ({M_OUT},{M_PROD});"
        f"DELETE FROM wm_storage_location WHERE tenant_id='000000' AND location_id={LOC_ID};"
        f"DELETE FROM wm_storage_area WHERE tenant_id='000000' AND area_id={AREA_ID};"
        f"DELETE FROM wm_warehouse WHERE tenant_id='000000' AND warehouse_id={WH_ID};"
    )


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and all(code not in m.text for code in ["status of 400", "status of 403", "status of 401", "status of 404"]):
            ERRORS.append(f"console {m.text}")

    page.on("console", on_console)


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
    page.wait_for_timeout(400)


def wait_toast(page, text, timeout=12000):
    page.wait_for_function(
        "(needle) => { var el = document.querySelector('.toast'); return !!el && (el.textContent || '').indexOf(needle) >= 0; }",
        arg=text, timeout=timeout)


def search_subcontract(page):
    page.fill("#doc-search", SC_NO)
    page.click("#doc-search-btn")
    page.wait_for_selector(f'.page tbody tr:has-text("{SC_NO}")', timeout=9000)


def main():
    cleanup()
    psql(
        f"INSERT INTO wm_warehouse (warehouse_id, warehouse_code, warehouse_name, status, tenant_id, del_flag, create_time) VALUES "
        f"({WH_ID}, 'E26WH-{SUF}', 'E26委外仓', 1, '000000', '0', now());"
        f"INSERT INTO wm_storage_area (area_id, area_code, area_name, warehouse_id, location_flag, enable_flag, frozen_flag, tenant_id, del_flag, create_time) VALUES "
        f"({AREA_ID}, 'E26A-{SUF}', 'E26A区', {WH_ID}, 1, 1, 0, '000000', '0', now());"
        f"INSERT INTO wm_storage_location (location_id, location_code, location_name, warehouse_id, area_id, location_type, status, enable_flag, frozen_flag, tenant_id, del_flag, create_time) VALUES "
        f"({LOC_ID}, 'E26L-{SUF}', 'E26L1', {WH_ID}, {AREA_ID}, 'STORAGE', 0, 1, 0, '000000', '0', now());"
        "INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version, create_time) VALUES "
        f"({R_BATCH}, '000000', 'E26BT', 'E26 Batch Rule', 'BATCH_NO', 'E26B-', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now());"
        "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, tracking_stage, base_uom_id, status, is_serial_manage, is_batch_manage, inspection_required, sn_rule_id, batch_rule_id, standard_cost, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M_OUT}, 'E26OUT-{SUF}', 'E26委外发料件', 'E26-O', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, NULL, {R_BATCH}, 2, 0, 0, 0, '000000', now(), '0'),"
        f"({M_PROD}, 'E26PROD-{SUF}', 'E26委外产出件', 'E26-P', 1, 2, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, NULL, {R_BATCH}, 8, 0, 0, 0, '000000', now(), '0');"
        "INSERT INTO prd_subcontract (subcontract_id, tenant_id, subcontract_no, vendor_id, vendor_code, vendor_name, material_id, material_code, material_name, material_spec, base_uom_name, planned_qty, actual_qty, unit_price, total_amount, status, sn_generated_qty, target_warehouse_id, target_warehouse_name, del_flag, create_time, update_time) VALUES "
        f"({SC_E2E}, '000000', '{SC_NO}', 1, 'V1', 'E26供应商', {M_PROD}, 'E26PROD-{SUF}', 'E26委外产出件', 'E26-P', '件', 5, 0, 3, 15, 'APPROVED', 0, {WH_ID}, 'E26委外仓', '0', now(), now());"
        "INSERT INTO prd_subcontract_bom_line (line_id, tenant_id, subcontract_id, material_id, material_code, material_name, material_spec, base_uom_name, quantity_per, loss_rate, demand_qty, issued_qty, supply_type, del_flag, create_time) VALUES "
        f"({BL_E2E}, '000000', {SC_E2E}, {M_OUT}, 'E26OUT-{SUF}', 'E26委外发料件', 'E26-O', '件', 2, 0, 2, 0, 'SELF_PROVIDED', '0', now());"
        "INSERT INTO wm_material_stock (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES "
        f"({ST_E2E}, '000000', 1, {M_OUT}, 'E26OUT-{SUF}', 'E26委外发料件', 'E26-O', '26', '件', {WH_ID}, 'E26WH-{SUF}', 'E26委外仓', {AREA_ID}, 'E26A-{SUF}', 'E26A区', {LOC_ID}, 'E26L-{SUF}', 'E26L1', 5, 0, 2, 10, 0, 1, 1, '2026-12-01', '0', now());"
    )
    check("e2e26 fixture inserted",
          psql(f"SELECT COUNT(*) FROM prd_subcontract WHERE subcontract_id={SC_E2E}") == "1"
          and psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id={ST_E2E}") == "1")

    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=CHROME, headless=True)
            ctx = browser.new_context(viewport={"width": 1440, "height": 950})
            page = ctx.new_page()
            attach(page)
            login(page, "admin")

            print("== 中文：委外收发弹窗 ==")
            nav(page, "/prd/subcontract", "#doc-search")
            search_subcontract(page)
            row = page.locator(f'.page tbody tr:has-text("{SC_NO}")').first
            check("subcontract row has flow action", row.locator('[data-row-action="flow"]').count() == 1, row.inner_text()[:160])
            row.locator('[data-row-action="flow"]').click()
            page.wait_for_selector("#wm-sc-issue-create", timeout=8000)
            modal_title = page.inner_text(".modal .modal-title")
            check("flow modal opens with zh title", "委外发料与收货" in modal_title, modal_title)
            page.wait_for_function("document.querySelectorAll('#wm-sc-rec-loc option').length > 1", timeout=8000)
            loc_opts = page.eval_on_selector_all("#wm-sc-rec-loc option", "els => els.map(e => e.value)")
            check("receive location options loaded", str(LOC_ID) in loc_opts, loc_opts)

            # 发料：按备料建议生成 → 过账 → 订单自动下达
            page.click("#wm-sc-issue-create")
            wait_toast(page, "发料单已创建")
            page.wait_for_selector("#wm-sc-issues tbody tr", timeout=8000)
            issue_row = page.locator("#wm-sc-issues tbody tr").first
            check("issue row appears as DRAFT with SCO no",
                  "SCO" in issue_row.inner_text() and "草稿" in issue_row.inner_text(),
                  issue_row.inner_text()[:160])
            issue_row.locator("[data-issue-post]").click()
            wait_toast(page, "过账成功")
            page.wait_for_selector('#wm-sc-issues tbody tr:has-text("已过账")', timeout=8000)
            issue_db = psql(f"SELECT status FROM wm_subcontract_issue WHERE tenant_id='000000' AND subcontract_id={SC_E2E} ORDER BY issue_id DESC LIMIT 1")
            bom_db = psql(f"SELECT issued_qty::text FROM prd_subcontract_bom_line WHERE line_id={BL_E2E}")
            stock_out = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={ST_E2E}")
            order_after_issue = psql(f"SELECT status||'|'||COALESCE(wo_no,'') FROM prd_subcontract WHERE subcontract_id={SC_E2E}")
            check("UI issue post deducts stock, updates BOM and releases order with WO",
                  issue_db == "POSTED" and bom_db == "2.0000" and stock_out == "3.0000"
                  and order_after_issue == f"RELEASED|WO-SC-{SC_NO}", (issue_db, bom_db, stock_out, order_after_issue))

            # 收货：新建 → 过账
            page.fill("#wm-sc-rec-qty", "1")
            page.select_option("#wm-sc-rec-loc", str(LOC_ID))
            page.click("#wm-sc-receive-create")
            wait_toast(page, "收货单已创建")
            page.wait_for_selector("#wm-sc-receives tbody tr", timeout=8000)
            recv_row = page.locator("#wm-sc-receives tbody tr").first
            recv_text = recv_row.inner_text()
            check("receive row appears as DRAFT with SCR no and localized EXEMPT",
                  "SCR" in recv_text and "草稿" in recv_text
                  and recv_row.locator("[data-iqc-status='EXEMPT']").count() == 1
                  and "免检" in recv_text, recv_text[:160])
            recv_row.locator("[data-recv-post]").click()
            wait_toast(page, "过账成功")
            page.wait_for_selector('#wm-sc-receives tbody tr:has-text("已过账")', timeout=8000)
            recv_db = psql(f"SELECT status||'|'||received_qty::text||'|'||COALESCE(target_location_id::text,'') FROM wm_subcontract_receive WHERE tenant_id='000000' AND subcontract_id={SC_E2E} ORDER BY receive_id DESC LIMIT 1")
            order_after_recv = psql(f"SELECT status||'|'||actual_qty::text FROM prd_subcontract WHERE subcontract_id={SC_E2E}")
            stock_in = psql(f"SELECT COALESCE(SUM(stock_quantity),0)::text FROM wm_material_stock WHERE tenant_id='000000' AND material_id={M_PROD}")
            check("UI receive post marks POSTED, accumulates order actual qty and creates stock",
                  recv_db == f"POSTED|1.0000|{LOC_ID}" and order_after_recv == "RELEASED|1.0000" and stock_in == "1.0000",
                  (recv_db, order_after_recv, stock_in))
            page.screenshot(path=str(SHOTS / "zh_wm_sc_flow.png"))

            print("== 英文 / RTL ==")
            page.locator(".modal .modal-close").click()
            page.wait_for_selector(".modal", state="detached", timeout=6000)
            page.select_option("#lang-select", "en")
            page.wait_for_timeout(1300)
            nav(page, "/prd/subcontract", "#doc-search")
            search_subcontract(page)
            page.locator(f'.page tbody tr:has-text("{SC_NO}") [data-row-action="flow"]').first.click()
            page.wait_for_selector("#wm-sc-issue-create", timeout=8000)
            page.wait_for_timeout(600)
            modal_text = page.inner_text(".modal")
            check("en flow modal localized",
                  "Subcontract Issue & Receive" in modal_text
                  and "Create Issue from Suggestions" in modal_text
                  and "New Receive Note" in modal_text, modal_text[:220])
            page.screenshot(path=str(SHOTS / "en_wm_sc_flow.png"))
            page.locator(".modal .modal-close").click()
            page.wait_for_selector(".modal", state="detached", timeout=6000)
            page.select_option("#lang-select", "ur")
            page.wait_for_timeout(1000)
            check("ur locale switches document to RTL",
                  page.evaluate("document.documentElement.dir") == "rtl",
                  page.evaluate("document.documentElement.dir"))
            page.select_option("#lang-select", "zh")
            page.wait_for_timeout(700)
            ctx.close()
            browser.close()
    finally:
        cleanup()

    if ERRORS:
        print("  FRONTEND_ERRORS:", len(ERRORS))
        for e in ERRORS[:8]:
            print("   -", e[:220])
        check("no pageerror/console error", False, ERRORS[:3])
    else:
        check("no pageerror/console error", True)
    print()
    print(f"Day 23 e2e_phase26 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
