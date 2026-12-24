#!/usr/bin/env python3
"""Day 57 / Batch QC-UI：质量管理目录 + 20 个真实表页面端到端。
- 左侧菜单出现「质量管理」及 20 个子菜单项；
- 20 个页面均渲染通用表页面（#table-search / #btn-add-record），标题为本地化表名，不再占位符；
- 英文 / 乌尔都语 RTL 标题本地化正常；无 console/pageerror。
用法：/Users/hedeyou/.workswarm-venv/bin/python poc/e2e_phase29.py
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
    ("/quality/inspect-template", "检验模板", "qc_inspect_template"),
    ("/quality/inspect-item", "检验项目", "qc_inspect_item"),
    ("/quality/inspect-detail", "检验明细", "qc_inspect_detail"),
    ("/quality/iqc", "来料检验", "qc_iqc"),
    ("/quality/ipqc", "过程检验", "qc_ipqc"),
    ("/quality/oqc", "出货检验", "qc_oqc"),
    ("/quality/evidence", "过程检验证据", "qc_ipqc_evidence"),
    ("/quality/evidence-review", "证据审核", "qc_ipqc_evidence_review"),
    ("/quality/inspect-receipt", "过程检验回执", "qc_ipqc_inspect_receipt"),
    ("/quality/vision-observation", "视觉观测", "qc_ipqc_vision_observation"),
    ("/quality/receipt-iqc", "收货检验来源", "qc_receipt_iqc_birth"),
    ("/quality/defect", "不良品", "ncr_defect"),
    ("/quality/defect-code", "缺陷代码", "ncr_defect_code"),
    ("/quality/ncr-order", "不合格品处理单", "ncr_order"),
    ("/quality/rework-order", "返工单", "ncr_rework_order"),
    ("/quality/report-8d", "8D 报告", "ncr_8d_report"),
    ("/quality/control-chart", "控制图", "spc_control_chart"),
    ("/quality/data-point", "SPC 数据点", "spc_data_point"),
    ("/quality/dhr-record", "DHR 记录", "dhr_record"),
    ("/quality/dhr-section", "DHR 章节", "dhr_section"),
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
        check("左侧菜单出现 质量管理", "质量管理" in sidebar.inner_text())
        # 展开 AI 管理目录
        try:
            item = page.locator(".nav-group-title", has_text="质量管理").first
            item.click()
            page.wait_for_timeout(400)
        except Exception:
            pass
        nav = sidebar.inner_text()
        for title in ["检验模板", "检验项目", "检验明细", "来料检验", "过程检验", "出货检验", "过程检验证据", "证据审核", "过程检验回执", "视觉观测", "收货检验来源", "不良品", "缺陷代码", "不合格品处理单", "返工单", "8D 报告", "控制图", "SPC 数据点", "DHR 记录", "DHR 章节"]:
            check("质量子菜单 " + title, title in nav)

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
        page.evaluate("() => { location.hash = '#/quality/control-chart'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('Control Charts') >= 0; }", timeout=8000)
        check("English 标题 Control Charts", page.locator(".placeholder").count() == 0)
        # 乌尔都语 RTL
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/quality/control-chart'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('کنٹرول چارٹس') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase34-quality.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 57 phase34 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
