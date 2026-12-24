#!/usr/bin/env python3
"""Day 65 / Batch WM-TRACE：仓储追溯目录 + 38 个真实表页面端到端。"""
import os
import pathlib
import sys

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
SHOTS = HERE / "intl-shots"
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
PASSED = 0
FAILED = 0
ERRORS = []

PAGES = [
    ("/warehouse-trace/sales-issue-line", "销售出库单明细", "wm_sales_issue_line", "Sales Issue Lines"),
    ("/warehouse-trace/sales-issue-oqc", "仓储销售出库OQC", "wm_sales_issue_oqc", "WM Sales Issue OQC"),
    ("/warehouse-trace/serial-lifecycle-command", "仓储序列号生命周期指令", "wm_serial_lifecycle_command", "WM Serial Lifecycle Command"),
    ("/warehouse-trace/serial-reservation", "仓储序列号预留", "wm_serial_reservation", "WM Serial Reservation"),
    ("/warehouse-trace/serial-sequence", "仓储序列号序列", "wm_serial_sequence", "WM Serial Sequence"),
    ("/warehouse-trace/sn", "序列号", "wm_sn", "Serial Numbers"),
    ("/warehouse-trace/sn-alias", "仓储序列号别名", "wm_sn_alias", "WM SN Alias"),
    ("/warehouse-trace/stock-alert", "库存预警", "wm_stock_alert", "Stock Alerts"),
    ("/warehouse-trace/stock-alert-run", "仓储库存预警运行", "wm_stock_alert_run", "WM Stock Alert Run"),
    ("/warehouse-trace/stock-reconciliation", "仓储库存对账", "wm_stock_reconciliation", "WM Stock Reconciliation"),
    ("/warehouse-trace/stock-reconciliation-run", "仓储库存对账运行", "wm_stock_reconciliation_run", "WM Stock Reconciliation Run"),
    ("/warehouse-trace/stock-reservation", "仓储预留单", "wm_stock_reservation", "Stock Reservations"),
    ("/warehouse-trace/stock-taking-audit", "仓储库存盘点审计", "wm_stock_taking_audit", "WM Stock Taking Audit"),
    ("/warehouse-trace/stock-taking-line", "盘点明细", "wm_stock_taking_line", "Stock Taking Lines"),
    ("/warehouse-trace/stock-taking-plan", "盘点计划", "wm_stock_taking_plan", "Stock Taking Plans"),
    ("/warehouse-trace/storage-area", "仓储仓储库区", "wm_storage_area", "WM Storage Area"),
    ("/warehouse-trace/storage-location", "仓储仓储库位", "wm_storage_location", "WM Storage Location"),
    ("/warehouse-trace/subcontract-disposition", "仓储委外处置", "wm_subcontract_disposition", "WM Subcontract Disposition"),
    ("/warehouse-trace/subcontract-disposition-receipt", "仓储委外处置收货", "wm_subcontract_disposition_receipt", "WM Subcontract Disposition Receipt"),
    ("/warehouse-trace/subcontract-disposition-sn", "仓储委外处置序列号", "wm_subcontract_disposition_sn", "WM Subcontract Disposition SN"),
    ("/warehouse-trace/subcontract-issue", "仓储委外出库", "wm_subcontract_issue", "WM Subcontract Issue"),
    ("/warehouse-trace/subcontract-issue-line", "仓储委外出库明细", "wm_subcontract_issue_line", "WM Subcontract Issue Line"),
    ("/warehouse-trace/subcontract-receive", "仓储委外收货", "wm_subcontract_receive", "WM Subcontract Receive"),
    ("/warehouse-trace/trace-audit-run", "仓储追溯审计运行", "wm_trace_audit_run", "WM Trace Audit Run"),
    ("/warehouse-trace/trace-inbox", "仓储追溯收件箱", "wm_trace_inbox", "WM Trace Inbox"),
    ("/warehouse-trace/trace-material-consumption", "仓储追溯物料消耗", "wm_trace_material_consumption", "WM Trace Material Consumption"),
    ("/warehouse-trace/trace-material-reservation", "仓储追溯物料预留", "wm_trace_material_reservation", "WM Trace Material Reservation"),
    ("/warehouse-trace/trace-material-reservation-line", "仓储追溯物料预留明细", "wm_trace_material_reservation_line", "WM Trace Material Reservation Line"),
    ("/warehouse-trace/trace-outbox", "仓储追溯发件箱", "wm_trace_outbox", "WM Trace Outbox"),
    ("/warehouse-trace/trace-posting-group", "仓储追溯过账分组", "wm_trace_posting_group", "WM Trace Posting Group"),
    ("/warehouse-trace/trace-repair-item", "仓储追溯修复明细", "wm_trace_repair_item", "WM Trace Repair Item"),
    ("/warehouse-trace/trace-repair-run", "仓储追溯修复运行", "wm_trace_repair_run", "WM Trace Repair Run"),
    ("/warehouse-trace/trace-stock-conversion-run", "仓储追溯库存转换运行", "wm_trace_stock_conversion_run", "WM Trace Stock Conversion Run"),
    ("/warehouse-trace/transfer", "库存调拨单", "wm_transfer", "Stock Transfers"),
    ("/warehouse-trace/transfer-line", "库存调拨明细", "wm_transfer_line", "Stock Transfer Lines"),
    ("/warehouse-trace/valuation-group", "仓储估值分组", "wm_valuation_group", "WM Valuation Group"),
    ("/warehouse-trace/work-order-policy-adoption", "仓储工作订单策略采纳", "wm_work_order_policy_adoption", "WM Work Order Policy Adoption"),
    ("/warehouse-trace/work-order-tracking-policy", "仓储工作订单跟踪策略", "wm_work_order_tracking_policy", "WM Work Order Tracking Policy"),
]


def check(name, cond, detail=""):
    global PASSED, FAILED
    if cond:
        PASSED += 1
        print("  PASS ", name)
    else:
        FAILED += 1
        print("  FAIL ", name, str(detail)[:300])


def main():
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = context.new_page()
        page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

        def on_console(m):
            if m.type == "error" and not any(x in m.text for x in ["status of 400", "status of 403", "status of 401", "status of 404"]):
                ERRORS.append(f"console {m.text}")

        page.on("console", on_console)
        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector(".nav-item", timeout=10000)
        page.wait_for_timeout(1000)
        sidebar = page.locator(".sidebar")
        check("左侧菜单出现 仓储追溯", "仓储追溯" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="仓储追溯").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for route, title, table, en in PAGES:
            check("子菜单 " + title, title in nav)

        for route, label, table, en in PAGES:
            page.evaluate("(h) => { location.hash = h; }", "#" + route)
            try:
                page.wait_for_function("(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf(t) >= 0; }", arg=label, timeout=8000)
            except Exception:
                pass
            page.wait_for_timeout(100)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            ok = (label in h1 and table in h1 and page.locator(".placeholder").count() == 0
                  and page.locator("#table-search").count() > 0 and page.locator("#btn-add-record").count() > 0)
            check(f"{route} 渲染 {label}", ok, h1)

        page.select_option("#lang-select", "en")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/warehouse-trace/sales-issue-line'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Sales Issue Lines') >= 0; }", timeout=8000)
        check("English 标题 Sales Issue Lines", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/warehouse-trace/sales-issue-line'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('اخراجی دستاویز کی تفصیل') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase42-wmtrace.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 65 phase42 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
