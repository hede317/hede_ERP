#!/usr/bin/env python3
"""hede_ERP Day 18 / Batch B-3 前端端到端（erp/wm 仓储第三批 2 个页面）：
收货入库（新建草稿含动态行 → 提交审批 → 上架确认选库位 → 执行入库 → 详情/导出）与
PDA 作业台（待办汇总、基础数据同步、PDA 收货待办列表），以及英文与 RTL 切换。

用法：python3 poc/e2e_phase20.py [截图输出目录]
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
M_ID = "9900001201"
M_CODE = "UI20MAT-" + SUF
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
    if not wh_id:
        return
    ids = f"SELECT receive_id FROM wm_material_receive WHERE warehouse_id = {wh_id}"
    psql(
        f"DELETE FROM wm_material_stock_tx WHERE source_doc_type = 'WM_MATERIAL_RECEIVE' AND source_doc_id IN ({ids});"
        f"DELETE FROM wm_purchase_receive_writeback WHERE receive_id IN ({ids});"
        f"DELETE FROM wm_material_receive_detail WHERE receive_id IN ({ids});"
        f"DELETE FROM wm_material_receive_line WHERE receive_id IN ({ids});"
        f"DELETE FROM wm_material_receive WHERE warehouse_id = {wh_id};"
        f"DELETE FROM wm_material_stock_tx WHERE material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id = {wh_id});"
        f"DELETE FROM wm_material_stock WHERE warehouse_id = {wh_id};"
        f"DELETE FROM bd_material WHERE material_id = {M_ID};"
    )


def main():
    admin_tok = login_token("admin")
    wh_res = api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "UI20仓-" + SUF}, admin_tok)
    wh = wh_res.get("data") or {}
    wh_id = str(wh.get("warehouse_id") or "")
    ar_res = api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "UI20A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok)
    area = ar_res.get("data") or {}
    area_id = str(area.get("area_id") or "")
    locs = []
    for name in ["UI20L1", "UI20L2"]:
        locs.append(api_call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, admin_tok).get("data") or {})
    loc1 = locs[0]
    check("setup warehouse/area/locations", bool(wh_id and area_id and loc1.get("location_id")), (wh_id, area_id))
    psql(
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES ({M_ID}, '{M_CODE}', 'UI20测试物料', 'UI20SPEC', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0');"
    )
    check("setup material fixture", psql(f"SELECT COUNT(*) FROM bd_material WHERE material_id={M_ID}") == "1")

    # 预置一条 APPROVED 的 PDA 收货待办（另一条走 UI 全流程）
    pda_draft = api_call("/api/v1/erp/wm/receive", "POST", {"receiveName": "UI20待收货-" + SUF, "warehouseId": wh_id, "vendorName": "UI20供应商", "lines": [{"materialId": int(M_ID), "quantityReceived": "2"}]}, admin_tok).get("data") or {}
    pda_rid = pda_draft.get("receive_id")
    api_call(f"/api/v1/erp/wm/receive/{pda_rid}/submit", "POST", {"selectFlowId": 5}, admin_tok)
    check("setup APPROVED pda receive todo fixture", bool(pda_rid))

    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=CHROME, headless=True)
            ctx = browser.new_context(viewport={"width": 1440, "height": 950})
            page = ctx.new_page()
            attach(page)
            login(page, "admin")

            # ==================== 收货入库 ====================
            print("== 收货入库 ==")
            nav(page, "/wm/receive", "#rv-new-btn")
            check("receive page title localized", "收货入库" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            page.click("#rv-new-btn")
            page.wait_for_selector("#rv2-save", timeout=6000)
            page.fill("#rv2-name", "UI20收货-" + SUF)
            page.select_option("#rv2-wh", wh_id)
            page.fill("#rv2-vendor", "UI20供应商")
            page.fill("#rv2-pur", "PO-UI20-" + SUF)
            page.fill("#rv2-flow", "4")
            page.select_option(".rv-line-material", M_ID)
            page.fill(".rv-line-qty", "3")
            page.click("#rv2-save")
            try:
                page.wait_for_selector("#rv2-save", state="detached", timeout=8000)
            except Exception:
                err_text = page.inner_text("#rv2-error") if page.locator("#rv2-error").count() else "modal not closed"
                check("receive create modal submit error", False, err_text)
                close_modals(page)
            wait_toast(page, "保存成功")
            page.wait_for_timeout(900)
            rrow = page.locator(f'.page tbody tr:has-text("UI20收货-{SUF}")').first
            rtext = rrow.inner_text() if rrow.count() else ""
            check("receive created & listed DRAFT with RC code", rrow.count() == 1 and "RC" in rtext and "DRAFT" in rtext and M_CODE not in rtext, rtext[:160])
            page.screenshot(path=str(SHOTS / "zh_wm_receive.png"))

            rrow.locator('[data-act="submit"]').click()
            page.wait_for_selector("#rv2s-run", timeout=6000)
            check("submit modal prefilled flow 4", page.input_value("#rv2s-flow") == "4", page.input_value("#rv2s-flow"))
            page.click("#rv2s-run")
            page.wait_for_selector("#rv2s-run", state="detached", timeout=7000)
            wait_toast(page, "保存成功")
            page.wait_for_timeout(900)
            rrow = page.locator(f'.page tbody tr:has-text("UI20收货-{SUF}")').first
            check("receive submit -> APPROVED", rrow.count() == 1 and "APPROVED" in rrow.inner_text(), rrow.inner_text()[:140] if rrow.count() else "missing")

            rrow.locator('[data-act="shelf"]').click()
            page.wait_for_selector(".rv-shelf-row", timeout=8000)
            check("shelf modal lists line with location select", page.locator(".rv-shelf-row").count() == 1 and page.locator(".rv-shelf-loc option").count() >= 2, page.locator(".rv-shelf-loc option").count())
            page.click("#rvsh-save")
            page.wait_for_selector("#rvsh-save", state="detached", timeout=7000)
            wait_toast(page, "上架确认完成")
            page.wait_for_timeout(900)
            rrow = page.locator(f'.page tbody tr:has-text("UI20收货-{SUF}")').first
            check("receive shelf -> SHELVED", "SHELVED" in rrow.inner_text(), rrow.inner_text()[:140])

            rrow.locator('[data-act="execute"]').click()
            wait_toast(page, "入库过账完成")
            page.wait_for_timeout(1000)
            rrow = page.locator(f'.page tbody tr:has-text("UI20收货-{SUF}")').first
            check("receive execute -> FINISHED", "FINISHED" in rrow.inner_text(), rrow.inner_text()[:140])
            check("stock posted 3 by UI execute", psql(f"SELECT (stock_quantity = 3)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID}") == "true", psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID}"))

            rrow.locator('[data-act="detail"]').click()
            page.wait_for_selector(".modal", timeout=7000)
            dm = page.inner_text(".modal")
            check("receive detail modal shows header & line with location/SN area", ("UI20收货-" + SUF) in dm and M_CODE in dm and "3" in dm and (loc1.get("location_code") or "L1") in dm, dm[:220])
            page.screenshot(path=str(SHOTS / "zh_wm_receive_detail.png"))
            close_modals(page)
            with page.expect_download(timeout=8000) as dl_info:
                page.click("#rv-export-btn")
            check("receive export downloads xlsx", dl_info.value.suggested_filename == "receives.xlsx", dl_info.value.suggested_filename)
            wait_toast(page, "保存成功")

            # ==================== PDA 作业台 ====================
            print("== PDA 作业台 ==")
            nav(page, "/wm/pda", "#pda-sync-btn")
            check("PDA workbench title localized", "PDA 作业台" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
            pda_text = page.inner_text(".page")
            check("PDA page shows summary cards & basedata counts", "待办汇总" in pda_text and "PDA 收货待办" in pda_text and "PDA 盘点待办" in pda_text and int(page.inner_text("#pda-mat-count")) >= 1, pda_text[:220])
            check("PDA receive todo lists APPROVED receive", page.locator(f'.page tbody tr:has-text("UI20待收货-{SUF}")').count() == 1 and "APPROVED" in page.inner_text(".page"), "")
            st_section = page.locator(".page section.panel:has-text('PDA 盘点待办')").last
            st_section_text = st_section.inner_text() if st_section.count() else ""
            check("PDA stocktaking todo section rendered", st_section.count() == 1 and ("暂无 PDA 盘点任务" in st_section_text or st_section.locator("tbody tr").count() >= 1), st_section_text[:160])
            page.click("#pda-sync-btn")
            wait_toast(page, "已同步基础数据")
            check("PDA sync toast contains material count", "物料" in page.inner_text("#toast"), page.inner_text("#toast"))
            page.screenshot(path=str(SHOTS / "zh_wm_pda.png"))

            # ==================== 英文 / RTL ====================
            print("== 英文 / RTL ==")
            page.select_option("#lang-select", "en")
            page.wait_for_timeout(1200)
            nav(page, "/wm/receive", "#rv-new-btn")
            en_r = page.inner_text(".page")
            check("en receive page localized", "Material Receiving" in en_r and "New receipt" in en_r, en_r[:220])
            page.screenshot(path=str(SHOTS / "en_wm_receive.png"))
            nav(page, "/wm/pda", "#pda-sync-btn")
            en_p = page.inner_text(".page")
            check("en PDA page localized", "PDA Workbench" in en_p and "Sync basedata" in en_p, en_p[:220])
            page.screenshot(path=str(SHOTS / "en_wm_pda.png"))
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
    print(f"Day 18 e2e_phase20 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
