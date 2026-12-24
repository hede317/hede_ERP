#!/usr/bin/env python3
"""hede_ERP Day 74 回归：IoT 设备与网络前端菜单与 14 个真实表页面。
覆盖：059 迁移目录/页面/按钮/六语言词条、表元数据标签（zh/en）、14 个通用表列表接口。
用法：python3 backend/tools/phase73_test.py
"""
import json
import subprocess
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TABLES = [
    "iot_gateway_config",
    "iot_gateway_job",
    "iot_gateway_job_recovery",
    "iot_device_activity",
    "iot_device_group_rel",
    "iot_device_model_binding",
    "iot_device_model_history",
    "iot_device_tag_rel",
    "iot_telemetry_latest",
    "iot_telemetry_minute",
    "iot_telemetry_sample",
    "iot_compat_ingress",
    "iot_ingress_receipt",
    "iot_forward_log",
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
    check("059 IOT-NET 目录菜单存在", psql("SELECT count(*) FROM sys_menu WHERE menu_id=5400 AND menu_type='M'") == "1")
    check("IOT-NET 页面菜单 14 个", psql("SELECT count(*) FROM sys_menu WHERE parent_id=5400 AND menu_type='C'") == "14")
    check("IOT-NET 按钮权限 56 个", psql("SELECT count(*) FROM sys_menu WHERE menu_type='F' AND parent_id BETWEEN 5401 AND 5414") == "56")
    menu_i18n = int(psql("SELECT count(*) FROM sys_i18n_entry WHERE namespace='menu' AND entity_key::int BETWEEN 5400 AND 5414") or "0")
    check("菜单六语言词条 90", menu_i18n == 90, menu_i18n)
    tbl_i18n = int(psql("SELECT count(*) FROM sys_i18n_entry WHERE namespace='table' AND entity_key IN ('iot_gateway_config','iot_gateway_job','iot_gateway_job_recovery','iot_device_activity','iot_device_group_rel','iot_device_model_binding','iot_device_model_history','iot_device_tag_rel','iot_telemetry_latest','iot_telemetry_minute','iot_telemetry_sample','iot_compat_ingress','iot_ingress_receipt','iot_forward_log')") or "0")
    check("表名六语言词条 >= 84", tbl_i18n >= 84, tbl_i18n)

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
