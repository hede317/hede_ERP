#!/usr/bin/env python3
"""Day 68 / Batch PRD-LT：生产计划与批次目录 + 30 个真实表页面端到端。"""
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
    ("/planning-lot/capacity-calendar", "生产计划产能日历", "prd_capacity_calendar", "Capacity Calendars"),
    ("/planning-lot/material-requirement", "物料需求", "prd_material_requirement", "Material Requirements"),
    ("/planning-lot/material-requirement-detail", "物料需求明细", "prd_material_requirement_detail", "Requirement Details"),
    ("/planning-lot/production-plan", "生产计划", "prd_production_plan", "Production Plans"),
    ("/planning-lot/rework-order", "生产计划返工订单", "prd_rework_order", "PRD Rework Order"),
    ("/planning-lot/schedule-capacity-booking", "生产计划排程产能预约", "prd_schedule_capacity_booking", "PRD Schedule Capacity Booking"),
    ("/planning-lot/schedule-no-sequence", "生产计划排程编号序列", "prd_schedule_no_sequence", "PRD Schedule No. Sequence"),
    ("/planning-lot/schedule-plan", "排程计划", "prd_schedule_plan", "Schedule Plans"),
    ("/planning-lot/schedule-task", "生产计划排程任务", "prd_schedule_task", "PRD Schedule Task"),
    ("/planning-lot/schedule-task-day-load", "生产计划排程任务日负荷", "prd_schedule_task_day_load", "PRD Schedule Task Day Load"),
    ("/planning-lot/schedule-v2-fact-config", "生产计划排程V2事实配置", "prd_schedule_v2_fact_config", "PRD Schedule V2 Fact Config"),
    ("/planning-lot/schedule-v2-guard", "生产计划排程V2守卫", "prd_schedule_v2_guard", "PRD Schedule V2 Guard"),
    ("/planning-lot/schedule-v2-plan", "生产计划排程V2计划", "prd_schedule_v2_plan", "PRD Schedule V2 Plan"),
    ("/planning-lot/schedule-v2-reservation", "生产计划排程V2预留", "prd_schedule_v2_reservation", "PRD Schedule V2 Reservation"),
    ("/planning-lot/schedule-v2-task", "生产计划排程V2任务", "prd_schedule_v2_task", "PRD Schedule V2 Task"),
    ("/planning-lot/subcontract", "委外加工单", "prd_subcontract", "Subcontract Orders"),
    ("/planning-lot/subcontract-bom-line", "生产计划委外BOM明细", "prd_subcontract_bom_line", "PRD Subcontract BOM Line"),
    ("/planning-lot/subcontract-quote", "生产计划委外报价", "prd_subcontract_quote", "PRD Subcontract Quote"),
    ("/planning-lot/trace-number-snapshot", "生产计划追溯号快照", "prd_trace_number_snapshot", "PRD Trace Number Snapshot"),
    ("/planning-lot/work-order", "生产工单", "prd_work_order", "Work Orders"),
    ("/planning-lot/work-order-material-supplement", "生产计划工作订单物料补充", "prd_work_order_material_supplement", "PRD Work Order Material Supplement"),
    ("/planning-lot/work-order-resource", "生产计划工作订单资源", "prd_work_order_resource", "PRD Work Order Resource"),
    ("/planning-lot/work-order-supplement", "生产计划工作订单补充", "prd_work_order_supplement", "PRD Work Order Supplement"),
    ("/planning-lot/work-report", "生产报工", "prd_work_report", "Work Reports"),
    ("/planning-lot/lot", "批次批次", "lt_lot", "LT Lot"),
    ("/planning-lot/lot-allocation", "批次批次分配", "lt_lot_allocation", "LT Lot Allocation"),
    ("/planning-lot/sn-binding", "批次序列号绑定", "lt_sn_binding", "LT SN Binding"),
    ("/planning-lot/sn-consumption", "批次序列号消耗", "lt_sn_consumption", "LT SN Consumption"),
    ("/planning-lot/sn-material-guard", "批次序列号物料守卫", "lt_sn_material_guard", "LT SN Material Guard"),
    ("/planning-lot/wo-consumption", "批次工单消耗", "lt_wo_consumption", "LT WO Consumption"),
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
        check("左侧菜单出现 生产计划与批次", "生产计划与批次" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="生产计划与批次").first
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
        page.evaluate("() => { location.hash = '#/planning-lot/capacity-calendar'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Capacity Calendars') >= 0; }", timeout=8000)
        check("English 标题 Capacity Calendars", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/planning-lot/capacity-calendar'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('صلاحیت کیلنڈرز') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase45-planlot.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 68 phase45 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
