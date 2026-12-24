#!/usr/bin/env python3
"""hede_ERP Day 59 回归：报表管理前端菜单与 37 个真实表页面。
覆盖：044 迁移目录/页面/按钮/六语言词条、报表表元数据标签（zh/en）、37 个通用表列表接口。
用法：python3 backend/tools/phase51_test.py
"""
import json
import subprocess
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TABLES = [
    "rpt_acl",
    "rpt_artifact_manifest",
    "rpt_asset",
    "rpt_asset_version",
    "rpt_audit",
    "rpt_batch",
    "rpt_batch_item",
    "rpt_batch_version",
    "rpt_catalog",
    "rpt_creation_receipt",
    "rpt_dashboard",
    "rpt_dashboard_favorite",
    "rpt_dashboard_version",
    "rpt_dataset",
    "rpt_dataset_version",
    "rpt_definition",
    "rpt_delivery",
    "rpt_dispatch_gate",
    "rpt_export_job",
    "rpt_font_resource",
    "rpt_plan_font",
    "rpt_query_dataset_binding",
    "rpt_query_definition",
    "rpt_query_version",
    "rpt_quota",
    "rpt_refresh_quota",
    "rpt_report_reference",
    "rpt_resource_artifact",
    "rpt_run",
    "rpt_snapshot_index",
    "rpt_subscription",
    "rpt_subscription_occurrence",
    "rpt_subscription_run",
    "rpt_subscription_schedule",
    "rpt_subscription_version",
    "rpt_template_installation",
    "rpt_version",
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
    check("044 报表目录菜单存在", psql("SELECT count(*) FROM sys_menu WHERE menu_id=2500 AND menu_type='M'") == "1")
    check("044 报表页面菜单 37 个", psql("SELECT count(*) FROM sys_menu WHERE parent_id=2500 AND menu_type='C'") == "37")
    check("044 报表按钮权限 148 个", psql("SELECT count(*) FROM sys_menu WHERE menu_type='F' AND parent_id BETWEEN 2501 AND 2537") == "148")
    menu_i18n = int(psql("SELECT count(*) FROM sys_i18n_entry WHERE namespace='menu' AND entity_key::int BETWEEN 2500 AND 2537") or "0")
    check("报表菜单六语言词条 228", menu_i18n == 228, menu_i18n)
    tbl_i18n = int(psql("SELECT count(*) FROM sys_i18n_entry WHERE namespace='table' AND entity_key IN ('rpt_acl','rpt_artifact_manifest','rpt_asset','rpt_asset_version','rpt_audit','rpt_batch','rpt_batch_item','rpt_batch_version','rpt_catalog','rpt_creation_receipt','rpt_dashboard','rpt_dashboard_favorite','rpt_dashboard_version','rpt_dataset','rpt_dataset_version','rpt_definition','rpt_delivery','rpt_dispatch_gate','rpt_export_job','rpt_font_resource','rpt_plan_font','rpt_query_dataset_binding','rpt_query_definition','rpt_query_version','rpt_quota','rpt_refresh_quota','rpt_report_reference','rpt_resource_artifact','rpt_run','rpt_snapshot_index','rpt_subscription','rpt_subscription_occurrence','rpt_subscription_run','rpt_subscription_schedule','rpt_subscription_version','rpt_template_installation','rpt_version')") or "0")
    check("报表表名六语言词条 >= 222", tbl_i18n >= 222, tbl_i18n)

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
