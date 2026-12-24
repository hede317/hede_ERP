#!/usr/bin/env python3
"""hede_ERP Day 106 验证：OpenAPI 销售域扩展（phase107）
- GET /openapi.json 路径总数由 49 扩到 127，销售域 /so/* 路径 78 个（新增 72 个）；
- 销售订单补充、客户订单、旧版报价/合同/价格表/退货/发票 + 报表/定价全部登记；
- 配置驱动单据 /so/quotations、/so/contracts、/so/price-lists、/so/returns、/so/invoices 与客户信用接口登记；
- 路径参数均声明为 required；列表接口带 page/pageSize/keyword/status 查询参数；
- 非导出 POST/PUT 均带 requestBody；创建接口 201、动作接口 200、导出 200 文件流；
- 英文 locale 下销售域所有 summary/response description 均为英文（无中文残留）；
- 既有 /health、/openapi.json、/api/v1/modules、/erp/so/orderheader/list 与 extended 路径保留。

用法：python3 backend/tools/phase107_test.py
"""
import json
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
        "code": code["data"]["debugCode"], "uuid": code["data"]["uuid"], "clientId": "phase107-test",
    })
    return ((resp or {}).get("data") or {}).get("access_token")


admin = login()
check("admin login", bool(admin))

st, doc = call("/openapi.json", token=admin)
check("openapi endpoint 200", st == 200, st)
check("openapi version 3.0.3", doc.get("openapi") == "3.0.3", doc.get("openapi"))
paths = doc.get("paths") or {}
check("paths total >= 127 (sales expansion)", len(paths) >= 127, len(paths))
so_paths = sorted(p for p in paths if "/so/" in p)
check("sales paths 78", len(so_paths) == 78, len(so_paths))

# 关键新增路径 + 方法
expected = {
    "/api/v1/erp/so/orderheader/export": {"post"},
    "/api/v1/erp/so/orderheader/fulfill/{soId}": {"put"},
    "/api/v1/erp/so/orderheader/resolvePrice": {"get"},
    "/api/v1/erp/so/orderheader/resolvePriceDetails": {"get"},
    "/api/v1/erp/so/orderheader/{soId}/proc": {"get"},
    "/api/v1/erp/so/orderheader/{soId}/submit": {"post"},
    "/api/v1/erp/so/customerOrder/list": {"get"},
    "/api/v1/erp/so/customerOrder/export": {"post"},
    "/api/v1/erp/so/customerOrder/{id}": {"get", "delete"},
    "/api/v1/erp/so/customerOrder": {"post", "put"},
    "/api/v1/erp/so/quotation/list": {"get"},
    "/api/v1/erp/so/quotation/export": {"post"},
    "/api/v1/erp/so/quotation/confirm/{quotationId}": {"put"},
    "/api/v1/erp/so/quotation/convertToOrder/{quotationId}": {"post"},
    "/api/v1/erp/so/quotation/{quotationId}": {"get", "delete"},
    "/api/v1/erp/so/quotation": {"post", "put"},
    "/api/v1/erp/so/contract/list": {"get"},
    "/api/v1/erp/so/contract/export": {"post"},
    "/api/v1/erp/so/contract/submit": {"post"},
    "/api/v1/erp/so/contract/terminate": {"post"},
    "/api/v1/erp/so/contract/procInsId/{contractIdStr}": {"get"},
    "/api/v1/erp/so/contract/{id}": {"get", "delete"},
    "/api/v1/erp/so/contract": {"post", "put"},
    "/api/v1/erp/so/price-list/list": {"get"},
    "/api/v1/erp/so/price-list/export": {"post"},
    "/api/v1/erp/so/price-list/{id}": {"get", "delete"},
    "/api/v1/erp/so/price-list": {"post", "put"},
    "/api/v1/erp/so/return/list": {"get"},
    "/api/v1/erp/so/return/export": {"post"},
    "/api/v1/erp/so/return/source-outs": {"get"},
    "/api/v1/erp/so/return/source-outs/sn": {"get"},
    "/api/v1/erp/so/return/confirm/{returnId}": {"put"},
    "/api/v1/erp/so/return/execute/{returnId}": {"put"},
    "/api/v1/erp/so/return/{returnId}/proc": {"get"},
    "/api/v1/erp/so/return/{returnId}/submit": {"post"},
    "/api/v1/erp/so/return/{returnId}": {"get", "delete"},
    "/api/v1/erp/so/return": {"post", "put"},
    "/api/v1/erp/so/invoice/list": {"get"},
    "/api/v1/erp/so/invoice/export": {"post"},
    "/api/v1/erp/so/invoice/cancel/{id}": {"put"},
    "/api/v1/erp/so/invoice/verify/{id}": {"put"},
    "/api/v1/erp/so/invoice/redFlush/{id}": {"put"},
    "/api/v1/erp/so/invoice/draft-from-order/{soId}": {"post"},
    "/api/v1/erp/so/invoice/{invoiceId}/proc": {"get"},
    "/api/v1/erp/so/invoice/{invoiceId}/submit": {"post"},
    "/api/v1/erp/so/invoice/{invoiceId}": {"get", "delete"},
    "/api/v1/erp/so/invoice": {"post", "put"},
    "/api/v1/erp/so/report/customerRanking": {"get"},
    "/api/v1/erp/so/report/execution": {"get"},
    "/api/v1/erp/so/pricing/resolve": {"get"},
    "/api/v1/erp/so/quotations": {"get", "post"},
    "/api/v1/erp/so/quotations/{id}": {"get", "put", "delete"},
    "/api/v1/erp/so/quotations/{id}/actions/{action}": {"post"},
    "/api/v1/erp/so/contracts": {"get", "post"},
    "/api/v1/erp/so/contracts/{id}": {"get", "put", "delete"},
    "/api/v1/erp/so/contracts/{id}/actions/{action}": {"post"},
    "/api/v1/erp/so/price-lists": {"get", "post"},
    "/api/v1/erp/so/price-lists/{id}": {"get", "put", "delete"},
    "/api/v1/erp/so/price-lists/{id}/actions/{action}": {"post"},
    "/api/v1/erp/so/credits": {"get", "post"},
    "/api/v1/erp/so/credits/{id}": {"put", "delete"},
    "/api/v1/erp/so/credits/{id}/actions/{action}": {"post"},
    "/api/v1/erp/so/credit-limits": {"get", "post"},
    "/api/v1/erp/so/credit-limits/{id}": {"put", "delete"},
    "/api/v1/erp/so/credit-summary": {"get"},
    "/api/v1/erp/so/returns": {"get", "post"},
    "/api/v1/erp/so/returns/{id}": {"get", "put", "delete"},
    "/api/v1/erp/so/returns/{id}/actions/{action}": {"post"},
    "/api/v1/erp/so/invoices": {"get", "post"},
    "/api/v1/erp/so/invoices/{id}": {"get", "put", "delete"},
    "/api/v1/erp/so/invoices/{id}/actions/{action}": {"post"},
}
missing = [p for p in expected if p not in paths]
check("all expected new sales paths registered", not missing, missing[:5])
bad_methods = [(p, sorted(expected[p] - set(paths.get(p, {})))) for p in expected if expected[p] - set(paths.get(p, {}))]
check("all expected sales methods registered", not bad_methods, bad_methods[:5])
check("base sales order paths preserved", all(p in paths for p in [
    "/api/v1/erp/so/orderheader/list", "/api/v1/erp/so/orderheader", "/api/v1/erp/so/orderheader/{soId}",
    "/api/v1/erp/so/orderheader/confirm/{soId}", "/api/v1/erp/so/orderheader/cancel/{soId}", "/api/v1/erp/so/orderheader/close/{soId}",
]))

# 每个销售操作结构完整性
bad_struct = []
for p in so_paths:
    for m, op in paths[p].items():
        if m not in ("get", "post", "put", "delete"):
            bad_struct.append((p, m, "method"))
        if not op.get("summary") or not op.get("description") or op.get("summary") != op.get("description"):
            bad_struct.append((p, m, "summary/description"))
        if not op.get("responses"):
            bad_struct.append((p, m, "responses"))
check("every sales op has summary/description/responses", not bad_struct, bad_struct[:5])

# 路径参数声明
bad_params = []
for p in so_paths:
    for m, op in paths[p].items():
        decl = {x.get("name"): x for x in op.get("parameters", []) if x.get("in") == "path"}
        for part in p.split("{")[1:]:
            n = part.split("}")[0]
            if n not in decl or decl[n].get("required") is not True:
                bad_params.append((p, m, n))
        names = [x.get("name") for x in op.get("parameters", [])]
        if len(names) != len(set(names)):
            bad_params.append((p, m, "duplicate"))
check("all sales path params declared & required", not bad_params, bad_params[:5])

st2, item = 200, paths.get("/api/v1/erp/so/quotations/{id}/actions/{action}", {})
op_params = {x["name"]: x for x in item.get("post", {}).get("parameters", [])}
check("action path params typed (id int64 / action string)",
      op_params.get("id", {}).get("schema", {}).get("format") == "int64"
      and op_params.get("action", {}).get("schema", {}).get("type") == "string", op_params)

# 列表查询参数
list_paths = [
    "/api/v1/erp/so/customerOrder/list", "/api/v1/erp/so/quotation/list", "/api/v1/erp/so/contract/list",
    "/api/v1/erp/so/price-list/list", "/api/v1/erp/so/return/list", "/api/v1/erp/so/invoice/list",
    "/api/v1/erp/so/quotations", "/api/v1/erp/so/contracts", "/api/v1/erp/so/price-lists",
    "/api/v1/erp/so/credits", "/api/v1/erp/so/credit-limits", "/api/v1/erp/so/returns", "/api/v1/erp/so/invoices",
]
bad_query = []
for p in list_paths:
    names = {x.get("name") for x in paths.get(p, {}).get("get", {}).get("parameters", []) if x.get("in") == "query"}
    if not {"page", "pageSize", "keyword", "status"} <= names:
        bad_query.append((p, sorted(names)))
check("list GET endpoints document page/pageSize/keyword/status", not bad_query, bad_query[:5])

# 请求体与响应码
exports = [p for p in so_paths if p.endswith("/export")]
bad_body = [(p, m) for p in so_paths if p not in exports for m, op in paths[p].items()
            if m in ("post", "put") and "requestBody" not in op]
check("non-export POST/PUT have requestBody", not bad_body, bad_body[:5])
bad_del_body = [p for p in so_paths for m, op in paths[p].items() if m == "delete" and "requestBody" in op]
check("DELETE ops have no requestBody", not bad_del_body, bad_del_body[:5])
created = [
    "/api/v1/erp/so/customerOrder", "/api/v1/erp/so/quotation", "/api/v1/erp/so/contract",
    "/api/v1/erp/so/price-list", "/api/v1/erp/so/return", "/api/v1/erp/so/invoice",
    "/api/v1/erp/so/quotations", "/api/v1/erp/so/contracts", "/api/v1/erp/so/price-lists",
    "/api/v1/erp/so/credits", "/api/v1/erp/so/credit-limits", "/api/v1/erp/so/returns", "/api/v1/erp/so/invoices",
]
bad_created = [p for p in created if "201" not in paths.get(p, {}).get("post", {}).get("responses", {})]
check("create POST endpoints document 201", not bad_created, bad_created)
check("action POST documents 200",
      "200" in paths["/api/v1/erp/so/quotations/{id}/actions/{action}"]["post"]["responses"])
check("export POST documents file stream",
      all("200" in paths[p]["post"]["responses"] for p in exports) and
      paths["/api/v1/erp/so/orderheader/export"]["post"]["responses"]["200"]["description"] == "导出文件流")

# 中文摘要
check("zh summaries present", paths["/api/v1/erp/so/orderheader/{soId}/proc"]["get"]["summary"] == "销售订单流程实例"
      and paths["/api/v1/erp/so/credit-summary"]["get"]["summary"] == "客户信用汇总"
      and paths["/api/v1/erp/so/quotations/{id}/actions/{action}"]["post"]["summary"] == "销售报价单动作")

# 英文 locale 无中文残留
st_en, en = call("/openapi.json?lang=en-US", token=admin)
check("openapi en-US 200", st_en == 200 and en.get("openapi") == "3.0.3")
en_paths = en.get("paths") or {}
bad_en = []
for p in so_paths:
    for m, op in en_paths.get(p, {}).items():
        if CJK.search(op.get("summary", "")) or CJK.search(op.get("description", "")):
            bad_en.append((p, m, op.get("summary")))
        for r in op.get("responses", {}).values():
            if CJK.search(r.get("description", "")):
                bad_en.append((p, m, r.get("description")))
check("en-US sales summaries/descriptions contain no CJK", not bad_en, bad_en[:5])
check("en-US specific translations",
      en_paths["/api/v1/erp/so/orderheader/export"]["post"]["summary"] == "Export sales orders"
      and en_paths["/api/v1/erp/so/quotations"]["get"]["summary"] == "Sales quotation document list"
      and en_paths["/api/v1/erp/so/credit-summary"]["get"]["summary"] == "Customer credit summary"
      and en_paths["/api/v1/erp/so/orderheader/fulfill/{soId}"]["put"]["summary"] == "Fulfill sales order"
      and en_paths["/api/v1/erp/so/quotations/{id}/actions/{action}"]["post"]["responses"]["200"]["description"] == "Operation result",
      {k: en_paths[k] for k in ["/api/v1/erp/so/orderheader/export", "/api/v1/erp/so/credit-summary"] if k in en_paths})

# 既有路径保留
check("existing docs endpoints preserved",
      all(p in paths for p in ["/health", "/openapi.json", "/api/v1/modules", "/erp/so/orderheader/list",
                               "/api/v1/erp/wm/sc-issue", "/api/v1/integration/webhooks",
                               "/api/v1/erp/bd/material/list", "/api/v1/erp/so/orderheader/confirm/{soId}"]))
check("non-sales path count >= 49 (preserved)", len([p for p in paths if "/so/" not in p]) >= 49,
      len([p for p in paths if "/so/" not in p]))
check("sales operations total", sum(len(v) for v in (paths[p] for p in so_paths)) == 110,
      sum(len(v) for v in (paths[p] for p in so_paths)))

print(f"\nDay 106 phase107 result: PASS {P} / FAIL {F}")
raise SystemExit(1 if F else 0)