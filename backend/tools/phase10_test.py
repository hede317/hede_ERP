#!/usr/bin/env python3
"""hede_ERP Day 5（Wave 2 扩展）接口验证：排程计划 / MES 派工 + 权限、菜单、六语言与性能索引。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~015，已导入迁移数据）。
用法：python3 backend/tools/phase10_test.py
"""
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "clean_test_fixtures.py")], stdout=subprocess.DEVNULL, check=False)
P = 0
F = 0


def call(path, method="GET", body=None, token=None, lang=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:240])


def login(u):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": "000000", "username": u, "password": "admin123", "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return r["data"]["access_token"]


def err(r):
    return r.get("error") or r.get("msg") or ""


admin = login("admin")
keeper = login("keeper")
finance = login("finance")
buyer = login("buyer")

# ---- 排程计划 ----
print("== 排程计划 ==")
sbody = {"planName": "T10装配排程", "workshopName": "装配车间", "startDate": "2026-12-18", "horizonDays": "7", "strategy": "ORDER_DATE",
         "woCount": "5", "taskCount": "12", "totalHours": "48", "remark": "T10"}
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", sbody, token=keeper)
d = r.get("data") or {}
sid = d.get("plan_id")
check("schedule plan create (keeper) SP no DRAFT", st == 200 and str(d.get("plan_no", "")).startswith("SP") and d.get("status") == "DRAFT", r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{sid}", "PUT", {**sbody, "planName": "T10装配排程改"}, token=keeper)
check("schedule plan update draft", st == 200 and (r.get("data") or {}).get("plan_name") == "T10装配排程改", err(r))
st, r = call("/api/v1/erp/prd/schedule-plans?page=1&pageSize=10&keyword=T10%E8%A3%85%E9%85%8D", token=keeper)
check("schedule list keyword finds it", st == 200 and (r.get("data") or {}).get("total") == 1, (r.get("data") or {}).get("total"))
st, r = call(f"/api/v1/erp/prd/schedule-plans/{sid}/actions/confirm", "POST", token=keeper)
check("schedule confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{sid}/actions/release", "POST", token=keeper)
check("schedule release -> RELEASED", st == 200 and (r.get("data") or {}).get("status") == "RELEASED", r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{sid}", "PUT", sbody, token=keeper)
check("schedule update RELEASED rejected", st == 400, st)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{sid}/actions/cancel", "POST", token=keeper)
check("schedule cancel RELEASED rejected", st == 400, st)
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", sbody, token=keeper)
s2 = (r.get("data") or {}).get("plan_id")
st, r = call(f"/api/v1/erp/prd/schedule-plans/{s2}/actions/cancel", "POST", token=keeper)
check("schedule cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", sbody, token=keeper)
s3 = (r.get("data") or {}).get("plan_id")
st, r = call(f"/api/v1/erp/prd/schedule-plans/{s3}", "DELETE", token=keeper)
st2, _ = call(f"/api/v1/erp/prd/schedule-plans/{s3}", "GET", token=keeper)
check("schedule delete draft then get 404", st == 200 and st2 == 404, (st, st2))
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", {"planName": ""}, token=keeper, lang="en")
check("schedule missing name rejected (en localized)", st == 400 and "required" in err(r).lower(), err(r))
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", sbody, token=finance)
check("finance (no prd: perms) create schedule 403", st == 403, st)

# ---- MES 派工 ----
print("== MES 派工 ==")
dbody = {"mesWoId": "10", "processId": "20", "woNo": "T10-WO-1", "processCode": "OP10", "processName": "装配", "workcenterCode": "WC-01",
         "operatorName": "张三", "plannedQty": "10", "goodQty": "0", "scrapQty": "0", "remark": "T10派工"}
st, r = call("/api/v1/erp/mes/dispatches", "POST", dbody, token=keeper)
d = r.get("data") or {}
did = d.get("dispatch_id")
check("dispatch create (keeper) PD no PENDING", st == 200 and str(d.get("dispatch_no", "")).startswith("PD") and d.get("dispatch_status") == "PENDING", r)
st, r = call(f"/api/v1/erp/mes/dispatches/{did}", "PUT", {**dbody, "operatorName": "李四", "plannedQty": "12"}, token=keeper)
check("dispatch update draft (operator/qty)", st == 200 and (r.get("data") or {}).get("operator_name") == "李四", err(r))
st, r = call(f"/api/v1/erp/mes/dispatches/{did}/actions/start", "POST", token=keeper)
d = r.get("data") or {}
check("dispatch start -> IN_PROGRESS with actual_start_time", st == 200 and d.get("dispatch_status") == "IN_PROGRESS" and bool(d.get("actual_start_time")), r)
st, r = call(f"/api/v1/erp/mes/dispatches/{did}/actions/start", "POST", token=keeper)
check("dispatch start again rejected", st == 400, st)
st, r = call(f"/api/v1/erp/mes/dispatches/{did}", "PUT", dbody, token=keeper)
check("dispatch update IN_PROGRESS rejected (locked)", st == 400 and err(r), err(r))
st, r = call(f"/api/v1/erp/mes/dispatches/{did}/actions/complete", "POST", token=keeper)
d = r.get("data") or {}
check("dispatch complete -> COMPLETED with actual_end_time", st == 200 and d.get("dispatch_status") == "COMPLETED" and bool(d.get("actual_end_time")), r)
st, r = call(f"/api/v1/erp/mes/dispatches/{did}/actions/cancel", "POST", token=keeper)
check("dispatch cancel COMPLETED rejected", st == 400, st)
st, r = call("/api/v1/erp/mes/dispatches", "POST", dbody, token=keeper)
d2 = (r.get("data") or {}).get("dispatch_id")
st, r = call(f"/api/v1/erp/mes/dispatches/{d2}/actions/cancel", "POST", token=keeper)
check("dispatch cancel PENDING -> CANCELLED", st == 200 and (r.get("data") or {}).get("dispatch_status") == "CANCELLED", r)
st, r = call("/api/v1/erp/mes/dispatches", "POST", dbody, token=keeper)
d3 = (r.get("data") or {}).get("dispatch_id")
st, r = call(f"/api/v1/erp/mes/dispatches/{d3}", "DELETE", token=keeper)
check("dispatch delete PENDING 200", st == 200, st)
st, r = call("/api/v1/erp/mes/dispatches", "POST", {"plannedQty": "1"}, token=keeper)
check("dispatch missing mesWoId/processId rejected", st == 400, st)
st, r = call("/api/v1/erp/mes/dispatches", "POST", dbody, token=buyer)
check("buyer create dispatch 403", st == 403, st)
st, r = call("/api/v1/erp/mes/dispatches?page=1&pageSize=10&keyword=WC-01", token=keeper)
check("dispatch list keyword workcenter finds rows", st == 200 and (r.get("data") or {}).get("total", 0) >= 1, (r.get("data") or {}).get("total"))

# ---- 菜单、权限、六语言、索引 ----
print("== 菜单、权限、六语言 ==")
st, rk = call("/getRouters", token=keeper, lang="zh")
ktxt = json.dumps(rk.get("data"), ensure_ascii=False)
check("keeper routers include 排程计划 / MES 派工", "排程计划" in ktxt and "MES 派工" in ktxt, ktxt[:100])
st, rf = call("/getRouters", token=finance, lang="zh")
ftxt = json.dumps(rf.get("data"), ensure_ascii=False)
check("finance routers exclude 排程计划 & MES 派工", "排程计划" not in ftxt and "MES 派工" not in ftxt, ftxt[:80])
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
atxt = json.dumps(data, ensure_ascii=False)
check("routers localized (Schedule Plans / MES Dispatch)", "Schedule Plans" in atxt and "MES Dispatch" in atxt, atxt[:100])
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column>=293", ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293, {k: v.get("keys") for k, v in ns.items()})
st, entries = call("/api/v1/i18n/entries?namespace=status&locale=ur-PK")
val = (entries.get("data") or {}).get("entries", {}).get("dispatch.IN_PROGRESS")
check("status dict dispatch.IN_PROGRESS localized in ur", bool(val) and val != "dispatch.IN_PROGRESS", val)
st, r = call("/api/v1/modules", token=keeper)
check("modules endpoint ok", st == 200, st)

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
