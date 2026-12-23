#!/usr/bin/env python3
"""Day 53 / Batch IoT-UI：IoT 管理目录 + 20 个 IoT 真实表页面端到端。
- 左侧菜单出现「IoT 管理」及 20 个子菜单项；
- 20 个页面均渲染通用表页面（#table-search / #btn-add-record），标题为本地化表名，不再占位符；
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
    ("/iot/product", "产品管理", "iot_product"),
    ("/iot/device", "设备管理", "iot_device"),
    ("/iot/gateway", "网关管理", "iot_gateway"),
    ("/iot/device-group", "设备分组", "iot_device_group"),
    ("/iot/device-tag", "设备标签", "iot_device_tag"),
    ("/iot/alert-rule", "告警规则", "iot_alert_rule"),
    ("/iot/alert-record", "告警记录", "iot_alert_record"),
    ("/iot/firmware", "固件管理", "iot_firmware"),
    ("/iot/ota", "OTA 任务", "iot_ota_task"),
    ("/iot/video-device", "视频设备", "iot_video_device"),
    ("/iot/video-channel", "视频通道", "iot_video_channel"),
    ("/iot/video-session", "视频会话", "iot_video_session"),
    ("/iot/video-event", "视频事件", "iot_video_event"),
    ("/iot/command", "设备指令", "iot_device_command"),
    ("/iot/event", "设备事件", "iot_device_event"),
    ("/iot/data", "设备数据", "iot_device_data"),
    ("/iot/forward-rule", "转发规则", "iot_forward_rule"),
    ("/iot/industrial-task", "工业任务", "iot_industrial_task"),
    ("/iot/industrial-event", "工业事件", "iot_industrial_event"),
    ("/iot/protocol-acceptance", "协议验收", "iot_protocol_acceptance"),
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
        check("左侧菜单出现 IoT 管理", "iot 管理" in sidebar.inner_text().lower())
        # 展开 AI 管理目录
        try:
            item = page.locator(".nav-group-title, .nav-item", has_text="IOT 管理").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for title in ["产品管理", "设备管理", "网关管理", "设备分组", "设备标签", "告警规则", "告警记录", "固件管理", "OTA 任务", "视频设备", "视频通道", "视频会话", "视频事件", "设备指令", "设备事件", "设备数据", "转发规则", "工业任务", "工业事件", "协议验收"]:
            check("IoT 子菜单 " + title, title in nav)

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
        page.evaluate("() => { location.hash = '#/iot/device'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT Devices') >= 0; }", timeout=8000)
        check("English 标题 IoT Devices", page.locator(".placeholder").count() == 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/iot/device'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT ڈیوائسز') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase30-iot.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 53 phase30 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
