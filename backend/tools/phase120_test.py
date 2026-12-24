#!/usr/bin/env python3
"""hede_ERP Day 119 115–119 收尾验证（phase120）：
- 服务健康、OpenAPI 757+ 路径、近批关键接口可访问；
- Day115–118 核心代码/宏/模块存在；
- README/GAP 收尾文档、run_all 默认 --to 120、phase 测试套件 114 个覆盖 2–40,43–88,92–120。
前置：后端 127.0.0.1:8082 + PostgreSQL。用法：python3 backend/tools/phase120_test.py
"""
import json
import os
import re
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
P = 0
F = 0


def call(path, method="GET", body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            raw = resp.read().decode("utf-8", "replace")
            try:
                return resp.status, json.loads(raw)
            except Exception:
                return resp.status, {"raw": raw[:200]}
    except urllib.error.HTTPError as err:
        raw = err.read().decode("utf-8", "replace")
        try:
            return err.code, json.loads(raw)
        except Exception:
            return err.code, {"error": raw[:200]}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as fh:
        return fh.read()


def login(username="admin", password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call("/auth/login?lang=zh-CN", "POST", {
        "tenantId": "000000", "username": username, "password": password,
        "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase120-test",
    })
    return ((resp or {}).get("data") or {}).get("access_token")


# 1) 服务健康与 OpenAPI
st, h = call("/health")
check("health 200 six locales", st == 200 and h.get("status") == "ok" and len(h.get("locales") or []) == 6, h)
st, doc = call("/openapi.json?lang=zh-CN")
paths = (doc or {}).get("paths") or {}
check("openapi 757+ paths", st == 200 and len(paths) >= 757, len(paths))
check("openapi report/system/monitor expanded",
      sum(1 for p in paths if p.startswith("/api/v1/report/")) >= 80
      and sum(1 for p in paths if p.startswith("/api/v1/system/")) >= 156
      and sum(1 for p in paths if p.startswith("/api/v1/monitor/")) >= 17)
st_en, doc_en = call("/openapi.json?lang=en-US")
en_paths = (doc_en or {}).get("paths") or {}
check("openapi en path set matches zh", st_en == 200 and set(en_paths) == set(paths))
check("openapi en summary sample translated", doc_en["paths"]["/api/v1/system/users"]["get"]["summary"].startswith("System"), doc_en["paths"]["/api/v1/system/users"]["get"]["summary"])

# 2) 登录与近批关键接口
token = login()
check("admin login", bool(token))
recent = [
    "/api/v1/system/users", "/api/v1/system/roles", "/api/v1/system/depts",
    "/api/v1/erp/fin/gl/voucher/list?page=1&pageSize=1", "/api/v1/erp/fin/arap/receipt/list?page=1&pageSize=1",
    "/api/v1/erp/fin/gl/account/list", "/api/v1/erp/fin/assets?page=1&pageSize=1",
    "/api/v1/erp/qc/iqcs?page=1&pageSize=1", "/api/v1/erp/qc/ipqc?page=1&pageSize=1",
    "/api/v1/erp/qc/oqc?page=1&pageSize=1", "/api/v1/erp/eq/equipments?page=1&pageSize=1",
    "/api/v1/erp/so/quotation/list?page=1&pageSize=1", "/api/v1/erp/pu/contract/list?page=1&pageSize=1",
    "/api/v1/report/definitions",
]
for url in recent:
    st, r = call(url, token=token)
    check(f"recent route 200 {url}", st == 200 and (r.get("ok") is True or "paths" in r or "openapi" in r), f"{st} {str(r)[:140]}")

# 3) 代码层核对
bill = read("backend/crates/api/src/erp/bill.rs")
for fn in ["ensure_scoped_access", "get_scoped", "update_root_scoped", "remove_many_scoped", "update_scoped", "action_scoped"]:
    check(f"bill.rs has {fn}", fn in bill)
check("bill.rs defines scoped_master_api macro", "macro_rules! scoped_master_api" in bill)
check("bill.rs defines scoped_bill_api macro", "macro_rules! scoped_bill_api" in bill)
fin = read("backend/crates/api/src/erp/fin.rs")
check("fin.rs scoped VOUCHER/RECEIPT macros", 'scoped_master_api!(VOUCHER' in fin and 'scoped_master_api!(RECEIPT' in fin)
check("fin.rs receipt confirm scope guard", fin.count('"fin_receipt", "create_by", "create_dept"') >= 2)
finance_docs = read("backend/crates/api/src/erp/finance_docs.rs")
check("finance_docs asset scoped macro", 'scoped_bill_api!(ASSET' in finance_docs)
day7 = read("backend/crates/api/src/erp/day7_docs.rs")
check("day7 iqc/equipment scoped macros + judge guard", 'scoped_bill_api!(IQC' in day7 and 'scoped_bill_api!(EQUIPMENT' in day7 and day7.count("ensure_scoped_access") >= 1)
mes_ext = read("backend/crates/api/src/erp/mes_ext.rs")
check("mes_ext ipqc/oqc scoped macros + judge guards", 'scoped_bill_api!(IPQC' in mes_ext and 'scoped_bill_api!(OQC' in mes_ext and mes_ext.count("ensure_scoped_access") >= 2)
rbac = read("backend/crates/api/src/rbac.rs")
check("rbac Day117 write_perm block", "Day 117：按钮权限后端强制补漏" in rbac)
check("rbac covers so quotation/purchase/fin paths", '"/api/v1/erp/so/quotation"' in rbac and '"/api/v1/erp/pu/contract"' in rbac and '"/api/v1/erp/fin/gl/voucher"' in rbac and '"/api/v1/erp/fin/arap/receipt"' in rbac)
openapi_rs = read("backend/crates/api/src/openapi.rs")
check("openapi.rs registers report_sys_paths", "crate::openapi_report_sys::report_sys_paths(is_en)" in openapi_rs)
rep_mod = read("backend/crates/api/src/openapi_report_sys.rs")
check("openapi_report_sys constants", "pub const REPORT_ROUTES" in rep_mod and "pub const SYSTEM_ROUTES" in rep_mod and "pub fn report_sys_paths" in rep_mod)

# 4) 文档与测试编排
readme = read("README.md")
gap = read("docs/GAP-ANALYSIS.md")
for day in [115, 116, 117, 118, 119]:
    check(f"README has Day {day} section", f"## Day {day} " in readme)
    check(f"GAP has Day {day} block", f"> Day {day} /" in gap)
check("README status includes Day 119 已完成", "Day 119 已完成" in readme[:12000])
top_block = gap.split("\n\n", 1)[1].lstrip() if "\n\n" in gap else ""
gm = re.match(r"> Day (\d+) /", top_block)
check("GAP top block is Day >= 119", bool(gm) and int(gm.group(1)) >= 119, top_block[:80])
run_all = read("backend/tools/run_all_phase_tests.py")
m = re.search(r"--to\"[^\n]*default=(\d+)", run_all)
check("run_all default --to >= 120", bool(m) and int(m.group(1)) >= 120, m.group(0) if m else "no match")
tools_dir = os.path.join(ROOT, "backend/tools")
nums = sorted(int(x) for x in re.findall(r"phase(\d+)_test\.py", " ".join(os.listdir(tools_dir))))
expected = list(range(2, 41)) + list(range(43, 89)) + list(range(92, 121))
check("114 base phase suites cover 2–40,43–88,92–120", set(expected).issubset(set(nums)),
      f"count={len(nums)} missing={sorted(set(expected)-set(nums))[:8]}")

print(f"Day 119 phase120 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
