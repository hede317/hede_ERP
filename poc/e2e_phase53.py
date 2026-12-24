#!/usr/bin/env python3
"""Day 76 / Batch IOT-OTA：IoT OTA 与视频目录 + 9 个真实表页面端到端。"""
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
    ("/iot-ota-video/firmware-artifact", "IoT固件制品", "iot_firmware_artifact", "IoT Firmware Artifacts"),
    ("/iot-ota-video/ota-command-recovery", "IoTOTA指令恢复", "iot_ota_command_recovery", "IoT OTA Command Recovery"),
    ("/iot-ota-video/ota-execution", "IoTOTA执行", "iot_ota_execution", "IoT OTA Execution"),
    ("/iot-ota-video/ota-execution-evidence", "IoTOTA执行凭证", "iot_ota_execution_evidence", "IoT OTA Execution Evidence"),
    ("/iot-ota-video/product-model-draft", "IoT产品模型草稿", "iot_product_model_draft", "IoT Product Model Draft"),
    ("/iot-ota-video/product-model-version", "IoT产品模型版本", "iot_product_model_version", "IoT Product Model Version"),
    ("/iot-ota-video/video-link", "IoT视频链接", "iot_video_link", "IoT Video Link"),
    ("/iot-ota-video/video-quota", "IoT视频配额", "iot_video_quota", "IoT Video Quota"),
    ("/iot-ota-video/video-recording", "IoT视频录像", "iot_video_recording", "IoT Video Recording"),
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
        check("左侧菜单出现 IoT OTA 与视频", "IoT OTA 与视频".lower() in sidebar.inner_text().lower())
        try:
            item = page.locator(".nav-group-title", has_text="IoT OTA 与视频").first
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
        page.evaluate("() => { location.hash = '#/iot-ota-video/firmware-artifact'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT Firmware Artifacts') >= 0; }", timeout=8000)
        check("English 标题 IoT Firmware Artifacts", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/iot-ota-video/firmware-artifact'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT فرم ویئر نوادرات') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase53-iotota.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 76 phase53 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1




if __name__ == "__main__":
    sys.exit(main())
