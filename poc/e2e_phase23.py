#!/usr/bin/env python3
"""hede_ERP Day 20 补充 / Batch B-5 前端端到端：PDA 执行台 -> 销售出库标签页
（待办列表 → 准备库位 → 扫码核对 → 完成出库）以及英文与 RTL 切换。

用法：python3 poc/e2e_phase23.py [截图输出目录]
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
M_ID = "9900001801"
CODE_M = "E2E23MAT-" + SUF
ST1, ST2 = "9900001861", "9900001862"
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
    page.wait_for_timeout(600)
    page.evaluate("window.scrollTo(0, 0)")
    page.wait_for_timeout(150)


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


def login_token(username):
    c = api_call("/auth/code")["data"]
    return api_call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]


def cleanup(wh_id, issue_ids):
    w = str(wh_id or 0)
    iids = ",".join(str(x) for x in issue_ids if x) or "0"
    ids = f"SELECT issue_id FROM wm_sales_issue WHERE issue_id IN ({iids}) OR tenant_id='000000' AND remark LIKE 'E2E23销售%'"
    psql(
        f"DELETE FROM wm_pda_sales_issue_command WHERE tenant_id='000000' AND issue_id IN ({ids});"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (warehouse_id IN ({w}) OR material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id IN ({w})) OR (source_doc_type='WM_SALES_ISSUE' AND source_doc_id IN ({ids})));"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND warehouse_id IN ({w});"
        f"DELETE FROM wm_sales_issue_line WHERE issue_id IN ({ids});"
        f"DELETE FROM wm_sales_issue WHERE issue_id IN ({ids});"
        f"DELETE FROM bd_material WHERE material_id={M_ID};"
    )


def main():
    admin_tok = login_token("admin")
    wh = api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "E2E23仓-" + SUF}, admin_tok).get("data") or {}
    wh_id, wh_code = str(wh.get("warehouse_id") or ""), wh.get("warehouse_code") or ""
    area = api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "E2E23A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok).get("data") or {}
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    locs = []
    for name in ["E23L1", "E23L2"]:
        locs.append(api_call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, admin_tok).get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    check("setup warehouse/area/2 locations", bool(wh_id and area_id and loc1_id and loc2_id), (wh_id, loc1_id))
    psql(
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES ({M_ID}, '{CODE_M}', 'E2E23普通物料', 'E23-P', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES "
        f"({ST1}, '000000', {M_ID}, '{CODE_M}', 'E2E23普通物料', 'E23-P', '26', '件', {wh_id}, '{wh_code}', 'E2E23仓', {area_id}, '{area_code}', 'E2E23A区', {loc1_id}, '{loc1_code}', 'E23L1', 5, 0, 10, 50, 0, 1, 1, '2026-12-01', '0', now()),"
        f"({ST2}, '000000', {M_ID}, '{CODE_M}', 'E2E23普通物料', 'E23-P', '26', '件', {wh_id}, '{wh_code}', 'E2E23仓', {area_id}, '{area_code}', 'E2E23A区', {loc2_id}, '{loc2_code}', 'E23L2', 5, 0, 10, 50, 0, 1, 1, '2026-12-01', '0', now());"
    )
    issue_resp = api_call("/api/v1/erp/wm/sales-issues", "POST", {"clientId": 1, "clientCode": "C00001", "clientName": "北京北方机械制造有限公司", "soNo": "SO-E23-" + SUF, "remark": "E2E23销售-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "3", "unitPrice": "10"}]}, admin_tok).get("data") or {}
    issue_id = issue_resp.get("issue_id") or issue_resp.get("issueId")
    issue_code = issue_resp.get("issue_code") or issue_resp.get("issueCode") or ""
    lines = issue_resp.get("lines") or issue_resp.get("wmSalesIssueLineList") or []
    line_id = lines[0].get("line_id") if lines else None
    issue_ids = [issue_id] if issue_id else []
    check("setup sales issue fixture", bool(issue_id and line_id and issue_code), issue_resp)
    api_call(f"/api/v1/erp/wm/sales-issues/{issue_id}/confirm", "POST", {}, admin_tok)
    check("sales issue confirmed & ERP sales-out posted", psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_id}") == "CONFIRMED" and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE stock_id={ST1}") == "true", psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_id}"))
    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=CHROME, headless=True)
            ctx = browser.new_context(viewport={"width": 1440, "height": 950})
            page = ctx.new_page()
            attach(page)
            login(page, "admin")
            nav(page, "/wm/pda-exec", "#px-search")
            ptext = page.inner_text(".page")
            check("PDA execution page shows 5 tabs including 销售出库", all(x in ptext for x in ["生产发料", "生产退料", "上料交接", "库存移库", "销售出库"]), ptext[:200])
            page.click('.pda-tab[data-tab="sales"]')
            page.wait_for_selector(f'#px-list tbody tr:has-text("{issue_code}")', timeout=9000)
            srow = page.locator(f'#px-list tbody tr:has-text("{issue_code}")').first
            check("sales tab lists CONFIRMED issue", "CONFIRMED" in srow.inner_text(), srow.inner_text()[:140])
            srow.locator(".pda-open").click()
            page.wait_for_selector(".px-line", timeout=8000)
            page.fill(".px-line .px-loc", loc2_code)
            page.click(".px-prepare")
            wait_toast(page, "库位准备完成")
            page.wait_for_timeout(1300)
            page.wait_for_selector(".px-scan", timeout=9000)
            check("prepareLocation refreshed modal with L2 and scan button", page.input_value(".px-line .px-loc") == loc2_code and CODE_M in page.inner_text(".modal"), page.inner_text(".modal")[:200])
            page.fill(".px-line .px-qty", "3")
            page.click(".px-scan")
            wait_toast(page, "扫码核对成功")
            page.wait_for_timeout(1300)
            page.wait_for_selector("#px-finish", timeout=9000)
            modal_text = page.inner_text(".modal")
            check("scan refreshed modal shows checked qty 3 / no remaining scan", "3" in modal_text and page.locator(".px-scan").count() == 0, modal_text[:220])
            page.screenshot(path=str(SHOTS / "zh_wm_pda_exec_sales_detail.png"))
            page.click("#px-finish")
            wait_toast(page, "销售出库完成")
            page.wait_for_timeout(1200)
            gone = page.locator(f'#px-list tbody tr:has-text("{issue_code}")').count() == 0
            check("sales issue COMPLETED, leaves CONFIRMED todo & no double stock deduction (L2 still 5)", gone and psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_id}") == "COMPLETED" and psql(f"SELECT (stock_quantity = 5)::text FROM wm_material_stock WHERE stock_id={ST2}") == "true" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_SALES_ISSUE' AND source_doc_id={issue_id}") == "1", (gone, psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_id}"), psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id={ST2}")))
            check("PDA sales commands saved (SCAN + COMPLETE)", psql(f"SELECT COUNT(*) FROM wm_pda_sales_issue_command WHERE issue_id={issue_id} AND action IN ('SCAN','COMPLETE')") == "2", psql(f"SELECT action||'|'||state FROM wm_pda_sales_issue_command WHERE issue_id={issue_id}"))
            page.screenshot(path=str(SHOTS / "zh_wm_pda_exec_sales.png"))
            page.select_option("#lang-select", "en")
            page.wait_for_timeout(1300)
            en = page.inner_text(".page")
            check("en page shows Sales Issue tab", "PDA Execution Workbench" in en and "Sales Issue" in en, en[:220])
            page.screenshot(path=str(SHOTS / "en_wm_pda_exec_sales.png"))
            page.select_option("#lang-select", "ur")
            page.wait_for_timeout(900)
            check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.dir"))
            page.select_option("#lang-select", "zh")
            page.wait_for_timeout(600)
            ctx.close()
            browser.close()
    finally:
        cleanup(wh_id, issue_ids)
        try:
            for lid in [loc1_id, loc2_id]:
                if lid:
                    api_call(f"/api/v1/erp/wm/storagelocation/{lid}", "DELETE", token=admin_tok)
            if area_id:
                api_call(f"/api/v1/erp/wm/storagearea/{area_id}", "DELETE", token=admin_tok)
            if wh_id:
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
    print(f"Day 20 supplement e2e_phase23 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
