#!/usr/bin/env python3
"""Day 55 / Batch WF-UI：工作流管理目录 + 16 个真实表页面端到端。
- 左侧菜单出现「工作流管理」及 16 个子菜单项；
- 16 个页面均渲染通用表页面（#table-search / #btn-add-record），标题为本地化表名，不再占位符；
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
    ("/workflow/category", "流程分类", "wf_category"),
    ("/workflow/definition", "流程定义", "wf_bpmn_definition"),
    ("/workflow/instance", "流程实例", "wf_bpmn_instance"),
    ("/workflow/task", "流程任务", "wf_bpmn_task"),
    ("/workflow/token", "流程令牌", "wf_bpmn_token"),
    ("/workflow/form", "表单定义", "wf_form"),
    ("/workflow/custom-form", "自定义表单", "wf_custom_form"),
    ("/workflow/flow-config", "流程配置", "wf_flow_config"),
    ("/workflow/custom-rule", "自定义规则", "wf_custom_rule"),
    ("/workflow/dd-flow", "钉钉流程", "wf_dd_flow"),
    ("/workflow/default-operate", "默认操作人", "wf_default_operate"),
    ("/workflow/demo", "流程演示", "wf_demo"),
    ("/workflow/my-business", "我的业务", "wf_my_business"),
    ("/workflow/nform", "动态表单", "wf_nform"),
    ("/workflow/operate-rule", "操作规则", "wf_operate_rule"),
    ("/workflow/copy", "抄送记录", "wf_copy"),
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
        check("左侧菜单出现 工作流管理", "工作流管理" in sidebar.inner_text())
        # 展开 AI 管理目录
        try:
            item = page.locator(".nav-group-title", has_text="工作流管理").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for title in ["流程分类", "流程定义", "流程实例", "流程任务", "流程令牌", "表单定义", "自定义表单", "流程配置", "自定义规则", "钉钉流程", "默认操作人", "流程演示", "我的业务", "动态表单", "操作规则", "抄送记录"]:
            check("工作流子菜单 " + title, title in nav)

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
        page.evaluate("() => { location.hash = '#/workflow/definition'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Process Definitions') >= 0; }", timeout=8000)
        check("English 标题 Process Definitions", page.locator(".placeholder").count() == 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/workflow/definition'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('عمل کی تعریفیں') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase32-workflow.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 55 phase32 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
