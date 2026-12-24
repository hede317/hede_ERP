#!/usr/bin/env python3
"""Day 74 / Batch IOT-NET：IoT 设备与网络目录 + 14 个真实表页面端到端。"""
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
    ("/iot-network/gateway-config", "IoT网关配置", "iot_gateway_config", "IoT Gateway Configs"),
    ("/iot-network/gateway-job", "IoT网关任务", "iot_gateway_job", "IoT Gateway Job"),
    ("/iot-network/gateway-job-recovery", "IoT网关任务恢复", "iot_gateway_job_recovery", "IoT Gateway Job Recovery"),
    ("/iot-network/device-activity", "IoT设备活动", "iot_device_activity", "IoT Device Activity"),
    ("/iot-network/device-group-rel", "IoT设备分组关系", "iot_device_group_rel", "IoT Device Group Rel"),
    ("/iot-network/device-model-binding", "IoT设备模型绑定", "iot_device_model_binding", "IoT Device Model Binding"),
    ("/iot-network/device-model-history", "IoT设备模型历史", "iot_device_model_history", "IoT Device Model History"),
    ("/iot-network/device-tag-rel", "IoT设备标签关系", "iot_device_tag_rel", "IoT Device Tag Rel"),
    ("/iot-network/telemetry-latest", "IoT遥测最新", "iot_telemetry_latest", "IoT Telemetry Latest"),
    ("/iot-network/telemetry-minute", "IoT遥测分钟", "iot_telemetry_minute", "IoT Telemetry Minute"),
    ("/iot-network/telemetry-sample", "IoT遥测样本", "iot_telemetry_sample", "IoT Telemetry Sample"),
    ("/iot-network/compat-ingress", "IoT兼容接入", "iot_compat_ingress", "IoT Compat Ingress"),
    ("/iot-network/ingress-receipt", "IoT接入收货", "iot_ingress_receipt", "IoT Ingress Receipt"),
    ("/iot-network/forward-log", "IoT转发日志", "iot_forward_log", "IoT Forward Log"),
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
        check("左侧菜单出现 IoT 设备与网络", "IoT 设备与网络".lower() in sidebar.inner_text().lower())
        try:
            item = page.locator(".nav-group-title", has_text="IoT 设备与网络").first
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
        page.evaluate("() => { location.hash = '#/iot-network/gateway-config'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT Gateway Configs') >= 0; }", timeout=8000)
        check("English 标题 IoT Gateway Configs", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/iot-network/gateway-config'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('IoT گیٹ وے کنفیگ') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase51-iotnet.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 74 phase51 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1




if __name__ == "__main__":
    sys.exit(main())
