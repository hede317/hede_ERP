#!/usr/bin/env python3
"""hede_ERP Day 15 前端端到端（安全收口配套页面）：
顶栏全局搜索（权限过滤后的分组与菜单跳转）、AQL 抽样计划（新建/试算/删除）、
行级数据作用域（新建/删除）、事件死信重放、销售订单自动预留按钮、成本结转按钮、
操作日志详情弹窗与 CSV 导出、英文切换与 RTL。

用法：python3 poc/e2e_phase17.py [截图输出目录]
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
TODAY_ISO = time.strftime("%Y-%m-%dT00:00:00Z", time.gmtime())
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
    # 预置：待重放的死信消息
    dead_topic = "ui-dead-" + SUF
    pub = api_call("/api/v1/erp/events/publish", "POST", {"topic": dead_topic, "payload": "ui-dead-payload", "max_retry": 1}, admin_tok)
    dead_id = (pub.get("data") or {}).get("message_id")
    dead_status = ""
    for _ in range(4):
        rr = api_call(f"/api/v1/erp/events/{dead_id}/retry", "POST", {}, admin_tok)
        dead_status = str((rr.get("data") or {}).get("status") or "")
        if dead_status == "DEAD":
            break
    check("setup dead-letter message DEAD", bool(dead_id) and dead_status == "DEAD", (dead_id, dead_status))
    # 预置：销售订单（自动预留）
    so_no = "UI-T17-SO-" + SUF
    line = {"materialId": 1, "materialCode": "IF20260914001", "materialName": "UI预留物料", "orderedQty": "1", "unitPrice": "10", "taxRate": "0"}
    so_body = {"soNo": so_no, "clientId": 1, "clientName": "北京北方机械制造有限公司", "orderDate": TODAY_ISO, "currency": "CNY", "exchangeRate": "1", "remark": "UI-T17", "soSalesOrderLineList": [line]}
    so_res = api_call("/api/v1/erp/so/orderheader", "POST", so_body, admin_tok)
    so_id = ((so_res.get("data") or {}).get("header") or {}).get("soId")
    check("setup sales order for auto-reserve", bool(so_id), so_res)

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN", accept_downloads=True)
        page = ctx.new_page()
        attach(page)
        login(page, "admin")
        nav_text = page.inner_text("#nav")
        check("admin nav has Day 15 pages", all(x in nav_text for x in ["AQL 抽样计划", "行级数据作用域", "事件死信管理"]), nav_text[:340])

        # ==================== 全局搜索（顶栏） ====================
        print("== 全局搜索 ==")
        page.wait_for_selector("#global-search-input", timeout=5000)
        page.fill("#global-search-input", "IF20260914001")
        page.keyboard.press("Enter")
        page.wait_for_selector('#global-search-results .search-group[data-group="materials"]', timeout=6000)
        res_text = page.inner_text("#global-search-results")
        check("global search shows material group with code", "IF20260914001" in res_text and "物料" in res_text, res_text[:160])
        page.screenshot(path=str(SHOTS / "zh_global_search.png"))
        page.fill("#global-search-input", "事件死信")
        page.keyboard.press("Enter")
        page.wait_for_selector('#global-search-results button[data-path="/system/dead-letters"]', timeout=6000)
        page.click('#global-search-results button[data-path="/system/dead-letters"]')
        page.wait_for_function("location.hash === '#/system/dead-letters'", timeout=6000)
        page.wait_for_selector("#dl-search", timeout=6000)
        check("menu search result navigates to dead letters page", "事件死信管理" in page.inner_text(".page"), page.inner_text(".page")[:120])

        # ==================== 死信重放 ====================
        print("== 死信重放 ==")
        page.fill("#dl-search", dead_topic)
        page.click("#dl-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{dead_topic}")', timeout=6000)
        check("dead letter listed with topic", dead_topic in page.inner_text(".page"), "")
        page.locator(f'.page tbody tr:has-text("{dead_topic}") [data-act="replay"]').first.click()
        confirm_ok(page)
        wait_toast(page, "死信已重放")
        page.wait_for_timeout(900)
        check("dead letter replayed & removed from DEAD list", page.locator(f'.page tbody tr:has-text("{dead_topic}")').count() == 0, page.inner_text(".page")[:160])
        page.screenshot(path=str(SHOTS / "zh_dead_letters.png"))

        # ==================== AQL 抽样计划 ====================
        print("== AQL 抽样计划 ==")
        plan_name = "UI-AQL-" + SUF
        nav(page, "/prd/sampling-plans", "#sp-new-btn")
        page.click("#sp-new-btn")
        page.wait_for_selector("#sp-save", timeout=6000)
        page.fill("#sp-name", plan_name)
        page.select_option("#sp-type", "IQC")
        page.fill("#sp-aql", "2.5")
        page.fill("#sp-lotmin", "0")
        page.fill("#sp-sample", "50")
        page.fill("#sp-accept", "1")
        page.fill("#sp-reject", "2")
        page.click("#sp-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        page.wait_for_selector(f'.page tbody tr:has-text("{plan_name}")', timeout=6000)
        row_text = page.locator(f'.page tbody tr:has-text("{plan_name}")').first.inner_text()
        check("sampling plan created & listed (AQL code, sample 50)", "AQL" in row_text and "50" in row_text and "IQC" in row_text, row_text[:160])
        page.click("#sp-resolve-btn")
        page.wait_for_selector("#sr-run", timeout=6000)
        page.select_option("#sr-type", "IQC")
        page.fill("#sr-lot", "100")
        page.click("#sr-run")
        page.wait_for_selector("#sr-result .detail-item", timeout=6000)
        sr_text = page.inner_text("#sr-result")
        check("sampling resolve shows plan & sample size", "AQL" in sr_text and "50" in sr_text, sr_text[:200])
        page.screenshot(path=str(SHOTS / "zh_sampling_plans.png"))
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)
        page.locator(f'.page tbody tr:has-text("{plan_name}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(700)
        check("sampling plan deleted", page.locator(f'.page tbody tr:has-text("{plan_name}")').count() == 0, "")

        # ==================== 行级数据作用域 ====================
        print("== 行级数据作用域 ==")
        scope_res = "ui_scope_" + SUF
        nav(page, "/system/data-scopes", "#ds-new-btn")
        page.click("#ds-new-btn")
        page.wait_for_selector("#ds-save", timeout=6000)
        page.select_option("#ds-role", "keeper")
        page.fill("#ds-resource", scope_res)
        page.select_option("#ds-type", "SELF")
        page.fill("#ds-remark", "UI行级作用域")
        page.click("#ds-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        page.wait_for_selector(f'.page tbody tr:has-text("{scope_res}")', timeout=6000)
        srow = page.locator(f'.page tbody tr:has-text("{scope_res}")').first.inner_text()
        check("data scope created & listed (keeper / SELF)", "keeper" in srow and "仅本人" in srow, srow[:160])
        page.locator(f'.page tbody tr:has-text("{scope_res}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(700)
        check("data scope deleted", page.locator(f'.page tbody tr:has-text("{scope_res}")').count() == 0, "")

        # ==================== 销售订单自动预留 ====================
        print("== 销售订单自动预留 ==")
        nav(page, "/so/orderheader", ".page tbody tr")
        page.wait_for_selector(f'.page tbody tr:has-text("{so_no}")', timeout=6000)
        page.locator(f'.page tbody tr:has-text("{so_no}") [data-reserve]').first.click()
        confirm_ok(page)
        wait_toast(page, "预留")
        page.wait_for_timeout(600)
        check("order auto-reserve button triggers confirm & result toast", "预留" in (page.inner_text("#toast") or ""), page.inner_text("#toast"))
        page.screenshot(path=str(SHOTS / "zh_auto_reserve.png"))

        # ==================== 成本结转 ====================
        print("== 成本结转 ==")
        nav(page, "/fin/cost", "#cost-carryover-btn")
        page.click("#cost-carryover-btn")
        confirm_ok(page)
        wait_toast(page, "结转")
        check("cost carryover button runs & shows toast", "结转" in (page.inner_text("#toast") or ""), page.inner_text("#toast"))

        # ==================== 操作日志详情 / CSV 导出 ====================
        print("== 操作日志详情 / CSV 导出 ==")
        nav(page, "/system/logs", "#log-search")
        page.wait_for_selector("[data-log-detail]", timeout=6000)
        page.locator("[data-log-detail]").first.click()
        page.wait_for_selector(".modal .log-detail-json", timeout=6000)
        detail_text = page.inner_text(".modal")
        check("oper log detail modal shows params/result", "操作日志详情" in detail_text and "请求参数" in detail_text and "响应结果" in detail_text, detail_text[:160])
        page.screenshot(path=str(SHOTS / "zh_log_detail.png"))
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=5000)
        with page.expect_download(timeout=8000) as dl_info:
            page.click("#log-export-csv-btn")
        dl = dl_info.value
        check("oper log CSV export downloads oper-logs.csv", dl.suggested_filename == "oper-logs.csv", dl.suggested_filename)

        # ==================== 英文切换 ====================
        print("== 英文切换 ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        placeholder = page.get_attribute("#global-search-input", "placeholder") or ""
        check("en global search placeholder localized", "Search materials" in placeholder, placeholder)
        nav(page, "/prd/sampling-plans", "#sp-new-btn")
        en_sampling = page.inner_text(".page")
        check("en sampling page localized (AQL Sampling Plans / Sampling Resolve)", "AQL Sampling Plans" in en_sampling and "Sampling Resolve" in en_sampling, en_sampling[:200])
        page.screenshot(path=str(SHOTS / "en_sampling_plans.png"))
        nav(page, "/system/dead-letters", "#dl-search")
        en_dead = page.inner_text(".page")
        check("en dead letters page localized (Dead Letter Events)", "Dead Letter Events" in en_dead, en_dead[:160])
        nav(page, "/system/logs", "#log-search")
        en_logs = page.inner_text(".page")
        check("en logs page localized (Detail / Export CSV)", "Detail" in en_logs and "Export CSV" in en_logs, en_logs[:200])
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()
        browser.close()

    # 清理：取消测试订单
    if so_id:
        api_call(f"/api/v1/erp/so/orderheader/cancel/{so_id}", "PUT", {}, admin_tok)

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
