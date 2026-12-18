#!/usr/bin/env python3
"""hede_ERP Wave 0 收尾前端端到端：字典管理、参数管理、新页面按钮级权限、日志审计联动。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~009）、前端静态服务 127.0.0.1:8100（dist）。
用法：python3 poc/e2e_phase4.py [截图输出目录]
"""
import json
import os
import pathlib
import sys
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")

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
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text and "status of 404" not in m.text:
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


def logout(page):
    page.click("#logout-btn")
    page.wait_for_url("**/index.html", timeout=6000)
    page.wait_for_timeout(400)


def nav(page, path, wait_selector):
    page.click(f'.nav-item[data-path="{path}"]')
    page.wait_for_selector(wait_selector, timeout=8000)
    page.wait_for_timeout(300)


def api_call(token, path, method="GET", body=None):
    h = {"Content-Type": "application/json", "Authorization": "Bearer " + token}
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(API + path, data=data, headers=h, method=method)
    with urllib.request.urlopen(req) as r:
        raw = r.read().decode()
        return json.loads(raw) if raw.strip() else {}


def api_login(username="admin", password="admin123"):
    def pub(path, method="GET", body=None):
        req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None,
                                     headers={"Content-Type": "application/json"}, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    c = pub("/auth/code")["data"]
    l = pub("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": password, "code": c["debugCode"], "uuid": c["uuid"]})
    return l["data"]["access_token"]


def main():
    admin_token = api_login()

    # 预清理历史测试数据
    try:
        for tp in api_call(admin_token, "/api/v1/system/dicts/types?page=1&pageSize=100")["data"]["items"]:
            if tp["dict_type"].startswith("ui_test_dict"):
                for d in api_call(admin_token, f"/api/v1/system/dicts/data?dictType={tp['dict_type']}&page=1&pageSize=100")["data"]["items"]:
                    api_call(admin_token, f"/api/v1/system/dicts/data/{d['dict_code']}", "DELETE")
                api_call(admin_token, f"/api/v1/system/dicts/types/{tp['dict_id']}", "DELETE")
        for cfg in api_call(admin_token, "/api/v1/system/configs?page=1&pageSize=100")["data"]["items"]:
            if cfg["config_key"] == "ui.test.key":
                api_call(admin_token, f"/api/v1/system/configs/{cfg['config_id']}", "DELETE")
        for u in api_call(admin_token, "/api/v1/system/users?page=1&pageSize=100")["data"]["items"]:
            if u["user_name"] == "dictviewer":
                api_call(admin_token, f"/api/v1/system/users/{u['user_id']}", "DELETE")
        for r in api_call(admin_token, "/api/v1/system/roles?page=1&pageSize=100")["data"]["items"]:
            if r["role_key"] == "dict_view":
                api_call(admin_token, f"/api/v1/system/roles/{r['role_id']}", "DELETE")
        api_call(admin_token, "/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"})
    except Exception as exc:  # noqa: BLE001
        print("pre-clean warning:", exc)

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "admin")
        login(page)
        nav_text = page.inner_text("#nav")
        check("nav has 字典管理 & 参数管理", "字典管理" in nav_text and "参数管理" in nav_text, nav_text[:160])

        print("== 字典管理页面 ==")
        nav(page, "/system/dicts", "#btn-new-dict-type")
        page.wait_for_selector(".page tbody tr")
        types_text = page.inner_text(".page")
        check("dict types rendered & first type data loaded", "sys_normal_disable" in types_text and "正常" in types_text and "停用" in types_text, types_text[:160])
        page.screenshot(path=str(SHOTS / "zh_dicts.png"))
        page.click('[data-act="select"][data-type="erp_receipt_type"]')
        page.wait_for_selector('.page tbody tr:has-text("银行")', timeout=7000)
        check("select type switches data", "现金" in page.inner_text(".page") and "erp_receipt_type" in page.inner_text(".page"))
        page.click("#btn-new-dict-type")
        page.wait_for_selector("#dt-name")
        page.fill("#dt-name", "UI测试字典")
        page.fill("#dt-type", "ui_test_dict")
        page.fill("#dt-remark", "UI 自动化测试")
        page.click("#dt-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "字典类型已保存")
        page.wait_for_selector('.page tbody tr:has-text("ui_test_dict")', timeout=7000)
        check("dict type created via UI", "UI测试字典" in page.inner_text(".page"))
        page.click("#btn-new-dict-data")
        page.wait_for_selector("#dd-label")
        page.fill("#dd-label", "选项A")
        page.fill("#dd-value", "A")
        page.select_option("#dd-class", "primary")
        page.select_option("#dd-default", "Y")
        page.screenshot(path=str(SHOTS / "zh_dict_modal.png"))
        page.click("#dd-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "字典数据已保存")
        page.wait_for_selector('.page tbody tr:has-text("选项A")', timeout=7000)
        check("dict data created via UI", "选项A" in page.inner_text(".page") and "是" in page.inner_text(".page"))
        row = page.locator('.page tbody tr:has-text("选项A")')
        row.locator('[data-act="delete-data"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "字典数据已删除")
        page.wait_for_function("!document.querySelector('.page').innerText.includes('选项A')", timeout=7000)
        check("dict data deleted", True)
        row = page.locator('.page tbody tr:has-text("ui_test_dict")')
        row.locator('[data-act="delete-type"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "字典类型已删除")
        page.wait_for_function("!document.querySelector('.page').innerText.includes('ui_test_dict')", timeout=7000)
        check("dict type deleted", True)

        print("== 参数管理页面 ==")
        nav(page, "/system/configs", "#btn-new-config")
        page.wait_for_selector(".page tbody tr")
        cfg_text = page.inner_text(".page tbody")
        check("configs rendered", "system.site.name" in cfg_text and "hede_ERP" in cfg_text, cfg_text[:140])
        page.screenshot(path=str(SHOTS / "zh_configs.png"))
        page.click("#btn-new-config")
        page.wait_for_selector("#cfg-name")
        page.fill("#cfg-name", "UI测试参数")
        page.fill("#cfg-key", "ui.test.key")
        page.fill("#cfg-value", "1")
        page.click("#cfg-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "参数已保存")
        page.fill("#cfg-search", "ui.test.key")
        page.click("#cfg-search-btn")
        page.wait_for_selector('.page tbody tr:has-text("ui.test.key")', timeout=7000)
        check("config created via UI", "UI测试参数" in page.inner_text(".page tbody"))
        row = page.locator('.page tbody tr:has-text("ui.test.key")')
        row.locator('[data-act="edit"]').click()
        page.wait_for_selector("#cfg-value")
        check("config edit prefilled", page.input_value("#cfg-value") == "1", page.input_value("#cfg-value"))
        page.fill("#cfg-value", "2")
        page.select_option("#cfg-type", "Y")
        page.click("#cfg-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        page.wait_for_selector('.page tbody tr:has-text("ui.test.key"):has-text("2")', timeout=7000)
        check("config updated", "是" in page.locator('.page tbody tr:has-text("ui.test.key")').inner_text(), page.locator('.page tbody tr:has-text("ui.test.key")').inner_text())
        row = page.locator('.page tbody tr:has-text("ui.test.key")')
        row.locator('[data-act="delete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "参数已删除")
        page.wait_for_function("!document.querySelector('.page tbody').innerText.includes('ui.test.key')", timeout=7000)
        check("config deleted", True)

        print("== 日志审计联动 ==")
        nav(page, "/system/logs", "#log-tab-oper")
        page.fill("#log-search", "/system/dicts")
        page.click("#log-search-btn")
        page.wait_for_timeout(800)
        logs_text = page.inner_text(".page tbody")
        check("oper logs contain dict writes", "/api/v1/system/dicts" in logs_text and "admin" in logs_text, logs_text[:140])

        print("== 新页面按钮级权限 ==")
        role = api_call(admin_token, "/api/v1/system/roles", "POST", {"roleName": "字典只读", "roleKey": "dict_view", "roleSort": 22, "menuIds": [1, 400, 408]})["data"]
        api_call(admin_token, "/api/v1/system/users", "POST", {"userName": "dictviewer", "nickName": "字典查看员", "password": "view1234", "roleIds": [role["role_id"]]})
        logout(page)
        login(page, "dictviewer", "view1234")
        dnav = page.inner_text("#nav")
        check("viewer nav has 字典管理 only", "字典管理" in dnav and "用户管理" not in dnav and "参数管理" not in dnav and "采购管理" not in dnav, dnav[:140])
        nav(page, "/system/dicts", ".page tbody tr")
        page.wait_for_timeout(600)
        check("viewer has no add buttons", page.locator("#btn-new-dict-type").count() == 0 and page.locator("#btn-new-dict-data").count() == 0)
        check("viewer rows have no edit/delete actions", page.locator('.page [data-act="delete-type"]').count() == 0 and page.locator('.page [data-act="edit-type"]').count() == 0)
        page.screenshot(path=str(SHOTS / "dict_viewer_readonly.png"))
        status = page.evaluate("""async () => { const r = await fetch('http://127.0.0.1:8082/api/v1/system/dicts/types', {method: 'POST', headers: {'Content-Type': 'application/json', Authorization: 'Bearer ' + sessionStorage.getItem('hede_ERP_access_token')}, body: JSON.stringify({dictName: 'x', dictType: 'x'})}); return r.status; }""")
        check("viewer dict write API 403", status == 403, status)
        page.click("#logout-btn")
        page.wait_for_url("**/index.html", timeout=6000)
        ctx.close()
        browser.close()

    try:
        for u in api_call(admin_token, "/api/v1/system/users?page=1&pageSize=100")["data"]["items"]:
            if u["user_name"] == "dictviewer":
                api_call(admin_token, f"/api/v1/system/users/{u['user_id']}", "DELETE")
        for r in api_call(admin_token, "/api/v1/system/roles?page=1&pageSize=100")["data"]["items"]:
            if r["role_key"] == "dict_view":
                api_call(admin_token, f"/api/v1/system/roles/{r['role_id']}", "DELETE")
    except Exception as exc:  # noqa: BLE001
        print("cleanup warning:", exc)

    if ERRORS:
        for e in ERRORS[:10]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
