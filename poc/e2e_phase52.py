#!/usr/bin/env python3
"""Day 75 / Batch IOT-CTL：IoT 控制与告警目录 + 11 个真实表页面端到端。"""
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
    ("/iot-control/action-mq-outbox", "IoT动作MQ发件箱", "iot_action_mq_outbox", "IoT Action MQ Outbox"),
    ("/iot-control/alert-notify-log", "IoT预警通知日志", "iot_alert_notify_log", "IoT Alert Notify Log"),
    ("/iot-control/control-ack-evidence", "IoT控制回执凭证", "iot_control_ack_evidence", "IoT Control Ack Evidence"),
    ("/iot-control/control-operation", "IoT控制操作", "iot_control_operation", "IoT Control Operation"),
    ("/iot-control/industrial-dead-letter", "IoT工业死信信", "iot_industrial_dead_letter", "IoT Industrial Dead Letter"),
    ("/iot-control/industrial-event-latest", "IoT工业事件最新", "iot_industrial_event_latest", "IoT Industrial Event Latest"),
    ("/iot-control/industrial-evidence", "IoT工业凭证", "iot_industrial_evidence", "IoT Industrial Evidence"),
    ("/iot-control/rule-runtime-state", "IoT规则运行时状态", "iot_rule_runtime_state", "IoT Rule Runtime State"),
    ("/iot-control/simulation-action", "IoT仿真动作", "iot_simulation_action", "IoT Simulation Action"),
    ("/iot-control/simulation-run", "IoT仿真运行", "iot_simulation_run", "IoT Simulation Run"),
    ("/iot-control/simulation-workspace", "IoT仿真工作区", "iot_simulation_workspace", "IoT Simulation Workspace"),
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
        check("左侧菜单出现 IoT 控制与告警", "IoT 控制与告警".lower() in sidebar.inner_text().lower())
        try:
            item = page.locator(".nav-group-title", has_text="IoT 控制与告警").first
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
        page.evaluate("() => { location.hash = '#/iot-control/action-mq-outbox'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT Action MQ Outbox') >= 0; }", timeout=8000)
        check("English 标题 IoT Action MQ Outbox", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/iot-control/action-mq-outbox'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT ایکشن MQ آؤٹ باکس') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase52-iotctl.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 75 phase52 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1




if __name__ == "__main__":
    sys.exit(main())
