#!/usr/bin/env python3
"""Day 59 / Batch RPT-UI：报表管理目录 + 37 个真实表页面端到端。
- 左侧菜单出现「报表管理」及 37 个子菜单项；
- 30 个页面均渲染通用表页面（#table-search / #btn-add-record），标题为本地化表名，不再占位符；
- 英文 / 乌尔都语 RTL 标题本地化正常；无 console/pageerror。
用法：/Users/hedeyou/.workswarm-venv/bin/python poc/e2e_phase36.py
"""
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
    ("/report/access-control", "报表访问控制", "rpt_acl"),
    ("/report/artifact-manifest", "制品清单", "rpt_artifact_manifest"),
    ("/report/asset", "报表资产", "rpt_asset"),
    ("/report/asset-version", "资产版本", "rpt_asset_version"),
    ("/report/audit", "报表审计", "rpt_audit"),
    ("/report/batch", "报表批次", "rpt_batch"),
    ("/report/batch-item", "批次明细", "rpt_batch_item"),
    ("/report/batch-version", "批次版本", "rpt_batch_version"),
    ("/report/catalog", "报表目录", "rpt_catalog"),
    ("/report/creation-receipt", "创建回执", "rpt_creation_receipt"),
    ("/report/dashboard", "仪表盘", "rpt_dashboard"),
    ("/report/dashboard-favorite", "仪表盘收藏", "rpt_dashboard_favorite"),
    ("/report/dashboard-version", "仪表盘版本", "rpt_dashboard_version"),
    ("/report/dataset", "数据集", "rpt_dataset"),
    ("/report/dataset-version", "数据集版本", "rpt_dataset_version"),
    ("/report/definition", "报表定义", "rpt_definition"),
    ("/report/delivery", "投递记录", "rpt_delivery"),
    ("/report/dispatch-gate", "派发闸门", "rpt_dispatch_gate"),
    ("/report/export-job", "导出任务", "rpt_export_job"),
    ("/report/font-resource", "字体资源", "rpt_font_resource"),
    ("/report/plan-font", "方案字体", "rpt_plan_font"),
    ("/report/query-dataset-binding", "查询数据集绑定", "rpt_query_dataset_binding"),
    ("/report/query-definition", "查询定义", "rpt_query_definition"),
    ("/report/query-version", "查询版本", "rpt_query_version"),
    ("/report/quota", "配额", "rpt_quota"),
    ("/report/refresh-quota", "刷新配额", "rpt_refresh_quota"),
    ("/report/report-reference", "报表引用", "rpt_report_reference"),
    ("/report/resource-artifact", "资源制品", "rpt_resource_artifact"),
    ("/report/run", "运行记录", "rpt_run"),
    ("/report/snapshot-index", "快照索引", "rpt_snapshot_index"),
    ("/report/subscription", "订阅", "rpt_subscription"),
    ("/report/subscription-occurrence", "订阅事件", "rpt_subscription_occurrence"),
    ("/report/subscription-run", "订阅运行", "rpt_subscription_run"),
    ("/report/subscription-schedule", "订阅调度", "rpt_subscription_schedule"),
    ("/report/subscription-version", "订阅版本", "rpt_subscription_version"),
    ("/report/template-installation", "模板安装", "rpt_template_installation"),
    ("/report/version", "报表版本", "rpt_version"),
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
        check("左侧菜单出现 报表管理", "报表管理" in sidebar.inner_text())
        # 展开 AI 管理目录
        try:
            item = page.locator(".nav-group-title", has_text="报表管理").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for title in ['报表访问控制', '制品清单', '报表资产', '资产版本', '报表审计', '报表批次', '批次明细', '批次版本', '报表目录', '创建回执', '仪表盘', '仪表盘收藏', '仪表盘版本', '数据集', '数据集版本', '报表定义', '投递记录', '派发闸门', '导出任务', '字体资源', '方案字体', '查询数据集绑定', '查询定义', '查询版本', '配额', '刷新配额', '报表引用', '资源制品', '运行记录', '快照索引', '订阅', '订阅事件', '订阅运行', '订阅调度', '订阅版本', '模板安装', '报表版本']:
            check("报表子菜单 " + title, title in nav)

        for route, label, table in PAGES:
            page.evaluate("(h) => { location.hash = h; }", "#" + route)
            try:
                page.wait_for_function("(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf(t) >= 0; }", arg=label, timeout=8000)
            except Exception:
                pass
            page.wait_for_timeout(120)
            h1 = page.locator(".page-head h1").inner_text() if page.locator(".page-head h1").count() else ""
            ok = (label in h1 and table in h1 and page.locator(".placeholder").count() == 0
                  and page.locator("#table-search").count() > 0 and page.locator("#btn-add-record").count() > 0)
            check(f"{route} 渲染 {label}", ok, h1)

        # 英文
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/report/asset'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Report Assets') >= 0; }", timeout=8000)
        check("English 标题 Report Assets", page.locator(".placeholder").count() == 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/report/asset'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('رپورٹ اثاثے') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase36-report.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 59 phase36 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
