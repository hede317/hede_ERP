#!/usr/bin/env python3
"""hede_ERP Wave 1-1 采购申请前端端到端：草稿→提交→审批（调整批准数量）→转采购订单→采购订单页可见，含英文/RTL 走查。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~010）、前端 127.0.0.1:8100（dist）。
用法：python3 poc/e2e_phase5.py [截图输出目录]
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
TODAY = time.strftime("%Y%m%d")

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
        print("  FAIL ", name, str(detail)[:280])


def attach(page, tag):
    page.on("pageerror", lambda e: ERRORS.append(f"[{tag}] pageerror {e}"))

    def on_console(m):
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text:
            ERRORS.append(f"[{tag}] console {m.text}")

    page.on("console", on_console)


def wait_toast(page, text, timeout=7000):
    page.wait_for_function(
        "(t) => { const el = document.getElementById('toast'); return el && el.textContent.includes(t) && el.classList.contains('show'); }",
        arg=text, timeout=timeout,
    )


def login(page, username="admin", password="admin123"):
    page.goto(BASE + "/index.html", wait_until="networkidle")
    page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
    page.fill("#username", username)
    page.fill("#password", password)
    page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
    page.click(".login-btn")
    page.wait_for_url("**/workspace.html", timeout=10000)
    page.wait_for_selector("#app:not([hidden])", timeout=10000)
    page.wait_for_function("location.hash === '#/index'", timeout=8000)
    page.wait_for_timeout(800)


def nav(page, path, wait_selector):
    page.click(f'.nav-item[data-path="{path}"]')
    page.wait_for_selector(wait_selector, timeout=8000)
    page.wait_for_timeout(300)


def api_login():
    def pub(path, method="GET", body=None):
        req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None,
                                     headers={"Content-Type": "application/json"}, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    c = pub("/auth/code")["data"]
    l = pub("/auth/login", "POST", {"tenantId": "000000", "username": "buyer", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})
    return l["data"]["access_token"]


def main():
    # 重置 admin 与 buyer 语言偏好，避免受其他测试影响
    for user in ("admin", "buyer"):
        try:
            def pub(path, method="GET", body=None):
                req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None,
                                             headers={"Content-Type": "application/json"}, method=method)
                with urllib.request.urlopen(req) as r:
                    return json.loads(r.read().decode())
            c = pub("/auth/code")["data"]
            l = pub("/auth/login", "POST", {"tenantId": "000000", "username": user, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})
            tok = l["data"]["access_token"]
            req = urllib.request.Request(API + "/api/v1/system/profile/language", data=json.dumps({"lang": "zh-CN"}).encode(),
                                         headers={"Content-Type": "application/json", "Authorization": "Bearer " + tok}, method="PUT")
            urllib.request.urlopen(req).read()
        except Exception:
            pass

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "buyer")
        login(page, "buyer", "admin123")
        check("buyer nav has 采购申请", "采购申请" in page.inner_text("#nav"), page.inner_text("#nav")[:120])

        print("== 采购申请页面 ==")
        nav(page, "/pu/requisition", "#btn-new-req")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "zh_requisition_list.png"))
        page.click("#btn-new-req")
        page.wait_for_selector("#rq-name")
        page.fill("#rq-name", "UI采购申请")
        page.fill("#rq-applicant", "采购员")
        page.wait_for_selector("#rq-lines-body tr")
        row = page.locator("#rq-lines-body tr").nth(0)
        row.locator(".rq-line-material").select_option(index=1)
        row.locator(".rq-line-qty").fill("4")
        page.screenshot(path=str(SHOTS / "zh_requisition_editor.png"))
        page.click("#rq-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "采购申请已保存")
        page.wait_for_timeout(600)
        first_text = page.locator(".page tbody tr").first.inner_text()
        check("requisition created at top (draft)", ("CGSQ" + TODAY) in first_text and "草稿" in first_text and "UI采购申请" in first_text, first_text[:140])
        req_no = first_text.split("\t")[0].strip()

        row = page.locator('.page tbody tr:has-text("%s")' % req_no)
        row.locator('[data-act="submit"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "采购申请已提交")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已提交")' % req_no, timeout=7000)
        check("requisition submitted", True)

        row = page.locator('.page tbody tr:has-text("%s")' % req_no)
        row.locator('[data-act="approve"]').click()
        page.wait_for_selector("#rq-approve-save")
        qty_input = page.locator(".rq-approve-qty").first
        check("approve modal defaults to applied qty", qty_input.input_value() == "4", qty_input.input_value())
        qty_input.fill("3")
        page.screenshot(path=str(SHOTS / "zh_requisition_approve.png"))
        page.click("#rq-approve-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "采购申请已审批")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已审批")' % req_no, timeout=7000)
        check("requisition approved with adjusted qty", True)

        row = page.locator('.page tbody tr:has-text("%s")' % req_no)
        row.locator('[data-act="convert"]').click()
        page.wait_for_selector("#rqc-save")
        page.select_option("#rqc-vendor", index=1)
        page.click("#rqc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "已生成采购订单")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已转订单")' % req_no, timeout=7000)
        row_text = page.locator('.page tbody tr:has-text("%s")' % req_no).inner_text()
        check("converted order no shown on row", ("CGDD" + TODAY) in row_text, row_text[:160])
        order_no = [part for part in row_text.replace("\t", " ").split() if part.startswith("CGDD")][0]
        page.screenshot(path=str(SHOTS / "zh_requisition_list.png"))

        print("== 采购订单页核对 ==")
        nav(page, "/pu/order", "#btn-new-po")
        page.wait_for_selector('.page tbody tr:has-text("%s")' % order_no, timeout=7000)
        po_text = page.locator('.page tbody tr:has-text("%s")' % order_no).inner_text()
        check("generated PO visible in purchase order list", "草稿" in po_text and order_no in po_text, po_text[:140])
        row = page.locator('.page tbody tr:has-text("%s")' % order_no)
        row.locator('[data-act="detail"]').click()
        page.wait_for_selector(".modal .detail-grid")
        detail_text = page.inner_text(".modal")
        check("PO detail references source requisition", req_no in detail_text and "3" in detail_text, detail_text[:160])
        page.screenshot(path=str(SHOTS / "zh_purchase_from_requisition.png"))
        page.click(".modal .modal-close")

        print("== 采购申请详情 / 英文 / RTL ==")
        nav(page, "/pu/requisition", "#btn-new-req")
        row = page.locator('.page tbody tr:has-text("%s")' % req_no)
        row.locator('[data-act="detail"]').click()
        page.wait_for_selector(".modal .detail-grid")
        modal_text = page.inner_text(".modal")
        check("requisition detail shows converted order & lines", order_no in modal_text and "申请数量" in modal_text and "批准数量" in modal_text, modal_text[:160])
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=4000)
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1100)
        en_text = page.inner_text(".page")
        check("en requisition page localized", "Purchase Requisitions" in en_text and "Draft" in en_text, en_text[:140])
        page.screenshot(path=str(SHOTS / "en_requisition.png"))
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1100)
        box = page.locator(".sidebar").bounding_box()
        check("ur requisition RTL", page.evaluate("document.documentElement.dir") == "rtl" and box["x"] > 700, box)
        page.screenshot(path=str(SHOTS / "ur_requisition_rtl.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(900)
        ctx.close()
        browser.close()

    if ERRORS:
        for e in ERRORS[:10]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
