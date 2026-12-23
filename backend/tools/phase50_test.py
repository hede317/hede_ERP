#!/usr/bin/env python3
"""hede_ERP Day 50 回归：erp/sch 排班考勤前端菜单与接口。
覆盖：035 迁移菜单/权限/六语言词条、9 个列表接口、teamSchedule week_day 搜索修复、班次与计划 CRUD。
用法：python3 backend/tools/phase50_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
P = 0
F = 0
SUF = str(int(time.time()) % 1000000)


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
    _, r = call("/auth/login", "POST", {"tenantId": TENANT, "username": "admin", "password": "admin123", "code": d.get("debugCode"), "uuid": d.get("uuid")})
    return (r.get("data") or {}).get("access_token", "")


def main():
    tok = login()
    check("admin 登录", bool(tok))
    check("035 目录菜单存在", psql("SELECT count(*) FROM sys_menu WHERE menu_id=1200 AND menu_type='M'") == "1")
    check("035 页面菜单 9 个", psql("SELECT count(*) FROM sys_menu WHERE parent_id=1200 AND menu_type='C'") == "9")
    btn = int(psql("SELECT count(*) FROM sys_menu WHERE menu_type='F' AND menu_id>=1210 AND menu_id<1280") or "0")
    check("035 按钮权限已生成", btn >= 40, btn)
    i18n = int(psql("SELECT count(*) FROM sys_i18n_entry WHERE namespace='menu' AND entity_key IN ('1200','1201','1202','1203','1204','1205','1206','1207','1208','1209')") or "0")
    check("六语言菜单词条 >= 60", i18n >= 60, i18n)

    lists = [
        "/api/v1/erp/sch/plan/list", "/api/v1/erp/sch/employeeSchedule/list", "/api/v1/erp/sch/attendance/list",
        "/api/v1/erp/sch/shift/list", "/api/v1/erp/sch/team/list", "/api/v1/erp/sch/holiday/list",
        "/api/v1/erp/sch/punchRule/list", "/api/v1/erp/sch/apply/list", "/api/v1/erp/sch/worker/list",
        "/api/v1/erp/sch/teamSchedule/list", "/api/v1/erp/sch/planteam/list",
    ]
    for path in lists:
        st, d = call(path, token=tok)
        check("列表 200 " + path.split("/sch/")[1], st == 200 and d.get("code") in (0, None, 200), (st, str(d)[:160]))

    # teamSchedule week_day 是 bigint，旧搜索 SQL 用 ILIKE 会 500
    st, d = call("/api/v1/erp/sch/teamSchedule/list?keyword=1", token=tok)
    check("teamSchedule 数字 week_day 搜索 200", st == 200, (st, str(d)[:200]))
    st, d = call("/api/v1/erp/sch/teamSchedule/list?keyword=Mon", token=tok)
    check("teamSchedule 文本搜索 200", st == 200, (st, str(d)[:200]))

    # 班次 CRUD
    code = "T50S" + SUF
    st, r = call("/api/v1/erp/sch/shift", "POST", {"shift_code": code, "shift_name": "Phase50班次", "start_time": "08:00", "end_time": "17:00", "work_hours": 8}, tok)
    check("班次新增", st == 200 and r.get("code") in (0, None, 200), (st, str(r)[:200]))
    st, r = call("/api/v1/erp/sch/shift/list?keyword=" + code, token=tok)
    items = ((r.get("data") or {}).get("items") or []) if isinstance(r.get("data"), dict) else []
    check("班次列表可查到", st == 200 and len(items) >= 1, str(r)[:200])
    if items:
        sid = items[0].get("shift_id")
        st, r = call("/api/v1/erp/sch/shift", "PUT", {"shift_id": sid, "shift_code": code, "shift_name": "Phase50班次-改", "work_hours": 7.5}, tok)
        check("班次编辑", st == 200 and r.get("code") in (0, None, 200), (st, str(r)[:200]))
        st, r = call("/api/v1/erp/sch/shift/" + str(sid), "DELETE", token=tok)
        check("班次删除", st == 200 and r.get("code") in (0, None, 200), (st, str(r)[:200]))
        st, r = call("/api/v1/erp/sch/shift/list?keyword=" + code, token=tok)
        items2 = ((r.get("data") or {}).get("items") or []) if isinstance(r.get("data"), dict) else []
        check("班次删除后列表为空", len(items2) == 0, len(items2))

    # 排班计划 CRUD
    pcode = "T50P" + SUF
    st, r = call("/api/v1/erp/sch/plan", "POST", {"plan_code": pcode, "plan_name": "Phase50计划", "start_date": "2026-12-24", "end_date": "2026-12-31", "period_type": "WEEK"}, tok)
    check("计划新增", st == 200 and r.get("code") in (0, None, 200), (st, str(r)[:200]))
    st, r = call("/api/v1/erp/sch/plan/list?keyword=" + pcode, token=tok)
    items = ((r.get("data") or {}).get("items") or []) if isinstance(r.get("data"), dict) else []
    check("计划列表可查到", st == 200 and len(items) >= 1, str(r)[:200])
    if items:
        pid = items[0].get("plan_id")
        st, r = call("/api/v1/erp/sch/plan", "PUT", {"plan_id": pid, "plan_code": pcode, "plan_name": "Phase50计划-改", "start_date": "2026-12-24", "end_date": "2026-12-31", "period_type": "WEEK"}, tok)
        check("计划编辑", st == 200 and r.get("code") in (0, None, 200), (st, str(r)[:200]))
        st, r = call("/api/v1/erp/sch/plan/" + str(pid), "DELETE", token=tok)
        check("计划删除", st == 200 and r.get("code") in (0, None, 200), (st, str(r)[:200]))

    # 清理硬删除夹具（软删除会保留唯一键占用）
    psql("DELETE FROM sch_shift WHERE shift_code LIKE 'T50S%'; DELETE FROM sch_plan WHERE plan_code LIKE 'T50P%';")
    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
