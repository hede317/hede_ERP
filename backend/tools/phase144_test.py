#!/usr/bin/env python3
"""hede_ERP Day 143 验证：设备维修状态机/统计汇总与维修备件明细真实化。"""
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase144"})
    return r["data"]["access_token"]
admin=login("admin")
eid=0; reps=[]; spares=[]
def cleanup():
    if reps:
        ids=",".join(str(x) for x in reps)
        psql(f"DELETE FROM eq_repair_spare WHERE repair_id IN ({ids}); DELETE FROM eq_repair WHERE repair_id IN ({ids});")
    if eid: psql(f"DELETE FROM eq_equipment WHERE equipment_id={eid};")
cleanup()
try:
    st,r=call("/api/v1/mes/eq/equipment","POST",{"equipmentName":f"D143设备{TAG}","equipmentType":"PUMP"},admin)
    eid=(r.get("data") or {}).get("equipment_id",0)
    check("fixture equipment",st==200 and eid>0,r)
    st,r=call("/api/v1/mes/eq/repair","POST",{"equipmentId":eid,"faultType":"MECH","faultDesc":"轴承异响"},admin)
    rep=r.get("data") or {}; rid=rep.get("repair_id",0); reps.append(rid)
    check("create repair",st==200 and rid>0 and str(rep.get("repair_no","")).startswith("REP-") and rep.get("status")=="REPORTED" and rep.get("reporter_name")=="admin",r)
    st,r=call("/api/v1/mes/eq/repair","POST",{"faultDesc":"缺设备"},admin)
    check("create repair missing equipment 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/repair/{rid}",token=admin)
    check("repair detail",st==200 and r["data"]["repair_id"]==rid,r)
    st,r=call(f"/api/v1/mes/eq/repair/list?equipmentId={eid}&status=REPORTED",token=admin)
    check("repair list filter",st==200 and any(x["repair_id"]==rid for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/eq/repair/complete/{rid}","PUT",{},admin)
    check("complete before start 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/repair/start/{rid}","PUT",{"repairerName":"维修工甲"},admin)
    check("start repair",st==200 and r["data"]["status"]=="REPAIRING" and r["data"].get("repair_start") is not None and r["data"]["repairer_name"]=="维修工甲",r)
    st,r=call(f"/api/v1/mes/eq/repair/start/{rid}","PUT",{},admin)
    check("start idempotent",st==200 and r["data"]["status"]=="REPAIRING",r)
    # 备件
    st,r=call("/api/v1/mes/eq/repair-spare/batch","POST",{"repairId":rid,"items":[{"spareId":101,"spareCode":"SP101","spareName":"轴承","quantity":2},{"spareId":102,"spareCode":"SP102","spareName":"密封圈","quantity":4}]},admin)
    saved=(r.get("data") or {}).get("items") or []
    check("repair-spare batch",st==200 and r["data"].get("saved")==2 and all(x["repair_id"]==rid for x in saved),r)
    spare_ids=[x["id"] for x in saved]; spares.extend(spare_ids)
    st,r=call("/api/v1/mes/eq/repair-spare/batch","POST",{"repairId":rid,"items":[{"spareId":103,"quantity":0}]},admin)
    check("repair-spare invalid quantity 400",st==400,st)
    st,r=call("/api/v1/mes/eq/repair-spare/batch","POST",{"repairId":99999999,"items":[{"spareId":103,"quantity":1}]},admin)
    check("repair-spare missing repair 404",st==404,st)
    st,r=call(f"/api/v1/mes/eq/repair-spare/repair/{rid}",token=admin)
    check("repair-spare list by repair",st==200 and r["data"]["total"]==2,r)
    st,r=call(f"/api/v1/mes/eq/repair-spare/{spare_ids[0]}","DELETE",token=admin)
    check("repair-spare delete soft",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT del_flag FROM eq_repair_spare WHERE id={spare_ids[0]}")=="1",r)
    st,r=call(f"/api/v1/mes/eq/repair-spare/repair/{rid}",token=admin)
    check("repair-spare list after delete",st==200 and r["data"]["total"]==1,r)
    # 完成维修恢复设备
    psql(f"UPDATE eq_equipment SET status='FAULT' WHERE equipment_id={eid}")
    st,r=call(f"/api/v1/mes/eq/repair/complete/{rid}","PUT",{"downtimeHours":2.5,"repairCost":180,"remark":"已更换轴承"},admin)
    check("complete repair",st==200 and r["data"]["status"]=="COMPLETED" and r["data"].get("repair_end") is not None and float(r["data"]["downtime_hours"])==2.5 and float(r["data"]["repair_cost"])==180,r)
    check("equipment restored ACTIVE",psql(f"SELECT status FROM eq_equipment WHERE equipment_id={eid}")=="ACTIVE")
    st,r=call(f"/api/v1/mes/eq/repair/complete/{rid}","PUT",{},admin)
    check("complete idempotent",st==200 and r["data"]["status"]=="COMPLETED",r)
    # 取消流程
    st,r=call("/api/v1/mes/eq/repair","POST",{"equipmentId":eid,"faultType":"ELEC","faultDesc":"误报"},admin)
    rid2=(r.get("data") or {}).get("repair_id",0); reps.append(rid2)
    st,r=call(f"/api/v1/mes/eq/repair/cancel/{rid2}","PUT",{"remark":"误报取消"},admin)
    check("cancel repair",st==200 and r["data"]["status"]=="CANCELLED" and r["data"]["remark"]=="误报取消",r)
    st,r=call(f"/api/v1/mes/eq/repair/start/{rid2}","PUT",{},admin)
    check("start cancelled 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/repair/cancel/{rid}","PUT",{},admin)
    check("cancel completed 400",st==400,st)
    # 统计与导出
    st,r=call("/api/v1/mes/eq/repair/statistics",token=admin)
    d=r.get("data") or {}
    check("repair statistics",st==200 and d.get("total",0)>=2 and any(x.get("status")=="COMPLETED" for x in d.get("byStatus",[])) and float(d.get("totalCost",0))>=180,r)
    st,r=call("/api/v1/mes/eq/repair/summary",token=admin)
    d=r.get("data") or {}
    check("repair summary",st==200 and d.get("total",0)>=2 and d.get("completed",0)>=1 and d.get("cancelled",0)>=1,r)
    st,r=call("/api/v1/mes/eq/repair/export","POST",{},admin)
    check("repair export",st==200 and r["data"]["total"]>=2 and r["data"]["fileName"]=="repair.csv",r)
    st,r=call("/api/v1/mes/eq/repair/99999999",token=admin)
    check("missing repair 404",st==404,st)
finally:
    cleanup()
print(f"PHASE144 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)