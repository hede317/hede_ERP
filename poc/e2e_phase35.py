#!/usr/bin/env python3
"""Day 58 / Batch EQ-UI：设备管理目录 + 30 个真实表页面端到端。
- 左侧菜单出现「设备管理」及 30 个子菜单项；
- 30 个页面均渲染通用表页面（#table-search / #btn-add-record），标题为本地化表名，不再占位符；
- 英文 / 乌尔都语 RTL 标题本地化正常；无 console/pageerror。
用法：/Users/hedeyou/.workswarm-venv/bin/python poc/e2e_phase29.py
"""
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
    ("/equipment/cycle-standard", "循环标准", "eq_cycle_standard_v2"),
    ("/equipment/equipment", "设备台账", "eq_equipment"),
    ("/equipment/incident", "设备事件", "eq_equipment_incident"),
    ("/equipment/recovery-audit", "恢复审计", "eq_equipment_recovery_audit"),
    ("/equipment/health-record", "设备健康记录", "eq_health_record"),
    ("/equipment/inspection-record", "设备点检记录", "eq_inspection_record"),
    ("/equipment/iot-binding", "IoT 绑定", "eq_iot_binding"),
    ("/equipment/iot-binding-audit", "绑定审计", "eq_iot_binding_audit"),
    ("/equipment/maintenance-plan", "保养计划", "eq_maintenance_plan"),
    ("/equipment/maintenance-record", "保养记录", "eq_maintenance_record"),
    ("/equipment/oee-record", "OEE 记录", "eq_oee_record"),
    ("/equipment/oee-runtime-fact", "OEE 运行事实", "eq_oee_runtime_fact"),
    ("/equipment/oee-shift-fact", "OEE 班次事实", "eq_oee_shift_fact"),
    ("/equipment/patrol-record", "巡检记录", "eq_patrol_record"),
    ("/equipment/patrol-route", "巡检路线", "eq_patrol_route"),
    ("/equipment/patrol-task", "巡检任务", "eq_patrol_task"),
    ("/equipment/repair", "维修单", "eq_repair"),
    ("/equipment/repair-spare", "维修备件", "eq_repair_spare"),
    ("/equipment/spare-erp-sync", "备件 ERP 同步", "eq_spare_erp_sync"),
    ("/equipment/spare-part", "备件台账", "eq_spare_part"),
    ("/equipment/spare-return", "备件退库", "eq_spare_return"),
    ("/equipment/spare-return-line", "备件退库明细", "eq_spare_return_line"),
    ("/equipment/spare-stock-log", "备件库存流水", "eq_spare_stock_log"),
    ("/equipment/dispatch-tooling", "工装派工绑定", "tg_dispatch_tooling"),
    ("/equipment/tg-maintenance-plan", "工装保养计划", "tg_maintenance_plan"),
    ("/equipment/tg-maintenance-record", "工装保养记录", "tg_maintenance_record"),
    ("/equipment/tooling", "工装台账", "tg_tooling"),
    ("/equipment/tooling-event", "工装事件", "tg_tooling_event"),
    ("/equipment/tooling-fit", "工装适配", "tg_tooling_fit"),
    ("/equipment/usage-record", "工装使用记录", "tg_usage_record"),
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
        check("左侧菜单出现 设备管理", "设备管理" in sidebar.inner_text())
        # 展开 AI 管理目录
        try:
            item = page.locator(".nav-group-title", has_text="设备管理").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for title in ["循环标准", "设备台账", "设备事件", "恢复审计", "设备健康记录", "设备点检记录", "IoT 绑定", "绑定审计", "保养计划", "保养记录", "OEE 记录", "OEE 运行事实", "OEE 班次事实", "巡检记录", "巡检路线", "巡检任务", "维修单", "维修备件", "备件 ERP 同步", "备件台账", "备件退库", "备件退库明细", "备件库存流水", "工装派工绑定", "工装保养计划", "工装保养记录", "工装台账", "工装事件", "工装适配", "工装使用记录"]:
            check("设备子菜单 " + title, title in nav)

        for route, label, table in PAGES:
            page.evaluate("(h) => { location.hash = h; }", "#" + route)
            try:
                page.wait_for_function("(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf(t) >= 0; }", arg=label, timeout=8000)
            except Exception:
                pass
            page.wait_for_timeout(120)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            ok = (label in h1 and table in h1 and page.locator(".placeholder").count() == 0
                  and page.locator("#table-search").count() > 0 and page.locator("#btn-add-record").count() > 0)
            check(f"{route} 渲染 {label}", ok, h1)

        # 英文
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/equipment/equipment'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Equipment Ledger') >= 0; }", timeout=8000)
        check("English 标题 Equipment Ledger", page.locator(".placeholder").count() == 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/equipment/equipment'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('آلات کا رجسٹر') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase35-equipment.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 58 phase35 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
