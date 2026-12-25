#!/usr/bin/env python3
"""hede_ERP Day 141 验证：设备保养计划与保养记录真实 CRUD、完成计划生成记录并推进下次保养日期。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
def psql(sql):
    b="/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    return subprocess.run([b,DB,"-At","-q","-c",sql],capture_output=True,text=True,timeout=30).stdout.strip()
def call(path,method="GET",body=None,token=None):
    h={"Content-Type":"application/json"}
    if token: h["Authorization"]="Bearer "+token
    req=urllib.request.Request(BASE+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
    try:
        with urllib.request.urlopen(req,timeout=30) as r: return r.status,json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        try: return e.code,json.loads(e.read().decode())
        except Exception: return e.code,{}
def check(n,ok,d=""):
    global P,F
    if ok: P+=1; print("  PASS ",n)
    else: F+=1; print("  FAIL ",n,str(d)[:300])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase142"})
    return r["data"]["access_token"]
admin=login("admin")
eid=0; pid=0; rid=0
def cleanup():
    if pid: psql(f"DELETE FROM eq_maintenance_record WHERE plan_id={pid}; DELETE FROM eq_maintenance_plan WHERE plan_id={pid};")
    if eid: psql(f"DELETE FROM eq_equipment WHERE equipment_id={eid};")
cleanup()
try:
    st,r=call("/api/v1/mes/eq/equipment","POST",{"equipmentName":f"D141设备{TAG}","equipmentType":"CNC"},admin)
    eid=(r.get("data") or {}).get("equipment_id",0)
    check("fixture equipment created",st==200 and eid>0,r)
    st,r=call("/api/v1/mes/eq/maintenance-plan","POST",{"planName":f"保养计划{TAG}","equipmentId":eid,"maintenanceType":"ROUTINE","cycleDays":15,"content":"润滑检查"},admin)
    plan=r.get("data") or {}; pid=plan.get("plan_id",0)
    check("create plan",st==200 and pid>0 and plan.get("status")=="ACTIVE" and plan.get("tenant_id")=="000000",r)
    check("plan defaults stored",plan.get("cycle_days")==15 and plan.get("plan_name")==f"保养计划{TAG}",plan)
    st,r=call("/api/v1/mes/eq/maintenance-plan","POST",{"equipmentId":eid},admin)
    check("create plan missing name 400",st==400,st)
    st,r=call("/api/v1/mes/eq/maintenance-plan","POST",{"planName":"缺设备"},admin)
    check("create plan missing equipment 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/maintenance-plan/{pid}",token=admin)
    check("plan detail",st==200 and r["data"]["plan_id"]==pid,r)
    st,r=call(f"/api/v1/mes/eq/maintenance-plan/list?keyword=%E4%BF%9D%E5%85%BB%E8%AE%A1%E5%88%92{TAG}&equipmentId={eid}",token=admin)
    check("plan list filter",st==200 and any(x["plan_id"]==pid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/maintenance-plan","PUT",{"planId":pid,"cycleDays":20,"responsibleName":"张工","remark":f"r{TAG}"},admin)
    check("plan update",st==200 and r["data"]["cycle_days"]==20 and r["data"]["responsible_name"]=="张工",r)
    check("plan update persisted",psql(f"SELECT cycle_days FROM eq_maintenance_plan WHERE plan_id={pid}")=="20")
    st,r=call("/api/v1/mes/eq/maintenance-plan/export","POST",{},admin)
    check("plan export",st==200 and r["data"]["total"]>=1 and r["data"]["fileName"]=="maintenance-plan.csv",r)
    # 完成计划 -> 生成记录并推进 next_date
    st,r=call(f"/api/v1/mes/eq/maintenance-plan/{pid}/complete","POST",{"executorName":"李工","content":"更换机油","durationMinutes":45},admin)
    rec=(r.get("data") or {}).get("record") or {}; rid=rec.get("record_id",0)
    check("complete plan creates record",st==200 and rid>0 and rec.get("plan_id")==pid and rec.get("equipment_id")==eid and rec.get("result")=="COMPLETED",r)
    check("complete plan advances next_date",st==200 and (r["data"].get("plan") or {}).get("next_date") is not None,r)
    check("record persisted",psql(f"SELECT executor_name FROM eq_maintenance_record WHERE record_id={rid}")=="李工")
    st,r=call("/api/v1/mes/eq/maintenance-plan/99999999/complete","POST",{},admin)
    check("complete missing plan 404",st==404,st)
    # 记录接口
    st,r=call(f"/api/v1/mes/eq/maintenance-record/{rid}",token=admin)
    check("record detail",st==200 and r["data"]["record_id"]==rid,r)
    st,r=call(f"/api/v1/mes/eq/maintenance-record/list?planId={pid}",token=admin)
    check("record list filter",st==200 and any(x["record_id"]==rid for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/eq/maintenance-record/equipment/{eid}",token=admin)
    check("record by equipment",st==200 and r["data"]["total"]>=1,r)
    st,r=call("/api/v1/mes/eq/maintenance-record","POST",{"equipmentId":eid,"maintenanceType":"ROUTINE","content":"临时检查","durationMinutes":10},admin)
    rid2=(r.get("data") or {}).get("record_id",0)
    check("create record defaults executor/result",st==200 and rid2>0 and r["data"].get("executor_name")=="admin" and r["data"].get("result")=="COMPLETED",r)
    st,r=call("/api/v1/mes/eq/maintenance-record","POST",{"content":"缺设备"},admin)
    check("create record missing equipment 400",st==400,st)
    st,r=call("/api/v1/mes/eq/maintenance-record/export","POST",{},admin)
    check("record export",st==200 and r["data"]["total"]>=2,r)
    st,r=call(f"/api/v1/mes/eq/maintenance-record/{rid2}","DELETE",token=admin)
    check("delete record soft",st==200 and psql(f"SELECT del_flag FROM eq_maintenance_record WHERE record_id={rid2}")=="1",r)
    st,r=call(f"/api/v1/mes/eq/maintenance-record/{rid2}",token=admin)
    check("deleted record 404",st==404,st)
    st,r=call(f"/api/v1/mes/eq/maintenance-plan/{pid}","DELETE",token=admin)
    check("delete plan soft",st==200 and psql(f"SELECT del_flag FROM eq_maintenance_plan WHERE plan_id={pid}")=="1",r)
finally:
    cleanup()
print(f"PHASE142 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)