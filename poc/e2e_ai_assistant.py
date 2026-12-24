#!/usr/bin/env python3
"""AI 智能对话页面 e2e：/ai/session 定制会话列表 + 消息气泡 + 发送。"""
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
    marker = f"ai-ux-{int(time.time())}"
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
        page.wait_for_timeout(500)

        page.evaluate("() => { location.hash = '#/ai/session'; }")
        page.wait_for_selector("#ai-messages", timeout=8000)
        check("自定义 AI 对话页渲染", page.locator("#ai-messages").count() == 1 and page.locator("#ai-input").count() == 1)
        check("会话列表加载", page.locator(".ai-session-item").count() > 0)

        page.click("#ai-new-session")
        page.fill("#ai-input", marker)
        page.click("#ai-send")
        page.wait_for_function("(t) => document.querySelector('#ai-messages') && document.querySelector('#ai-messages').innerText.indexOf(t) >= 0", arg=marker, timeout=10000)
        page.wait_for_function("() => document.querySelector('#ai-messages') && document.querySelector('#ai-messages').innerText.indexOf('本地规则回复') >= 0", timeout=10000)
        msgs = page.locator(".ai-msg")
        check("用户消息与 AI 回复气泡显示", msgs.count() >= 2 and marker in page.locator("#ai-messages").inner_text())
        check("新会话出现在列表", marker in page.locator("#ai-session-list").inner_text())
        check("无 console/pageerror", len(ERRORS) == 0, ERRORS[:3])

        # 清理本次创建的新会话
        try:
            page.evaluate(
                """async (marker) => {
                    var res = await window.hede_ERP.api("GET", "/api/v1/ai/chat/sessions?page=1&pageSize=100");
                    var items = (res.data && res.data.items) || [];
                    var target = items.filter(function (s) { return (s.title || "").indexOf(marker.slice(0, 12)) >= 0; })[0];
                    if (target) await window.hede_ERP.api("DELETE", "/api/v1/ai/chat/session/" + target.id);
                }""",
                marker,
            )
        except Exception:
            pass
        browser.close()
    print(f"\nAI assistant e2e result: PASS {PASSED} / FAIL {FAILED}")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())