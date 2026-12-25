#!/usr/bin/env python3
"""hede_ERP Day 146 验证：设备健康评分评估、列表与趋势。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]; EQ=9901461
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase147"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"DELETE FROM eq_health_record WHERE equipment_id={EQ}; DELETE FROM eq_repair WHERE equipment_id={EQ}; DELETE FROM eq_equipment WHERE equipment_id={EQ};")
cleanup()
try:
    psql(f"INSERT INTO eq_equipment (equipment_id,tenant_id,equipment_code,equipment_name,status) VALUES ({EQ},'000000','EQH-{TAG}','健康测试设备{TAG}','ACTIVE')")
    psql(f"INSERT INTO eq_repair (repair_id,tenant_id,repair_no,equipment_id,status,create_time) VALUES (9901461,'000000','REP-H1-{TAG}',{EQ},'REPAIRING',now()),(9901462,'000000','REP-H2-{TAG}',{EQ},'COMPLETED',now())")
    st,r=call("/api/v1/mes/eq/health/evaluate","POST",{},admin)
    check("evaluate missing equipmentId 400",st==400,st)
    st,r=call("/api/v1/mes/eq/health/evaluate","POST",{"equipmentId":99999999},admin)
    check("evaluate missing equipment 404",st==404,st)
    st,r=call("/api/v1/mes/eq/health/evaluate","POST",{"equipmentId":EQ,"recordDate":"2026-12-20"},admin)
    d=r.get("data") or {}
    check("evaluate first record",st==200 and d.get("score")==88 and d.get("grade")=="B" and d.get("repair_count_90d")==2 and d.get("open_repair_count")==1 and d.get("score_change")==0 and d.get("equipment_code")==f"EQH-{TAG}",r)
    check("detail_json persisted", '"openRepairCount":1' in (d.get("detail_json") or ""))
    psql("UPDATE eq_repair SET status='COMPLETED' WHERE repair_id=9901461")
    st,r=call("/api/v1/mes/eq/health/evaluate","POST",{"equipmentId":EQ,"recordDate":"2026-12-21"},admin)
    d2=r.get("data") or {}
    check("evaluate second record improves score",st==200 and d2.get("score")==96 and d2.get("grade")=="A" and d2.get("open_repair_count")==0 and d2.get("prev_score")==88 and d2.get("score_change")==8,r)
    st,r=call("/api/v1/mes/eq/health/evaluate","POST",{"equipmentId":EQ,"recordDate":"2026-12-21"},admin)
    check("evaluate same date upserts",st==200 and r["data"]["record_id"]==d2.get("record_id") and psql(f"SELECT COUNT(*) FROM eq_health_record WHERE equipment_id={EQ}")=="2",r)
    st,r=call(f"/api/v1/mes/eq/health/list?equipmentId={EQ}",token=admin)
    check("health list filter",st==200 and r["data"]["total"]==2,r)
    st,r=call(f"/api/v1/mes/eq/health/list?equipmentId={EQ}&grade=A",token=admin)
    check("health list grade filter",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["grade"]=="A",r)
    st,r=call(f"/api/v1/mes/eq/health/list?keyword=EQH-{TAG}",token=admin)
    check("health list keyword",st==200 and r["data"]["total"]==2,r)
    st,r=call(f"/api/v1/mes/eq/health/trend/{EQ}",token=admin)
    pts=(r.get("data") or {}).get("points") or []
    check("health trend ascending points",st==200 and len(pts)==2 and pts[0]["score"]==88 and pts[1]["score"]==96 and pts[1]["scoreChange"]==8 and pts[0]["recordDate"].startswith("2026-12-20"),r)
    st,r=call("/api/v1/mes/eq/health/trend/abc",token=admin)
    check("health trend invalid id 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/health/list?equipmentId={EQ}",token=admin)
    check("multi-tenant not configured but tenant scoped",st==200 and all(x["tenant_id"]=="000000" for x in r["data"]["items"]),r)
finally:
    cleanup()
print(f"PHASE147 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)