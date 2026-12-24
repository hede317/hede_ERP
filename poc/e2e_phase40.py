#!/usr/bin/env python3
"""Day 63 / Batch PRO：生产执行目录 + 23 个真实表页面端到端。"""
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
    ("/production-execution/andon", "生产安灯", "pro_andon", "Andon Boards"),
    ("/production-execution/completion-manifest", "生产完工清单", "pro_completion_manifest", "PRO Completion Manifest"),
    ("/production-execution/completion-manifest-line", "生产完工清单明细", "pro_completion_manifest_line", "PRO Completion Manifest Line"),
    ("/production-execution/completion-material-allocation", "生产完工物料分配", "pro_completion_material_allocation", "PRO Completion Material Allocation"),
    ("/production-execution/dispatch", "MES 派工单", "pro_dispatch", "MES Dispatches"),
    ("/production-execution/dispatch-report", "生产派工报表", "pro_dispatch_report", "PRO Dispatch Report"),
    ("/production-execution/flow-card", "生产流程卡", "pro_flow_card", "PRO Flow Card"),
    ("/production-execution/flow-card-step", "生产流程卡工步", "pro_flow_card_step", "PRO Flow Card Step"),
    ("/production-execution/ncr-disposition-settlement", "生产NCR处置结算", "pro_ncr_disposition_settlement", "PRO NCR Disposition Settlement"),
    ("/production-execution/ncr-isolated-lot", "生产NCR隔离批次", "pro_ncr_isolated_lot", "PRO NCR Isolated Lot"),
    ("/production-execution/parameter-limit", "生产参数限制", "pro_parameter_limit", "PRO Parameter Limit"),
    ("/production-execution/product-lot-output", "生产产品批次产出", "pro_product_lot_output", "PRO Product Lot Output"),
    ("/production-execution/sn", "生产序列号", "pro_sn", "PRO SN"),
    ("/production-execution/stage-release", "生产工序放行", "pro_stage_release", "PRO Stage Release"),
    ("/production-execution/step-check-rule", "生产工步检查规则", "pro_step_check_rule", "PRO Step Check Rule"),
    ("/production-execution/step-guide", "生产工步指导", "pro_step_guide", "PRO Step Guide"),
    ("/production-execution/step-report-scope", "生产工步报表范围", "pro_step_report_scope", "PRO Step Report Scope"),
    ("/production-execution/step-transfer", "生产工步调拨", "pro_step_transfer", "PRO Step Transfer"),
    ("/production-execution/work-order", "生产工作订单", "pro_work_order", "PRO Work Order"),
    ("/production-execution/work-order-bom-line", "生产工作订单BOM明细", "pro_work_order_bom_line", "PRO Work Order BOM Line"),
    ("/production-execution/work-order-step", "生产工作订单工步", "pro_work_order_step", "PRO Work Order Step"),
    ("/production-execution/requisition", "生产领用申请", "po_requisition", "PO Requisition"),
    ("/production-execution/requisition-detail", "生产领用申请明细", "po_requisition_detail", "PO Requisition Detail"),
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
        check("左侧菜单出现 生产执行", "生产执行" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="生产执行").first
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
        page.evaluate("() => { location.hash = '#/production-execution/andon'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Andon Boards') >= 0; }", timeout=8000)
        check("English 标题 Andon Boards", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/production-execution/andon'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('اینڈون بورڈز') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase40-prodexec.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 63 phase40 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
