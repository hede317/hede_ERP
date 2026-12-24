#!/usr/bin/env python3
"""Day 82 / Batch FLOW-HIS：流程历史与身份目录 + 19 个真实表页面端到端。"""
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
    ("/flow-history/hi-actinst", "流程引擎历史活动实例", "act_hi_actinst", "History Activity Instances"),
    ("/flow-history/hi-attachment", "流程引擎历史附件", "act_hi_attachment", "ACT Hi Attachment"),
    ("/flow-history/hi-comment", "流程引擎历史评论", "act_hi_comment", "ACT Hi Comment"),
    ("/flow-history/hi-detail", "流程引擎历史明细", "act_hi_detail", "ACT Hi Detail"),
    ("/flow-history/hi-entitylink", "流程引擎历史实体链接", "act_hi_entitylink", "ACT Hi Entitylink"),
    ("/flow-history/hi-identitylink", "流程引擎历史身份链接", "act_hi_identitylink", "ACT Hi Identitylink"),
    ("/flow-history/hi-procinst", "流程引擎历史流程实例", "act_hi_procinst", "ACT Hi Procinst"),
    ("/flow-history/hi-taskinst", "流程引擎历史任务实例", "act_hi_taskinst", "ACT Hi Taskinst"),
    ("/flow-history/hi-tsk-log", "流程引擎历史任务日志", "act_hi_tsk_log", "ACT Hi Tsk Log"),
    ("/flow-history/hi-varinst", "流程引擎历史变量实例", "act_hi_varinst", "ACT Hi Varinst"),
    ("/flow-history/id-bytearray", "流程引擎身份字节数组", "act_id_bytearray", "ACT ID Bytearray"),
    ("/flow-history/id-group", "流程引擎身份分组", "act_id_group", "ACT ID Group"),
    ("/flow-history/id-info", "流程引擎身份信息", "act_id_info", "ACT ID Info"),
    ("/flow-history/id-membership", "流程引擎身份成员关系", "act_id_membership", "ACT ID Membership"),
    ("/flow-history/id-priv", "流程引擎身份权限", "act_id_priv", "ACT ID Priv"),
    ("/flow-history/id-priv-mapping", "流程引擎身份权限映射", "act_id_priv_mapping", "ACT ID Priv Mapping"),
    ("/flow-history/id-property", "流程引擎身份属性", "act_id_property", "ACT ID Property"),
    ("/flow-history/id-token", "流程引擎身份令牌", "act_id_token", "ACT ID Token"),
    ("/flow-history/id-user", "流程引擎身份用户", "act_id_user", "ACT ID User"),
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
        check("左侧菜单出现 流程历史与身份", "流程历史与身份".lower() in sidebar.inner_text().lower())
        try:
            item = page.locator(".nav-group-title", has_text="流程历史与身份").first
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
        page.evaluate("() => { location.hash = '#/flow-history/hi-actinst'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('History Activity Instances') >= 0; }", timeout=8000)
        check("English 标题 History Activity Instances", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/flow-history/hi-actinst'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('ہسٹری سرگرمی مثالیں') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase59-flowhis.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 82 phase59 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1




if __name__ == "__main__":
    sys.exit(main())
