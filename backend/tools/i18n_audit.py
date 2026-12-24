#!/usr/bin/env python3
"""审计前端 t("key") 使用与 i18n 字典缺词情况，输出 docs/I18N-AUDIT.md。

用法：python3 backend/tools/i18n_audit.py
"""
import os
import pathlib
import re
import sys
from datetime import datetime

ROOT = pathlib.Path(__file__).resolve().parents[2]
APP = ROOT / "poc" / "login-app"
OUT = ROOT / "docs" / "I18N-AUDIT.md"
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")


def collect_keys():
    ignores = {"i18n.js", "dist"}
    keys = {}
    pattern = re.compile(r"""(?:\bt|root\.t)\(\s*["']([A-Za-z0-9_]+)["']""")
    for path in sorted(APP.glob("*.js")):
        if path.name in ignores:
            continue
        text = path.read_text(encoding="utf-8")
        for key in pattern.findall(text):
            keys.setdefault(key, set()).add(path.name)
    return keys


def main():
    keys = collect_keys()
    missing = {}
    error = None
    try:
        from playwright.sync_api import sync_playwright

        with sync_playwright() as pw:
            browser = pw.chromium.launch(executable_path=CHROME, headless=True)
            page = browser.new_page()
            page.goto("http://127.0.0.1:8100/index.html", wait_until="networkidle")
            page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
            page.fill("#username", "admin")
            page.fill("#password", "admin123")
            page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
            page.click(".login-btn")
            page.wait_for_url("**/workspace.html", timeout=10000)
            page.wait_for_load_state("networkidle", timeout=15000)
            page.wait_for_selector(".nav-item", timeout=10000)
            page.wait_for_timeout(300)
            # has() 在 zh 缺词时返回 false；同时检查 t(key) 是否原样回退 key
            result = page.evaluate(
                """(keys) => {
                  const i = window.hede_ERP.i18n;
                  return keys.filter(k => !i.has(k) || i.t(k) === k);
                }""",
                list(keys),
            )
            for key in result:
                missing[key] = sorted(keys[key])
            browser.close()
    except Exception as exc:
        error = str(exc)
        print("audit via browser failed:", error, file=sys.stderr)

    lines = [
        "# 前端国际化词条审计",
        "",
        f"- 生成时间：{datetime.now().strftime('%Y-%m-%d %H:%M:%S')}",
        f"- 扫描 JS 文件中 `t(\"key\")` 调用：**{len(keys)}** 个唯一 key",
        f"- 字典缺失 / 回退为 key：**{len(missing)}** 个",
        "",
    ]
    if error:
        lines += [f"> 浏览器审计执行失败：{error}", ""]
    if missing:
        lines += ["## 缺失词条", "", "| key | 使用文件 |", "| --- | --- |"]
        for key, files in sorted(missing.items()):
            lines.append(f"| `{key}` | {', '.join(files)} |")
    elif not error:
        lines += ["## 结论", "", "全部静态 i18n key 均已在当前字典（含中文兜底）中找到，无遗漏。"]
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"keys={len(keys)} missing={len(missing)} -> {OUT}")
    for key in sorted(missing):
        print("  MISSING", key, ",".join(missing[key]))
    return 0 if not missing else 1


if __name__ == "__main__":
    raise SystemExit(main())