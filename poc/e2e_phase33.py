#!/usr/bin/env python3
"""Day 56 / Batch MES-UI：MES 管理目录 + 24 个真实表页面端到端。
- 左侧菜单出现「MES 管理」及 24 个子菜单项；
- 24 个页面均渲染通用表页面（#table-search / #btn-add-record），标题为本地化表名，不再占位符；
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
    ("/mes/content-file", "内容文件", "mes_content_file"),
    ("/mes/firmware", "固件管理", "mes_firmware"),
    ("/mes/flash-record", "烧录记录", "mes_flash_record"),
    ("/mes/flash-type", "烧录类型", "mes_flash_type"),
    ("/mes/label-print-log", "标签打印日志", "mes_label_print_log"),
    ("/mes/label-task", "标签打印任务", "mes_label_print_task"),
    ("/mes/label-template", "标签模板", "mes_label_template"),
    ("/mes/material-load", "物料上料", "mes_material_load"),
    ("/mes/mbom", "制造 BOM", "mes_mbom"),
    ("/mes/mbom-line", "制造 BOM 明细", "mes_mbom_line"),
    ("/mes/release-package", "发布包", "mes_release_package"),
    ("/mes/release-bom", "发布包 BOM 项", "mes_release_pkg_bom_item"),
    ("/mes/release-config", "发布包配置", "mes_release_pkg_config"),
    ("/mes/release-firmware", "发布包固件", "mes_release_pkg_firmware"),
    ("/mes/resource-item", "资源项", "mes_resource_item"),
    ("/mes/resource-pool", "资源池", "mes_resource_pool"),
    ("/mes/sn-bind-log", "SN 绑定日志", "mes_sn_bind_log"),
    ("/mes/station-device", "工位设备", "mes_station_device"),
    ("/mes/station-report", "工位报工", "mes_station_report"),
    ("/mes/test-item", "测试项", "mes_test_item"),
    ("/mes/test-record", "测试记录", "mes_test_record"),
    ("/mes/trace-inbox", "追溯收件箱", "mes_trace_inbox"),
    ("/mes/trace-outbox", "追溯发件箱", "mes_trace_outbox"),
    ("/mes/trace-repair", "追溯修复运行", "mes_trace_repair_run"),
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
        check("左侧菜单出现 MES 管理", "mes 管理" in sidebar.inner_text().lower())
        # 展开 AI 管理目录
        try:
            item = page.locator(".nav-group-title", has_text="MES 管理").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for title in ["内容文件", "固件管理", "烧录记录", "烧录类型", "标签打印日志", "标签打印任务", "标签模板", "物料上料", "制造 BOM", "制造 BOM 明细", "发布包", "发布包 BOM 项", "发布包配置", "发布包固件", "资源项", "资源池", "SN 绑定日志", "工位设备", "工位报工", "测试项", "测试记录", "追溯收件箱", "追溯发件箱", "追溯修复运行"]:
            check("MES 子菜单 " + title, title in nav)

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
        page.evaluate("() => { location.hash = '#/mes/mbom'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Manufacturing BOMs') >= 0; }", timeout=8000)
        check("English 标题 Manufacturing BOMs", page.locator(".placeholder").count() == 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/mes/mbom'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('مینوفیکچرنگ BOM') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase33-mes.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 56 phase33 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
