#!/usr/bin/env python3
"""Phase 2 前端端到端：采购订单、库存/销售出库、生产工单、系统管理（用户/角色/菜单）与 RBAC 菜单裁剪。"""
"""hede_ERP Phase 2 前端端到端：采购订单、库存/销售出库、生产工单、系统管理（用户/角色/菜单）与 RBAC 菜单裁剪。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true）、前端静态服务 127.0.0.1:8100（dist）。
用法：python3 poc/e2e_phase2.py [截图输出目录]
"""
import json, os, pathlib, sys, time, urllib.request
from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
TODAY = time.strftime("%Y%m%d")

def _reset_admin_lang():
    """测试隔离：其他端到端脚本可能把 admin 的语言偏好改成 ur/en 等，这里先重置为 zh-CN。"""
    try:
        import json, urllib.request
        api = "http://127.0.0.1:8082"
        def _call(path, method="GET", body=None, token=None):
            h = {"Content-Type": "application/json"}
            if token:
                h["Authorization"] = "Bearer " + token
            data = json.dumps(body).encode() if body is not None else None
            req = urllib.request.Request(api + path, data=data, headers=h, method=method)
            with urllib.request.urlopen(req) as resp:
                return json.loads(resp.read().decode())
        c = _call("/auth/code")["data"]
        l = _call("/auth/login", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})
        _call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, l["data"]["access_token"])
    except Exception:
        pass


_reset_admin_lang()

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
        print("  FAIL ", name, str(detail)[:260])


def attach(page, tag):
    page.on("pageerror", lambda e: ERRORS.append(f"[{tag}] pageerror {e}"))
    page.on("console", lambda m: ERRORS.append(f"[{tag}] console {m.text}") if (m.type == "error" and "status of 403" not in m.text) else None)
    page.on("response", lambda r: ERRORS.append(f"[{tag}] HTTP {r.status} {r.url}") if (r.status >= 500 or (r.status == 400 and False)) else None)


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
    page.wait_for_timeout(700)


def nav(page, path, wait_selector):
    page.click(f'.nav-item[data-path="{path}"]')
    page.wait_for_selector(wait_selector, timeout=8000)
    page.wait_for_timeout(250)


def api_login(username="admin"):
    def call(path, method="GET", body=None, token=None):
        h = {"Content-Type": "application/json"}
        if token:
            h["Authorization"] = "Bearer " + token
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(API + path, data=data, headers=h, method=method)
        with urllib.request.urlopen(req) as r:
            return json.loads(r.read().decode())
    c = call("/auth/code")["data"]
    l = call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})
    return l["data"]["access_token"]


def main():
    token = api_login()
    req = urllib.request.Request(API + "/api/v1/erp/wm/stock?page=1&pageSize=50&inStock=1", headers={"Authorization": "Bearer " + token})
    stock = json.loads(urllib.request.urlopen(req).read().decode())["data"]["items"]
    stock_item = [s for s in stock if float(s["available_quantity"]) >= 1][0]

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = ctx.new_page()
        attach(page, "admin")
        login(page)

        print("== 菜单与 RBAC 渲染 ==")
        nav_text = page.inner_text("#nav")
        for label in ["采购管理", "采购订单", "生产管理", "生产工单", "物料清单", "用户管理", "角色管理", "菜单管理", "销售发票", "库存流水"]:
            check(f"nav contains {label}", label in nav_text, nav_text[:120])

        print("== 采购订单 ==")
        nav(page, "/pu/order", "#btn-new-po")
        page.wait_for_selector(".page tbody tr")
        page.screenshot(path=str(SHOTS / "zh_purchase_list.png"))
        page.click("#btn-new-po")
        page.wait_for_selector("#po-vendor")
        page.select_option("#po-vendor", index=1)
        page.wait_for_selector("#po-lines-body tr")
        row = page.locator("#po-lines-body tr").nth(0)
        row.locator(".po-line-material").select_option(index=1)
        row.locator(".po-line-qty").fill("3")
        page.wait_for_timeout(200)
        price = row.locator(".po-line-price").input_value()
        amount = row.locator(".po-line-amount").inner_text()
        check("editor auto price & amount", float(price) >= 0 and "¥" in amount, (price, amount))
        page.fill("#po-remark", "UI自动化采购单")
        page.screenshot(path=str(SHOTS / "zh_purchase_editor.png"))
        page.click("#po-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "采购订单已保存")
        page.wait_for_timeout(600)
        first_row = page.locator(".page tbody tr").first
        first_text = first_row.inner_text()
        check("PO created at top of list", ("CGDD" + TODAY) in first_text and "草稿" in first_text, first_text[:120])
        po_no = first_text.split("\t")[0].strip()
        # 编辑
        first_row.locator('[data-act="edit"]').click()
        page.wait_for_selector("#po-remark")
        check("PO edit prefilled", page.input_value("#po-remark") == "UI自动化采购单", page.input_value("#po-remark"))
        page.fill("#po-remark", "UI自动化采购单-改")
        page.click("#po-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        page.wait_for_timeout(600)
        # 确认
        first_row = page.locator(".page tbody tr").first
        first_row.locator('[data-act="confirm"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "采购订单已确认")
        page.wait_for_selector('.page tbody tr:has-text("CGDD%s") .tag:has-text("已确认")' % TODAY, timeout=7000)
        # 收货
        row = page.locator('.page tbody tr:has-text("%s")' % po_no)
        row.locator('[data-act="receive"]').click()
        page.wait_for_selector("#rc-warehouse")
        page.screenshot(path=str(SHOTS / "zh_purchase_receive.png"))
        page.click("#rc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "收货入库成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已收货")' % po_no, timeout=7000)
        check("PO received -> 已收货", True)
        # 详情
        row = page.locator('.page tbody tr:has-text("%s")' % po_no)
        row.locator('[data-act="detail"]').click()
        page.wait_for_selector(".modal .detail-grid")
        detail_text = page.inner_text(".modal")
        check("PO detail modal", po_no in detail_text and "入库" not in detail_text and "全部收货" in detail_text, detail_text[:160])
        page.screenshot(path=str(SHOTS / "zh_purchase_detail.png"))
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=4000)
        # 关闭
        row = page.locator('.page tbody tr:has-text("%s")' % po_no)
        row.locator('[data-act="close"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "采购订单已关闭")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已关闭")' % po_no, timeout=7000)

        print("== 库存流水与库存台账 ==")
        nav(page, "/wm/stock-tx", "#tx-search")
        page.wait_for_selector(".page tbody tr")
        check("stock tx rows", page.locator(".page tbody tr").count() > 0 and "RECEIVE_IN" in page.inner_text(".page tbody"))
        page.fill("#tx-search", po_no)
        page.click("#tx-search-btn")
        page.wait_for_timeout(700)
        check("stock tx search by PO", page.locator(".page tbody tr").count() == 1 and "RECEIVE_IN" in page.inner_text(".page tbody"), page.inner_text(".page tbody")[:160])
        page.screenshot(path=str(SHOTS / "zh_stock_tx.png"))
        nav(page, "/wm/material_stock", "#stock-search")
        page.wait_for_selector(".page tbody tr")
        check("stock page rows", page.locator(".page tbody tr").count() > 0)
        page.screenshot(path=str(SHOTS / "zh_stock.png"))

        print("== 销售出库 ==")
        nav(page, "/wm/sales_issue", "#btn-new-issue")
        page.wait_for_selector(".page tbody tr")
        page.screenshot(path=str(SHOTS / "zh_sales_issue_list.png"))
        page.click("#btn-new-issue")
        page.wait_for_selector("#is-client")
        page.select_option("#is-client", index=1)
        page.select_option("#is-warehouse", value=str(stock_item["warehouse_id"]))
        row = page.locator("#is-lines-body tr").nth(0)
        row.locator(".is-line-material").select_option(value=str(stock_item["material_id"]))
        row.locator(".is-line-qty").fill("1")
        page.fill("#is-remark", "UI自动化出库单")
        page.screenshot(path=str(SHOTS / "zh_sales_issue_editor.png"))
        page.click("#is-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "出库单已保存")
        page.wait_for_timeout(600)
        first_text = page.locator(".page tbody tr").first.inner_text()
        check("issue created", ("XSCK" + TODAY) in first_text and "草稿" in first_text, first_text[:140])
        issue_no = first_text.split("\t")[0].strip()
        row = page.locator('.page tbody tr:has-text("%s")' % issue_no)
        row.locator('[data-act="confirm"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "出库成功")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已确认")' % issue_no, timeout=7000)
        row = page.locator('.page tbody tr:has-text("%s")' % issue_no)
        row.locator('[data-act="complete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "出库单已完成")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已完成")' % issue_no, timeout=7000)
        check("issue confirmed & completed", True)

        print("== 生产工单 ==")
        nav(page, "/prd/work-order", "#btn-new-wo")
        page.wait_for_selector(".page tbody tr")
        page.screenshot(path=str(SHOTS / "zh_work_order_list.png"))
        page.click("#btn-new-wo")
        page.wait_for_selector("#wo-material")
        page.select_option("#wo-material", index=1)
        page.fill("#wo-qty", "4")
        page.fill("#wo-workshop", "装配车间")
        page.fill("#wo-remark", "UI自动化工单")
        page.screenshot(path=str(SHOTS / "zh_work_order_editor.png"))
        page.click("#wo-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "生产工单已保存")
        page.wait_for_timeout(600)
        first_text = page.locator(".page tbody tr").first.inner_text()
        check("WO created", "SCGD" in first_text and "已创建" in first_text, first_text[:140])
        wo_no = first_text.split("\t")[0].strip()
        row = page.locator('.page tbody tr:has-text("%s")' % wo_no)
        row.locator('[data-act="release"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "生产工单已下达")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已下达")' % wo_no, timeout=7000)
        row = page.locator('.page tbody tr:has-text("%s")' % wo_no)
        row.locator('[data-act="start"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "生产工单已开工")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("生产中")' % wo_no, timeout=7000)
        row = page.locator('.page tbody tr:has-text("%s")' % wo_no)
        row.locator('[data-act="complete"]').click()
        page.wait_for_selector("#wc-completed")
        page.fill("#wc-completed", "3")
        page.fill("#wc-scrap", "1")
        page.click("#wc-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "生产工单已完工")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已完工")' % wo_no, timeout=7000)
        row = page.locator('.page tbody tr:has-text("%s")' % wo_no)
        row.locator('[data-act="detail"]').click()
        page.wait_for_selector(".modal .detail-grid")
        check("WO detail shows BOM section", "BOM" in page.inner_text(".modal") or "物料清单" in page.inner_text(".modal"), page.inner_text(".modal")[:160])
        page.screenshot(path=str(SHOTS / "zh_work_order_detail.png"))
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=4000)
        row = page.locator('.page tbody tr:has-text("%s")' % wo_no)
        row.locator('[data-act="close"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "生产工单已关闭")
        page.wait_for_selector('.page tbody tr:has-text("%s") .tag:has-text("已关闭")' % wo_no, timeout=7000)

        print("== 用户管理 ==")
        nav(page, "/system/users", "#btn-new-user")
        page.wait_for_selector(".page tbody tr")
        check("users list rows", page.locator(".page tbody tr").count() >= 4)
        page.screenshot(path=str(SHOTS / "zh_users.png"))
        page.click("#btn-new-user")
        page.wait_for_selector("#um-name")
        page.fill("#um-name", "uitester")
        page.fill("#um-nick", "UI测试员")
        page.fill("#um-password", "test1234")
        page.locator('.user-role-cb[value="4"]').check()
        page.screenshot(path=str(SHOTS / "zh_user_modal.png"))
        page.click("#user-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "用户已保存")
        page.fill("#user-search", "uitester")
        page.click("#user-search-btn")
        page.wait_for_selector('.page tbody tr:has-text("uitester")', timeout=7000)
        check("user created with role", "UI测试员" in page.inner_text(".page tbody") and "财务专员" in page.inner_text(".page tbody"), page.inner_text(".page tbody")[:160])
        row = page.locator('.page tbody tr:has-text("uitester")')
        row.locator('[data-act="edit"]').click()
        page.wait_for_selector("#um-nick")
        check("user edit prefilled", page.input_value("#um-nick") == "UI测试员" and page.locator('.user-role-cb[value="4"]').is_checked())
        page.fill("#um-nick", "UI测试员改")
        page.click("#user-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        page.wait_for_selector('.page tbody tr:has-text("UI测试员改")', timeout=7000)
        row = page.locator('.page tbody tr:has-text("uitester")')
        row.locator('[data-act="delete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "用户已删除")
        page.wait_for_function("!document.querySelector('.page tbody').innerText.includes('uitester')", timeout=7000)
        check("user updated & deleted", True)

        print("== 角色管理 ==")
        nav(page, "/system/roles", "#btn-new-role")
        page.wait_for_selector(".page tbody tr")
        page.screenshot(path=str(SHOTS / "zh_roles.png"))
        page.click("#btn-new-role")
        page.wait_for_selector("#role-name")
        page.fill("#role-name", "UI临时角色")
        page.fill("#role-key", "ui_tmp_role")
        page.locator('.role-menu-cb[value="1"]').check()
        page.locator('.role-menu-cb[value="101"]').check()
        page.screenshot(path=str(SHOTS / "zh_role_modal.png"))
        page.click("#role-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "角色已保存")
        page.wait_for_selector('.page tbody tr:has-text("ui_tmp_role")', timeout=7000)
        check("role created with menu perms", "UI临时角色" in page.inner_text(".page tbody"))
        row = page.locator('.page tbody tr:has-text("ui_tmp_role")')
        row.locator('[data-act="delete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "角色已删除")
        page.wait_for_function("!document.querySelector('.page tbody').innerText.includes('ui_tmp_role')", timeout=7000)
        check("role deleted", True)

        print("== 菜单管理 ==")
        nav(page, "/system/menus", "#btn-new-menu")
        page.wait_for_selector(".page tbody tr")
        menu_text = page.inner_text(".page tbody")
        check("menus list has new modules", "采购订单" in menu_text and "用户管理" in menu_text and "生产工单" in menu_text, menu_text[:100])
        page.screenshot(path=str(SHOTS / "zh_menus.png"))
        page.click("#btn-new-menu")
        page.wait_for_selector("#menu-name")
        page.select_option("#menu-parent", "400")
        page.fill("#menu-name", "UI测试菜单")
        page.fill("#menu-path", "/system/uitest")
        page.fill("#menu-component", "system/uitest")
        page.fill("#menu-perms", "system:uitest:list")
        page.click("#menu-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "菜单已保存")
        page.wait_for_selector('.page tbody tr:has-text("UI测试菜单")', timeout=7000)
        check("menu created", "/system/uitest" in page.inner_text(".page tbody"))
        row = page.locator('.page tbody tr:has-text("UI测试菜单")')
        row.locator('[data-act="delete"]').click()
        page.wait_for_selector("#modal-confirm-ok")
        page.click("#modal-confirm-ok")
        wait_toast(page, "菜单已删除")
        page.wait_for_function("!document.querySelector('.page tbody').innerText.includes('UI测试菜单')", timeout=7000)
        check("menu deleted", True)

        print("== 多语言 + RTL（新页面） ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1000)
        nav(page, "/pu/order", "#btn-new-po")
        page.wait_for_selector(".page tbody tr")
        en_text = page.inner_text(".page")
        check("en purchase title", "Purchase Orders" in en_text and "Vendor" not in en_text or "Supplier" in en_text, en_text[:120])
        check("en purchase no CJK in header", all(ord(c) < 0x4E00 for c in page.inner_text(".page-head p")), page.inner_text(".page-head p"))
        page.screenshot(path=str(SHOTS / "en_purchase.png"))
        nav(page, "/prd/work-order", "#btn-new-wo")
        page.wait_for_selector(".page tbody tr")
        check("en work orders", "Work Orders" in page.inner_text(".page-head"), page.inner_text(".page-head h1"))
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1100)
        nav(page, "/pu/order", "#btn-new-po")
        page.wait_for_selector(".page tbody tr")
        box = page.locator(".sidebar").bounding_box()
        check("ur purchase RTL", page.evaluate("document.documentElement.dir") == "rtl" and box["x"] > 700, box)
        page.screenshot(path=str(SHOTS / "ur_purchase_rtl.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(900)

        print("== RBAC：采购员只看到被授权菜单 ==")
        page.click("#logout-btn")
        page.wait_for_url("**/index.html", timeout=6000)
        login(page, "buyer", "admin123")
        buyer_nav = page.inner_text("#nav")
        check("buyer nav has purchase", "采购管理" in buyer_nav and "采购订单" in buyer_nav, buyer_nav[:120])
        check("buyer nav hides finance/system/production", "财务中心" not in buyer_nav and "系统工具" not in buyer_nav and "生产管理" not in buyer_nav, buyer_nav[:160])
        page.screenshot(path=str(SHOTS / "buyer_dashboard.png"))
        page.goto(BASE + "/workspace.html#/system/users", wait_until="domcontentloaded")
        page.wait_for_timeout(1500)
        check("buyer cannot open users page (falls back to dashboard)", page.locator("#btn-new-user").count() == 0 and "用户管理" not in page.inner_text(".page-head h1"), page.inner_text(".page-head h1"))
        status = page.evaluate("""async () => { const r = await fetch('http://127.0.0.1:8082/api/v1/system/users', {headers: {Authorization: 'Bearer ' + sessionStorage.getItem('hede_ERP_access_token')}}); return r.status; }""")
        check("buyer system API returns 403", status == 403, status)
        page.goto(BASE + "/workspace.html#/pu/order", wait_until="domcontentloaded")
        page.wait_for_selector("#btn-new-po", timeout=7000)
        check("buyer can open purchase page", page.locator("#btn-new-po").count() == 1)
        ctx.close()

        print("== 移动端 390px（采购页） ==")
        mctx = browser.new_context(viewport={"width": 390, "height": 844}, locale="zh-CN")
        mp = mctx.new_page()
        attach(mp, "mobile")
        login(mp)
        mp.click('.nav-item[data-path="/pu/order"]')
        mp.wait_for_selector("#btn-new-po", timeout=8000)
        mp.wait_for_selector(".page tbody tr", timeout=8000)
        overflow = mp.evaluate("document.documentElement.scrollWidth - window.innerWidth")
        check("mobile purchase no overflow", overflow <= 1, overflow)
        mp.screenshot(path=str(SHOTS / "mobile_purchase.png"))
        mctx.close()
        browser.close()

    print()
    if ERRORS:
        for e in ERRORS[:10]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
