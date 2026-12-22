#!/usr/bin/env python3
"""hede_ERP Day 22 / Batch B-7 前端端到端：
序列号档案页「手工发号」弹窗（/api/v1/erp/wm/sn/reserve：生成 REGISTERED 正式SN并刷新列表）、
行内「别名」弹窗（/api/v1/erp/wm/sn/{id}/aliases）、行内「退休」弹窗（/api/v1/erp/wm/sn/{id}/retire，状态转 RETIRED）、
状态筛选新增 REGISTERED/RETIRED 选项、英文与 RTL 切换、无 pageerror/console 错误。

用法：python3 poc/e2e_phase25.py [截图输出目录]
"""
import json
import os
import pathlib
import subprocess
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone, timedelta

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
SUF = str(int(time.time()) % 100000)
TODAY = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y%m%d")
M_ID = "9900002501"
RULE_ID = "9900002511"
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
        print("  FAIL ", name, str(detail)[:300])


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=20)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:200])
    return proc.stdout.strip()


def cleanup():
    psql(
        f"DELETE FROM wm_sn_alias WHERE tenant_id='000000' AND (material_id={M_ID} OR command_id LIKE 'SNA%');"
        f"DELETE FROM wm_serial_lifecycle_command WHERE tenant_id='000000' AND (identity_id IN (SELECT sn_id FROM wm_sn WHERE tenant_id='000000' AND material_id={M_ID}) OR command_id LIKE 'SNRT%');"
        f"DELETE FROM wm_serial_reservation WHERE tenant_id='000000' AND material_id={M_ID};"
        f"DELETE FROM wm_sn WHERE tenant_id='000000' AND material_id={M_ID};"
        f"DELETE FROM wm_serial_sequence WHERE tenant_id='000000' AND namespace='SERIAL';"
        f"DELETE FROM bd_serial_number_rule WHERE tenant_id='000000' AND rule_id={RULE_ID};"
        f"DELETE FROM bd_material WHERE tenant_id='000000' AND material_id={M_ID};"
    )


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and all(code not in m.text for code in ["status of 400", "status of 403", "status of 401"]):
            ERRORS.append(f"console {m.text}")

    page.on("console", on_console)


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
    page.wait_for_selector(wait_selector, timeout=9000)
    page.wait_for_timeout(500)
    page.evaluate("window.scrollTo(0, 0)")


def wait_toast(page, text, timeout=12000):
    page.wait_for_function(
        "(needle) => { var el = document.querySelector('.toast'); return !!el && (el.textContent || '').indexOf(needle) >= 0; }",
        arg=text, timeout=timeout)


def main():
    cleanup()
    psql(
        "INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, "
        "seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version, create_time) VALUES "
        f"({RULE_ID}, '000000', 'E25SN', 'E2E25 SN Rule', 'PRODUCT_SN', 'E25SN-', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now());"
        "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, "
        "tracking_version, tracking_stage, base_uom_id, status, is_serial_manage, is_batch_manage, inspection_required, sn_rule_id, batch_rule_id, "
        "safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M_ID}, 'E25M-{SUF}', 'E2E25手工SN物料', 'E25-P', 1, 1, 0, 1, 'AUDIT', 26, 1, 1, 0, 0, {RULE_ID}, NULL, 0, 0, 0, '000000', now(), '0');"
    )
    check("fixture material & SN rule inserted",
          psql(f"SELECT COUNT(*) FROM bd_material WHERE material_id={M_ID}") == "1"
          and psql(f"SELECT COUNT(*) FROM bd_serial_number_rule WHERE rule_id={RULE_ID}") == "1")
    first_code = f"E25SN-{TODAY}-0001"

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 950})
        page = ctx.new_page()
        attach(page)
        login(page, "admin")

        print("== 序列号档案：手工发号 / 别名 / 退休 ==")
        nav(page, "/wm/sn-archive", "#sn-search")
        check("SN archive page shows manual reserve button", page.locator("#sn-reserve-btn").count() == 1)
        status_opts = page.eval_on_selector_all("#sn-status-filter option", "els => els.map(e => e.value)")
        check("status filter includes REGISTERED & RETIRED", "REGISTERED" in status_opts and "RETIRED" in status_opts, status_opts)
        page.click("#sn-reserve-btn")
        page.wait_for_selector(".modal", timeout=8000)
        modal_title = page.inner_text(".modal .modal-title") if page.locator(".modal .modal-title").count() else page.inner_text(".modal")
        check("reserve modal opens", "手工登记序列号" in modal_title, modal_title[:120])
        page.fill("#snr-material", M_ID)
        page.fill("#snr-qty", "2")
        page.fill("#snr-rule", RULE_ID)
        page.click("#snr-save")
        wait_toast(page, "已发号 2 个SN")
        page.wait_for_selector(".modal", state="detached", timeout=7000)
        page.wait_for_timeout(700)
        sn_count = psql(f"SELECT COUNT(*) FROM wm_sn WHERE tenant_id='000000' AND material_id={M_ID} AND status='REGISTERED' AND registration_command LIKE 'SNR%'")
        check("reserve creates 2 REGISTERED SN via UI", sn_count == "2", sn_count)
        page.fill("#sn-search", first_code)
        page.click("#sn-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{first_code}")', timeout=8000)
        row = page.locator(f'.page tbody tr:has-text("{first_code}")').first
        row_text = row.inner_text()
        check("row shows REGISTERED with retire/alias actions",
              "REGISTERED" in row_text and row.locator('[data-act="retire"]').count() == 1
              and row.locator('[data-act="alias"]').count() == 1, row_text[:200])
        row.locator('[data-act="alias"]').click()
        page.wait_for_selector("#sna-code", timeout=8000)
        page.select_option("#sna-source", "SUPPLIER")
        page.fill("#sna-source-id", "77")
        page.fill("#sna-code", "E25-ALIAS-" + SUF)
        page.click("#sna-save")
        wait_toast(page, "保存成功")
        page.wait_for_selector(".modal", state="detached", timeout=7000)
        page.wait_for_timeout(600)
        alias_db = psql(f"SELECT source_type||'|'||source_id||'|'||alias_code FROM wm_sn_alias WHERE tenant_id='000000' AND material_id={M_ID} AND alias_code='E25-ALIAS-{SUF}'")
        check("alias saved for ERP_MANUAL SN", alias_db == f"SUPPLIER|77|E25-ALIAS-{SUF}", alias_db)
        page.fill("#sn-search", first_code)
        page.click("#sn-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{first_code}")', timeout=8000)
        row = page.locator(f'.page tbody tr:has-text("{first_code}")').first
        row.locator('[data-act="retire"]').click()
        page.wait_for_selector("#snrt-reason", timeout=8000)
        page.fill("#snrt-reason", "E2E25 测试退休")
        page.click("#snrt-save")
        wait_toast(page, "保存成功")
        page.wait_for_selector(".modal", state="detached", timeout=7000)
        page.wait_for_timeout(700)
        page.fill("#sn-search", first_code)
        page.click("#sn-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{first_code}")', timeout=8000)
        retired_row = page.locator(f'.page tbody tr:has-text("{first_code}")').first
        sn_status = psql(f"SELECT status||'|'||identity_version FROM wm_sn WHERE tenant_id='000000' AND sn_code='{first_code}'")
        check("UI retire moves SN to RETIRED",
              "RETIRED" in retired_row.inner_text() and sn_status == "RETIRED|2" and retired_row.locator('[data-act="retire"]').count() == 0,
              (retired_row.inner_text()[:160], sn_status))
        page.screenshot(path=str(SHOTS / "zh_wm_sn_retired.png"))

        print("== 英文 / RTL ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        nav(page, "/wm/sn-archive", "#sn-search")
        check("en toolbar localized", page.inner_text("#sn-reserve-btn").strip() == "Manual SN Issue", page.inner_text("#sn-reserve-btn"))
        page.click("#sn-reserve-btn")
        page.wait_for_selector("#snr-material", timeout=8000)
        modal_text = page.inner_text(".modal")
        check("en reserve modal localized", "Manual SN Registration" in modal_text and "Material ID" in modal_text, modal_text[:160])
        page.screenshot(path=str(SHOTS / "en_wm_sn_reserve.png"))
        page.locator(".modal .modal-close").click()
        page.wait_for_selector(".modal", state="detached", timeout=5000)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(1000)
        check("ur locale switches document to RTL", page.evaluate("document.documentElement.dir") == "rtl", page.evaluate("document.documentElement.dir"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(700)
        ctx.close()
        browser.close()

    cleanup()
    if ERRORS:
        print("  FRONTEND_ERRORS:", len(ERRORS))
        for e in ERRORS[:8]:
            print("   -", e[:220])
        check("no pageerror/console error", False, ERRORS[:3])
    else:
        check("no pageerror/console error", True)
    print()
    print(f"Day 22 e2e_phase25 result: PASS {PASSED} / FAIL {FAILED}")
    raise SystemExit(0 if FAILED == 0 else 1)


if __name__ == "__main__":
    main()
