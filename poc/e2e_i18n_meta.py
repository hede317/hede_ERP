#!/usr/bin/env python3
"""Day 183 六语言元数据表格 + 专用页面 E2E 回归。
覆盖：表名/列名六语言、详情弹窗、列搜索/全选/清空、类型化表单控件、RTL、AI/工作流/报表/SN/系统页标题。
前置：后端 8082 与前端 8100 已启动（dist 已重建）。
"""
import os
import pathlib
import sys
import time

from playwright.sync_api import sync_playwright

BASE = "http://127.0.0.1:8100"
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
        print("  FAIL ", name, str(detail)[:300])


def set_lang(page, code):
    page.select_option("#lang-select", code)
    page.wait_for_timeout(800)


def wait_h1(page, text, timeout=10000):
    page.wait_for_function(
        "(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.innerText.indexOf(t) >= 0; }",
        arg=text,
        timeout=timeout,
    )


def main():
    suffix = str(int(time.time() * 1000))[-8:]
    key = "i18n-" + suffix
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = context.new_page()
        page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))
        page.on("console", lambda m: ERRORS.append(f"console {m.text}") if m.type == "error" and "Failed to load resource" not in m.text else None)

        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector(".nav-item", timeout=10000)
        page.wait_for_timeout(600)
        set_lang(page, "zh")

        created = page.evaluate(
            """async (key) => {
                var res = await window.hede_ERP.api("POST", "/api/v1/generic/test_demo", {test_key: key, value: "i18n", order_num: 7});
                return (res.data || {}).id || null;
            }""",
            key,
        )
        check("创建测试记录", created is not None, created)

        page.evaluate("() => { location.hash = '#/system/tables/test_demo'; }")
        wait_h1(page, "测试演示表")
        check("zh 表名本地化显示", "测试演示表" in page.locator(".page-head h1").inner_text())
        th = page.locator('th[data-sort="tenant_id"]')
        check("zh 列名 tenant_id 显示为租户ID", th.count() == 1 and "租户ID" in th.inner_text(), th.inner_text() if th.count() else "missing")

        # 详情弹窗
        row = page.locator("tbody tr", has_text=key)
        check("测试记录出现在表格中", row.count() == 1)
        row.locator('[data-act="detail"]').click()
        page.wait_for_selector(".detail-grid", timeout=5000)
        detail_rows = page.locator(".detail-grid .detail-row")
        check("详情弹窗展示全部字段", detail_rows.count() >= 10, detail_rows.count())
        detail_text = page.locator(".detail-grid").inner_text()
        check("详情弹窗包含记录值与字段名", key in detail_text and "tenant_id" in detail_text, detail_text[:120])
        page.locator(".modal-close").click()
        page.wait_for_selector(".detail-grid", state="detached", timeout=3000)

        # 列设置：搜索 / 全选 / 清空 / 取消
        page.click("#btn-columns")
        page.wait_for_selector("#col-search", timeout=5000)
        total_rows = page.locator("[data-col-row]:visible").count()
        page.fill("#col-search", "order_num")
        page.wait_for_timeout(150)
        filtered_rows = page.locator("[data-col-row]:visible").count()
        check("列搜索过滤生效", 0 < filtered_rows < total_rows, (total_rows, filtered_rows))
        page.click("#col-clear-all")
        page.wait_for_timeout(150)
        checked_after_clear = page.locator(".col-toggle:checked").count()
        check("清空按钮仅保留锁定主键", checked_after_clear == 1, checked_after_clear)
        page.click("#col-select-all")
        page.wait_for_timeout(150)
        checked_after_all = page.locator(".col-toggle:checked").count()
        total_toggles = page.locator(".col-toggle").count()
        check("全选按钮选中全部列", checked_after_all == total_toggles, (checked_after_all, total_toggles))
        count_text = page.locator("#col-count").inner_text()
        check("列设置显示已选数量", str(total_toggles) in count_text, count_text)
        page.locator(".modal-foot .btn", has_text="取消").click()
        page.wait_for_selector("#col-search", state="detached", timeout=3000)

        # 类型化表单控件
        page.click("#btn-add-record")
        page.wait_for_selector("#gf-order_num", timeout=5000)
        check("int4 字段渲染为 number 输入框", page.locator("#gf-order_num").get_attribute("type") == "number")
        page.locator(".modal-close").click()
        page.wait_for_selector("#gf-order_num", state="detached", timeout=3000)

        # 六语言切换：表名 + 列名 + RTL
        expected_tables = {
            "en": ("Test Demo", "Tenant ID", "ltr"),
            "pt": ("Demonstração de Teste", "ID do Locatário", "ltr"),
            "fr": ("Table démo test", "ID locataire", "ltr"),
            "ur": ("ٹیسٹ ڈیمو", "ٹیننٹ آئی ڈی", "rtl"),
            "bn": ("পরীক্ষা ডেমো", "ভাড়াটিয়া আইডি", "ltr"),
        }
        for code, (tbl_label, col_label, direction) in expected_tables.items():
            set_lang(page, code)
            wait_h1(page, tbl_label)
            th = page.locator('th[data-sort="tenant_id"]')
            h1_text = page.locator(".page-head h1").inner_text()
            th_text = th.inner_text() if th.count() else ""
            dir_attr = page.evaluate("document.documentElement.dir")
            check(f"{code} 表名/列名/方向 ({tbl_label})", tbl_label in h1_text and col_label in th_text and dir_attr == direction, (h1_text, th_text, dir_attr))

        # 专用页面六语言标题
        special_pages = [
            ("en", "/ai/session", "AI Assistant"),
            ("bn", "/ai/flow", "AI কর্মপ্রবাহ"),
            ("pt", "/workflow/task", "Tarefas de Fluxo"),
            ("ur", "/report/definition", "رپورٹ سینٹر"),
            ("fr", "/production-execution/sn", "Traçabilité série production"),
            ("en", "/system/info", "System Information"),
        ]
        for code, path, expected_h1 in special_pages:
            set_lang(page, code)
            page.evaluate("(p) => { location.hash = '#' + p; }", path)
            wait_h1(page, expected_h1)
            head_text = page.locator(".page-head").inner_text()
            has_cjk = any("\u4e00" <= ch <= "\u9fff" for ch in head_text)
            check(f"{code} {path} 标题本地化且无中文残留", expected_h1 in head_text and not has_cjk, head_text[:120])

        # 清理测试记录
        page.evaluate("""async (id) => {
            await window.hede_ERP.api("DELETE", "/api/v1/generic/test_demo/" + encodeURIComponent(String(id)));
        }""", created)
        set_lang(page, "zh")
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay183 i18n metadata e2e result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())