#!/usr/bin/env python3
"""hede_ERP Day 9 前端端到端：字段权限（新建/生效/删除）、在线用户（列表/强制下线）、
缓存监控（Redis 后端/清理验证码）、OSS 二进制上传/下载/删除 + 英文切换。

用法：python3 poc/e2e_phase14.py [截图输出目录]
"""
import base64
import json
import os
import pathlib
import sys
import time
import urllib.error
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
TODAY = time.strftime("%Y%m%d", time.gmtime())
SUF = str(int(time.time()) % 100000)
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


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and "status of 403" not in m.text and "status of 400" not in m.text and "status of 401" not in m.text:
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
    page.wait_for_timeout(400)
    page.evaluate("window.scrollTo(0, 0)")
    page.wait_for_timeout(150)


def confirm_ok(page):
    page.wait_for_selector("#modal-confirm-ok")
    page.click("#modal-confirm-ok")


def api_call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    with urllib.request.urlopen(req) as r:
        return json.loads(r.read().decode())


def api_status(path, token=None):
    h = {}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(API + path, headers=h)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status
    except urllib.error.HTTPError as e:
        return e.code


def login_token(username, tenant="000000", password="admin123"):
    c = api_call("/auth/code")["data"]
    return api_call("/auth/login", "POST", {"tenantId": tenant, "username": username, "password": password, "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]


def jwt_jti(token):
    payload = token.split(".")[1]
    payload += "=" * (-len(payload) % 4)
    return json.loads(base64.urlsafe_b64decode(payload).decode()).get("jti", "")


def reset_lang(username="admin"):
    try:
        c = api_call("/auth/code")["data"]
        tok = api_call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
        api_call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
    except Exception:
        pass


def main():
    reset_lang()
    admin_tok = login_token("admin")
    buyer_tok = login_token("buyer")
    finance_tok = login_token("finance")
    fin_jti = jwt_jti(finance_tok)

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN", accept_downloads=True)
        page = ctx.new_page()
        attach(page)
        login(page, "admin")
        nav_text = page.inner_text("#nav")
        check("admin nav has Day 9 pages", all(x in nav_text for x in ["字段权限", "在线用户", "缓存监控"]), nav_text[:260])

        # ==================== 字段权限 ====================
        print("== 字段权限 ==")
        nav(page, "/system/field-perms", "#fp-new-btn")
        check("field perm page zh head", "字段权限" in page.inner_text(".page"), page.inner_text(".page")[:120])
        page.click("#fp-new-btn")
        page.wait_for_selector("#fp-save")
        check("field perm type select includes MASK option (Day 14)", page.locator('#fp-type option[value="MASK"]').count() == 1, "")
        page.select_option("#fp-role", "buyer")
        page.fill("#fp-table", "bd_material")
        page.fill("#fp-field", "standard_cost")
        page.select_option("#fp-type", "HIDDEN")
        page.fill("#fp-remark", "UI隐藏成本")
        page.click("#fp-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        row = page.locator('.page tbody tr:has-text("standard_cost")').first.inner_text()
        check("field perm created & listed (buyer / bd_material / 隐藏)", "buyer" in row and "bd_material" in row and "隐藏" in row and "UI隐藏成本" in row, row[:180])
        admin_mat = api_call("/api/v1/generic/bd_material?page=1&pageSize=1&orderBy=material_id&orderDir=asc", token=admin_tok)["data"]["items"][0]
        buyer_mat = api_call("/api/v1/generic/bd_material?page=1&pageSize=1&orderBy=material_id&orderDir=asc", token=buyer_tok)["data"]["items"][0]
        check("buyer generic API hides standard_cost; admin still sees it", "standard_cost" in admin_mat and "standard_cost" not in buyer_mat, (list(admin_mat.keys())[:8], list(buyer_mat.keys())[:8]))
        page.screenshot(path=str(SHOTS / "zh_field_perms.png"))
        page.locator('.page tbody tr:has-text("standard_cost") [data-act="edit"]').first.click()
        page.wait_for_selector("#fp-save")
        page.fill("#fp-remark", "UI隐藏成本改")
        page.click("#fp-save")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=8000)
        wait_toast(page, "保存成功")
        page.wait_for_timeout(550)
        check("field perm edited (remark updated)", "UI隐藏成本改" in page.locator('.page tbody tr:has-text("standard_cost")').first.inner_text(), page.locator('.page tbody tr:has-text("standard_cost")').first.inner_text()[:160])
        page.locator('.page tbody tr:has-text("standard_cost") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        check("field perm deleted from list", page.locator('.page tbody tr:has-text("standard_cost")').count() == 0, "")

        # ==================== 在线用户 ====================
        print("== 在线用户 ==")
        nav(page, "/system/online-users", "#online-refresh-btn")
        on_text = page.inner_text(".page")
        check("online users page shows backend redis & admin session", "在线用户" in on_text and "redis" in on_text and "admin" in on_text, on_text[:200])
        fin_short = fin_jti[:18]
        page.wait_for_selector(f'.page tbody tr:has-text("{fin_short}")', timeout=6000)
        frow = page.locator(f'.page tbody tr:has-text("{fin_short}")').first.inner_text()
        check("online list includes newly logged-in finance session (tenant 000000)", "finance" in frow and "000000" in frow, frow[:180])
        page.screenshot(path=str(SHOTS / "zh_online_users.png"))
        page.locator(f'.page tbody tr:has-text("{fin_short}") [data-act="kick"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(600)
        check("finance session kicked from online list", page.locator(f'.page tbody tr:has-text("{fin_short}")').count() == 0, "")
        check("kicked finance token rejected 401", api_status("/api/v1/erp/fin/period-closes", finance_tok) == 401, api_status("/api/v1/erp/fin/period-closes", finance_tok))

        # ==================== 缓存监控 ====================
        print("== 缓存监控 ==")
        api_call("/auth/code")  # 生成一个验证码，确保 captcha 计数 > 0
        nav(page, "/system/cache", "#cache-backend")
        cache_text = page.inner_text(".page")
        backend = page.inner_text("#cache-backend")
        check("cache page zh head & backend redis & captcha count > 0", "缓存监控" in cache_text and backend == "redis" and int(page.inner_text("#cache-captcha") or 0) >= 1, (cache_text[:140], backend))
        check("cache page shows session & revoked counts", int(page.inner_text("#cache-sessions") or 0) >= 1 and int(page.inner_text("#cache-revoked") or 0) >= 1, (page.inner_text("#cache-sessions"), page.inner_text("#cache-revoked")))
        page.screenshot(path=str(SHOTS / "zh_cache_monitor.png"))
        page.click("#cache-clear-captcha")
        wait_toast(page, "操作成功")
        page.wait_for_selector('#cache-captcha:has-text("0")', timeout=6000)
        check("cache clear captcha -> captcha count 0", page.inner_text("#cache-captcha").strip() == "0", page.inner_text("#cache-captcha"))
        page.click("#cache-refresh")
        page.wait_for_timeout(500)
        check("cache refresh keeps backend redis", page.inner_text("#cache-backend").strip() == "redis", page.inner_text("#cache-backend"))

        # ==================== 日志导出 XLSX（Day 14） ====================
        print("== 日志导出 XLSX ==")
        nav(page, "/system/logs", "#log-export-btn")
        with page.expect_download(timeout=8000) as dl_log:
            page.click("#log-export-btn")
        log_download = dl_log.value
        log_path = log_download.path()
        with open(log_path, "rb") as fh:
            log_head = fh.read(4)
        check("oper log XLSX export downloads .xlsx with PK magic", log_download.suggested_filename == "oper-logs.xlsx" and log_head == b"PK\x03\x04", (log_download.suggested_filename, log_head))
        wait_toast(page, "XLSX 已导出")

        # ==================== OSS 上传 / 下载 / 删除 ====================
        print("== OSS 上传 / 下载 / 删除 ==")
        nav(page, "/system/oss", "#oss-upload-btn")
        file_name = "ui-day9-" + SUF + ".txt"
        content = ("hello oss day9 " + SUF).encode()
        page.set_input_files("#oss-upload-input", files=[{"name": file_name, "mimeType": "text/plain", "buffer": content}])
        page.click("#oss-upload-btn")
        wait_toast(page, "保存成功")
        page.wait_for_selector(f'.page tbody tr:has-text("{file_name}")', timeout=8000)
        orow = page.locator(f'.page tbody tr:has-text("{file_name}")').first.inner_text()
        check("OSS uploaded file listed (local service, download url)", file_name in orow and "local" in orow and "/download/" in orow, orow[:200])
        page.screenshot(path=str(SHOTS / "zh_oss_upload.png"))
        with page.expect_download(timeout=8000) as dl_info:
            page.locator(f'.page tbody tr:has-text("{file_name}") [data-act="download"]').first.click()
        download = dl_info.value
        saved_path = SHOTS / ("dl_" + file_name)
        download.save_as(str(saved_path))
        saved = pathlib.Path(saved_path).read_bytes()
        check("OSS download via UI returns identical bytes & filename", saved == content and file_name in (download.suggested_filename or ""), (len(saved), download.suggested_filename))
        try:
            saved_path.unlink()
        except Exception:
            pass
        page.locator(f'.page tbody tr:has-text("{file_name}") [data-act="delete"]').first.click()
        confirm_ok(page)
        wait_toast(page, "删除成功")
        page.wait_for_timeout(500)
        check("OSS file deleted from list", page.locator(f'.page tbody tr:has-text("{file_name}")').count() == 0, "")

        # ==================== 英文切换 ====================
        print("== 英文切换 ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        nav(page, "/system/cache", "#cache-backend")
        en_cache = page.inner_text(".page")
        check("en cache page localized (Cache Monitor / Cache Backend)", "Cache Monitor" in en_cache and "Cache Backend" in en_cache, en_cache[:160])
        page.screenshot(path=str(SHOTS / "en_cache_monitor.png"))
        nav(page, "/system/online-users", "#online-refresh-btn")
        en_online = page.inner_text(".page")
        check("en online users page localized (Online Users / Force Logout)", "Online Users" in en_online and "Force Logout" in en_online, en_online[:160])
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
