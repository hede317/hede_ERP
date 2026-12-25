#!/usr/bin/env python3
"""hede_ERP Day 142 验证：设备巡检路线/任务/记录真实 CRUD、完成任务与批量记录。"""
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase143"})
    return r["data"]["access_token"]
admin=login("admin")
eid=0; rid=0; tid=0; recs=[]
def cleanup():
    if eid: psql(f"DELETE FROM eq_patrol_record WHERE equipment_id={eid}; DELETE FROM eq_equipment WHERE equipment_id={eid};")
    if rid: psql(f"DELETE FROM eq_patrol_task WHERE route_id={rid}; DELETE FROM eq_patrol_route WHERE route_id={rid};")
cleanup()
try:
    st,r=call("/api/v1/mes/eq/equipment","POST",{"equipmentName":f"D142设备{TAG}","equipmentType":"PUMP"},admin)
    eid=(r.get("data") or {}).get("equipment_id",0)
    check("fixture equipment",st==200 and eid>0,r)
    st,r=call("/api/v1/mes/eq/patrol/route","POST",{"routeName":f"巡检路线{TAG}","description":"日常点检","equipmentIds":str(eid),"checkItems":"温度,压力"},admin)
    route=r.get("data") or {}; rid=route.get("route_id",0)
    check("create route",st==200 and rid>0 and route.get("status")=="ACTIVE",r)
    st,r=call("/api/v1/mes/eq/patrol/route","POST",{"description":"缺名称"},admin)
    check("create route missing name 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/patrol/route/{rid}",token=admin)
    check("route detail",st==200 and r["data"]["route_name"]==f"巡检路线{TAG}",r)
    st,r=call(f"/api/v1/mes/eq/patrol/route/list?keyword=%E5%B7%A1%E6%A3%80%E8%B7%AF%E7%BA%BF{TAG}",token=admin)
    check("route list filter",st==200 and any(x["route_id"]==rid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/patrol/route/listAll",token=admin)
    check("route listAll",st==200 and any(x["route_id"]==rid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/patrol/route","PUT",{"routeId":rid,"frequency":"DAILY"},admin)
    check("route update",st==200 and r["data"]["frequency"]=="DAILY",r)
    st,r=call("/api/v1/mes/eq/patrol/task","POST",{"routeId":rid,"planDate":"2026-12-25","assignedToName":"巡检员甲"},admin)
    task=r.get("data") or {}; tid=task.get("task_id",0)
    check("create task derives route name",st==200 and tid>0 and task.get("route_name")==f"巡检路线{TAG}" and task.get("status")=="PENDING",r)
    st,r=call("/api/v1/mes/eq/patrol/task","POST",{"planDate":"2026-12-25"},admin)
    check("create task missing route 400",st==400,st)
    st,r=call("/api/v1/mes/eq/patrol/task","POST",{"routeId":rid},admin)
    check("create task defaults planDate today",st==200 and r["data"].get("plan_date") is not None,r)
    extra_tid=(r.get("data") or {}).get("task_id",0)
    st,r=call(f"/api/v1/mes/eq/patrol/task/list?routeId={rid}&status=PENDING",token=admin)
    check("task list filter",st==200 and any(x["task_id"]==tid for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/eq/patrol/task/{tid}",token=admin)
    check("task detail",st==200 and r["data"]["task_id"]==tid,r)
    st,r=call(f"/api/v1/mes/eq/patrol/task/complete/{tid}","PUT",{"remark":"已完成巡检"},admin)
    check("complete task",st==200 and r["data"]["status"]=="COMPLETED" and r["data"].get("actual_date") is not None,r)
    st,r=call(f"/api/v1/mes/eq/patrol/task/complete/{tid}","PUT",{},admin)
    check("complete task idempotent",st==200 and r["data"]["status"]=="COMPLETED",r)
    st,r=call(f"/api/v1/mes/eq/patrol/task/complete/99999999","PUT",{},admin)
    check("complete missing task 404",st==404,st)
    st,r=call("/api/v1/mes/eq/patrol/task","PUT",{"taskId":extra_tid,"status":"CANCELLED"},admin)
    check("task update",st==200 and r["data"]["status"]=="CANCELLED",r)
    # 巡检记录
    st,r=call("/api/v1/mes/eq/patrol/record","POST",{"taskId":tid,"routeId":rid,"equipmentId":eid,"checkItem":"温度","actualValue":"42","result":"NORMAL"},admin)
    rec=r.get("data") or {}; recid=rec.get("record_id",0)
    check("create record auto fills equipment/executor",st==200 and recid>0 and rec.get("equipment_name")==f"D142设备{TAG}" and rec.get("executor_name")=="admin" and rec.get("execute_time"),r)
    st,r=call("/api/v1/mes/eq/patrol/record/batch","POST",{"records":[{"taskId":tid,"routeId":rid,"equipmentId":eid,"checkItem":"压力","actualValue":"1.2","result":"NORMAL"},{"taskId":tid,"routeId":rid,"equipmentId":eid,"checkItem":"振动","actualValue":"0.3","result":"ABNORMAL"}]},admin)
    check("batch create records",st==200 and r["data"].get("saved")==2 and len(r["data"].get("items",[]))==2,r)
    batch_ids=[x["record_id"] for x in r["data"]["items"]]
    st,r=call("/api/v1/mes/eq/patrol/record/batch","POST",{"records":[]},admin)
    check("batch empty 400",st==400,st)
    st,r=call("/api/v1/mes/eq/patrol/record","POST",{"checkItem":"缺设备"},admin)
    check("create record missing equipment 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/patrol/record/task/{tid}",token=admin)
    check("records by task",st==200 and r["data"]["total"]>=3,r)
    st,r=call(f"/api/v1/mes/eq/patrol/record/list?equipmentId={eid}&result=NORMAL",token=admin)
    check("record list filter",st==200 and any(x["record_id"]==recid for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/eq/patrol/record/{recid}",token=admin)
    check("record detail",st==200 and r["data"]["record_id"]==recid,r)
    st,r=call("/api/v1/mes/eq/patrol/record/export","POST",{},admin)
    check("record export",st==200 and r["data"]["total"]>=3,r)
    st,r=call(f"/api/v1/mes/eq/patrol/record/{batch_ids[0]}","DELETE",token=admin)
    check("delete record soft",st==200 and psql(f"SELECT del_flag FROM eq_patrol_record WHERE record_id={batch_ids[0]}")=="1",r)
    st,r=call(f"/api/v1/mes/eq/patrol/record/{batch_ids[0]}",token=admin)
    check("deleted record 404",st==404,st)
    st,r=call(f"/api/v1/mes/eq/patrol/task/{extra_tid}","DELETE",token=admin)
    check("delete task soft",st==200 and psql(f"SELECT del_flag FROM eq_patrol_task WHERE task_id={extra_tid}")=="1",r)
    st,r=call(f"/api/v1/mes/eq/patrol/route/{rid}","DELETE",token=admin)
    check("delete route soft",st==200 and psql(f"SELECT del_flag FROM eq_patrol_route WHERE route_id={rid}")=="1",r)
finally:
    cleanup()
print(f"PHASE143 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)