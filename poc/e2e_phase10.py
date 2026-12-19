#!/usr/bin/env python3
"""hede_ERP Day 5 前端端到端：排程计划 / MES 派工页面流转与六语言。

用法：python3 poc/e2e_phase10.py [截图输出目录]
"""
import json
import os
import pathlib
import sys
import time
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
TODAY = time.strftime("%Y%m%d", time.gmtime())
PASSED = 0
FAILED = 0
ERRORS = []


def check(name, cond, detail=""):
    global PASSED, FAILED
    if cond:
        PASSED += 1
        print("  PASS ", name)
    else:
        FAILED += 1
        print("  FAIL ", name, str(detail)[:240])


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text:
            ERRORS.append(f"console {m.text}")

    page.on("console", on_console)


def wait_toast(page, text, timeout=7000):
    page.wait_for_function("(t) => { const el = document.getElementById('toast'); return el && el.textContent.includes(t) && el.classList.contains('show'); }", arg=text, timeout=timeout)


def login(page, username):
    page.goto(BASE + "/index.html", wait_until="networkidle")
    page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
    page.fill("#username", username)
    page.fill("#password", "admin123")
    page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
    page.click(".login-btn")
    page.wait_for_url("**/workspace.html", timeout=10000)
    page.wait_for_selector("#app:not([hidden])", timeout=10000)
    page.wait_for_function("location.hash === '#/index'", timeout=8000)
    page.wait_for_timeout(800)


def nav(page, path, wait_selector):
    page.click(f'.nav-item[data-path="{path}"]')
    page.wait_for_selector(wait_selector, timeout=8000)
    page.wait_for_timeout(350)


def confirm_ok(page):
    page.wait_for_selector("#modal-confirm-ok")
    page.click("#modal-confirm-ok")


def do_action(page, row_no, action, expect_tag):
    page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="%s"]' % (row_no, action)).first.click()
    confirm_ok(page)
    wait_toast(page, "操作成功")
    page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("%s")' % (row_no, expect_tag), timeout=7000)


def reset_lang():
    def pub(path, method="GET", body=None, token=None):
        h = {"Content-Type": "application/json"}
        if token:
            h["Authorization"] = "Bearer " + token
        req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    try:
        c = pub("/auth/code")["data"]
        tok = pub("/auth/login", "POST", {"tenantId": "000000", "username": "keeper", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
        pub("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
    except Exception:
        pass


def main():
    reset_lang()
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page)
        login(page, "keeper")
        nav_text = page.inner_text("#nav")
        check("keeper nav has 排程计划 & MES 派工", "排程计划" in nav_text and "MES 派工" in nav_text, nav_text[:160])

        print("== 排程计划 ==")
        nav(page, "/prd/schedule-plan", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="plan_name"]', "UI排程计划")
        page.fill('.doc-field[data-col="workshop_name"]', "装配车间")
        page.fill('.doc-field[data-col="wo_count"]', "5")
        page.fill('.doc-field[data-col="task_count"]', "12")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        first = page.locator(".page tbody tr").first.inner_text()
        check("schedule plan created at top (SP no, draft, 装配车间)", ("SP" + TODAY) in first and "UI排程计划" in first and "草稿" in first and "装配车间" in first, first[:160])
        pno = first.split("\t")[0].strip()
        do_action(page, pno, "confirm", "已确认")
        do_action(page, pno, "release", "已下达")
        check("schedule plan confirmed then released", True)
        page.screenshot(path=str(SHOTS / "zh_schedule_plan_list.png"))

        print("== MES 派工 ==")
        nav(page, "/prd/mes-dispatch", "#doc-new-btn")
        page.click("#doc-new-btn")
        page.wait_for_selector("#doc-save")
        page.fill('.doc-field[data-col="wo_no"]', "UI-WO-9")
        page.fill('.doc-field[data-col="process_name"]', "装配")
        page.fill('.doc-field[data-col="workcenter_code"]', "WC-01")
        page.fill('.doc-field[data-col="operator_name"]', "UI操作工")
        page.fill('.doc-field[data-col="planned_qty"]', "10")
        page.click("#doc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        first = page.locator(".page tbody tr").first.inner_text()
        check("dispatch created at top (PD no, 待开工, WC-01)", ("PD" + TODAY) in first and "UI-WO-9" in first and "待开工" in first and "WC-01" in first, first[:170])
        dno = first.split("\t")[0].strip()
        do_action(page, dno, "start", "生产中")
        do_action(page, dno, "complete", "已完工")
        check("dispatch started then completed", True)
        page.screenshot(path=str(SHOTS / "zh_mes_dispatch_list.png"))

        print("== 英文切换 ==")
        nav(page, "/prd/schedule-plan", "#doc-new-btn")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1100)
        en_text = page.inner_text(".page")
        check("en schedule page localized", "Schedule Plans" in en_text, en_text[:140])
        page.screenshot(path=str(SHOTS / "en_schedule_plan.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()
        browser.close()

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
