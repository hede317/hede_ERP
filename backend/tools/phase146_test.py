#!/usr/bin/env python3
"""hede_ERP Day 145 验证：设备 OEE 聚合、分析视图与 v2 班次/运行事实。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
EQ1=9901451; EQ2=9901452; SHIFT=9901451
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase146"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"DELETE FROM eq_oee_runtime_fact WHERE shift_id={SHIFT}; DELETE FROM eq_oee_shift_fact WHERE equipment_id IN ({EQ1},{EQ2}); DELETE FROM eq_oee_record WHERE equipment_id IN ({EQ1},{EQ2});")
cleanup()
try:
    st,r=call("/api/v1/mes/eq/oee/aggregate","POST",{"plannedMinutes":480},admin)
    check("aggregate missing equipmentId 400",st==400,st)
    st,r=call("/api/v1/mes/eq/oee/aggregate","POST",{"equipmentId":EQ1,"plannedMinutes":0},admin)
    check("aggregate zero planned 400",st==400,st)
    st,r=call("/api/v1/mes/eq/oee/aggregate","POST",{"equipmentId":EQ1,"equipmentCode":f"EQ-{EQ1}","equipmentName":f"冲压机{TAG}","equipmentType":"PRESS","workcenterId":11,"statDate":"2026-12-20","plannedMinutes":480,"downtimeMinutes":48,"maintenanceMinutes":0,"faultCount":2,"performanceRate":0.9,"qualityRate":0.95,"remark":"首日"},admin)
    d=r.get("data") or {}; rid1=d.get("record_id",0)
    check("aggregate creates OEE record with computed metrics",st==200 and rid1>0 and abs(float(d["availability"])-0.9)<1e-4 and abs(float(d["run_minutes"])-432)<1e-3 and abs(float(d["oee"])-0.7695)<1e-4 and d.get("formula_version")=="V1",r)
    st,r=call("/api/v1/mes/eq/oee/aggregate","POST",{"equipmentId":EQ1,"equipmentCode":f"EQ-{EQ1}","equipmentName":f"冲压机{TAG}","statDate":"2026-12-20","plannedMinutes":480,"downtimeMinutes":96,"performanceRate":0.8,"qualityRate":0.9,"faultCount":3},admin)
    d2=r.get("data") or {}
    check("aggregate same equipment+date upserts",st==200 and d2.get("record_id")==rid1 and abs(float(d2["availability"])-0.8)<1e-4 and abs(float(d2["oee"])-0.576)<1e-4 and d2.get("fault_count")==3,r)
    check("upsert keeps single row",psql(f"SELECT COUNT(*) FROM eq_oee_record WHERE equipment_id={EQ1} AND stat_date='2026-12-20'")=="1")
    st,r=call("/api/v1/mes/eq/oee/aggregate","POST",{"equipmentId":EQ2,"equipmentCode":f"EQ-{EQ2}","equipmentName":f"注塑机{TAG}","equipmentType":"INJECT","workcenterId":12,"statDate":"2026-12-21","plannedMinutes":480,"downtimeMinutes":240,"performanceRate":0.8,"qualityRate":1.0,"faultCount":5},admin)
    rid2=(r.get("data") or {}).get("record_id",0)
    check("aggregate second record POOR",st==200 and rid2>0 and abs(float(r["data"]["oee"])-0.4)<1e-4,r)
    st,r=call(f"/api/v1/mes/eq/oee/list?equipmentId={EQ1}",token=admin)
    check("oee list filter equipment",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["record_id"]==rid1,r)
    st,r=call(f"/api/v1/mes/eq/oee/list?keyword={TAG}",token=admin)
    check("oee list keyword",st==200 and r["data"]["total"]>=2,r)
    st,r=call(f"/api/v1/mes/eq/oee/overview?equipmentId={EQ1}",token=admin)
    d=r.get("data") or {}
    check("oee overview",st==200 and d["totalRecords"]==1 and abs(d["totalDowntimeMinutes"]-96)<1e-3 and abs(d["avgOee"]-0.576)<1e-4 and d["totalFaultCount"]==3,r)
    st,r=call(f"/api/v1/mes/eq/oee/trend?equipmentId={EQ1}",token=admin)
    pts=(r.get("data") or {}).get("points") or []
    check("oee trend grouped by date",st==200 and len(pts)==1 and pts[0]["date"].startswith("2026-12-20") and abs(float(pts[0]["oee"])-0.576)<1e-4,r)
    st,r=call(f"/api/v1/mes/eq/oee/trend?equipmentId={EQ1}&dateFrom=2026-12-21",token=admin)
    check("oee trend dateFrom excludes",st==200 and len(r["data"]["points"])==0,r)
    st,r=call(f"/api/v1/mes/eq/oee/distribution?equipmentId={EQ2}",token=admin)
    b=(r.get("data") or {}).get("buckets") or []
    check("oee distribution POOR bucket",st==200 and len(b)==4 and b[3]["count"]==1 and abs(float(b[3]["percent"])-100.0)<1e-3,r)
    st,r=call(f"/api/v1/mes/eq/oee/topDowntime?equipmentId={EQ2}&limit=1",token=admin)
    items=(r.get("data") or {}).get("items") or []
    check("oee topDowntime",st==200 and len(items)==1 and items[0]["equipmentId"]==EQ2 and float(items[0]["downtimeMinutes"])==240.0,r)
    st,r=call(f"/api/v1/mes/eq/oee/export?equipmentId={EQ1}","POST",{},admin)
    check("oee export",st==200 and r["data"]["fileName"]=="oee.csv" and r["data"]["total"]==1,r)
    # v2 班次 / 运行 / 周期
    st,r=call("/api/v1/mes/eq/oee/v2/shifts","POST",{"shiftId":SHIFT,"equipmentId":EQ1,"shiftCode":"DAY","sourceRef":"phase146"},admin)
    check("v2 shift create",st==200 and r["data"]["shift_id"]==SHIFT and r["data"]["shift_code"]=="DAY" and r["data"]["command_payload"] is not None,r)
    st,r=call("/api/v1/mes/eq/oee/v2/shifts","POST",{"shiftId":SHIFT,"equipmentId":EQ1,"shiftCode":"NIGHT"},admin)
    check("v2 shift upsert",st==200 and r["data"]["shift_code"]=="NIGHT",r)
    st,r=call("/api/v1/mes/eq/oee/v2/shifts","POST",{"shiftCode":"NOEQ"},admin)
    check("v2 shift missing equipment 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/oee/v2/shifts?equipmentId={EQ1}",token=admin)
    check("v2 shifts list",st==200 and any(x["shift_id"]==SHIFT for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/oee/v2/runtime","POST",{"shiftId":999999999,"state":"RUN"},admin)
    check("v2 runtime missing shift 404",st==404,st)
    st,r=call("/api/v1/mes/eq/oee/v2/runtime","POST",{"shiftId":SHIFT,"state":"RUN","reasonCode":"OK"},admin)
    check("v2 runtime record",st==200 and r["data"]["shift_id"]==SHIFT and r["data"]["state"]=="RUN" and r["data"]["command_payload"] is not None,r)
    st,r=call("/api/v1/mes/eq/oee/v2/runtime","POST",{"shiftId":SHIFT},admin)
    check("v2 runtime missing state 400",st==400,st)
    st,r=call("/api/v1/mes/eq/oee/v2/cycles","POST",{"shiftId":SHIFT,"cycleCount":10,"goodCount":9},admin)
    check("v2 cycles quality",st==200 and r["data"]["cycleCount"]==10 and r["data"]["goodCount"]==9 and abs(float(r["data"]["qualityRate"])-0.9)<1e-4,r)
    st,r=call(f"/api/v1/mes/eq/oee/v2/shifts/{SHIFT}",token=admin)
    d=r.get("data") or {}
    check("v2 shift detail aggregates facts",st==200 and d["factCount"]==2 and d["stateCounts"].get("RUN")==1 and d["stateCounts"].get("CYCLE")==1,r)
    st,r=call("/api/v1/mes/eq/oee/v2/shifts/999999999",token=admin)
    check("v2 shift detail missing 404",st==404,st)
finally:
    cleanup()
print(f"PHASE146 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)