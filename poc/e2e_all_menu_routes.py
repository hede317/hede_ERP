#!/usr/bin/env python3
"""全量菜单页面路由冒烟：逐个打开 getRouters 返回的全部页面，检查无占位/报错。

用法：python3 poc/e2e_all_menu_routes.py [--limit N]
"""
import argparse
import os
import pathlib
import sys

from playwright.sync_api import sync_playwright

BASE = "http://127.0.0.1:8100"
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--limit", type=int, default=0)
    args = ap.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=CHROME, headless=True)
        context = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN")
        page = context.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(BASE + "/index.html", wait_until="networkidle")
        page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
        page.fill("#username", "admin")
        page.fill("#password", "admin123")
        page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
        page.click(".login-btn")
        page.wait_for_url("**/workspace.html", timeout=10000)
        page.wait_for_selector(".nav-item", timeout=10000)
        page.wait_for_timeout(500)

        res = page.evaluate("() => window.hede_ERP.api('GET', '/getRouters')")
        routers = res.get("data") if isinstance(res, dict) else res
        paths = []
        for top in routers or []:
            children = top.get("children") or []
            if children:
                paths.extend([c.get("path") for c in children if c.get("path")])
            elif top.get("path"):
                paths.append(top.get("path"))
        paths = sorted(dict.fromkeys(paths))
        if args.limit > 0:
            paths = paths[: args.limit]
        print(f"checking {len(paths)} menu pages...", flush=True)

        failures = []
        for i, path in enumerate(paths, 1):
            before = len(errors)
            try:
                page.evaluate(
                    "async (p) => { location.hash = '#' + p; await window.hede_ERP._render(); }",
                    path,
                )
                page.wait_for_timeout(30)
                if page.locator(".placeholder").count() > 0:
                    # 抵消 hashchange 自动渲染与手动 _render 的竞态，再确认一次
                    page.evaluate("async () => { await window.hede_ERP._render(); }")
                    page.wait_for_timeout(120)
                banner = page.locator(".placeholder").count()
                title = page.locator(".page-head h1").first.inner_text() if page.locator(".page-head h1").count() else ""
                if banner > 0:
                    detail = page.locator(".placeholder").first.inner_text()[:100]
                    failures.append((path, f"placeholder: {detail}"))
                elif len(errors) > before:
                    failures.append((path, f"js error: {errors[-1][:100]}"))
            except Exception as exc:
                failures.append((path, f"exception: {str(exc)[:100]}"))
            if i % 100 == 0:
                print(f"  {i}/{len(paths)} done, failures={len(failures)}", flush=True)

        print(f"\nTOTAL menu pages checked: {len(paths)}, failures: {len(failures)}")
        for path, reason in failures[:60]:
            print(f"  FAIL {path} -> {reason}")
        browser.close()
        return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())