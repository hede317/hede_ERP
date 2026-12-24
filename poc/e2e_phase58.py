#!/usr/bin/env python3
"""Day 81 / Batch FLOW-RT：流程运行时目录 + 20 个真实表页面端到端。"""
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
    ("/flow-runtime/ru-actinst", "流程引擎运行时活动实例", "act_ru_actinst", "Runtime Activity Instances"),
    ("/flow-runtime/ru-deadletter-job", "流程引擎运行时死信任务", "act_ru_deadletter_job", "ACT Ru Deadletter Job"),
    ("/flow-runtime/ru-entitylink", "流程引擎运行时实体链接", "act_ru_entitylink", "ACT Ru Entitylink"),
    ("/flow-runtime/ru-event-subscr", "流程引擎运行时事件订阅", "act_ru_event_subscr", "ACT Ru Event Subscr"),
    ("/flow-runtime/ru-execution", "流程引擎运行时执行", "act_ru_execution", "ACT Ru Execution"),
    ("/flow-runtime/ru-external-job", "流程引擎运行时外部任务", "act_ru_external_job", "ACT Ru External Job"),
    ("/flow-runtime/ru-history-job", "流程引擎运行时历史任务", "act_ru_history_job", "ACT Ru History Job"),
    ("/flow-runtime/ru-identitylink", "流程引擎运行时身份链接", "act_ru_identitylink", "ACT Ru Identitylink"),
    ("/flow-runtime/ru-job", "流程引擎运行时任务", "act_ru_job", "ACT Ru Job"),
    ("/flow-runtime/ru-suspended-job", "流程引擎运行时挂起任务", "act_ru_suspended_job", "ACT Ru Suspended Job"),
    ("/flow-runtime/ru-task", "流程引擎运行时任务", "act_ru_task", "ACT Ru Task"),
    ("/flow-runtime/ru-timer-job", "流程引擎运行时定时任务", "act_ru_timer_job", "ACT Ru Timer Job"),
    ("/flow-runtime/ru-variable", "流程引擎运行时变量", "act_ru_variable", "ACT Ru Variable"),
    ("/flow-runtime/ge-bytearray", "流程引擎通用字节数组", "act_ge_bytearray", "ACT Ge Bytearray"),
    ("/flow-runtime/ge-property", "流程引擎通用属性", "act_ge_property", "ACT Ge Property"),
    ("/flow-runtime/evt-log", "流程引擎事件日志", "act_evt_log", "ACT Evt Log"),
    ("/flow-runtime/procdef-info", "流程引擎流程定义信息", "act_procdef_info", "ACT Procdef Info"),
    ("/flow-runtime/re-deployment", "流程引擎资源库部署", "act_re_deployment", "ACT Re Deployment"),
    ("/flow-runtime/re-model", "流程引擎资源库模型", "act_re_model", "ACT Re Model"),
    ("/flow-runtime/re-procdef", "流程引擎资源库流程定义", "act_re_procdef", "ACT Re Procdef"),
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
        check("左侧菜单出现 流程运行时", "流程运行时".lower() in sidebar.inner_text().lower())
        try:
            item = page.locator(".nav-group-title", has_text="流程运行时").first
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
        page.evaluate("() => { location.hash = '#/flow-runtime/ru-actinst'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Runtime Activity Instances') >= 0; }", timeout=8000)
        check("English 标题 Runtime Activity Instances", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/flow-runtime/ru-actinst'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('رن ٹائم سرگرمی مثالیں') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase58-flowrt.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 81 phase58 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1




if __name__ == "__main__":
    sys.exit(main())
