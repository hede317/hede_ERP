#!/usr/bin/env python3
"""根据 docs/frontend-coverage.json 生成原版路径兼容表 poc/login-app/original-routes.js。"""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
data = json.loads((ROOT / "docs" / "frontend-coverage.json").read_text(encoding="utf-8"))

routes = {}
for page in data.get("pages", []):
    raw = page["original_path"].strip("/")
    key = raw.split("/:")[0].strip("/")
    if not key:
        continue
    # 当前已有同名真实路径时不覆盖现有路由；仅在 JS 里按需兜底。
    routes.setdefault(key, page["target"])

out = ROOT / "poc" / "login-app" / "original-routes.js"
lines = [
    "/* 原版 NexusERP 前端路径 -> hede_ERP 当前页面兼容别名（由 backend/tools/build_original_routes.py 生成） */",
    "(function (global) {",
    '  "use strict";',
    "  global.hede_ERP_ORIGINAL_ROUTES = " + json.dumps(routes, ensure_ascii=False, indent=2, sort_keys=True) + ";",
    "})(window);",
    "",
]
out.write_text("\n".join(lines), encoding="utf-8")
print(f"wrote {out} with {len(routes)} aliases")