#!/usr/bin/env python3
"""hede_ERP Day 68 回归：生产计划与批次前端菜单与 30 个真实表页面。
覆盖：053 迁移目录/页面/按钮/六语言词条、表元数据标签（zh/en）、30 个通用表列表接口。
用法：python3 backend/tools/phase67_test.py
"""
import json
import subprocess
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TABLES = [
    "prd_capacity_calendar",
    "prd_material_requirement",
    "prd_material_requirement_detail",
    "prd_production_plan",
    "prd_rework_order",
    "prd_schedule_capacity_booking",
    "prd_schedule_no_sequence",
    "prd_schedule_plan",
    "prd_schedule_task",
    "prd_schedule_task_day_load",
    "prd_schedule_v2_fact_config",
    "prd_schedule_v2_guard",
    "prd_schedule_v2_plan",
    "prd_schedule_v2_reservation",
    "prd_schedule_v2_task",
    "prd_subcontract",
    "prd_subcontract_bom_line",
    "prd_subcontract_quote",
    "prd_trace_number_snapshot",
    "prd_work_order",
    "prd_work_order_material_supplement",
    "prd_work_order_resource",
    "prd_work_order_supplement",
    "prd_work_report",
    "lt_lot",
    "lt_lot_allocation",
    "lt_sn_binding",
    "lt_sn_consumption",
    "lt_sn_material_guard",
    "lt_wo_consumption",
]
P = 0
F = 0


def call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req, timeout=15) as r:
            text = r.read().decode()
            try:
                return r.status, json.loads(text or "{}")
            except Exception:
                return r.status, {"raw": text[:400]}
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        try:
            return e.code, json.loads(text)
        except Exception:
            return e.code, {"raw": text[:400]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:400])


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr.strip())
    return proc.stdout.strip()


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123", "code": d.get("debugCode"), "uuid": d.get("uuid")})
    return (r.get("data") or {}).get("access_token", "")


def main():
    tok = login()
    check("admin 登录", bool(tok))
    check("053 PRD-LT 目录菜单存在", psql("SELECT count(*) FROM sys_menu WHERE menu_id=4800 AND menu_type='M'") == "1")
    check("PRD-LT 页面菜单 30 个", psql("SELECT count(*) FROM sys_menu WHERE parent_id=4800 AND menu_type='C'") == "30")
    check("PRD-LT 按钮权限 120 个", psql("SELECT count(*) FROM sys_menu WHERE menu_type='F' AND parent_id BETWEEN 4801 AND 4830") == "120")
    menu_i18n = int(psql("SELECT count(*) FROM sys_i18n_entry WHERE namespace='menu' AND entity_key::int BETWEEN 4800 AND 4830") or "0")
    check("菜单六语言词条 186", menu_i18n == 186, menu_i18n)
    tbl_i18n = int(psql("SELECT count(*) FROM sys_i18n_entry WHERE namespace='table' AND entity_key IN ('prd_capacity_calendar','prd_material_requirement','prd_material_requirement_detail','prd_production_plan','prd_rework_order','prd_schedule_capacity_booking','prd_schedule_no_sequence','prd_schedule_plan','prd_schedule_task','prd_schedule_task_day_load','prd_schedule_v2_fact_config','prd_schedule_v2_guard','prd_schedule_v2_plan','prd_schedule_v2_reservation','prd_schedule_v2_task','prd_subcontract','prd_subcontract_bom_line','prd_subcontract_quote','prd_trace_number_snapshot','prd_work_order','prd_work_order_material_supplement','prd_work_order_resource','prd_work_order_supplement','prd_work_report','lt_lot','lt_lot_allocation','lt_sn_binding','lt_sn_consumption','lt_sn_material_guard','lt_wo_consumption')") or "0")
    check("表名六语言词条 >= 180", tbl_i18n >= 180, tbl_i18n)

    for tbl in TABLES:
        st, m = call("/api/v1/meta/tables/" + tbl + "?lang=zh-CN", token=tok)
        d = m.get("data") or {}
        check("元数据 zh " + tbl, st == 200 and d.get("table") == tbl and d.get("label"), (st, str(m)[:140]))
        st, m2 = call("/api/v1/meta/tables/" + tbl + "?lang=en-US", token=tok)
        d2 = m2.get("data") or {}
        check("元数据 en " + tbl, st == 200 and d2.get("label") and d2.get("label") != d.get("label"), (st, d2.get("label")))
        st, r = call("/api/v1/generic/" + tbl + "?page=1&pageSize=10", token=tok)
        dd = r.get("data") or {}
        check("通用表列表 " + tbl, st == 200 and isinstance(dd.get("items"), list) and "total" in dd, (st, str(r)[:140]))
        st, r = call("/api/v1/generic/" + tbl + "?page=1&pageSize=10&keyword=" + urllib.parse.quote("__not_exists__"), token=tok)
        check("通用表搜索 " + tbl, st == 200, (st, str(r)[:140]))

    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
