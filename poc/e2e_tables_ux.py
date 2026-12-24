#!/usr/bin/env python3
"""通用真实表页面 UX 回归：排序 / CSV 导出 / 列设置 / 分页大小 / 批量删除。"""
import os
import pathlib
import sys
import time

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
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


def main():
    suffix = str(int(time.time() * 1000))[-8:]
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN", accept_downloads=True)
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
        page.wait_for_timeout(500)

        # 创建 2 条一次性测试数据，用于批量删除验证
        keys = [f"ux-{suffix}-a", f"ux-{suffix}-b"]
        for i, key in enumerate(keys):
            page.evaluate(
                """async ({key, i}) => {
                    await window.hede_ERP.api("POST", "/api/v1/generic/test_demo", {test_key: key, value: "ux", order_num: i + 1});
                }""",
                {"key": key, "i": i},
            )

        reqs = []
        page.on("request", lambda r: reqs.append(r.url))
        page.evaluate("() => { location.hash = '#/system/tables/test_demo'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('test_demo') >= 0; }", timeout=8000)
        check("表格页渲染", page.locator("#table-search").count() > 0)
        check("新增按钮/导出/列设置/分页大小存在",
              page.locator("#btn-add-record").count() > 0 and page.locator("#btn-export-csv").count() > 0
              and page.locator("#btn-columns").count() > 0 and page.locator("#table-page-size").count() > 0)

        # 1) 排序
        reqs.clear()
        first_sort = page.locator("th[data-sort]").first
        sort_name = first_sort.get_attribute("data-sort")
        first_sort.click()
        page.wait_for_timeout(700)
        check("点击表头触发 orderBy 请求", any("orderBy=" + sort_name in u for u in reqs), reqs[-3:])
        check("表头显示排序箭头", "▲" in page.locator("th[data-sort]").first.inner_text() or "▼" in page.locator("th[data-sort]").first.inner_text())

        # 2) 每页条数
        page.select_option("#table-page-size", "50")
        page.wait_for_timeout(600)
        prefs = page.evaluate("() => JSON.parse(localStorage.getItem('hede_erp_table_prefs_v1') || '{}')")
        check("每页 50 条写入 localStorage", prefs.get("pageSize") == 50, prefs)
        page.reload(wait_until="networkidle")
        page.wait_for_selector("#table-page-size", timeout=8000)
        check("刷新后每页条数保持 50", page.locator("#table-page-size").input_value() == "50")

        # 3) 列设置
        before = page.locator("thead th").count()
        page.click("#btn-columns")
        page.wait_for_selector(".col-toggle", timeout=5000)
        toggles = page.locator(".col-toggle:checked:not([disabled])")
        check("列设置弹窗列出列", toggles.count() > 0)
        toggles.last.uncheck()
        page.locator(".modal-foot .btn--primary").click()
        page.wait_for_timeout(700)
        after = page.locator("thead th").count()
        prefs = page.evaluate("() => JSON.parse(localStorage.getItem('hede_erp_table_prefs_v1') || '{}')")
        check("隐藏列后表头减少并保存", after == before - 1 and isinstance(prefs.get("columns", {}).get("test_demo"), list), (before, after, prefs.keys()))
        page.click("#btn-columns")
        page.wait_for_selector(".col-toggle", timeout=5000)
        page.locator(".modal-foot .btn", has_text="恢复默认").click()
        page.wait_for_timeout(700)
        check("恢复默认列设置", page.locator("thead th").count() == before)

        # 4) CSV 导出
        with page.expect_download(timeout=10000) as dl_info:
            page.click("#btn-export-csv")
        dl = dl_info.value
        path = dl.path()
        content = pathlib.Path(path).read_text(encoding="utf-8-sig") if path else ""
        check("CSV 文件名与内容正确", dl.suggested_filename.endswith(".csv") and "test_key" in content and keys[0] in content, dl.suggested_filename)

        # 5) 批量删除（只删自己创建的两条）
        rows = page.locator("tbody tr")
        check("两条测试数据已出现", rows.filter(has_text=keys[0]).count() == 1 and rows.filter(has_text=keys[1]).count() == 1)
        for key in keys:
            rows.filter(has_text=key).locator(".table-row-check").check()
        btn = page.locator("#btn-batch-delete")
        check("选中后批量删除按钮启用", btn.is_enabled() and "2" in btn.inner_text())
        btn.click()
        page.wait_for_selector("#modal-confirm-ok", timeout=5000)
        page.click("#modal-confirm-ok")
        page.wait_for_timeout(1200)
        remaining = page.locator("tbody tr").all_inner_texts()
        check("批量删除成功且两条测试数据消失", all(k not in "\n".join(remaining) for k in keys), remaining[:2])
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nTable UX e2e result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())