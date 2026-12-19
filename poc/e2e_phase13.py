#!/usr/bin/env python3
"""hede_ERP Day 8 前端端到端：资产折旧（计提/过账）/ 往来核销 / 账龄未核销列 / 仓储预留（预留/释放/出库）/
序列号管理（生成/出库）/ 序列号规则（新建/删除）/ MRP BOM 展开 / 现金流量表按期间 + 英文切换。

用法：python3 poc/e2e_phase13.py [截图输出目录]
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
SUF = str(int(time.time()) % 100000)
ASSET_NO = "UI-FA-" + SUF
RULE_CODE = "UI-SN-" + SUF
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
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text:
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


def admin_token():
    c = api_call("/auth/code")["data"]
    return api_call("/auth/login", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]


def reset_lang(username="admin"):
    try:
        c = api_call("/auth/code")["data"]
        tok = api_call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
        api_call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
    except Exception:
        pass


def main():
    reset_lang()
    tok = admin_token()
    # ---- 预置数据：一张待折旧资产（2400 / 12 月 = 200/月） ----
    api_call("/api/v1/erp/fin/assets", "POST", {
        "assetNo": ASSET_NO, "assetName": "UI折旧设备", "categoryId": "1", "originalValue": "2400", "salvageValue": "0",
        "usefulLife": "12", "depreciationMethod": "STRAIGHT_LINE", "acquisitionDate": "2026-12-01",
        "cumulativeDepreciation": "0", "netBookValue": "2400",
    }, tok)
    periods = api_call("/api/v1/erp/fin/period-closes", token=tok)["data"]["items"]
    dec = next((p for p in periods if p.get("fiscal_year") == 2026 and p.get("period_no") == 12), None)
    pid12 = str(dec["period_id"]) if dec else "12"
    stocks = api_call("/api/v1/erp/wm/stock?page=1&pageSize=200", token=tok)["data"]["items"]
    pick = next((x for x in stocks if float(x.get("available_quantity") or 0) >= 1 and float(x.get("stock_quantity") or 0) >= 1), None)

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page)
        login(page, "admin")
        nav_text = page.inner_text("#nav")
        check("admin nav has Day 8 pages", all(x in nav_text for x in ["资产折旧", "往来核销", "仓储预留", "序列号管理", "序列号规则"]), nav_text[:240])

        # ==================== 资产折旧 ====================
        print("== 资产折旧 ==")
        nav(page, "/fin/depreciation", "#dep-run")
        check("depreciation page zh head & buttons", "资产折旧" in page.inner_text(".page") and page.locator("#dep-post").count() == 1, page.inner_text(".page")[:140])
        page.select_option("#dep-period", pid12)
        page.wait_for_timeout(500)
        page.click("#dep-run")
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector(f'.page tbody tr:has-text("{ASSET_NO}") .tag:has-text("已计划")', timeout=8000)
        drow = page.locator(f'.page tbody tr:has-text("{ASSET_NO}")').first.inner_text()
        check("asset depreciation planned row (asset no, 已计划, amount 200)", ASSET_NO in drow and "已计划" in drow and "200" in drow, drow[:180])
        page.click("#dep-post")
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector(f'.page tbody tr:has-text("{ASSET_NO}") .tag:has-text("已过账")', timeout=8000)
        drow = page.locator(f'.page tbody tr:has-text("{ASSET_NO}")').first.inner_text()
        check("asset depreciation posted row (已过账, voucher 记-20261231)", "已过账" in drow and "记-20261231" in drow, drow[:200])
        asset_body = api_call(f"/api/v1/erp/fin/assets/{api_call('/api/v1/erp/fin/assets?page=1&pageSize=50&keyword=' + ASSET_NO, token=tok)['data']['items'][0]['asset_id']}", token=tok)["data"]
        check("asset cumulative 200 & net book value 2200", abs(float(asset_body.get("cumulative_depreciation") or 0) - 200) < 0.01 and abs(float(asset_body.get("net_book_value") or 0) - 2200) < 0.01, asset_body)
        page.screenshot(path=str(SHOTS / "zh_depreciation.png"))

        # ==================== 往来核销 ====================
        print("== 往来核销 ==")
        nav(page, "/fin/settlement", "#stl-new-btn")
        check("settlement page zh head", "往来核销" in page.inner_text(".page"), page.inner_text(".page")[:120])
        page.click("#stl-new-btn")
        page.wait_for_selector("#stl-save")
        page.wait_for_function("document.querySelectorAll('#stl-invoice option').length > 1 && document.querySelectorAll('#stl-receipt option').length > 1", timeout=8000)
        inv_val = page.evaluate("() => { const opts = Array.from(document.querySelectorAll('#stl-invoice option')); const o = opts.find(x => x.textContent.includes('FP20261201000004')); return o ? o.value : ''; }")
        rcp_val = page.evaluate("() => { const opts = Array.from(document.querySelectorAll('#stl-receipt option')).filter(x => x.value); return opts.length ? opts[0].value : ''; }")
        rcp_no = page.evaluate("(v) => { const o = Array.from(document.querySelectorAll('#stl-receipt option')).find(x => x.value === v); return o ? o.textContent.split(' · ')[0] : ''; }", rcp_val)
        check("settlement modal loads AR open invoices (FP20261201000004) & receipts", bool(inv_val) and bool(rcp_val), (inv_val, rcp_val))
        page.select_option("#stl-invoice", inv_val)
        page.select_option("#stl-receipt", rcp_val)
        page.fill("#stl-amount", "2")
        page.fill("#stl-remark", "UI核销")
        page.click("#stl-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        srow = page.locator(".page tbody tr").first.inner_text()
        check("settlement created at top (ST no, AR, invoice, receipt, 2.00)", ("ST" + TODAY) in srow and "FP20261201000004" in srow and rcp_no in srow and "2.00" in srow, (srow[:200], rcp_no))
        page.screenshot(path=str(SHOTS / "zh_settlement.png"))
        page.locator(".page tbody tr").first.locator('[data-act="delete"]').click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        check("settlement deleted from list", "FP20261201000004" not in page.locator(".page tbody tr").first.inner_text() or "2.00" not in page.locator(".page tbody tr").first.inner_text(), page.locator(".page tbody tr").first.inner_text()[:120])

        print("== 账龄未核销列 ==")
        nav(page, "/fin/aging", "#aging-load")
        page.wait_for_selector("#aging-buckets")
        head = page.inner_text(".page table thead")
        check("aging table shows original / settled / outstanding columns", all(x in head for x in ["原金额", "已核销", "未核销余额"]), head[:160])
        page.screenshot(path=str(SHOTS / "zh_aging.png"))

        # ==================== 仓储预留 ====================
        print("== 仓储预留 ==")
        nav(page, "/wm/reservation", "#rsv-new-btn")
        check("reservation page zh head", "仓储预留" in page.inner_text(".page"), page.inner_text(".page")[:120])
        mat_val = str(pick.get("material_id")) if pick else "1"
        wh_val = str(pick.get("warehouse_id")) if pick else "1"
        page.click("#rsv-new-btn")
        page.wait_for_selector("#rsv-save")
        page.select_option("#rsv-material", mat_val)
        page.select_option("#rsv-warehouse", wh_val)
        page.fill("#rsv-qty", "1")
        page.fill("#rsv-source", "UI-RSV")
        page.click("#rsv-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        rrow = page.locator(".page tbody tr").first.inner_text()
        check("reservation created at top (RSV no, 已预留, UI-RSV)", ("RSV" + TODAY) in rrow and "已预留" in rrow and "UI-RSV" in rrow, rrow[:200])
        page.locator(".page tbody tr").first.locator('[data-action="release"]').click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("UI-RSV") .tag:has-text("已释放")', timeout=8000)
        check("reservation released -> 已释放 tag & actions hidden", page.locator('.page tbody tr:has-text("UI-RSV") [data-action="consume"]').count() == 0, "")
        page.click("#rsv-new-btn")
        page.wait_for_selector("#rsv-save")
        page.select_option("#rsv-material", mat_val)
        page.select_option("#rsv-warehouse", wh_val)
        page.fill("#rsv-qty", "1")
        page.fill("#rsv-source", "UI-RSV2")
        page.click("#rsv-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        page.locator('.page tbody tr:has-text("UI-RSV2") [data-action="consume"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("UI-RSV2") .tag:has-text("已出库")', timeout=8000)
        check("reservation consumed -> 已出库 tag", True)
        page.screenshot(path=str(SHOTS / "zh_reservation.png"))

        # ==================== 序列号管理 ====================
        print("== 序列号管理与规则 ==")
        nav(page, "/wm/serial", "#sn-generate-btn")
        check("serial page zh head & generate button", "序列号管理" in page.inner_text(".page") and page.locator("#doc-new-btn").count() == 1, page.inner_text(".page")[:120])
        page.click("#sn-generate-btn")
        page.wait_for_selector("#sn-gen-save")
        page.select_option("#sn-gen-rule", "1")
        page.select_option("#sn-gen-material", "1")
        page.fill("#sn-gen-qty", "2")
        page.fill("#sn-gen-source", "UI-GEN")
        page.click("#sn-gen-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        srow = page.locator(".page tbody tr").first.inner_text()
        check("serial generated (SN+today code, 已登记 tag, material 1)", ("SN" + TODAY) in srow and "已登记" in srow, srow[:200])
        page.locator(".page tbody tr").first.locator('[data-action="issue"]').click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:first-child:has-text("已出库")', timeout=8000)
        check("serial issued -> 已出库 tag & issue button gone", page.locator('.page tbody tr').first.locator('[data-action="issue"]').count() == 0, page.locator(".page tbody tr").first.inner_text()[:160])
        page.screenshot(path=str(SHOTS / "zh_serial.png"))

        nav(page, "/wm/sn-rule", "#doc-new-btn")
        check("serial rule page zh head", "序列号规则" in page.inner_text(".page"), page.inner_text(".page")[:120])
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="rule_code"]', RULE_CODE)
        page.fill('.doc-field[data-col="rule_name"]', "UI序列号规则")
        page.fill('.doc-field[data-col="prefix"]', "UI")
        page.fill('.doc-field[data-col="date_format"]', "yyyyMMdd")
        page.fill('.doc-field[data-col="seq_length"]', "4")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        rr = page.locator(f'.page tbody tr:has-text("{RULE_CODE}")').first.inner_text()
        check("serial rule created & listed (code, name, prefix UI)", RULE_CODE in rr and "UI序列号规则" in rr and "UI" in rr, rr[:160])
        page.locator(f'.page tbody tr:has-text("{RULE_CODE}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        check("serial rule deleted from list", page.locator(f'.page tbody tr:has-text("{RULE_CODE}")').count() == 0, "")
        page.screenshot(path=str(SHOTS / "zh_sn_rule.png"))

        # ==================== MRP BOM 展开 ====================
        print("== MRP BOM 展开 ==")
        nav(page, "/prd/mrp", "#mrp-explode-btn")
        page.click("#mrp-explode-btn")
        page.wait_for_selector("#mrp-explode-save")
        page.select_option("#mrp-parent", "1")
        page.fill("#mrp-qty", "1")
        page.fill("#mrp-planner", "UI计划员")
        page.fill("#mrp-remark", "UI展开")
        page.click("#mrp-explode-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        page.fill("#doc-search", "UI计划员")
        page.click("#doc-search-btn")
        page.wait_for_timeout(700)
        mrow = page.locator(".page tbody tr").first.inner_text()
        check("MRP explode created row (MRP no, 草稿)", ("MRP" + TODAY) in mrow and "草稿" in mrow, mrow[:180])
        page.locator(".page tbody tr").first.locator('[data-act="detail"]').click()
        page.wait_for_selector("#modal-root .modal-backdrop")
        page.wait_for_timeout(500)
        modal_text = page.inner_text("#modal-root")
        check("MRP detail modal shows exploded lines", "物料需求" in modal_text and page.locator("#modal-root tbody tr").count() > 0, modal_text[:180])
        page.screenshot(path=str(SHOTS / "zh_mrp_explode.png"))
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 现金流量表按期间 ====================
        print("== 现金流量表按期间 ==")
        nav(page, "/fin/cash-flow", "#cash-period")
        all_v = page.inner_text("#cash-total-vouchers")
        page.select_option("#cash-period", pid12)
        page.wait_for_function("document.querySelector('#cash-period-note').textContent.includes('2026-12')", timeout=6000)
        page.wait_for_timeout(400)
        p12_v = page.inner_text("#cash-total-vouchers")
        cf_text = page.inner_text(".page")
        check("cashflow filter by period 2026-12 (period note & totals row)", "2026-12" in page.inner_text("#cash-period-note") and "合计" in cf_text and bool(p12_v), (all_v, p12_v, cf_text[:120]))
        page.screenshot(path=str(SHOTS / "zh_cashflow_period.png"))
        page.select_option("#cash-period", "")
        page.wait_for_timeout(400)
        check("cashflow back to all periods", "全部期间" in page.inner_text("#cash-period-note"), page.inner_text("#cash-period-note"))

        # ==================== 英文切换 ====================
        print("== 英文切换 ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        nav(page, "/fin/depreciation", "#dep-run")
        en_dep = page.inner_text(".page")
        check("en depreciation page localized (Asset Depreciation / Run Depreciation)", "Asset Depreciation" in en_dep and "Run Depreciation" in en_dep, en_dep[:160])
        page.screenshot(path=str(SHOTS / "en_depreciation.png"))
        nav(page, "/fin/settlement", "#stl-new-btn")
        en_stl = page.inner_text(".page")
        check("en settlement page localized (Settlement / New Settlement)", "Settlement" in en_stl and "New Settlement" in en_stl, en_stl[:160])
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()
        browser.close()

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
