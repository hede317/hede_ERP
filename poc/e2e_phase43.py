#!/usr/bin/env python3
"""Day 66 / Batch PU-UI：采购协同目录 + 24 个真实表页面端到端。"""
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
    ("/purchase-collab/certified-purchase-command", "采购认证采购指令", "pu_certified_purchase_command", "Certified Purchase Commands"),
    ("/purchase-collab/certified-purchase-order-operation", "采购认证采购订单操作", "pu_certified_purchase_order_operation", "PU Certified Purchase Order Operation"),
    ("/purchase-collab/certified-purchase-order-terms", "采购认证采购订单条款", "pu_certified_purchase_order_terms", "PU Certified Purchase Order Terms"),
    ("/purchase-collab/certified-purchase-order-terms-confirmation", "采购认证采购订单条款确认", "pu_certified_purchase_order_terms_confirmation", "PU Certified Purchase Order Terms Confirmation"),
    ("/purchase-collab/certified-purchase-return-posting", "采购认证采购退货过账", "pu_certified_purchase_return_posting", "PU Certified Purchase Return Posting"),
    ("/purchase-collab/contract", "采购合同", "pu_contract", "Purchase Contracts"),
    ("/purchase-collab/contract-line", "采购合同明细", "pu_contract_line", "Purchase Contract Lines"),
    ("/purchase-collab/direct-order-request", "采购直接订单申请", "pu_direct_order_request", "PU Direct Order Request"),
    ("/purchase-collab/invoice", "采购发票", "pu_invoice", "Purchase Invoices"),
    ("/purchase-collab/invoice-line", "采购发票明细", "pu_invoice_line", "Purchase Invoice Lines"),
    ("/purchase-collab/purchase-order", "采购订单", "pu_purchase_order", "Purchase Orders"),
    ("/purchase-collab/purchase-order-line", "采购订单明细", "pu_purchase_order_line", "Purchase Order Lines"),
    ("/purchase-collab/purchase-requisition", "采购申请", "pu_purchase_requisition", "Purchase Requisitions"),
    ("/purchase-collab/purchase-requisition-line", "采购申请明细", "pu_purchase_requisition_line", "Purchase Requisition Lines"),
    ("/purchase-collab/purchase-return", "采购退货", "pu_purchase_return", "Purchase Returns"),
    ("/purchase-collab/purchase-return-line", "采购退货明细", "pu_purchase_return_line", "Purchase Return Lines"),
    ("/purchase-collab/requirement-allocation-event", "采购需求分配事件", "pu_requirement_allocation_event", "PU Requirement Allocation Event"),
    ("/purchase-collab/requirement-allocation-ledger", "采购需求分配台账", "pu_requirement_allocation_ledger", "PU Requirement Allocation Ledger"),
    ("/purchase-collab/requirement-material-guard", "采购需求物料守卫", "pu_requirement_material_guard", "PU Requirement Material Guard"),
    ("/purchase-collab/sales-purchase-allocation", "采购销售采购分配", "pu_sales_purchase_allocation", "PU Sales Purchase Allocation"),
    ("/purchase-collab/sales-purchase-command", "采购销售采购指令", "pu_sales_purchase_command", "PU Sales Purchase Command"),
    ("/purchase-collab/sales-purchase-event", "采购销售采购事件", "pu_sales_purchase_event", "PU Sales Purchase Event"),
    ("/purchase-collab/vendor-evaluation", "供应商评价", "pu_vendor_evaluation", "Supplier Evaluations"),
    ("/purchase-collab/vendor-evaluation-v2", "采购供应商评价V2", "pu_vendor_evaluation_v2", "PU Vendor Evaluation V2"),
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
        check("左侧菜单出现 采购协同", "采购协同" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="采购协同").first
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
        page.evaluate("() => { location.hash = '#/purchase-collab/certified-purchase-command'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Certified Purchase Commands') >= 0; }", timeout=8000)
        check("English 标题 Certified Purchase Commands", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/purchase-collab/certified-purchase-command'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('تصدیق شدہ خریداری احکام') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase43-purcollab.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 66 phase43 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
