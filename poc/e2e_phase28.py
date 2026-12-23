#!/usr/bin/env python3
"""Day 50 / Batch H-2：erp/sch 排班考勤前端端到端。
- 左侧菜单出现「排班考勤」及 9 个子页面；
- 9 个页面均渲染真实列表（非占位符）；
- 班次页完成 UI 新增 -> 列表出现 -> 删除 全流程；
- 英文 / 乌尔都语 RTL 下页面仍可渲染；无 console/pageerror。
"""
import os
import pathlib
import sys
import time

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
    ("/sch/plan", "排班计划"),
    ("/sch/employee-schedule", "员工排班"),
    ("/sch/attendance", "考勤记录"),
    ("/sch/shift", "班次设置"),
    ("/sch/team", "班组管理"),
    ("/sch/holiday", "节假日管理"),
    ("/sch/punch-rule", "打卡规则"),
    ("/sch/apply", "请假与补卡"),
    ("/sch/worker", "员工档案"),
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
        nav_text = page.locator(".sidebar").inner_text() if page.locator(".sidebar").count() else page.locator("body").inner_text()
        check("左侧菜单出现 排班考勤", "排班考勤" in nav_text)
        # 展开目录
        if page.locator(".nav-group-title, .nav-item", has_text="排班考勤").count():
            try:
                page.locator(".nav-group-title, .nav-item", has_text="排班考勤").first.click()
                page.wait_for_timeout(300)
            except Exception:
                pass
        for title in ["排班计划", "员工排班", "考勤记录", "班次设置", "班组管理", "节假日管理", "打卡规则", "请假与补卡", "员工档案"]:
            check(f"子菜单项 {title}", title in page.locator(".sidebar").inner_text())

        for route, title in PAGES:
            page.evaluate("(h) => { location.hash = h; }", "#" + route)
            try:
                page.wait_for_function("(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf(t) >= 0; }", arg=title, timeout=8000)
            except Exception:
                pass
            page.wait_for_timeout(150)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            placeholder = page.locator(".placeholder").count()
            table = page.locator(".table-wrap table").count()
            check(f"{route} 渲染 {title}", title in h1 and placeholder == 0 and table > 0, f"h1={h1} placeholder={placeholder} table={table}")

        # 班次 UI 新增 + 删除
        page.evaluate("() => { location.hash = '#/sch/shift'; }")
        page.wait_for_selector("#sch-add", timeout=8000)
        page.click("#sch-add")
        page.wait_for_selector("#sch-form-save", timeout=5000)
        code = "T50S" + str(int(time.time() * 1000) % 1000000)
        page.fill("#sch-f-shift_code", code)
        page.fill("#sch-f-shift_name", "E2E测试班次")
        page.click("#sch-form-save")
        try:
            page.wait_for_function("(c) => document.body.innerText.indexOf(c) >= 0", arg=code, timeout=8000)
        except Exception:
            pass
        err_text = page.locator("#sch-form-error").inner_text() if page.locator("#sch-form-error").count() else ""
        check("班次 UI 新增成功", code in page.locator(".table-wrap").inner_text(), err_text)
        if code in page.locator(".table-wrap").inner_text():
            row = page.locator(".table-wrap tbody tr", has_text=code).first
            row.locator('[data-act="delete"]').click()
            page.wait_for_selector("#modal-confirm-ok", timeout=5000)
            page.click("#modal-confirm-ok")
            try:
                page.wait_for_function("(c) => document.querySelector('.table-wrap') && document.querySelector('.table-wrap').innerText.indexOf(c) < 0", arg=code, timeout=8000)
            except Exception:
                pass
            check("班次 UI 删除成功", code not in page.locator(".table-wrap").inner_text())

        # 英文
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(500)
        page.evaluate("() => { location.hash = '#/sch/plan'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Schedule Plans') >= 0; }", timeout=8000)
        check("English 页面渲染", page.locator(".placeholder").count() == 0 and page.locator("#sch-add").count() > 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(500)
        page.evaluate("() => { location.hash = '#/sch/worker'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('کارکن پروفائل') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 页面渲染", page.locator(".placeholder").count() == 0 and direction == "rtl", direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(300)
        page.screenshot(path=str(SHOTS / "phase28-sch.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 50 phase28 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
