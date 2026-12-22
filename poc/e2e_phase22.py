#!/usr/bin/env python3
"""hede_ERP Day 20 / Batch B-5 前端端到端（PDA 执行台 /wm/pda-exec）：
生产发料（拣货 → 完成发料）、生产退料（核销 → 完成退料）、上料交接（核销 → 签收）、库存移库（下架 → 上架执行），以及英文与 RTL 切换。

用法：python3 poc/e2e_phase22.py [截图输出目录]
"""
import json
import os
import pathlib
import random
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
# 随机独立夹具 ID，避免与历史测试残留主键冲突。
FIXTURE_SEED = random.randint(10_000_000_000_000, 99_999_999_999_999)
M_ID = str(FIXTURE_SEED + 1)
CODE_M = "E2E22MAT-" + SUF
STOCK = str(FIXTURE_SEED + 2)
TR1, TR1L = str(FIXTURE_SEED + 3), str(FIXTURE_SEED + 4)
ISS_CODE = "T26ISS-A-" + SUF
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


def wait_db(sql, expected, timeout=20000):
    """轮询数据库到确定状态，避免依赖瞬时 toast 或固定 sleep。"""
    deadline = time.time() + timeout / 1000
    while time.time() < deadline:
        if psql(sql) == expected:
            return True
        time.sleep(0.15)
    return False


def wait_row_status(page, text, status, timeout=15000):
    """等待 PDA 列表行出现指定状态（确定性 DOM 状态）。"""
    page.wait_for_function(
        "({text, status}) => { const rows = [...document.querySelectorAll('#px-list tbody tr')]; "
        "const row = rows.find(r => (r.innerText || '').includes(text)); "
        "return !!row && (row.innerText || '').includes(status); }",
        arg={"text": text, "status": status}, timeout=timeout)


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
    # 用户语言偏好持久化在服务端，先显式复位到中文，避免上一轮 e2e 的 ur/en 残留影响断言。
    page.select_option("#lang-select", "zh")
    page.wait_for_function("() => document.documentElement.dir !== 'rtl'", timeout=10000)
    page.wait_for_timeout(400)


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


def cleanup(wh_ids, return_ids, handover_ids):
    w = ",".join(str(x) for x in wh_ids if x) or "0"
    psql(
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (warehouse_id IN ({w}) OR material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id IN ({w})));"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND (warehouse_id IN ({w}) OR stock_id={STOCK});"
        f"DELETE FROM wm_production_issue_line WHERE tenant_id='000000' AND issue_id IN (SELECT issue_id FROM wm_production_issue WHERE tenant_id='000000' AND issue_code LIKE 'T26ISS-%');"
        "DELETE FROM wm_production_issue WHERE tenant_id='000000' AND issue_code LIKE 'T26ISS-%';"
    )
    for rid in return_ids:
        psql(f"DELETE FROM wm_material_return_line WHERE return_id={rid}; DELETE FROM wm_material_return WHERE return_id={rid};")
    for hid in handover_ids:
        psql(f"DELETE FROM wm_material_handover_line WHERE handover_id={hid}; DELETE FROM wm_material_handover WHERE handover_id={hid};")
    psql(
        f"DELETE FROM wm_transfer_line WHERE transfer_id={TR1}; DELETE FROM wm_transfer WHERE transfer_id={TR1};"
        f"DELETE FROM bd_material WHERE material_id={M_ID};"
    )


def main():
    admin_tok = login_token("admin")
    wh = api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "E2E22仓-" + SUF}, admin_tok).get("data") or {}
    wh_id, wh_code = str(wh.get("warehouse_id") or ""), wh.get("warehouse_code") or ""
    area = api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "E2E22A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok).get("data") or {}
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    locs = []
    for name in ["E22L1", "E22L2"]:
        locs.append(api_call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, admin_tok).get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    wh2 = api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "E2E22目标仓-" + SUF}, admin_tok).get("data") or {}
    wh2_id, wh2_code = str(wh2.get("warehouse_id") or ""), wh2.get("warehouse_code") or ""
    area2 = api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh2_id, "areaName": "E2E22B区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok).get("data") or {}
    area2_id, area2_code = str(area2.get("area_id") or ""), area2.get("area_code") or ""
    loc4 = api_call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area2_id, "locationName": "E22L4", "enableFlag": 1}, admin_tok).get("data") or {}
    loc4_id, loc4_code = str(loc4.get("location_id") or ""), loc4.get("location_code") or ""
    check("setup warehouses/areas/3 locations", bool(wh_id and area_id and loc1_id and loc2_id and wh2_id and area2_id and loc4_id), (wh_id, wh2_id))
    psql(
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES ({M_ID}, '{CODE_M}', 'E2E22测试物料', 'E22-S', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES ({STOCK}, '000000', {M_ID}, '{CODE_M}', 'E2E22测试物料', 'E22-S', '26', '件', {wh_id}, '{wh_code}', 'E2E22仓', {area_id}, '{area_code}', 'E2E22A区', {loc1_id}, '{loc1_code}', 'E22L1', 20, 0, 10, 200, 0, 1, 1, '2026-12-01', '0', now());"
        f"INSERT INTO wm_transfer (transfer_id, transfer_no, from_warehouse_id, from_warehouse_code, from_warehouse_name, from_area_id, from_area_code, from_area_name, to_warehouse_id, to_warehouse_code, to_warehouse_name, to_area_id, to_area_code, to_area_name, transfer_type, total_quantity, status, operator_name, transfer_date, tenant_id, del_flag, create_by, create_time) VALUES "
        f"({TR1}, 'TR-E2E22-{SUF}', {wh_id}, '{wh_code}', 'E2E22仓', {area_id}, '{area_code}', 'E2E22A区', {wh2_id}, '{wh2_code}', 'E2E22目标仓', {area2_id}, '{area2_code}', 'E2E22B区', 'NORMAL', 2, 'APPROVED', 'E2E操作员', CURRENT_DATE, '000000', '0', 1, now());"
        f"INSERT INTO wm_transfer_line (line_id, transfer_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, from_location_id, from_location_code, from_location_name, to_location_id, to_location_code, to_location_name, quantity, tenant_id, del_flag, create_by, create_time) VALUES "
        f"({TR1L}, {TR1}, {M_ID}, '{CODE_M}', 'E2E22测试物料', 'E22-S', '26', '件', {loc1_id}, '{loc1_code}', 'E22L1', {loc4_id}, '{loc4_code}', 'E22L4', 2, '000000', '0', 1, now());"
    )
    iss = api_call("/api/v1/erp/wm/productionissue", "POST", {"issueCode": ISS_CODE, "warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "2", "requiredQty": "2", "currentQty": "0"}]}, admin_tok).get("data") or {}
    iss_id, iss_line = iss.get("issue_id"), ((iss.get("lines") or [{}])[0]).get("line_id")
    psql(f"UPDATE wm_production_issue_line SET current_qty=0, issued_qty=0, short_qty=required_qty, line_status='PENDING' WHERE issue_id={iss_id}; UPDATE wm_production_issue SET status='CREATED' WHERE issue_id={iss_id};")
    check("setup issue & transfer fixtures", bool(iss_id and psql(f"SELECT COUNT(*) FROM wm_transfer WHERE transfer_id={TR1}") == "1"))
    return_ids, handover_ids = [], []
    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=CHROME, headless=True)
            ctx = browser.new_context(viewport={"width": 1440, "height": 950})
            page = ctx.new_page()
            attach(page)
            login(page, "admin")
            nav(page, "/wm/pda-exec", "#px-search")
            ptext = page.inner_text(".page")
            check("PDA execution page title & 4 tabs localized", "PDA 执行台" in ptext and all(x in ptext for x in ["生产发料", "生产退料", "上料交接", "库存移库"]), ptext[:220])
            # ===== 生产发料 =====
            row = page.locator(f'#px-list tbody tr:has-text("{ISS_CODE}")').first
            check("issue tab lists fixture issue", row.count() == 1 and "CREATED" in row.inner_text(), row.inner_text()[:120] if row.count() else "missing")
            row.locator(".pda-open").click()
            page.wait_for_selector(".px-line", timeout=8000)
            page.fill(".px-line .px-qty", "2")
            page.fill(".px-line .px-loc", loc1_code)
            page.screenshot(path=str(SHOTS / "zh_wm_pda_exec_issue_detail.png"))
            page.click(".px-pick")
            page.wait_for_function("() => { const m = document.querySelector('.modal'); return m && m.innerText.includes('ISSUED'); }", timeout=20000)
            check("issue pick refreshed modal shows ISSUED (single line completes)", "ISSUED" in page.inner_text(".modal"), page.inner_text(".modal")[:200])
            page.click(".modal .modal-close")
            wait_row_status(page, ISS_CODE, "COMPLETED")
            row = page.locator(f'#px-list tbody tr:has-text("{ISS_CODE}")').first
            check("issue row COMPLETED & stock deducted to 18",
                  "COMPLETED" in row.inner_text() and wait_db(f"SELECT (stock_quantity = 18)::text FROM wm_material_stock WHERE stock_id={STOCK}", "true"),
                  (row.inner_text()[:120], psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id={STOCK}")))
            page.screenshot(path=str(SHOTS / "zh_wm_pda_exec.png"))
            # 依据刚才发料流水创建退料与交接草稿
            tx_id = psql(f"SELECT tx_id FROM wm_material_stock_tx WHERE source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id={iss_id} ORDER BY tx_id DESC LIMIT 1")
            ret = api_call("/api/v1/erp/wm/return", "POST", {"returnType": "GOOD", "sourceDoc": "E2E退料", "lines": [{"originalIssueTxId": tx_id, "quantity": "2", "locationId": loc1_id}]}, admin_tok).get("data") or {}
            ret_id, ret_no = ret.get("return_id"), ret.get("return_no") or ""
            if ret_id:
                return_ids.append(ret_id)
            hand = api_call("/api/v1/erp/wm/handover", "POST", {"woNo": "WO-E2E22-H-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "2", "fromLocationId": loc1_id, "fromLocationCode": loc1_code, "toLocationId": loc2_id, "toLocationCode": loc2_code}]}, admin_tok).get("data") or {}
            hand_id = hand.get("handover_id")
            if hand_id:
                handover_ids.append(hand_id)
            check("fixture return & handover created from API", bool(ret_id and hand_id), (ret, hand))
            # ===== 生产退料 =====
            page.click('.pda-tab[data-tab="return"]')
            page.wait_for_selector(f'#px-list tbody tr:has-text("{ret_no}")', timeout=8000)
            page.locator(f'#px-list tbody tr:has-text("{ret_no}") .pda-open').first.click()
            page.wait_for_selector(".px-line", timeout=8000)
            page.fill(".px-line .px-qty", "2")
            page.click(".px-confirm")
            page.wait_for_selector("#px-finish", timeout=8000)
            page.click("#px-finish")
            wait_row_status(page, ret_no, "COMPLETED")
            rrow = page.locator(f'#px-list tbody tr:has-text("{ret_no}")').first
            check("return finished COMPLETED & stock back to 20",
                  "COMPLETED" in rrow.inner_text() and wait_db(f"SELECT (stock_quantity = 20)::text FROM wm_material_stock WHERE stock_id={STOCK}", "true"),
                  (rrow.inner_text()[:120], psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id={STOCK}")))
            # ===== 上料交接 =====
            page.click('.pda-tab[data-tab="handover"]')
            page.wait_for_selector(f'#px-list tbody tr:has-text("WO-E2E22-H-{SUF}")', timeout=8000)
            page.locator(f'#px-list tbody tr:has-text("WO-E2E22-H-{SUF}") .pda-open').first.click()
            page.wait_for_selector(".px-line", timeout=8000)
            page.fill(".px-line .px-qty", "2")
            page.click(".px-confirm")
            page.wait_for_selector("#px-finish", timeout=8000)
            page.click("#px-finish")
            wait_row_status(page, "WO-E2E22-H-" + SUF, "SIGNED")
            hrow = page.locator(f'#px-list tbody tr:has-text("WO-E2E22-H-{SUF}")').first
            check("handover signed & stock L1 18 / L2 2", "SIGNED" in hrow.inner_text() and psql(f"SELECT (stock_quantity = 18)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID} AND location_id={loc1_id}") == "true" and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID} AND location_id={loc2_id}") == "true", (hrow.inner_text()[:120], psql(f"SELECT location_id||'|'||stock_quantity FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID}")))
            # ===== 库存移库 =====
            page.click('.pda-tab[data-tab="transfer"]')
            page.wait_for_selector(f'#px-list tbody tr:has-text("TR-E2E22-{SUF}")', timeout=8000)
            page.locator(f'#px-list tbody tr:has-text("TR-E2E22-{SUF}") .pda-open').first.click()
            page.wait_for_selector(".px-line", timeout=8000)
            check("transfer modal shows route and takeoff control", loc1_code in page.inner_text(".modal") and loc4_code in page.inner_text(".modal") and page.locator(".px-takeoff").count() == 1, page.inner_text(".modal")[:200])
            page.click(".px-takeoff")
            page.wait_for_selector("#px-shelf", timeout=8000)
            page.screenshot(path=str(SHOTS / "zh_wm_pda_exec_transfer_detail.png"))
            page.click("#px-shelf")
            wait_row_status(page, "TR-E2E22-" + SUF, "EXECUTED")
            trow = page.locator(f'#px-list tbody tr:has-text("TR-E2E22-{SUF}")').first
            check("transfer EXECUTED & stock W L1 16 / W2 L4 2", "EXECUTED" in trow.inner_text() and psql(f"SELECT (stock_quantity = 16)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID} AND location_id={loc1_id}") == "true" and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE warehouse_id={wh2_id} AND material_id={M_ID} AND location_id={loc4_id}") == "true", (trow.inner_text()[:120], psql(f"SELECT warehouse_id||'|'||stock_quantity FROM wm_material_stock WHERE material_id={M_ID}")))
            check("TRANSFER_OUT/IN tx rows exist for transfer", psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_TRANSFER' AND source_doc_id={TR1} AND tx_type IN ('TRANSFER_OUT','TRANSFER_IN')") == "2", "")
            # ===== 英文 / RTL =====
            page.select_option("#lang-select", "en")
            page.wait_for_function("() => (document.querySelector('.page')?.innerText || '').includes('PDA Execution Workbench')", timeout=10000)
            en = page.inner_text(".page")
            check("en PDA execution localized", "PDA Execution Workbench" in en and "Production Issue" in en and "Material Return" in en and "Handover" in en and "Stock Transfer" in en, en[:240])
            page.screenshot(path=str(SHOTS / "en_wm_pda_exec.png"))
            page.select_option("#lang-select", "ur")
            page.wait_for_function("document.documentElement.dir === 'rtl'", timeout=10000)
            check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.dir"))
            page.select_option("#lang-select", "zh")
            page.wait_for_timeout(600)
            ctx.close()
            browser.close()
    finally:
        cleanup([wh_id, wh2_id], return_ids, handover_ids)
        try:
            for lid in [loc1_id, loc2_id, loc4_id]:
                if lid:
                    api_call(f"/api/v1/erp/wm/storagelocation/{lid}", "DELETE", token=admin_tok)
            for aid in [area_id, area2_id]:
                if aid:
                    api_call(f"/api/v1/erp/wm/storagearea/{aid}", "DELETE", token=admin_tok)
            for wid in [wh_id, wh2_id]:
                if wid:
                    api_call(f"/api/v1/erp/wm/warehouse/{wid}", "DELETE", token=admin_tok)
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
    print(f"Day 20 e2e_phase22 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
