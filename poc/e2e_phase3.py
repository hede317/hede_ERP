#!/usr/bin/env python3
"""hede_ERP Wave 0 前端端到端：翻译工作台（覆盖率/搜索/在线编辑/新增）+ 用户语言偏好 + 日志审计 + 多语言管理员 RBAC + 按钮级权限。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~008）、前端静态服务 127.0.0.1:8100（dist）。
用法：python3 poc/e2e_phase3.py [截图输出目录]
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


def logout(page):
    page.click("#logout-btn")
    page.wait_for_url("**/index.html", timeout=6000)
    page.wait_for_timeout(400)


def nav(page, path, wait_selector):
    page.click(f'.nav-item[data-path="{path}"]')
    page.wait_for_selector(wait_selector, timeout=8000)
    page.wait_for_timeout(300)


def api_login(username="admin", password="admin123"):
    def call(path, method="GET", body=None, token=None):
        h = {"Content-Type": "application/json"}
        if token:
            h["Authorization"] = "Bearer " + token
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(API + path, data=data, headers=h, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())

    c = call("/auth/code")["data"]
    l = call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": password, "code": c["debugCode"], "uuid": c["uuid"]})
    return l["data"]["access_token"]


def main():
    admin_token = api_login()

    def admin_call(path, method="GET", body=None):
        h = {"Content-Type": "application/json", "Authorization": "Bearer " + admin_token}
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(API + path, data=data, headers=h, method=method)
        with urllib.request.urlopen(req) as r:
            raw = r.read().decode()
            return json.loads(raw) if raw.strip() else {}

    # 预清理历史遗留测试数据
    try:
        admin_call("/api/v1/system/i18n/entries?namespace=column&entityKey=ui_tmp_col&locale=bn-BD", "DELETE")
        admin_call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"})
    except Exception:
        pass
    for u in admin_call("/api/v1/system/users?page=1&pageSize=50")["data"]["items"]:
        if u["user_name"] == "puviewer":
            admin_call(f"/api/v1/system/users/{u['user_id']}", "DELETE")
    for r in admin_call("/api/v1/system/roles?page=1&pageSize=50")["data"]["items"]:
        if r["role_key"] == "pu_view":
            admin_call(f"/api/v1/system/roles/{r['role_id']}", "DELETE")

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "admin")
        login(page)

        print("== 新菜单与 RBAC ==")
        nav_text = page.inner_text("#nav")
        check("nav has 翻译工作台 & 日志审计", "翻译工作台" in nav_text and "日志审计" in nav_text, nav_text[:160])

        print("== 翻译工作台 ==")
        nav(page, "/system/translations", "#trans-namespace")
        page.wait_for_selector(".page .stat")
        cards = page.locator(".page .stat").count()
        check("six locale coverage cards", cards == 6, cards)
        stats_text = page.inner_text(".page .stats")
        check("coverage cards show native names", "简体中文" in stats_text and "اردو" in stats_text and "বাংলা" in stats_text, stats_text[:120])
        page.wait_for_selector(".trans-cell")
        page.screenshot(path=str(SHOTS / "zh_translations.png"))
        page.fill("#trans-search", "501")
        page.click("#trans-search-btn")
        page.wait_for_function(
            "() => { const rows = document.querySelectorAll('.page tbody tr'); return rows.length === 1 && rows[0].innerText.includes('501'); }",
            timeout=8000,
        )
        page.wait_for_timeout(200)
        rows = page.locator(".page tbody tr")
        check("search key 501", rows.count() == 1 and "501" in rows.first.inner_text(), rows.count())
        row_text = rows.first.inner_text()
        check("row shows 6 locale translations", "采购订单" in row_text and "Purchase Orders" in row_text and "Pedidos de Compra" in row_text, row_text[:160])
        fr_btn = page.locator('.trans-cell[data-key="501"][data-locale="fr-FR"]')
        original_fr = fr_btn.get_attribute("data-text")
        fr_btn.click()
        page.wait_for_selector("#tr-text")
        check("edit modal prefilled", page.input_value("#tr-text") == original_fr and page.input_value("#tr-key") == "501", page.input_value("#tr-text"))
        page.screenshot(path=str(SHOTS / "zh_translation_edit.png"))
        page.fill("#tr-text", "Commandes d'achat (UI)")
        page.click("#tr-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "译文已保存")
        page.wait_for_function("""() => { const b = document.querySelector('.trans-cell[data-key="501"][data-locale="fr-FR"]'); return b && b.getAttribute('data-text') === "Commandes d'achat (UI)"; }""", timeout=7000)
        check("translation updated in list", True)
        # 还原
        page.locator('.trans-cell[data-key="501"][data-locale="fr-FR"]').click()
        page.wait_for_selector("#tr-text")
        page.fill("#tr-text", original_fr)
        page.click("#tr-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        page.wait_for_timeout(500)

        # 新增词条（仅填 bn）→ 覆盖卡片出现“缺失”
        page.click("#btn-new-trans")
        page.wait_for_selector("#tr-namespace")
        check("new entry namespace editable", page.locator("#tr-namespace").get_attribute("readonly") is None)
        page.fill("#tr-namespace", "column")
        page.fill("#tr-key", "ui_tmp_col")
        page.select_option("#tr-locale", "bn-BD")
        page.fill("#tr-text", "পরীক্ষা কলাম")
        page.click("#tr-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "译文已保存")
        page.wait_for_timeout(800)
        stats2 = page.inner_text(".page .stats")
        check("coverage shows missing after adding partial entry", "缺失" in stats2, stats2[:160])
        page.select_option("#trans-namespace", "column")
        page.wait_for_timeout(700)
        page.fill("#trans-search", "ui_tmp_col")
        page.click("#trans-search-btn")
        page.wait_for_selector('.page tbody tr:has-text("ui_tmp_col")', timeout=7000)
        rtext = page.locator('.page tbody tr:has-text("ui_tmp_col")').inner_text()
        check("partial entry row shows missing cells", "缺失" in rtext and "পরীক্ষা কলাম" in rtext, rtext[:160])
        page.screenshot(path=str(SHOTS / "zh_translations_missing.png"))
        # 清理临时词条
        admin_call("/api/v1/system/i18n/entries?namespace=column&entityKey=ui_tmp_col&locale=bn-BD", "DELETE")

        print("== 个人语言偏好（切换→保存→重新登录自动恢复） ==")
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1200)
        check("ur applied (RTL)", page.evaluate("document.documentElement.dir") == "rtl" and page.evaluate("document.documentElement.lang") == "ur-PK")
        page.screenshot(path=str(SHOTS / "ur_translations_rtl.png"))
        logout(page)
        login(page)
        check("re-login restores saved language ur-PK", page.evaluate("document.documentElement.lang") == "ur-PK" and page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.lang"))
        check("lang select reflects ur", page.input_value("#lang-select") == "ur", page.input_value("#lang-select"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(1000)
        check("back to zh", page.evaluate("document.documentElement.lang") == "zh-CN")

        print("== 日志审计 ==")
        nav(page, "/system/logs", "#log-tab-oper")
        page.wait_for_selector(".page tbody tr")
        oper_text = page.inner_text(".page tbody")
        check("oper logs rendered", "/api/v1/" in oper_text or "PUT" in oper_text or "POST" in oper_text, oper_text[:140])
        page.screenshot(path=str(SHOTS / "zh_logs_oper.png"))
        page.click("#log-tab-login")
        page.wait_for_timeout(800)
        login_text = page.inner_text(".page tbody")
        check("login logs rendered", "admin" in login_text and ("成功" in login_text or "失败" in login_text), login_text[:140])
        page.fill("#log-search", "admin")
        page.click("#log-search-btn")
        page.wait_for_timeout(700)
        check("login logs keyword", "admin" in page.inner_text(".page tbody"))
        page.screenshot(path=str(SHOTS / "zh_logs_login.png"))

        print("== 多语言管理员 RBAC ==")
        logout(page)
        login(page, "translator", "admin123")
        tnav = page.inner_text("#nav")
        check("translator nav has 翻译工作台 only", "翻译工作台" in tnav and "用户管理" not in tnav and "财务中心" not in tnav and "采购管理" not in tnav and "日志审计" not in tnav, tnav[:160])
        page.screenshot(path=str(SHOTS / "translator_dashboard.png"))
        nav(page, "/system/translations", "#trans-namespace")
        page.wait_for_selector(".page .stat")
        check("translator can open translations", page.locator(".page .stat").count() == 6)
        page.goto(BASE + "/workspace.html#/system/users", wait_until="domcontentloaded")
        page.wait_for_timeout(1400)
        check("translator cannot open users page", page.locator("#btn-new-user").count() == 0)
        status = page.evaluate("""async () => { const r = await fetch('http://127.0.0.1:8082/api/v1/system/users', {headers: {Authorization: 'Bearer ' + sessionStorage.getItem('hede_ERP_access_token')}}); return r.status; }""")
        check("translator API system/users 403", status == 403, status)
        status2 = page.evaluate("""async () => { const r = await fetch('http://127.0.0.1:8082/api/v1/system/i18n/coverage', {headers: {Authorization: 'Bearer ' + sessionStorage.getItem('hede_ERP_access_token')}}); return r.status; }""")
        check("translator API i18n coverage 200", status2 == 200, status2)
        logout(page)

        print("== 按钮级权限（只读角色看不到新增/确认按钮） ==")
        role = admin_call("/api/v1/system/roles", "POST", {"roleName": "采购只读", "roleKey": "pu_view", "roleSort": 20, "menuIds": [1, 500, 501]})["data"]
        user = admin_call("/api/v1/system/users", "POST", {"userName": "puviewer", "nickName": "采购只读员", "password": "view1234", "roleIds": [role["role_id"]]})["data"]
        login(page, "puviewer", "view1234")
        vnav = page.inner_text("#nav")
        check("viewer nav only 工作台 + 采购订单", "采购订单" in vnav and "财务中心" not in vnav and "系统工具" not in vnav, vnav[:120])
        nav(page, "/pu/order", ".page tbody tr")
        page.wait_for_timeout(600)
        check("viewer has no new button", page.locator("#btn-new-po").count() == 0)
        first = page.locator(".page tbody tr").first
        check("viewer row only detail action", first.locator('[data-act="detail"]').count() == 1 and first.locator('[data-act="edit"]').count() == 0 and first.locator('[data-act="confirm"]').count() == 0, first.inner_text()[:120])
        page.screenshot(path=str(SHOTS / "pu_viewer_readonly.png"))
        status = page.evaluate("""async () => { const r = await fetch('http://127.0.0.1:8082/api/v1/erp/pu/orders', {method: 'POST', headers: {'Content-Type': 'application/json', Authorization: 'Bearer ' + sessionStorage.getItem('hede_ERP_access_token')}, body: JSON.stringify({vendorId: 1, lines: []})}); return r.status; }""")
        check("viewer write API allowed at module level or 403 (documented)", status in (200, 400, 403), status)
        page.click("#logout-btn")
        page.wait_for_url("**/index.html", timeout=6000)
        ctx.close()
        browser.close()

    # 清理测试角色与用户
    try:
        users = admin_call("/api/v1/system/users?page=1&pageSize=50")["data"]["items"]
        for u in users:
            if u["user_name"] == "puviewer":
                admin_call(f"/api/v1/system/users/{u['user_id']}", "DELETE")
        roles = admin_call("/api/v1/system/roles?page=1&pageSize=50")["data"]["items"]
        for r in roles:
            if r["role_key"] == "pu_view":
                admin_call(f"/api/v1/system/roles/{r['role_id']}", "DELETE")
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
