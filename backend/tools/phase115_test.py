#!/usr/bin/env python3
"""hede_ERP Day 114 收尾验证（phase115）：
- Day 95–114 二十批次的回归闭环与文档总览落地检查；
- 近期能力路由冒烟：AQL IPQC/OQC、报表看板、事件投递统计、预留、销售/采购 7 类作用域单据列表；
- 迁移/模块落地：087 AQL 迁移列、rpt_dashboard、wm_stock_reservation 核销列、bill 作用域函数；
- 文档与回归注册：README/GAP-ANALYSIS Day 114 总览、Day 95–114 小节齐全、run_all 默认 --to 115。

前置：后端 127.0.0.1:8082 + PostgreSQL。用法：python3 backend/tools/phase115_test.py
"""
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
P = 0
F = 0


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def call(path, method="GET", body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=headers,
        method=method,
    )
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
            return err.code, {"error": raw}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def read_file(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as fh:
        return fh.read()


def login():
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call(
        "/auth/login?lang=zh-CN", "POST",
        {"tenantId": "000000", "username": "admin", "password": "admin123",
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase115-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


# ---------- 1. 服务与近期路由冒烟 ----------
st, health = call("/health")
check("health returns ok with six locales",
      st == 200 and health.get("status") == "ok" and len(health.get("locales") or []) >= 6,
      f"{st} {str(health)[:160]}")
token = login()
check("admin login succeeds", bool(token))

st, oa = call("/openapi.json")
oa_paths = ((oa or {}).get("paths") or {})
check("OpenAPI paths >= 503", st == 200 and len(oa_paths) >= 503, f"st={st} paths={len(oa_paths)}")

recent_routes = [
    ("Day 101 AQL IQC", "/api/v1/erp/qc/iqcs?page=1&pageSize=1"),
    ("Day 111 AQL IPQC", "/api/v1/erp/qc/ipqc?page=1&pageSize=1"),
    ("Day 111 AQL OQC", "/api/v1/erp/qc/oqc?page=1&pageSize=1"),
    ("Day 112 报表看板", "/api/v1/report/dashboards?page=1&pageSize=1"),
    ("Day 110 事件投递统计", "/api/v1/erp/events/deliveries/stats"),
    ("Day 108 库存预留", "/api/v1/erp/wm/reservations?page=1&pageSize=1"),
    ("Day 113 销售报价", "/api/v1/erp/so/quotation/list?page=1&pageSize=1"),
    ("Day 113 销售合同", "/api/v1/erp/so/contract/list?page=1&pageSize=1"),
    ("Day 113 销售退货", "/api/v1/erp/so/return/list?page=1&pageSize=1"),
    ("Day 113 销售发票", "/api/v1/erp/so/invoice/list?page=1&pageSize=1"),
    ("Day 113 采购合同", "/api/v1/erp/pu/contract/list?page=1&pageSize=1"),
    ("Day 113 采购发票", "/api/v1/erp/pu/invoice/list?page=1&pageSize=1"),
    ("Day 113 采购退货", "/api/v1/erp/pu/return/list?page=1&pageSize=1"),
]
for label, path in recent_routes:
    st, body = call(path, token=token)
    check(f"{label} route responds 200", st == 200 and body.get("ok") is True,
          f"st={st} body={str(body)[:160]}")

# ---------- 2. 迁移与模块落地 ----------
check("migration 087 AQL file exists",
      os.path.exists(os.path.join(ROOT, "backend/migrations/087_day111_qc_aql_ipqc_oqc.sql")))
check("DB qc_ipqc has sampling_plan_id/aql columns",
      psql("SELECT count(*) FROM information_schema.columns WHERE table_name='qc_ipqc' AND column_name IN ('sampling_plan_id','aql','accept_qty','reject_qty')") == "4")
check("DB qc_oqc has sampling_plan_id/aql columns",
      psql("SELECT count(*) FROM information_schema.columns WHERE table_name='qc_oqc' AND column_name IN ('sampling_plan_id','aql','accept_qty','reject_qty')") == "4")
check("DB rpt_dashboard tables exist",
      psql("SELECT count(*) FROM information_schema.tables WHERE table_name IN ('rpt_dashboard','rpt_dashboard_version','rpt_dashboard_favorite')") == "3")
check("DB wm_stock_reservation consumed_quantity column exists",
      psql("SELECT count(*) FROM information_schema.columns WHERE table_name='wm_stock_reservation' AND column_name='consumed_quantity'") == "1")

bill_rs = read_file("backend/crates/api/src/erp/bill.rs")
so_rs = read_file("backend/crates/api/src/erp/so.rs")
pu_rs = read_file("backend/crates/api/src/erp/pu.rs")
check("bill.rs exposes list_scoped/export_scoped/create_scoped",
      all(fn in bill_rs for fn in ("pub async fn list_scoped", "pub async fn export_scoped", "pub async fn create_scoped")))
check("so.rs scoped_doc_api covers 4 sales docs",
      so_rs.count("scoped_doc_api!(") == 4, so_rs.count("scoped_doc_api!("))
check("pu.rs scoped_doc_api covers 3 purchase docs",
      pu_rs.count("scoped_doc_api!(") == 3, pu_rs.count("scoped_doc_api!("))

# ---------- 3. 文档总览与回归注册 ----------
readme = read_file("README.md")
gap = read_file("docs/GAP-ANALYSIS.md")
missing_days = [d for d in range(95, 115) if f"## Day {d} " not in readme]
check("README contains Day 95–114 sections", not missing_days, f"missing={missing_days}")
check("README has Day 114 closure overview section", "## Day 114 " in readme)
check("README status line mentions Day 114", "Day 114 已完成" in readme)
check("GAP-ANALYSIS has Day 114 closure overview block",
      gap.startswith("# hede_ERP 复刻差距核对报告") and "> Day 114 /" in gap[:600],
      gap[:200])
run_all = read_file("backend/tools/run_all_phase_tests.py")
m = re.search(r'ap\.add_argument\("--to", dest="end", type=int, default=(\d+)\)', run_all)
check("run_all_phase_tests default --to is 115", bool(m) and int(m.group(1)) == 115, m.group(0) if m else "no match")
phase_files = glob.glob(os.path.join(ROOT, "backend/tools/phase*_test.py"))
nums = sorted(int(re.search(r"phase(\d+)_test", os.path.basename(p)).group(1)) for p in phase_files if re.search(r"phase(\d+)_test", os.path.basename(p)))
# 历史套件编号并非连续：phase41/42 与 89–91 无脚本，其余 phase2–40、43–88、92–115 均有测试
expected_phases = list(range(2, 41)) + list(range(43, 89)) + list(range(92, 116))
missing_phases = [n for n in expected_phases if n not in nums]
check("phase test suite covers expected phases (2–40, 43–88, 92–115)", not missing_phases, f"missing={missing_phases[:10]}")
check("109 phase test suites registered incl. phase114/115", len(nums) == len(expected_phases) and 114 in nums and 115 in nums, f"count={len(nums)} expected={len(expected_phases)}")

print(f"Day 114 phase115 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
