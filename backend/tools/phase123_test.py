#!/usr/bin/env python3
"""hede_ERP Day 122 深化验证：排程/考勤、质检、设备点检、MES 安灯按钮权限后端强制补漏。
覆盖：仅授予列表权限时写请求 403；按权限点授予按钮后写请求不再 403；IQC judge 需 pass/fail 而非 edit；
无独立按钮的 IPQC/OQC/点检/安灯分别落到 IQC/设备/派工既有按钮；列表读取保持 200；角色授权清理。
用法：python3 backend/tools/phase123_test.py
"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P=F=0; ROLE=2
LISTS=[751,752,753,754,755,756,757,758,760,761,762,763,764,765,761,829,1201,1202,1203,1204,1205,1206,1207,1208,1209]
BUTTONS=[796,797,798,799,800,801,802,803,832,833,834,1210,1211,1212,1213,1214,1215,1216,1217,1218,1219,1220,1221,1222,1223,1224,1225,1226,1227,1228,1229,1230,1231,1232,1233,1234,1235,1236,1237,1238,1239,1240,1241,1242,1243,1244,1245,1246,1247,1248,1249,1250,1251,1252,1253,766,767,768,769,770,771,804]
TARGETS=sorted(set(LISTS+BUTTONS))


def psql(sql):
    b="/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    return subprocess.run([b,DB,"-At","-q","-c",sql],capture_output=True,text=True,timeout=30).stdout.strip()
def call(path, method="GET", body=None, token=None):
    h={"Content-Type":"application/json"}
    if token: h["Authorization"]="Bearer "+token
    req=urllib.request.Request(BASE+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
    try:
        with urllib.request.urlopen(req,timeout=30) as r:
            t=r.read().decode("utf-8","replace")
            try: return r.status,json.loads(t)
            except Exception: return r.status,{"raw":t[:200]}
    except urllib.error.HTTPError as e:
        t=e.read().decode("utf-8","replace")
        try: return e.code,json.loads(t)
        except Exception: return e.code,{"error":t[:200]}
def check(n,ok,d=""):
    global P,F
    if ok: P+=1; print("  PASS ",n)
    else: F+=1; print("  FAIL ",n,str(d)[:400])
def login(u,p="admin123"):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase123-test"})
    return ((r or {}).get("data") or {}).get("access_token")
def grant(ids):
    for m in ids: psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE},{m}) ON CONFLICT DO NOTHING")
def revoke(ids):
    for m in ids: psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE} AND menu_id={m};")

pre=set(int(x) for x in psql(f"SELECT menu_id FROM sys_role_menu WHERE role_id={ROLE} AND menu_id IN ({','.join(map(str,TARGETS))});").split() if x.strip())
def cleanup_menus():
    revoke(TARGETS)
    for m in pre: psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE},{m}) ON CONFLICT DO NOTHING")
cleanup_menus()
grant(LISTS)
admin=login("admin"); buyer=login("buyer")
check("admin & buyer login",bool(admin) and bool(buyer))

try:
    # 1) 列表读取保持可用
    list_paths=[
      "/api/v1/erp/sch/plan/list","/api/v1/erp/sch/employeeSchedule/list","/api/v1/erp/sch/attendance/list",
      "/api/v1/erp/sch/shift/list","/api/v1/erp/sch/team/list","/api/v1/erp/sch/holiday/list",
      "/api/v1/erp/sch/punchRule/list","/api/v1/erp/sch/apply/list","/api/v1/erp/sch/worker/list",
      "/api/v1/erp/sch/teamSchedule/list","/api/v1/erp/sch/planteam/list",
      "/api/v1/erp/qc/iqcs","/api/v1/erp/qc/ipqc","/api/v1/erp/qc/oqc","/api/v1/erp/qc/sampling-plans",
      "/api/v1/erp/eq/equipments","/api/v1/erp/eq/inspections","/api/v1/erp/mes/dispatches","/api/v1/erp/mes/andon",
    ]
    for p in list_paths:
        st,_=call(p,token=buyer)
        check(f"list-only read 200 {p.replace('/api/v1/erp/','')}",st==200,st)

    # 2) 仅列表权限时写请求全部 403
    writes=[
      ("POST","/api/v1/erp/sch/plan",{}),("PUT","/api/v1/erp/sch/plan",{}),("DELETE","/api/v1/erp/sch/plan/9931",None),
      ("POST","/api/v1/erp/sch/plan/9931/publish",{}),("POST","/api/v1/erp/sch/plan/9931/close",{}),
      ("POST","/api/v1/erp/sch/plan/9931/preview",{}),("PUT","/api/v1/erp/sch/plan/9931/matrix",{}),
      ("POST","/api/v1/erp/sch/plan/9931/freeze-future",{}),
      ("POST","/api/v1/erp/sch/employeeSchedule",{}),("PUT","/api/v1/erp/sch/employeeSchedule",{}),
      ("DELETE","/api/v1/erp/sch/employeeSchedule/9931",None),("POST","/api/v1/erp/sch/employeeSchedule/generate",{}),
      ("POST","/api/v1/erp/sch/attendance",{}),("PUT","/api/v1/erp/sch/attendance",{}),
      ("DELETE","/api/v1/erp/sch/attendance/9931",None),("PUT","/api/v1/erp/sch/attendance/9931/face/mark-pass",{}),
      ("PUT","/api/v1/erp/sch/attendance/9931/face/mark-proxy",{}),
      ("POST","/api/v1/erp/sch/shift",{}),("PUT","/api/v1/erp/sch/shift",{}),("DELETE","/api/v1/erp/sch/shift/9931",None),
      ("POST","/api/v1/erp/sch/team",{}),("PUT","/api/v1/erp/sch/team",{}),("DELETE","/api/v1/erp/sch/team/9931",None),
      ("POST","/api/v1/erp/sch/holiday",{}),("PUT","/api/v1/erp/sch/holiday",{}),("DELETE","/api/v1/erp/sch/holiday/9931",None),
      ("POST","/api/v1/erp/sch/holiday/batch",{}),("POST","/api/v1/erp/sch/holiday/batch-preview",{}),
      ("POST","/api/v1/erp/sch/punchRule",{}),("PUT","/api/v1/erp/sch/punchRule",{}),("DELETE","/api/v1/erp/sch/punchRule/9931",None),
      ("POST","/api/v1/erp/sch/punchRule/preview",{}),
      ("POST","/api/v1/erp/sch/worker",{}),("PUT","/api/v1/erp/sch/worker",{}),("DELETE","/api/v1/erp/sch/worker/9931",None),
      ("POST","/api/v1/erp/sch/worker/9931/certificates",{}),
      ("POST","/api/v1/erp/sch/apply/leave",{}),("POST","/api/v1/erp/sch/apply/outdoor",{}),
      ("POST","/api/v1/erp/sch/apply/supplement",{}),("POST","/api/v1/erp/sch/apply/leave/9931/retry",{}),
      ("POST","/api/v1/erp/sch/teamSchedule",{}),("PUT","/api/v1/erp/sch/teamSchedule",{}),
      ("DELETE","/api/v1/erp/sch/teamSchedule/9931",None),
      ("POST","/api/v1/erp/sch/planteam",{}),("PUT","/api/v1/erp/sch/planteam",{}),
      ("DELETE","/api/v1/erp/sch/planteam/9931",None),
      ("POST","/api/v1/erp/qc/ipqc",{}),("PUT","/api/v1/erp/qc/ipqc/9931",{}),("DELETE","/api/v1/erp/qc/ipqc/9931",None),
      ("POST","/api/v1/erp/qc/ipqc/9931/judge",{}),("POST","/api/v1/erp/qc/ipqc/9931/actions/start",{}),
      ("POST","/api/v1/erp/qc/oqc",{}),("PUT","/api/v1/erp/qc/oqc/9931",{}),("DELETE","/api/v1/erp/qc/oqc/9931",None),
      ("POST","/api/v1/erp/qc/oqc/9931/judge",{}),("POST","/api/v1/erp/qc/oqc/9931/actions/start",{}),
      ("POST","/api/v1/erp/qc/sampling-plans",{}),("PUT","/api/v1/erp/qc/sampling-plans/9931",{}),
      ("DELETE","/api/v1/erp/qc/sampling-plans/9931",None),
      ("POST","/api/v1/erp/qc/iqcs/9931/judge",{}),
      ("POST","/api/v1/erp/eq/equipments",{}),("PUT","/api/v1/erp/eq/equipments/9931",{}),
      ("DELETE","/api/v1/erp/eq/equipments/9931",None),("POST","/api/v1/erp/eq/equipments/9931/actions/start",{}),
      ("POST","/api/v1/erp/eq/inspections",{}),("POST","/api/v1/erp/eq/inspections/auto-generate",{}),
      ("PUT","/api/v1/erp/eq/inspections/9931",{}),("DELETE","/api/v1/erp/eq/inspections/9931",None),
      ("POST","/api/v1/erp/eq/inspections/9931/actions/complete",{}),
      ("POST","/api/v1/erp/mes/dispatches",{}),("PUT","/api/v1/erp/mes/dispatches/9931",{}),
      ("DELETE","/api/v1/erp/mes/dispatches/9931",None),("POST","/api/v1/erp/mes/dispatches/9931/actions/start",{}),
      ("POST","/api/v1/erp/mes/andon",{}),("PUT","/api/v1/erp/mes/andon/9931",{}),
      ("DELETE","/api/v1/erp/mes/andon/9931",None),("POST","/api/v1/erp/mes/andon/9931/actions/handle",{}),
    ]
    for method,p,b in writes:
        st,_=call(p,method,b,token=buyer)
        check(f"list-only write 403 {method} {p.replace('/api/v1/erp/','')}",st==403,st)

    # 3) IQC judge 必须是 pass/fail，仅 edit 仍 403
    grant([797]); st,_=call("/api/v1/erp/qc/iqcs/9931/judge","POST",{"result":"PASS"},token=buyer)
    check("iqc judge edit-only 403",st==403,st)
    grant([799]); st,_=call("/api/v1/erp/qc/iqcs/9931/judge","POST",{"result":"PASS"},token=buyer)
    check("iqc judge pass button not 403",st!=403 and st<500,st)

    # 4) 授予按钮后请求不再被权限拦截
    grant([1210,1211,1212,1213,1214,1215,1216,1217,1218,1219,1220,1221,1222,1223,1224,1225,1226,1227,1228,1229,1230,1231,1232,1233,1234,1235,1236,1237,1238,1239,1240,1241,1242,1243,1244,1245,1246,1247,1248,1249,1250,1251,1252,1253])
    pos_sch=[
      ("DELETE","/api/v1/erp/sch/plan/9931",None),("POST","/api/v1/erp/sch/plan/9931/close",{}),
      ("POST","/api/v1/erp/sch/plan/9931/preview",{}),("PUT","/api/v1/erp/sch/plan/9931/matrix",{}),
      ("PUT","/api/v1/erp/sch/employeeSchedule/9931",{}),("DELETE","/api/v1/erp/sch/employeeSchedule/9931",None),
      ("PUT","/api/v1/erp/sch/attendance/9931/face/mark-pass",{}),("DELETE","/api/v1/erp/sch/shift/9931",None),
      ("DELETE","/api/v1/erp/sch/team/9931",None),("PUT","/api/v1/erp/sch/holiday/9931",{}),
      ("POST","/api/v1/erp/sch/holiday/batch-preview",{}),("PUT","/api/v1/erp/sch/punchRule/9931",{}),
      ("DELETE","/api/v1/erp/sch/worker/9931",None),("POST","/api/v1/erp/sch/apply/leave/9931/retry",{}),
      ("DELETE","/api/v1/erp/sch/teamSchedule/9931",None),("DELETE","/api/v1/erp/sch/planteam/9931",None),
    ]
    for method,p,b in pos_sch:
        st,_=call(p,method,b,token=buyer)
        check(f"button granted not 403 {method} {p.replace('/api/v1/erp/','')}",st!=403 and st<500,st)

    grant([832,833,834])
    for method,p,b in [("PUT","/api/v1/erp/qc/sampling-plans/9931",{}),("DELETE","/api/v1/erp/qc/sampling-plans/9931",None)]:
        st,_=call(p,method,b,token=buyer)
        check(f"sampling button granted not 403 {method}",st!=403 and st<500,st)

    grant([796,797,798,800])
    for method,p,b in [("POST","/api/v1/erp/qc/ipqc",{}),("PUT","/api/v1/erp/qc/ipqc/9931",{}),
                       ("DELETE","/api/v1/erp/qc/ipqc/9931",None),("POST","/api/v1/erp/qc/ipqc/9931/judge",{}),
                       ("POST","/api/v1/erp/qc/ipqc/9931/actions/start",{})]:
        st,_=call(p,method,b,token=buyer)
        check(f"ipqc button granted not 403 {method}",st!=403 and st<500,st)

    for method,p,b in [("POST","/api/v1/erp/qc/oqc",{}),("PUT","/api/v1/erp/qc/oqc/9931",{}),
                       ("DELETE","/api/v1/erp/qc/oqc/9931",None),("POST","/api/v1/erp/qc/oqc/9931/judge",{}),
                       ("POST","/api/v1/erp/qc/oqc/9931/actions/start",{})]:
        st,_=call(p,method,b,token=buyer)
        check(f"oqc button granted not 403 {method}",st!=403 and st<500,st)

    grant([801,802,803])
    for method,p,b in [("PUT","/api/v1/erp/eq/equipments/9931",{}),("DELETE","/api/v1/erp/eq/equipments/9931",None)]:
        st,_=call(p,method,b,token=buyer)
        check(f"equipment button granted not 403 {method}",st!=403 and st<500,st)

    for method,p,b in [("POST","/api/v1/erp/eq/inspections",{}),("PUT","/api/v1/erp/eq/inspections/9931",{}),
                       ("DELETE","/api/v1/erp/eq/inspections/9931",None)]:
        st,_=call(p,method,b,token=buyer)
        check(f"inspection button granted not 403 {method}",st!=403 and st<500,st)

    grant([766,767,768,769,770,771])
    for method,p,b in [("PUT","/api/v1/erp/mes/dispatches/9931",{}),("DELETE","/api/v1/erp/mes/dispatches/9931",None),
                       ("POST","/api/v1/erp/mes/dispatches/9931/actions/start",{})]:
        st,_=call(p,method,b,token=buyer)
        check(f"dispatch button granted not 403 {method}",st!=403 and st<500,st)

    for method,p,b in [("POST","/api/v1/erp/mes/andon",{}),("PUT","/api/v1/erp/mes/andon/9931",{}),
                       ("DELETE","/api/v1/erp/mes/andon/9931",None),("POST","/api/v1/erp/mes/andon/9931/actions/handle",{})]:
        st,_=call(p,method,b,token=buyer)
        check(f"andon button granted not 403 {method}",st!=403 and st<500,st)
finally:
    cleanup_menus()
print(f"PHASE123 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
