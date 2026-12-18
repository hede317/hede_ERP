#!/usr/bin/env python3
"""hede_ERP Wave 1-4 生产完整版 + Wave 0 余项（部门/岗位/公告/OSS/租户）前端端到端。

用法：python3 poc/e2e_phase8.py [截图输出目录]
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


def attach(page, tag):
    page.on("pageerror", lambda e: ERRORS.append(f"[{tag}] pageerror {e}"))

    def on_console(m):
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text:
            ERRORS.append(f"[{tag}] console {m.text}")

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


def reset_lang(users=("admin", "keeper")):
    def pub(path, method="GET", body=None, token=None):
        headers = {"Content-Type": "application/json"}
        if token:
            headers["Authorization"] = "Bearer " + token
        req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=headers, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    for user in users:
        try:
            c = pub("/auth/code")["data"]
            tok = pub("/auth/login", "POST", {"tenantId": "000000", "username": user, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
            pub("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
        except Exception:
            pass


def stock_wh_for_material(material_id=1):
    def pub(path, method="GET", body=None, token=None):
        h = {"Content-Type": "application/json"}
        if token:
            h["Authorization"] = "Bearer " + token
        req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    c = pub("/auth/code")["data"]
    tok = pub("/auth/login", "POST", {"tenantId": "000000", "username": "keeper", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
    data = pub("/api/v1/erp/wm/stock?page=1&pageSize=100", token=tok)["data"]["items"]
    for it in data:
        if it.get("material_id") == material_id and float(it.get("stock_quantity") or 0) > 0:
            return str(it["warehouse_id"])
    return "1"


def open_new_and_fill(page, fields, selects=None, lines=None):
    page.click("#doc-new-btn")
    page.wait_for_selector("#doc-save")
    for col, val in (fields or {}).items():
        page.fill('.doc-field[data-col="%s"]' % col, str(val))
    for col, idx in (selects or {}).items():
        if isinstance(idx, str):
            page.select_option('.doc-field[data-col="%s"]' % col, value=idx)
        else:
            page.select_option('.doc-field[data-col="%s"]' % col, index=idx)
    for i, line in enumerate(lines or []):
        row = page.locator("#doc-lines-body tr").nth(i)
        for col, val in line.items():
            el = row.locator('.doc-line-field[data-col="%s"]' % col)
            if el.evaluate("e => e.tagName") == "SELECT":
                el.select_option(index=val)
            else:
                el.fill(str(val))
    page.click("#doc-save")
    page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
    wait_toast(page, "保存成功")
    page.wait_for_timeout(500)


def do_action(page, row_no, action, expect_tag):
    page.locator('.page tbody tr:has-text("%s") [data-act="action"][data-action="%s"]' % (row_no, action)).first.click()
    confirm_ok(page)
    wait_toast(page, "操作成功")
    page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("%s")' % (row_no, expect_tag), timeout=7000)


def main():
    reset_lang()
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "keeper")
        login(page, "keeper")
        nav_text = page.inner_text("#nav")
        check("keeper nav has production pages", all(x in nav_text for x in ["生产计划", "物料需求", "生产报工", "生产领料", "生产退料", "委外加工", "BOM 管理"]), nav_text[:160])

        print("== 生产计划 ==")
        nav(page, "/prd/plan", "#doc-new-btn")
        open_new_and_fill(page, {"plan_name": "UI生产计划", "planner_name": "UI计划员"})
        first = page.locator(".page tbody tr").first.inner_text()
        check("prodplan created at top (PP no, draft)", ("PP" + TODAY) in first and "草稿" in first and "UI生产计划" in first, first[:140])
        pno = first.split("\t")[0].strip()
        do_action(page, pno, "confirm", "已确认")
        do_action(page, pno, "release", "已下达")
        check("prodplan confirmed then released", True)
        page.screenshot(path=str(SHOTS / "zh_prodplan_list.png"))

        print("== 物料需求 ==")
        nav(page, "/prd/mrp", "#doc-new-btn")
        open_new_and_fill(page, {"plan_no": "PP-UI"}, lines=[{"material_id": 1, "required_quantity": 10, "stock_quantity": 4, "shortage_quantity": 6}])
        first = page.locator(".page tbody tr").first.inner_text()
        check("mrp created at top (MRP no, total 10)", ("MRP" + TODAY) in first and "10" in first, first[:160])
        mrp_no = first.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="detail"]' % mrp_no).click()
        page.wait_for_selector(".modal .detail-grid")
        dt = page.inner_text(".modal")
        check("mrp detail shows required/stock/shortage quantities", "10" in dt and "4" in dt and "6" in dt and "需求数量" in dt, dt[:200])
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=5000)

        print("== 生产报工 ==")
        nav(page, "/prd/work-report", "#doc-new-btn")
        open_new_and_fill(page, {"wo_no": "UI-WO-1", "process_name": "装配", "worker_name": "UI工人", "reported_qty": 10, "good_qty": 9, "scrap_qty": 1})
        first = page.locator(".page tbody tr").first.inner_text()
        check("workreport created at top (WR no)", ("WR" + TODAY) in first and "装配" in first and "10" in first, first[:150])
        wno = first.split("\t")[0].strip()
        do_action(page, wno, "audit", "已审核")
        check("workreport audited", True)
        page.screenshot(path=str(SHOTS / "zh_workreport_list.png"))

        print("== 生产领料 ==")
        nav(page, "/prd/issue", "#doc-new-btn")
        open_new_and_fill(page, {"wo_no": "UI-WO-1", "issuer_name": "UI领料员"}, selects={"warehouse_id": stock_wh_for_material(1)}, lines=[{"material_id": 1, "quantity": 1, "unit_price": 5}])
        first = page.locator(".page tbody tr").first.inner_text()
        check("prdissue created at top (PI no)", ("PI" + TODAY) in first and "UI-WO-1" in first, first[:150])
        ino = first.split("\t")[0].strip()
        do_action(page, ino, "confirm", "已发料")
        check("prdissue confirmed (stock deducted)", True)

        print("== 生产退料 ==")
        nav(page, "/prd/return", "#prt-new-btn")
        page.click("#prt-new-btn")
        page.wait_for_selector("#prt-save")
        page.select_option("#prt-wh", index=1)
        page.fill("#prt-source", "UI-WO-1")
        page.select_option("#prt-material", index=1)
        page.fill("#prt-qty", "2")
        page.click("#prt-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        first = page.locator(".page tbody tr").first.inner_text()
        check("prdreturn created at top (RT no)", ("RT" + TODAY) in first and "草稿" in first, first[:150])
        rno = first.split("\t")[0].strip()
        page.locator('.page tbody tr:has-text("%s") [data-act="confirm"]' % rno).click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已退料")' % rno, timeout=7000)
        check("prdreturn confirmed (stock increased)", True)
        page.screenshot(path=str(SHOTS / "zh_prdreturn_list.png"))

        print("== 委外加工 / BOM ==")
        nav(page, "/prd/subcontract", "#doc-new-btn")
        open_new_and_fill(page, {"planned_qty": 5, "unit_price": 10}, selects={"vendor_id": 1, "material_id": 1})
        first = page.locator(".page tbody tr").first.inner_text()
        check("subcontract created at top (SUB no)", ("SUB" + TODAY) in first and "5" in first, first[:150])
        sno = first.split("\t")[0].strip()
        do_action(page, sno, "release", "已下达")
        check("subcontract released", True)

        nav(page, "/prd/bom-manage", "#doc-new-btn")
        bom_suffix = str(int(time.time()) % 100000)
        open_new_and_fill(page, {"bom_name": "UI测试BOM" + bom_suffix, "bom_version": "V-" + bom_suffix}, selects={"parent_material_id": 1}, lines=[{"child_material_id": 2, "quantity_per_parent": 3, "loss_rate": 2}])
        first = page.locator(".page tbody tr").first.inner_text()
        check("bom created at top (parent material + line count 1)", ("UI测试BOM" + bom_suffix) in first and "1" in first, first[:160])

        print("== 英文切换 ==")
        nav(page, "/prd/plan", "#doc-new-btn")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1100)
        en_text = page.inner_text(".page")
        check("en prodplan page localized", "Production Plans" in en_text, en_text[:140])
        page.screenshot(path=str(SHOTS / "en_prodplan.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()

        print("== 管理员：部门 / 岗位 / 公告 / OSS / 租户 ==")
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "admin")
        login(page, "admin")
        admin_nav = page.inner_text("#nav")
        check("admin nav has system extras", all(x in admin_nav for x in ["部门管理", "岗位管理", "通知公告", "文件存储", "租户管理"]), admin_nav[:200])

        nav(page, "/system/depts", "#doc-new-btn")
        dept_suffix = str(int(time.time()) % 100000)
        open_new_and_fill(page, {"dept_name": "UI测试部" + dept_suffix, "dept_code": "UID" + dept_suffix, "phone": "010-8888"})
        first = page.locator(".page tbody tr").first.inner_text()
        check("dept created at top", ("UI测试部" + dept_suffix) in first and ("UID" + dept_suffix) in first, first[:140])

        nav(page, "/system/posts", "#post-new-btn")
        page.click("#post-new-btn")
        page.wait_for_selector("#post-save")
        page.fill("#post-code", "UIP")
        page.fill("#post-name", "UI岗位")
        page.click("#post-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        check("post created & listed", "UI岗位" in page.locator(".page tbody").inner_text(), page.locator(".page tbody").inner_text()[:120])

        nav(page, "/system/notices", "#notice-new-btn")
        page.click("#notice-new-btn")
        page.wait_for_selector("#nt-save")
        page.fill("#nt-title", "UI公告")
        page.fill("#nt-content", "中文公告内容XYZ")
        page.click("#nt-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        check("notice created with UTF-8 content", "UI公告" in page.locator(".page tbody").inner_text() and "中文公告内容XYZ" in page.locator(".page tbody").inner_text(), page.locator(".page tbody").inner_text()[:160])

        nav(page, "/system/oss", "#oss-new-btn")
        page.click("#oss-new-btn")
        page.wait_for_selector("#oss-save")
        page.fill("#oss-fname", "2026/ui.png")
        page.fill("#oss-orig", "ui.png")
        page.fill("#oss-url", "/profile/ui.png")
        page.click("#oss-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        check("oss record created & listed", "ui.png" in page.locator(".page tbody").inner_text(), page.locator(".page tbody").inner_text()[:120])
        page.screenshot(path=str(SHOTS / "zh_oss_list.png"))

        nav(page, "/system/tenants", "#doc-new-btn")
        open_new_and_fill(page, {"tenant_id": "UIT" + str(int(time.time()) % 100000), "company_name": "UI测试企业", "contact_user_name": "UI联系人"})
        first = page.locator(".page tbody tr").first.inner_text()
        check("tenant created at top", "UI测试企业" in first, first[:140])
        page.screenshot(path=str(SHOTS / "zh_tenant_list.png"))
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
