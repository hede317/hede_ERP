#!/usr/bin/env python3
"""hede_ERP Day 21 / Batch B-6 前端端到端：
库存台账“可用量”弹窗（/api/v1/erp/wm/stock/availability：在库/预留/合格/冻结/过期 + 批次不可供原因）、
仓库设置“孪生”弹窗（/api/v1/erp/wm/warehouse/{id}/twin：库区库位状态与库存快照）、
既有单据页（销售出库/其他入库/其他出库/库存调拨/仓储预留）后端回归可用、英文与 RTL 切换。

用法：python3 poc/e2e_phase24.py [截图输出目录]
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
M_ID = "9900002401"
CODE_M = "E2E24MAT-" + SUF
ST1, ST2, ST3, ST4 = "9900002411", "9900002412", "9900002413", "9900002414"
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
    page.wait_for_timeout(450)
    page.evaluate("window.scrollTo(0, 0)")


def close_modal(page):
    page.click(".modal .modal-close")
    page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=5000)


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


def main():
    admin_tok = login_token("admin")
    cleanup_sql = (
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND material_stock_id IN ({ST1},{ST2},{ST3},{ST4});"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND stock_id IN ({ST1},{ST2},{ST3},{ST4});"
        f"DELETE FROM bd_material WHERE material_id IN ({M_ID});"
    )
    psql(cleanup_sql)
    wh_name = "E2E24仓-" + SUF
    wh = (api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": wh_name}, admin_tok).get("data") or {})
    wh_id, wh_code = str(wh.get("warehouse_id") or ""), wh.get("warehouse_code") or ""
    area = (api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "E2E24A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok).get("data") or {})
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    locs = []
    for name in ["E2E24L1", "E2E24L2"]:
        locs.append(api_call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, admin_tok).get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    check("setup warehouse/area/2 locations", bool(wh_id and area_id and loc1_id and loc2_id))
    psql(
        "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, "
        "tracking_version, tracking_stage, base_uom_id, status, is_serial_manage, is_batch_manage, inspection_required, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M_ID}, '{CODE_M}', 'E2E24可供物料', 'E24-P', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, "
        f"base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, "
        f"location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, "
        f"tracking_version, recpt_date, del_flag, create_time) VALUES "
        f"({ST1}, '000000', 1, {M_ID}, '{CODE_M}', 'E2E24可供物料', 'E24-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', '{wh_name}', {area_id}, '{area_code}', 'E2E24A区', {loc1_id}, '{loc1_code}', 'E2E24L1', 10, 0, 10, 100, 0, 1, 1, '2026-12-01', '0', now()),"
        f"({ST2}, '000000', 1, {M_ID}, '{CODE_M}', 'E2E24可供物料', 'E24-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', '{wh_name}', {area_id}, '{area_code}', 'E2E24A区', {loc2_id}, '{loc2_code}', 'E2E24L2', 4, 0, 10, 40, 0, 1, 1, '2026-12-01', '0', now()),"
        f"({ST3}, '000000', 1, {M_ID}, '{CODE_M}', 'E2E24可供物料', 'E24-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', '{wh_name}', {area_id}, '{area_code}', 'E2E24A区', {loc1_id}, '{loc1_code}', 'E2E24L1', 2, 0, 10, 20, 1, 1, 1, '2026-12-01', '0', now()),"
        f"({ST4}, '000000', 1, {M_ID}, '{CODE_M}', 'E2E24可供物料', 'E24-P', '26', '件', NULL, 'E2E24BATCH-{SUF}', {wh_id}, '{wh_code}', '{wh_name}', {area_id}, '{area_code}', 'E2E24A区', {loc2_id}, '{loc2_code}', 'E2E24L2', 3, 0, 10, 30, 0, 1, 1, '2026-12-01', '0', now());"
    )
    check("fixture material & 4 stock rows inserted", psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id IN ({ST1},{ST2},{ST3},{ST4})") == "4")
    av = (api_call(f"/api/v1/erp/wm/stock/availability?materialId={M_ID}&warehouseId={wh_id}", token=admin_tok).get("data") or {})
    check("API availability fixture (on_hand 19 / eligible 14 / frozen 2)",
          float(av.get("on_hand_qty") or 0) == 19 and float(av.get("eligible_qty") or 0) == 14 and float(av.get("frozen_qty") or 0) == 2,
          (av.get("on_hand_qty"), av.get("eligible_qty"), av.get("frozen_qty")))

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 950})
        page = ctx.new_page()
        attach(page)
        login(page, "admin")

        print("== 库存台账 可用量弹窗 ==")
        nav(page, "/wm/material_stock", "#stock-search")
        page.fill("#stock-search", CODE_M)
        page.click("#stock-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{CODE_M}")', timeout=8000)
        row = page.locator(f'.page tbody tr:has-text("{CODE_M}")').first
        check("stock row shows availability action", row.locator("[data-avail-material]").count() == 1)
        row.locator("[data-avail-material]").click()
        page.wait_for_selector(".modal", timeout=8000)
        page.wait_for_timeout(500)
        modal_text = page.inner_text(".modal")
        check("availability modal renders summary & lots",
              "库存可供量解释" in modal_text and "在库量" in modal_text and "19" in modal_text
              and "合格可供量" in modal_text and "14" in modal_text and "冻结量" in modal_text and "2" in modal_text,
              modal_text[:300])
        check("availability modal shows batch reason for unverified batch",
              "BATCH_UNVERIFIED" in modal_text and CODE_M in modal_text, modal_text[:300])
        page.screenshot(path=str(SHOTS / "zh_wm_availability.png"))
        close_modal(page)

        print("== 仓库设置 孪生弹窗 ==")
        nav(page, "/wm/warehouse", "#wh-new-btn")
        page.fill("#wh-search", wh_name)
        page.click("#wh-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{wh_name}")', timeout=8000)
        wh_row = page.locator(f'.page tbody tr:has-text("{wh_name}")').first
        check("warehouse row shows twin action", wh_row.locator('[data-act="twin"]').count() == 1)
        wh_row.locator('[data-act="twin"]').click()
        page.wait_for_selector(".modal", timeout=8000)
        page.wait_for_timeout(600)
        twin_text = page.inner_text(".modal")
        twin_rows = page.locator(".modal tbody tr").count()
        check("twin modal renders counts & area/location statuses",
              "仓库孪生快照" in twin_text and "库位总数" in twin_text and "2" in twin_text
              and "占用库位" in twin_text and "锁定库位" in twin_text
              and "OCCUPIED" in twin_text and "LOCKED" in twin_text, twin_text[:300])
        check("twin modal lists positive stock items", twin_rows == 4 and CODE_M in twin_text, (twin_rows, twin_text[:200]))
        page.screenshot(path=str(SHOTS / "zh_wm_twin.png"))
        close_modal(page)

        print("== 既有单据页回归（沿用旧 REST 页面） ==")
        for path, sel, name in [
            ("/wm/sales_issue", "#btn-new-issue", "销售出库"),
            ("/wm/misc_recpt", ".page-head h1", "其他入库"),
            ("/wm/misc_issue", ".page-head h1", "其他出库"),
            ("/wm/transfer", ".page-head h1", "库存调拨"),
            ("/wm/reservation", ".page-head h1", "仓储预留"),
        ]:
            nav(page, path, sel)
            heading = page.inner_text(".page-head h1")
            check(f"{name} page renders with new backend", bool(heading.strip()), heading)

        print("== 英文 / RTL ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        nav(page, "/wm/warehouse", "#wh-new-btn")
        page.fill("#wh-search", wh_name)
        page.click("#wh-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{wh_name}")', timeout=8000)
        page.locator(f'.page tbody tr:has-text("{wh_name}")').first.locator('[data-act="twin"]').click()
        page.wait_for_selector(".modal", timeout=8000)
        page.wait_for_timeout(500)
        en_twin = page.inner_text(".modal")
        check("en twin modal localized", "Warehouse twin snapshot" in en_twin and "Total locations" in en_twin and "Occupied" in en_twin, en_twin[:260])
        page.screenshot(path=str(SHOTS / "en_wm_twin.png"))
        close_modal(page)
        nav(page, "/wm/material_stock", "#stock-search")
        page.fill("#stock-search", CODE_M)
        page.click("#stock-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{CODE_M}")', timeout=8000)
        page.locator(f'.page tbody tr:has-text("{CODE_M}")').first.locator("[data-avail-material]").click()
        page.wait_for_selector(".modal", timeout=8000)
        page.wait_for_timeout(400)
        en_av = page.inner_text(".modal")
        check("en availability modal localized", "Stock availability" in en_av and "Eligible qty" in en_av and "Frozen" in en_av, en_av[:260])
        page.screenshot(path=str(SHOTS / "en_wm_availability.png"))
        close_modal(page)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1000)
        check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.dir"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()
        browser.close()

    psql(cleanup_sql)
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
    print(f"Day 21 e2e_phase24 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
