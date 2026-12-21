#!/usr/bin/env python3
"""hede_ERP Day 16 / Batch B-1 前端端到端（erp/wm 仓储核心 9 个页面）：
仓库设置（新建/编辑/仓库树/导出/删除）、库区（新建）、库位（批量生成）、
到货通知（新建含明细/提交/转收货/终止剩余被拒）、上架规则（新建/推荐试算/删除）、
拣货规则（新建/删除）、条码（新建/编辑/停用/导出）、序列号档案（标签/编辑备注/删除被拒）、
库存报表（汇总/库龄/周转率）、英文与 RTL 切换。

用法：python3 poc/e2e_phase18.py [截图输出目录]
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


def wait_toast(page, text, timeout=8000):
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
    page.wait_for_timeout(450)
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


def close_modal(page):
    page.click(".modal .modal-close")
    page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=5000)


def main():
    admin_tok = login_token("admin")
    # 预置：测试仓库 / 物料 / 序列号
    wh_name = "UI-T18仓-" + SUF
    wh_res = api_call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": wh_name, "location": "UI测试"}, admin_tok)
    wh_id = str((wh_res.get("data") or {}).get("warehouse_id") or "")
    check("setup warehouse via API", bool(wh_id), wh_res)
    opts = (api_call("/api/v1/erp/common/options", token=admin_tok).get("data") or {})
    mat0 = (opts.get("materials") or [{}])[0]
    mat_id = str(mat0.get("material_id") or "")
    sn_code = "SN-UI-" + SUF
    sn_res = api_call("/api/v1/erp/wm/sns", "POST", {"snCode": sn_code, "materialId": mat_id}, admin_tok)
    sn_id = str((sn_res.get("data") or {}).get("sn_id") or "")
    check("setup serial number fixture via bill API", bool(sn_id), sn_res)
    area_res = api_call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "UI库区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin_tok)
    area = area_res.get("data") or {}
    area_id = str(area.get("area_id") or "")
    check("setup storage area via API", bool(area_id), area_res)
    area_code = str(area.get("area_code") or "")

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 950})
        page = ctx.new_page()
        attach(page)
        login(page, "admin")

        # ==================== 仓库设置 ====================
        print("== 仓库设置 ==")
        nav(page, "/wm/warehouse", "#wh-new-btn")
        check("wm warehouse page title localized", "仓库设置" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.click("#wh-new-btn")
        page.wait_for_selector("#wh-save", timeout=6000)
        page.fill("#wh-name", "UI仓库-" + SUF)
        page.fill("#wh-location", "UI地址")
        page.click("#wh-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        page.wait_for_selector(f'.page tbody tr:has-text("UI仓库-{SUF}")', timeout=6000)
        check("warehouse created & listed (auto code)", True)
        page.locator(f'.page tbody tr:has-text("UI仓库-{SUF}") [data-act="edit"]').first.click()
        page.wait_for_selector("#wh-save", timeout=6000)
        page.fill("#wh-name", "UI仓库改-" + SUF)
        page.fill("#wh-manager", "仓管员")
        page.click("#wh-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        check("warehouse edited & listed", page.locator(f'.page tbody tr:has-text("UI仓库改-{SUF}")').count() == 1, "")
        page.click("#wh-tree-btn")
        page.wait_for_selector(".modal", timeout=6000)
        tree_text = page.inner_text(".modal")
        check("warehouse tree modal shows hierarchy", "仓库树" in tree_text and ("UI库区-" + SUF) in tree_text, tree_text[:160])
        page.screenshot(path=str(SHOTS / "zh_wm_warehouse.png"))
        close_modal(page)
        with page.expect_download(timeout=8000) as dl_info:
            page.click("#wh-export-btn")
        dl = dl_info.value
        check("warehouse export downloads xlsx", dl.suggested_filename == "warehouses.xlsx", dl.suggested_filename)
        wait_toast(page, "保存成功")
        page.locator(f'.page tbody tr:has-text("UI仓库改-{SUF}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(650)
        check("warehouse deleted", page.locator(f'.page tbody tr:has-text("UI仓库改-{SUF}")').count() == 0, "")

        # ==================== 库区管理 ====================
        print("== 库区管理 ==")
        nav(page, "/wm/storage-area", "#ar-new-btn")
        check("wm storage area page title localized", "库区管理" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.click("#ar-new-btn")
        page.wait_for_selector("#ar-save", timeout=6000)
        page.select_option("#ar-wh", wh_id)
        page.fill("#ar-name", "UI库区二-" + SUF)
        page.click("#ar-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        page.wait_for_selector(f'.page tbody tr:has-text("UI库区二-{SUF}")', timeout=6000)
        check("storage area created & listed", True)

        # ==================== 库位管理 ====================
        print("== 库位管理 ==")
        nav(page, "/wm/storage-location", "#lc-batch-btn")
        check("wm storage location page title localized", "库位管理" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.click("#lc-batch-btn")
        page.wait_for_selector("#bg-run", timeout=6000)
        page.select_option("#bg-wh", wh_id)
        page.wait_for_function("() => document.querySelectorAll('#bg-area option').length >= 1", timeout=6000)
        page.wait_for_timeout(300)
        page.select_option("#bg-area", area_id)
        page.fill("#bg-rs", "1")
        page.fill("#bg-re", "1")
        page.fill("#bg-col", "1")
        page.fill("#bg-layer", "1")
        page.click("#bg-run")
        wait_toast(page, "库位")
        page.wait_for_timeout(700)
        page.wait_for_selector(f'.page tbody tr:has-text("{area_code}-R01C01L01")', timeout=6000)
        check("storage location batch generated & listed", True)
        page.screenshot(path=str(SHOTS / "zh_wm_storage_location.png"))

        # ==================== 到货通知 ====================
        print("== 到货通知 ==")
        nav(page, "/wm/arrival-notice", "#an-new-btn")
        check("wm arrival notice page title localized", "到货通知" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.click("#an-new-btn")
        page.wait_for_selector("#an-save", timeout=8000)
        page.fill("#an-name", "UI到货-" + SUF)
        page.fill("#an-po", "PO-UI-" + SUF)
        page.fill("#an-vendor", "UI供应商")
        page.click("#an-add-line")
        page.wait_for_selector(".an-line", timeout=5000)
        page.fill(".an-line .an-line-qty", "6")
        page.click("#an-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        page.wait_for_selector(f'.page tbody tr:has-text("UI到货-{SUF}")', timeout=6000)
        row_text = page.locator(f'.page tbody tr:has-text("UI到货-{SUF}")').first.inner_text()
        check("arrival notice created with line & DRAFT", "DRAFT" in row_text and "/ 0" in row_text, row_text[:160])
        page.locator(f'.page tbody tr:has-text("UI到货-{SUF}") [data-act="submit"]').first.click()
        page.wait_for_selector("#sb-run", timeout=6000)
        page.click("#sb-run")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        page.wait_for_selector(f'.page tbody tr:has-text("UI到货-{SUF}"):has-text("APPROVED")', timeout=6000)
        check("arrival notice submitted -> APPROVED", True)
        page.locator(f'.page tbody tr:has-text("UI到货-{SUF}") [data-act="receive"]').first.click()
        wait_toast(page, "收货单")
        page.wait_for_timeout(700)
        check("arrival notice -> receipt created toast", "已生成收货单" in (page.inner_text("#toast") or ""), page.inner_text("#toast"))
        page.locator(f'.page tbody tr:has-text("UI到货-{SUF}") [data-act="close"]').first.click()
        page.wait_for_selector("#cl-save", timeout=6000)
        page.fill("#cl-reason", "UI终止测试")
        page.click("#cl-save")
        page.wait_for_timeout(900)
        cl_err = page.inner_text("#cl-error")
        check("close remainder blocked while draft receipt pending", "收货" in cl_err, cl_err)
        page.screenshot(path=str(SHOTS / "zh_wm_arrival_notice.png"))
        close_modal(page)

        # ==================== 上架规则 & 推荐 ====================
        print("== 上架规则 / 推荐 ==")
        nav(page, "/wm/putaway-rule", "#rl-new-btn")
        check("wm putaway rule page title localized", "上架规则" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.click("#rl-new-btn")
        page.wait_for_selector("#rl-save", timeout=6000)
        page.fill("#rl-name", "UI上架-" + SUF)
        page.select_option("#rl-wh", wh_id)
        page.click("#rl-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        page.wait_for_selector(f'.page tbody tr:has-text("UI上架-{SUF}")', timeout=6000)
        check("putaway rule created (auto PR code & strategy)", "NEAREST_EMPTY" in page.locator(f'.page tbody tr:has-text("UI上架-{SUF}")').first.inner_text(), "")
        page.click("#rl-rec-btn")
        page.wait_for_selector("#rc-run", timeout=6000)
        page.select_option("#rc-wh", wh_id)
        page.fill("#rc-qty", "1")
        page.click("#rc-run")
        page.wait_for_selector("#rc-result .detail-item", timeout=6000)
        rec_text = page.inner_text("#rc-result")
        check("putaway recommendation renders result details", "推荐资格" in rec_text and "可用数量" in rec_text, rec_text[:160])
        close_modal(page)
        page.locator(f'.page tbody tr:has-text("UI上架-{SUF}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(650)
        check("putaway rule deleted", page.locator(f'.page tbody tr:has-text("UI上架-{SUF}")').count() == 0, "")

        # ==================== 拣货规则 ====================
        print("== 拣货规则 ==")
        nav(page, "/wm/picking-rule", "#rl-new-btn")
        check("wm picking rule page title localized", "拣货规则" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.click("#rl-new-btn")
        page.wait_for_selector("#rl-save", timeout=6000)
        page.fill("#rl-name", "UI拣货-" + SUF)
        page.select_option("#rl-wh", wh_id)
        page.click("#rl-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        prow = page.locator(f'.page tbody tr:has-text("UI拣货-{SUF}")').first.inner_text()
        check("picking rule created with FIFO", "FIFO" in prow, prow[:160])
        page.locator(f'.page tbody tr:has-text("UI拣货-{SUF}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(650)
        check("picking rule deleted", page.locator(f'.page tbody tr:has-text("UI拣货-{SUF}")').count() == 0, "")

        # ==================== 条码管理 ====================
        print("== 条码管理 ==")
        bc_code = "UI-BC-" + SUF
        nav(page, "/wm/barcode", "#bc-new-btn")
        check("wm barcode page title localized", "条码管理" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.click("#bc-new-btn")
        page.wait_for_selector("#bc-save", timeout=6000)
        page.fill("#bc-code", bc_code)
        page.select_option("#bc-material", mat_id)
        page.click("#bc-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        page.wait_for_selector(f'.page tbody tr:has-text("{bc_code}")', timeout=6000)
        check("barcode created ACTIVE", "ACTIVE" in page.locator(f'.page tbody tr:has-text("{bc_code}")').first.inner_text(), "")
        page.locator(f'.page tbody tr:has-text("{bc_code}") [data-act="edit"]').first.click()
        page.wait_for_selector("#bc-save", timeout=6000)
        page.fill("#bc-remark", "UI备注")
        page.click("#bc-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        with page.expect_download(timeout=8000) as dl_info2:
            page.click("#bc-export-btn")
        check("barcode export downloads xlsx", dl_info2.value.suggested_filename == "barcodes.xlsx", dl_info2.value.suggested_filename)
        page.locator(f'.page tbody tr:has-text("{bc_code}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(700)
        bc_row = page.locator(f'.page tbody tr:has-text("{bc_code}")').first.inner_text()
        check("barcode delete -> INACTIVE mapping", "INACTIVE" in bc_row, bc_row[:160])

        # ==================== 序列号档案 ====================
        print("== 序列号档案 ==")
        nav(page, "/wm/sn-archive", "#sn-search")
        check("wm sn archive page title localized", "序列号档案" in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        page.fill("#sn-search", sn_code)
        page.click("#sn-search-btn")
        page.wait_for_timeout(600)
        page.wait_for_selector(f'.page tbody tr:has-text("{sn_code}")', timeout=6000)
        page.locator(f'.page tbody tr:has-text("{sn_code}") [data-act="label"]').first.click()
        page.wait_for_selector(".modal", timeout=6000)
        lab_text = page.inner_text(".modal")
        check("sn label modal shows trace code", "追溯标签" in lab_text and sn_code in lab_text and mat0.get("material_code") in lab_text, lab_text[:160])
        close_modal(page)
        page.locator(f'.page tbody tr:has-text("{sn_code}") [data-act="edit"]').first.click()
        page.wait_for_selector("#sne-save", timeout=6000)
        page.fill("#sne-remark", "UI序列号备注")
        page.click("#sne-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(650)
        page.locator(f'.page tbody tr:has-text("{sn_code}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "不可删除")
        check("sn delete rejected by backend guard with localized toast", "不可删除" in (page.inner_text("#toast") or ""), page.inner_text("#toast"))
        page.screenshot(path=str(SHOTS / "zh_wm_sn_archive.png"))

        # ==================== 库存报表 ====================
        print("== 库存报表 ==")
        nav(page, "/wm/report", "#rp-sum-body table")
        page.wait_for_timeout(600)
        sum_text = page.inner_text("#rp-sum-body")
        age_text = page.inner_text("#rp-age-body")
        trn_text = page.inner_text("#rp-trn-body")
        check("report summary table renders categories", "分类名称" in sum_text and "金额" in sum_text and len(sum_text.splitlines()) >= 2, sum_text[:160])
        check("report aging table renders buckets", "库龄区间" in age_text and len(age_text.splitlines()) >= 2, age_text[:160])
        check("report turnover table renders months", "月份" in trn_text and "周转率" in trn_text and len(trn_text.splitlines()) >= 2, trn_text[:160])
        page.screenshot(path=str(SHOTS / "zh_wm_report.png"))

        # ==================== 英文切换 / RTL ====================
        print("== 英文切换 / RTL ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        nav(page, "/wm/warehouse", "#wh-new-btn")
        en_wh = page.inner_text(".page")
        check("en warehouse page localized (Warehouses / New warehouse)", "Warehouses" in en_wh and "New warehouse" in en_wh, en_wh[:200])
        page.screenshot(path=str(SHOTS / "en_wm_warehouse.png"))
        nav(page, "/wm/report", "#rp-sum-body table")
        page.wait_for_timeout(500)
        en_rp = page.inner_text(".page")
        check("en report page localized (Inventory Reports / Inventory summary)", "Inventory Reports" in en_rp and "Inventory summary" in en_rp, en_rp[:200])
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1000)
        check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.dir"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()
        browser.close()

    # 清理：仓库/库区/库位（库位无库存）、序列号 fixture；到货通知保留
    if sn_id:
        api_call(f"/api/v1/erp/wm/sns/{sn_id}", "DELETE", token=admin_tok)
    locs = ((api_call(f"/api/v1/erp/wm/storagelocation/list?warehouseId={wh_id}", token=admin_tok).get("data") or {}).get("items") or [])
    for loc in locs:
        api_call(f"/api/v1/erp/wm/storagelocation/{loc.get('location_id')}", "DELETE", token=admin_tok)
    areas = api_call(f"/api/v1/erp/wm/storagearea/list?warehouseId={wh_id}", token=admin_tok).get("data", {}).get("items") or []
    for a in areas:
        api_call(f"/api/v1/erp/wm/storagearea/{a.get('area_id')}", "DELETE", token=admin_tok)
    if wh_id:
        api_call(f"/api/v1/erp/wm/warehouse/{wh_id}", "DELETE", token=admin_tok)

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
