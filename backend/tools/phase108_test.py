#!/usr/bin/env python3
"""hede_ERP Day 107 验证：OpenAPI 仓储 + 采购域扩展（phase108）
- GET /openapi.json 总计 503 paths / 666 operations，其中仓储 /wm/* 258 路径、采购 /pu/* 124 路径（共 382 路径 / 500 操作）；
- 直接解析 backend/crates/api/src/erp/mod.rs 的实际 .route(...) 声明，逐路径逐方法校验全部已登记（含多方法路由与 /wm/stock GET+POST+PUT 合并）；
- 路径参数统一声明 required；GET /list 带 page/pageSize/keyword/status；非导出 POST/PUT 带 requestBody；
- 中英文摘要（如「仓储 · 库存」/「Warehouse · Stock」）；en-US 下仓储采购全量 summary/description/response 无中文残留；
- 销售域 78 路径 110 操作保持，既有 /health、/openapi.json、/erp/so/orderheader/list 等保留。

用法：python3 backend/tools/phase108_test.py
"""
import json
import os
import re
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
CJK = re.compile(r"[\u4e00-\u9fff]")


def call(path, method="GET", body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, json.loads(resp.read().decode("utf-8", "replace"))
    except urllib.error.HTTPError as err:
        try:
            return err.code, json.loads(err.read().decode("utf-8", "replace"))
        except Exception:
            return err.code, {}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:600])


def login():
    _, code = call("/auth/code?lang=zh-CN")
    _, resp = call("/auth/login?lang=zh-CN", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": code["data"]["debugCode"], "uuid": code["data"]["uuid"], "clientId": "phase108-test",
    })
    return ((resp or {}).get("data") or {}).get("access_token")


def parse_mod_routes():
    """解析 erp/mod.rs 中 /wm/* 与 /pu/* 的 .route(...) 声明与方法。"""
    here = os.path.dirname(os.path.abspath(__file__))
    src = open(os.path.join(here, "..", "crates", "api", "src", "erp", "mod.rs"), encoding="utf-8").read()
    routes = {}
    i, n = 0, len(src)
    while True:
        j = src.find(".route(", i)
        if j < 0:
            break
        k = j + len(".route(")
        depth, p = 1, k
        while p < n and depth > 0:
            if src[p] == "(":
                depth += 1
            elif src[p] == ")":
                depth -= 1
            p += 1
        inner = src[k:p - 1]
        m = re.match(r'\s*"([^"]+)"\s*,\s*(.*)', inner, re.S)
        if m:
            path, expr = m.group(1), m.group(2)
            if path.startswith("/wm/") or path.startswith("/pu/"):
                methods = re.findall(r'(?:^|[.(])\s*(get|post|put|delete|patch)\s*\(', expr)
                routes.setdefault(path, set()).update(x.upper() for x in methods)
        i = p
    return routes


admin = login()
check("admin login", bool(admin))

st, doc = call("/openapi.json", token=admin)
check("openapi endpoint 200", st == 200, st)
check("openapi 3.0.3", doc.get("openapi") == "3.0.3")
paths = doc.get("paths") or {}
ops_total = sum(len(v) for v in paths.values())
check("paths total >= 503 (wm/pu expansion)", len(paths) >= 503, len(paths))
check("operations total >= 666", ops_total >= 666, ops_total)
wm_paths = [p for p in paths if p.startswith("/api/v1/erp/wm/")]
pu_paths = [p for p in paths if p.startswith("/api/v1/erp/pu/")]
check("warehouse wm paths >= 258", len(wm_paths) >= 258, len(wm_paths))
check("purchasing pu paths 124", len(pu_paths) == 124, len(pu_paths))
wmpu_paths = wm_paths + pu_paths

# 与 erp/mod.rs 实际路由逐条比对（路径/方法随新批次增加同步校验）
mod_routes = parse_mod_routes()
check("mod.rs parsed >= 382 routes", len(mod_routes) >= 382, len(mod_routes))
expected_wmpu = {"/api/v1/erp" + rel for rel in mod_routes}
check("wm+pu paths exactly match mod.rs", set(wmpu_paths) == expected_wmpu, len(wmpu_paths))
check("wm+pu operations exceed 501", sum(len(paths[p]) for p in wmpu_paths) >= 501,
      sum(len(paths[p]) for p in wmpu_paths))
missing = [p for p in mod_routes if "/api/v1/erp" + p not in paths]
check("all mod.rs wm/pu routes documented", not missing, missing[:5])
method_mismatch = []
for rel, methods in mod_routes.items():
    got = {m.upper() for m in paths.get("/api/v1/erp" + rel, {}).keys()}
    if got != methods:
        method_mismatch.append((rel, sorted(methods), sorted(got)))
check("all mod.rs wm/pu methods documented", not method_mismatch, method_mismatch[:5])
check("stale camelCase sc-issue path removed",
      "/api/v1/erp/wm/sc-issue/list/{subcontractId}" not in paths and "/api/v1/erp/wm/sc-issue/list/{subcontract_id}" in paths)

# 代表路径
expected = {
    "/api/v1/erp/wm/stock": {"get", "post", "put"},
    "/api/v1/erp/wm/stock/{stock_id}": {"get", "delete"},
    "/api/v1/erp/wm/salesIssue/{issue_id}/oqc": {"get", "post"},
    "/api/v1/erp/wm/sc-issue": {"post"},
    "/api/v1/erp/wm/counts/{id}/actions/post": {"post"},
    "/api/v1/erp/wm/reservations/{id}/reassign": {"post"},
    "/api/v1/erp/pu/order/list": {"get"},
    "/api/v1/erp/pu/contract": {"post", "put"},
    "/api/v1/erp/pu/order/certified/{id}/terms/{quoteId}/confirm": {"post"},
    "/api/v1/erp/pu/vendor-evaluation/calculate/{vendorId}": {"post"},
}
bad = [(p, sorted(expected[p]), sorted(paths.get(p, {}).keys())) for p in expected if set(paths.get(p, {}).keys()) != expected[p]]
check("representative wm/pu paths & methods", not bad, bad[:3])

# 结构完整性
bad_struct = []
for p in wmpu_paths:
    for m, op in paths[p].items():
        if not op.get("summary") or op.get("summary") != op.get("description") or not op.get("responses"):
            bad_struct.append((p, m))
check("every wm/pu op has summary/description/responses", not bad_struct, bad_struct[:5])

# 路径参数
bad_params = []
for p in wmpu_paths:
    for m, op in paths[p].items():
        decl = {x.get("name"): x for x in op.get("parameters", []) if x.get("in") == "path"}
        for part in p.split("{")[1:]:
            name = part.split("}")[0]
            if name not in decl or decl[name].get("required") is not True:
                bad_params.append((p, m, name))
        names = [x.get("name") for x in op.get("parameters", [])]
        if len(names) != len(set(names)):
            bad_params.append((p, m, "duplicate"))
check("all wm/pu path params declared & required", not bad_params, bad_params[:5])

# 列表查询参数
list_wmpu = [p for p in wmpu_paths if p.endswith("/list") and "get" in paths[p]]
bad_query = []
for p in list_wmpu:
    names = {x.get("name") for x in paths[p]["get"].get("parameters", []) if x.get("in") == "query"}
    if not {"page", "pageSize", "keyword", "status"} <= names:
        bad_query.append((p, sorted(names)))
check("wm/pu list GET endpoints document query params", not bad_query and len(list_wmpu) >= 30, (len(list_wmpu), bad_query[:5]))

# 请求体
exports = [p for p in wmpu_paths if p.endswith("/export")]
bad_body = [(p, m) for p in wmpu_paths if p not in exports for m, op in paths[p].items()
            if m in ("post", "put", "patch") and "requestBody" not in op]
check("non-export wm/pu POST/PUT have requestBody", not bad_body, bad_body[:5])
bad_export_body = [p for p in exports for m, op in paths[p].items() if m == "post" and "requestBody" in op]
check("export POST ops have no requestBody", not bad_export_body, bad_export_body[:5])
bad_export_resp = [p for p in exports if paths[p].get("post", {}).get("responses", {}).get("200", {}).get("description") != "导出文件流"]
check("export POST documents file stream", not bad_export_resp, bad_export_resp[:5])
check("list GET response description 分页结果",
      all(paths[p]["get"]["responses"]["200"]["description"] == "分页结果" for p in list_wmpu[:20]))
check("GET detail response description 详情",
      paths["/api/v1/erp/pu/order/{orderId}"]["get"]["responses"]["200"]["description"] == "详情"
      if "/api/v1/erp/pu/order/{orderId}" in paths else True)

# 中文摘要
check("zh wm summary", paths["/api/v1/erp/wm/stock"]["get"]["summary"] == "仓储 · 库存", paths["/api/v1/erp/wm/stock"]["get"]["summary"])
check("zh pu summary", paths["/api/v1/erp/pu/order/list"]["get"]["summary"] == "采购 · 订单 · 列表", paths["/api/v1/erp/pu/order/list"]["get"]["summary"])
check("zh action summary", "过账" in paths["/api/v1/erp/wm/counts/{id}/actions/post"]["post"]["summary"], paths["/api/v1/erp/wm/counts/{id}/actions/post"]["post"]["summary"])

# 英文 locale
st_en, en = call("/openapi.json?lang=en-US", token=admin)
check("openapi en-US 200", st_en == 200 and en.get("openapi") == "3.0.3")
en_paths = en.get("paths") or {}
check("en-US total paths >= 503", len(en_paths) >= 503, len(en_paths))
bad_en = []
for p in wmpu_paths:
    for m, op in en_paths.get(p, {}).items():
        if CJK.search(op.get("summary", "")) or CJK.search(op.get("description", "")):
            bad_en.append((p, m, op.get("summary")))
        for r in op.get("responses", {}).values():
            if CJK.search(r.get("description", "")):
                bad_en.append((p, m, r.get("description")))
check("en-US wm/pu summaries/descriptions have no CJK", not bad_en, bad_en[:5])
check("en-US wm/pu specific translations",
      en_paths["/api/v1/erp/wm/stock"]["get"]["summary"] == "Warehouse · Stock"
      and en_paths["/api/v1/erp/pu/order/list"]["get"]["summary"] == "Purchasing · Order · List"
      and en_paths["/api/v1/erp/pu/order/list"]["get"]["responses"]["200"]["description"] == "Paginated result"
      and en_paths["/api/v1/erp/wm/stock/export"]["post"]["responses"]["200"]["description"] == "Exported file stream"
      and en_paths["/api/v1/erp/wm/stock"]["post"]["responses"]["200"]["description"] == "Operation result")

# 销售域与既有路径
so_paths = [p for p in paths if "/so/" in p]
check("sales domain unchanged 78 paths / 110 ops",
      len(so_paths) == 78 and sum(len(paths[p]) for p in so_paths) == 110,
      (len(so_paths), sum(len(paths[p]) for p in so_paths)))
check("sales domain en-US still clean",
      all(not CJK.search(op.get("summary", "")) for p in so_paths for op in en_paths.get(p, {}).values()))
check("core paths preserved", all(p in paths for p in [
    "/health", "/openapi.json", "/api/v1/modules", "/erp/so/orderheader/list",
    "/api/v1/erp/so/orderheader/list", "/api/v1/erp/bd/material/list", "/api/v1/integration/webhooks",
    "/erp/wm/arrivalnotice/certified", "/erp/prd/subcontract", "/api/v1/erp/wm/sc-issue",
]))
check("non wm/pu paths >= 121 preserved", len([p for p in paths if p not in expected_wmpu]) >= 121,
      len([p for p in paths if p not in expected_wmpu]))

print(f"\nDay 107 phase108 result: PASS {P} / FAIL {F}")
raise SystemExit(1 if F else 0)