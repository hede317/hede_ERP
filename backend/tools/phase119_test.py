#!/usr/bin/env python3
"""hede_ERP Day 118 OpenAPI 报表/系统域扩展验证（phase119）：
- /openapi.json 新增 /api/v1/report/*（80 路径）、/api/v1/system/*（156 路径）、/api/v1/monitor/*（17 路径）文档；
- 覆盖路径参数、列表查询参数、请求体、响应描述与中英文摘要（?lang=en-US）；
- 原有 ERP 销售/采购/仓储路径仍存在，不破坏既有 OpenAPI 输出。
前置：后端 127.0.0.1:8082。用法：python3 backend/tools/phase119_test.py
"""
import json
import re
import sys
import urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0


def get(path):
    with urllib.request.urlopen(BASE + path, timeout=30) as resp:
        return resp.status, json.loads(resp.read().decode("utf-8"))


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


st, zh = get("/openapi.json?lang=zh-CN")
st_en, en = get("/openapi.json?lang=en-US")
check("openapi zh/en 200", st == 200 and st_en == 200)
check("openapi version/title", zh.get("openapi") == "3.0.3" and zh.get("info", {}).get("title") == "hede_ERP Rust API")
zp, ep = zh.get("paths") or {}, en.get("paths") or {}
check("openapi paths non-empty", isinstance(zp, dict) and len(zp) >= 750, len(zp))
check("zh/en path sets match", set(zp.keys()) == set(ep.keys()), f"zh={len(zp)} en={len(ep)}")

report_paths = sorted(k for k in zp if k.startswith("/api/v1/report/"))
system_paths = sorted(k for k in zp if k.startswith("/api/v1/system/"))
monitor_paths = sorted(k for k in zp if k.startswith("/api/v1/monitor/"))
check("report domain >= 80 paths", len(report_paths) >= 80, len(report_paths))
check("system domain >= 156 paths", len(system_paths) >= 156, len(system_paths))
check("monitor domain >= 17 paths", len(monitor_paths) >= 17, len(monitor_paths))
check("report/system/monitor paths disjoint in prefix", len(set(report_paths) | set(system_paths) | set(monitor_paths)) == len(report_paths) + len(system_paths) + len(monitor_paths))

SAMPLES = {
    "/api/v1/report/definitions": ["get", "post"],
    "/api/v1/report/definitions/{id}/publish": ["post"],
    "/api/v1/report/dashboards/{id}": ["get", "put", "delete"],
    "/api/v1/report/dashboards/{id}/render": ["post"],
    "/api/v1/report/runtime/exports/{id}/file": ["get"],
    "/api/v1/report/runtime/runs/{id}/pivot": ["get"],
    "/api/v1/report/subscriptions/{id}/run": ["post"],
    "/api/v1/report/subscriptions/{id}/executions": ["get"],
    "/api/v1/report/assets/versions/{id}/metadata": ["get"],
    "/api/v1/report/lookups/{version}/{parameter}": ["get"],
    "/api/v1/report/batches/{id}/pdf": ["get"],
    "/api/v1/report/templates/import": ["post"],
    "/api/v1/system/users": ["get", "post"],
    "/api/v1/system/users/{user_id}": ["put", "delete"],
    "/api/v1/system/roles/{role_id}": ["put", "delete"],
    "/api/v1/system/oss-files/upload": ["post"],
    "/api/v1/system/oss-files/download/{oss_id}": ["get"],
    "/api/v1/system/data-scopes/{scope_id}": ["put", "delete"],
    "/api/v1/system/configs/{config_id}": ["put", "delete"],
    "/api/v1/system/cache/clear": ["post"],
    "/api/v1/system/security/posture": ["get"],
    "/api/v1/system/user/list": ["get"],
    "/api/v1/system/user": ["get", "post", "put"],
    "/api/v1/system/user/{userIds}": ["delete"],
    "/api/v1/system/dict/data/type/{dictType}": ["get"],
    "/api/v1/system/role/dataScope": ["put"],
    "/api/v1/system/tenant/package/export": ["post"],
    "/api/v1/monitor/online/list": ["get"],
    "/api/v1/monitor/dead-letter/redeliver/{id}": ["post"],
    "/api/v1/monitor/operlog/{operIds}": ["delete"],
}
for path, methods in SAMPLES.items():
    ok = path in zp and all(m in zp[path] for m in methods)
    check(f"path/methods {path} {methods}", ok, list((zp.get(path) or {}).keys()))

# 摘要前缀与语言
report_ok = all(
    (zp[p].get("get") or zp[p].get("post") or next(iter(zp[p].values()))).get("summary", "").startswith("报表 ·")
    for p in report_paths
)
system_ok = all(
    (zp[p].get("get") or zp[p].get("post") or next(iter(zp[p].values()))).get("summary", "").startswith("系统")
    for p in system_paths
)
monitor_ok = all(
    (zp[p].get("get") or zp[p].get("post") or next(iter(zp[p].values()))).get("summary", "").startswith("系统监控 ·")
    for p in monitor_paths
)
check("report zh summaries prefixed 报表 ·", report_ok)
check("system zh summaries prefixed 系统", system_ok)
check("monitor zh summaries prefixed 系统监控 ·", monitor_ok)

cjk = re.compile(r"[\u4e00-\u9fff]")
en_report_ok = all(
    (ep[p].get("get") or ep[p].get("post") or next(iter(ep[p].values()))).get("summary", "").startswith("Report ·")
    for p in report_paths
)
en_system_ok = all(
    (ep[p].get("get") or ep[p].get("post") or next(iter(ep[p].values()))).get("summary", "").startswith("System")
    for p in system_paths
)
en_clean = True
bad_en = []
for p in report_paths + system_paths + monitor_paths:
    for method, op in ep[p].items():
        text = (op.get("summary", "") or "") + (op.get("description", "") or "")
        if cjk.search(text):
            en_clean = False
            bad_en.append((p, method, text))
check("en report summaries prefixed Report ·", en_report_ok)
check("en system summaries prefixed System", en_system_ok)
check("en summaries/descriptions contain no CJK", en_clean, bad_en[:3])

# 参数、请求体、响应描述（中文 + 英文）
lookup = zp["/api/v1/report/lookups/{version}/{parameter}"]["get"]
names = {x.get("name") for x in lookup.get("parameters", [])}
check("report lookup path params version/parameter", {"version", "parameter"} <= names, names)
dl = zp["/api/v1/system/oss-files/download/{oss_id}"]["get"]
check("system download path param oss_id", "oss_id" in {x.get("name") for x in dl.get("parameters", [])})
ulist = zp["/api/v1/system/user/list"]["get"]
unames = {x.get("name") for x in ulist.get("parameters", [])}
check("system user list query params page/pageSize/keyword", {"page", "pageSize", "keyword"} <= unames, unames)
check("POST definitions has requestBody", "requestBody" in zp["/api/v1/report/definitions"]["post"])
check("PUT dashboard has requestBody", "requestBody" in zp["/api/v1/report/dashboards/{id}"]["put"])
check("GET report file has no requestBody", "requestBody" not in zp["/api/v1/report/runtime/exports/{id}/file"]["get"])
check("report file zh response = 导出文件流", zp["/api/v1/report/runtime/exports/{id}/file"]["get"]["responses"]["200"]["description"] == "导出文件流")
check("report file en response = Exported file stream", ep["/api/v1/report/runtime/exports/{id}/file"]["get"]["responses"]["200"]["description"] == "Exported file stream")
check("system user list zh response = 分页结果", zp["/api/v1/system/user/list"]["get"]["responses"]["200"]["description"] == "分页结果")
check("system user list en response = Paginated result", ep["/api/v1/system/user/list"]["get"]["responses"]["200"]["description"] == "Paginated result")
check("system user detail zh response = 详情", zp["/api/v1/system/depts/{id}"]["get"]["responses"]["200"]["description"] == "详情")
check("system user detail en response = Detail", ep["/api/v1/system/depts/{id}"]["get"]["responses"]["200"]["description"] == "Detail")

# 既有域保留
for old in ["/api/v1/erp/so/quotation", "/api/v1/erp/pu/contracts", "/api/v1/erp/so/orderheader/list", "/api/v1/erp/wm/warehouse"]:
    check(f"existing path preserved {old}", old in zp)
check("openapi zh/en descriptions localized", "Rust + PostgreSQL 迁移版接口" in zh["info"]["description"] and "Rust + PostgreSQL migration API" in en["info"]["description"])

print(f"Day 118 phase119 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
