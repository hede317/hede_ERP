#!/usr/bin/env python3
"""Day 67 / Batch SO-BD：销售与主数据目录 + 30 个真实表页面端到端。"""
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
    ("/sales-master/contract", "销售合同", "so_contract", "Sales Contracts"),
    ("/sales-master/contract-line", "销售合同明细", "so_contract_line", "Sales Contract Lines"),
    ("/sales-master/credit-usage", "信用额度占用", "so_credit_usage", "Credit Usage"),
    ("/sales-master/customer-order", "销售客户订单", "so_customer_order", "SO Customer Order"),
    ("/sales-master/invoice-line", "销售发票明细", "so_invoice_line", "Sales Invoice Lines"),
    ("/sales-master/price-list", "价格表", "so_price_list", "Price Lists"),
    ("/sales-master/price-list-line", "价格表明细", "so_price_list_line", "Price List Lines"),
    ("/sales-master/quotation", "销售报价单", "so_quotation", "Sales Quotations"),
    ("/sales-master/quotation-line", "销售报价明细", "so_quotation_line", "Sales Quotation Lines"),
    ("/sales-master/return", "销售退货单", "so_return", "Sales Returns"),
    ("/sales-master/return-draft-request", "销售退货草稿申请", "so_return_draft_request", "SO Return Draft Request"),
    ("/sales-master/return-line", "销售退货明细", "so_return_line", "Sales Return Lines"),
    ("/sales-master/sales-order-header", "销售订单", "so_sales_order_header", "Sales Orders"),
    ("/sales-master/sales-order-line", "销售订单行", "so_sales_order_line", "Sales Order Lines"),
    ("/sales-master/bom-alternative", "BOM 替代料", "bd_bom_alternative", "BOM Alternatives"),
    ("/sales-master/bom-detail", "物料清单明细", "bd_bom_detail", "BOM Details"),
    ("/sales-master/category-attribute", "基础数据分类属性", "bd_category_attribute", "BD Category Attribute"),
    ("/sales-master/client-credit", "基础数据客户信用", "bd_client_credit", "BD Client Credit"),
    ("/sales-master/material", "物料", "bd_material", "Materials"),
    ("/sales-master/material-attribute-value", "基础数据物料属性值", "bd_material_attribute_value", "BD Material Attribute Value"),
    ("/sales-master/material-category", "物料分类", "bd_material_category", "Material Categories"),
    ("/sales-master/material-vendor", "基础数据物料供应商", "bd_material_vendor", "BD Material Vendor"),
    ("/sales-master/process", "基础数据工艺", "bd_process", "BD Process"),
    ("/sales-master/routing", "基础数据工艺路线", "bd_routing", "BD Routing"),
    ("/sales-master/routing-step", "基础数据工艺路线工步", "bd_routing_step", "BD Routing Step"),
    ("/sales-master/serial-number-rule", "序列号规则", "bd_serial_number_rule", "Serial Number Rules"),
    ("/sales-master/trace-number-default", "基础数据追溯号默认", "bd_trace_number_default", "BD Trace Number Default"),
    ("/sales-master/unit-of-measure", "计量单位", "bd_unit_of_measure", "Units of Measure"),
    ("/sales-master/workshop", "基础数据车间", "bd_workshop", "BD Workshop"),
    ("/sales-master/workstation", "基础数据工位", "bd_workstation", "BD Workstation"),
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
        check("左侧菜单出现 销售与主数据", "销售与主数据" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="销售与主数据").first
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
        page.evaluate("() => { location.hash = '#/sales-master/contract'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Sales Contracts') >= 0; }", timeout=8000)
        check("English 标题 Sales Contracts", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/sales-master/contract'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('فروخت کے معاہدے') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase44-salesmaster.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 67 phase44 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
