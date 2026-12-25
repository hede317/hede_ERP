#!/usr/bin/env python3
"""Day 186 报表看板拖拽设计器 E2E 回归（Playwright）。
覆盖：新建看板、添加 KPI/图表/文本组件、绑定报表、拖拽移动、缩放、
保存、发布、预览渲染、后端落库校验、六语言切换（含 RTL 与无中文残留）、清理测试数据。
前置：后端 8082 与前端 8100 已启动（dist 已重建）。
用法：python3 poc/e2e_report_dashboard.py
"""
import json
import os
import sys
import time
import urllib.parse

from playwright.sync_api import sync_playwright

BASE = "http://127.0.0.1:8100"
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
PASSED = 0
FAILED = 0
ERRORS = []

TITLE = {
    "zh": "仪表盘拖拽设计器",
    "en": "Dashboard Drag-and-Drop Designer",
    "pt": "Designer de Painel Arrastar e Soltar",
    "fr": "Concepteur de tableau de bord par glisser-déposer",
    "ur": "ڈیش بورڈ ڈریگ اینڈ ڈراپ ڈیزائنر",
    "bn": "ড্যাশবোর্ড ড্র্যাগ-অ্যান্ড-ড্রপ ডিজাইনার",
}
SAVE = {"zh": "保存", "en": "Save", "pt": "Salvar", "fr": "Enregistrer", "ur": "محفوظ کریں", "bn": "সংরক্ষণ"}
PUBLISH = {"zh": "发布", "en": "Publish", "pt": "Publicar", "fr": "Publier", "ur": "شائع کریں", "bn": "প্রকাশ করুন"}
PREVIEW = {"zh": "预览", "en": "Preview", "pt": "Pré-visualizar", "fr": "Prévisualiser", "ur": "پیش نظارہ", "bn": "প্রাকদর্শন"}
NEW = {"zh": "新建仪表盘", "en": "New Dashboard", "pt": "Novo Painel", "fr": "Nouveau tableau de bord", "ur": "نیا ڈیش بورڈ", "bn": "নতুন ড্যাশবোর্ড"}
DIRECTION = {"zh": "ltr", "en": "ltr", "pt": "ltr", "fr": "ltr", "ur": "rtl", "bn": "ltr"}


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
    page.wait_for_timeout(900)


def wait_h1(page, text, timeout=10000):
    page.wait_for_function(
        "(t) => { var h = document.querySelector('.page-head h1'); return !!h && h.innerText.trim() === t; }",
        arg=text,
        timeout=timeout,
    )


def main():
    suffix = str(int(time.time() * 1000))[-8:]
    name = "设计器回归-" + suffix
    code = "RD" + suffix
    dashboard_id = None
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 950}, locale="zh-CN")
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
        page.wait_for_timeout(700)
        set_lang(page, "zh")

        page.evaluate("() => { location.hash = '#/report/dashboard'; }")
        wait_h1(page, TITLE["zh"])
        check("zh 报表看板设计器页面打开", page.locator("#rd-canvas").count() == 1 and page.locator("#rd-new").inner_text() == NEW["zh"])

        # 新建看板
        page.click("#rd-new")
        page.wait_for_selector("#rd-new-name", timeout=5000)
        page.fill("#rd-new-name", name)
        page.fill("#rd-new-code", code)
        page.locator(".modal-foot .btn--primary").click()
        page.wait_for_function("(n) => document.querySelector('#rd-name').value === n", arg=name, timeout=8000)
        page.wait_for_timeout(700)
        dashboard_id = page.evaluate(
            "async (c) => { var r = await hede_ERP.api('GET', '/api/v1/report/dashboards?pageSize=100'); var x = (r.data.items || []).find(i => String(i.code) === c); return x ? (x.dashboard_id || x.dashboardId) : null; }",
            code,
        )
        check("新建看板已落库并选中", dashboard_id is not None and page.input_value("#rd-code") == code, dashboard_id)
        check("新建看板初始无组件", page.locator(".rd-widget").count() == 0)

        report_options = page.locator("#rd-prop-report option").count()
        # 添加 KPI
        page.select_option("#rd-add-type", "kpi")
        page.click("#rd-add")
        page.wait_for_selector(".rd-widget", timeout=3000)
        opts = page.locator("#rd-prop-report option").evaluate_all("els => els.map(e => e.value).filter(v => v)")
        if opts:
            page.select_option("#rd-prop-report", opts[0])
        page.fill("#rd-prop-title", "总订单量")
        page.wait_for_timeout(200)
        x0 = page.input_value('[data-rd-box="x"]')
        h0 = int(page.input_value('[data-rd-box="h"]') or "0")
        check("添加 KPI 组件并绑定报表", page.locator(".rd-widget").count() == 1 and x0 == "0", (x0, opts[:1]))

        # 添加图表
        page.select_option("#rd-add-type", "chart")
        page.click("#rd-add")
        page.wait_for_timeout(350)
        opts = page.locator("#rd-prop-report option").evaluate_all("els => els.map(e => e.value).filter(v => v)")
        if opts:
            page.select_option("#rd-prop-report", opts[0])
        page.fill("#rd-prop-title", "订单趋势")

        # 添加文本
        page.select_option("#rd-add-type", "text")
        page.click("#rd-add")
        page.wait_for_timeout(350)
        page.fill("#rd-prop-content", "生产运营说明\n多语言适配")
        page.wait_for_timeout(250)
        check("共添加 KPI/图表/文本 3 个组件", page.locator(".rd-widget").count() == 3, page.locator(".rd-widget").count())

        # 拖拽第一个组件（KPI）到右侧空位
        widget = page.locator(".rd-widget").first
        page.wait_for_timeout(300)
        hb = widget.locator(".rd-widget-head").bounding_box()
        page.mouse.move(hb["x"] + 30, hb["y"] + 10)
        page.mouse.down()
        page.mouse.move(hb["x"] + 30 + 620, hb["y"] + 10, steps=14)
        page.mouse.up()
        page.wait_for_timeout(500)
        x1 = page.input_value('[data-rd-box="x"]')
        check("拖拽组件移动并吸附到右侧空位", x1 == "9", (x0, x1))

        # 缩放第一个组件高度
        widget = page.locator(".rd-widget").first
        rb = widget.locator(".rd-widget-resize").bounding_box()
        page.mouse.move(rb["x"] + 6, rb["y"] + 6)
        page.mouse.down()
        page.mouse.move(rb["x"] + 6, rb["y"] + 6 + 130, steps=12)
        page.mouse.up()
        page.wait_for_timeout(500)
        h1 = int(page.input_value('[data-rd-box="h"]') or "0")
        check("拖拽右下角缩放组件高度", h1 > h0, (h0, h1))

        # 保存
        page.click("#rd-save")
        page.wait_for_timeout(1300)
        page.wait_for_function("() => { var e = document.querySelector('.toast'); return !!e && e.innerText.indexOf('已保存') >= 0; }", timeout=6000)
        saved = page.evaluate(
            "async (id) => { var r = await hede_ERP.api('GET', '/api/v1/report/dashboards?pageSize=100'); return (r.data.items || []).find(i => String(i.dashboard_id || i.dashboardId) === String(id)); }",
            dashboard_id,
        )
        saved_widgets = ((saved or {}).get("definition") or {}).get("widgets") or []
        kpi = saved_widgets[0] if saved_widgets else {}
        textw = next((w for w in saved_widgets if w.get("type") == "text"), {})
        check("保存成功并写入 3 个组件", len(saved_widgets) == 3, len(saved_widgets))
        check("保存后位置与高度保持（x=9，h 增加）", kpi.get("x") == 9 and kpi.get("h") == h1, (kpi.get("x"), kpi.get("h"), h1))
        check("保存后绑定报表与文本配置保留", bool(kpi.get("reportId")) and "生产运营说明" in str((textw.get("config") or {}).get("content", "")), (kpi.get("reportId"), textw.get("config")))

        # 发布
        page.click("#rd-publish")
        page.wait_for_function("() => document.querySelector('#rd-status') && document.querySelector('#rd-status').innerText.indexOf('已发布') >= 0", timeout=6000)
        page.wait_for_timeout(500)
        published = page.evaluate(
            "async (id) => { var r = await hede_ERP.api('GET', '/api/v1/report/dashboards?pageSize=100'); var x = (r.data.items || []).find(i => String(i.dashboard_id || i.dashboardId) === String(id)); return x ? x.status : ''; }",
            dashboard_id,
        )
        check("发布成功且状态为 PUBLISHED", str(published).upper() == "PUBLISHED", published)

        # 预览渲染
        page.click("#rd-preview-btn")
        page.wait_for_function("() => document.querySelectorAll('#rd-preview-panel .rd-preview-card').length === 3", timeout=8000)
        preview_text = page.locator("#rd-preview-panel").inner_text()
        check("预览渲染 3 张组件卡片", page.locator("#rd-preview-panel .rd-preview-card").count() == 3)
        check("预览包含 KPI/图表/文本内容", "总订单量" in preview_text and "订单趋势" in preview_text and "生产运营说明" in preview_text, preview_text[:180])
        check("预览标题本地化（zh）", "渲染预览" in preview_text, preview_text[:80])

        # 六语言切换检查
        lang_order = ["en", "pt", "fr", "ur", "bn", "zh"]
        for lang in lang_order:
            set_lang(page, lang)
            wait_h1(page, TITLE[lang], timeout=8000)
            save_label = page.locator("#rd-save").inner_text().strip()
            publish_label = page.locator("#rd-publish").inner_text().strip()
            preview_label = page.locator("#rd-preview-btn").inner_text().strip()
            new_label = page.locator("#rd-new").inner_text().strip()
            direction = page.evaluate("document.documentElement.dir")
            head_text = page.locator(".page-head").inner_text()
            has_cjk = any("\u4e00" <= ch <= "\u9fff" for ch in head_text)
            cjk_ok = True if lang == "zh" else (not has_cjk and not any("\u4e00" <= ch <= "\u9fff" for ch in save_label + publish_label + preview_label + new_label))
            check(
                f"{lang} 设计器标题/按钮本地化与方向 ({TITLE[lang]})",
                TITLE[lang] in page.locator(".page-head h1").inner_text()
                and save_label == SAVE[lang] and publish_label == PUBLISH[lang]
                and preview_label == PREVIEW[lang] and new_label == NEW[lang]
                and direction == DIRECTION[lang] and cjk_ok,
                (save_label, publish_label, preview_label, new_label, direction),
            )

        # 清理测试看板
        page.evaluate("async (id) => { await hede_ERP.api('DELETE', '/api/v1/report/dashboards/' + encodeURIComponent(String(id))); }", dashboard_id)
        page.wait_for_timeout(500)
        remain = page.evaluate(
            "async (c) => { var r = await hede_ERP.api('GET', '/api/v1/report/dashboards?pageSize=100'); return (r.data.items || []).filter(i => String(i.code) === c).length; }",
            code,
        )
        check("测试看板已清理", remain == 0, remain)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay186 report dashboard e2e result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())