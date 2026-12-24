#!/usr/bin/env python3
"""Day 71 / Batch AI-MEM：AI 记忆目录 + 13 个真实表页面端到端。"""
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
    ("/ai-memory/memory-audit", "AI记忆审计", "ai_memory_audit", "AI Memory Audits"),
    ("/ai-memory/memory-job", "AI记忆任务", "ai_memory_job", "AI Memory Job"),
    ("/ai-memory/memory-note", "AI记忆笔记", "ai_memory_note", "AI Memory Note"),
    ("/ai-memory/memory-note-revision", "AI记忆笔记修订", "ai_memory_note_revision", "AI Memory Note Revision"),
    ("/ai-memory/memory-scene-preference", "AI记忆场景偏好", "ai_memory_scene_preference", "AI Memory Scene Preference"),
    ("/ai-memory/memory-setting", "AI记忆设置", "ai_memory_setting", "AI Memory Setting"),
    ("/ai-memory/memory-suggestion", "AI记忆建议", "ai_memory_suggestion", "AI Memory Suggestion"),
    ("/ai-memory/memory-suggestion-source", "AI记忆建议来源", "ai_memory_suggestion_source", "AI Memory Suggestion Source"),
    ("/ai-memory/memory-summary", "AI记忆汇总", "ai_memory_summary", "AI Memory Summary"),
    ("/ai-memory/memory-turn", "AI记忆轮次", "ai_memory_turn", "AI Memory Turn"),
    ("/ai-memory/memory-usage", "AI记忆使用", "ai_memory_usage", "AI Memory Usage"),
    ("/ai-memory/memory-vector-delete", "AI记忆向量删除", "ai_memory_vector_delete", "AI Memory Vector Delete"),
    ("/ai-memory/user-memory", "AI用户记忆", "ai_user_memory", "AI User Memory"),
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
        check("左侧菜单出现 AI 记忆", "AI 记忆" in sidebar.inner_text())
        try:
            item = page.locator(".nav-group-title", has_text="AI 记忆").first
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
        page.evaluate("() => { location.hash = '#/ai-memory/memory-audit'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('AI Memory Audits') >= 0; }", timeout=8000)
        check("English 标题 AI Memory Audits", page.locator(".placeholder").count() == 0)
        page.select_option("#lang-select", "ur")
        page.wait_for_timeout(600)
        page.evaluate("() => { location.hash = '#/ai-memory/memory-audit'; }")
        page.wait_for_function("() => { var h = document.querySelector('.page-head h1'); return !!h && h.textContent.indexOf('AI یاداشت آڈٹ') >= 0; }", timeout=8000)
        direction = page.evaluate("() => document.documentElement.dir")
        check("Urdu RTL 标题本地化", direction == "rtl" and page.locator(".placeholder").count() == 0, direction)
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(400)
        page.screenshot(path=str(SHOTS / "phase48-aimem.png"), full_page=True)
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])
        browser.close()
    print(f"\nDay 71 phase48 result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1




if __name__ == "__main__":
    sys.exit(main())
