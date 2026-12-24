#!/usr/bin/env python3
"""Day 62 / Batch SJ：任务调度目录 + 23 个真实表页面端到端。"""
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
    ("/scheduler/distributed-lock", "任务调度分布式锁", "sj_distributed_lock", "Distributed Locks"),
    ("/scheduler/group-config", "任务调度分组配置", "sj_group_config", "SJ Group Config"),
    ("/scheduler/job", "任务调度任务", "sj_job", "SJ Job"),
    ("/scheduler/job-executor", "任务调度任务执行器", "sj_job_executor", "SJ Job Executor"),
    ("/scheduler/job-log-message", "任务调度任务日志消息", "sj_job_log_message", "SJ Job Log Message"),
    ("/scheduler/job-summary", "任务调度任务汇总", "sj_job_summary", "SJ Job Summary"),
    ("/scheduler/job-task", "任务调度任务任务", "sj_job_task", "SJ Job Task"),
    ("/scheduler/job-task-batch", "任务调度任务任务批次", "sj_job_task_batch", "SJ Job Task Batch"),
    ("/scheduler/namespace", "任务调度命名空间", "sj_namespace", "SJ Namespace"),
    ("/scheduler/notify-config", "任务调度通知配置", "sj_notify_config", "SJ Notify Config"),
    ("/scheduler/notify-recipient", "任务调度通知接收人", "sj_notify_recipient", "SJ Notify Recipient"),
    ("/scheduler/retry", "任务调度重试", "sj_retry", "SJ Retry"),
    ("/scheduler/retry-dead-letter", "任务调度重试死信信", "sj_retry_dead_letter", "SJ Retry Dead Letter"),
    ("/scheduler/retry-scene-config", "任务调度重试场景配置", "sj_retry_scene_config", "SJ Retry Scene Config"),
    ("/scheduler/retry-summary", "任务调度重试汇总", "sj_retry_summary", "SJ Retry Summary"),
    ("/scheduler/retry-task", "任务调度重试任务", "sj_retry_task", "SJ Retry Task"),
    ("/scheduler/retry-task-log-message", "任务调度重试任务日志消息", "sj_retry_task_log_message", "SJ Retry Task Log Message"),
    ("/scheduler/server-node", "任务调度服务节点", "sj_server_node", "SJ Server Node"),
    ("/scheduler/system-user", "任务调度系统用户", "sj_system_user", "SJ System User"),
    ("/scheduler/system-user-permission", "任务调度系统用户权限", "sj_system_user_permission", "SJ System User Permission"),
    ("/scheduler/workflow", "任务调度工作流", "sj_workflow", "SJ Workflow"),
    ("/scheduler/workflow-node", "任务调度工作流节点", "sj_workflow_node", "SJ Workflow Node"),
    ("/scheduler/workflow-task-batch", "任务调度工作流任务批次", "sj_workflow_task_batch", "SJ Workflow Task Batch"),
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
        check("左侧菜单出现 任务调度", "任务调度" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="任务调度").first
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
        page.evaluate("() => { location.hash = '#/scheduler/distributed-lock'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Distributed Locks') >= 0; }", timeout=8000)
        check("English 标题 Distributed Locks", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/scheduler/distributed-lock'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('تقسیم شدہ تالے') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase39-scheduler.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 62 phase39 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
