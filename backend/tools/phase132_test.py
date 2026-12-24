#!/usr/bin/env python3
"""hede_ERP Day 131 验证：报表批次 CRUD / 发布 / 条目 / 启动队列 / 状态 / 删除。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
CODE="P132-"+str(int(time.time())%1000000)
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase132"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    ids=psql(f"SELECT batch_id FROM rpt_batch WHERE code='{CODE}'").split()
    for bid in ids:
        psql(f"DELETE FROM rpt_batch_item WHERE batch_id={bid}; DELETE FROM rpt_batch_version WHERE batch_id={bid}; DELETE FROM rpt_batch WHERE batch_id={bid};")
cleanup()
try:
    defn=json.dumps({"format":"pdf","template":"tpl-v1"})
    st,r=call("/api/v1/report/batches","POST",{"code":CODE,"name":"Phase132 批次","definitionJson":defn},admin)
    bid=(r.get("data") or {}).get("batch_id")
    check("create batch 200 DRAFT rev1",st==200 and bid and r["data"]["status"]=="DRAFT" and r["data"]["revision"]==1,r)
    st,r=call(f"/api/v1/report/batches/{bid}",token=admin)
    check("detail batch & empty versions/items",st==200 and r["data"]["batch"]["code"]==CODE and r["data"]["versions"]==[] and r["data"]["items"]==[],r)
    st,r=call(f"/api/v1/report/batches?keyword={CODE}",token=admin)
    check("list keyword total 1",st==200 and r["data"]["total"]==1 and len(r["data"]["items"])==1,r.get("data"))
    st,r=call(f"/api/v1/report/batches/{bid}/versions","POST",{},admin)
    check("publish v1 checksum 32 PUBLISHED",st==200 and r["data"]["versionNo"]==1 and len(r["data"]["checksum"])==32 and r["data"]["batch"]["status"]=="PUBLISHED",r)
    st,_=call(f"/api/v1/report/batches/{bid}/items","POST",{"parametersJson":"{}"},admin)
    check("add item missing reportVersionId 400",st==400,st)
    st,_=call(f"/api/v1/report/batches/{bid}/items","POST",{"reportVersionId":11,"parametersJson":"bad"},admin)
    check("add item invalid parameters 400",st==400,st)
    st,r=call(f"/api/v1/report/batches/{bid}/items","POST",{"reportVersionId":11,"parametersJson":json.dumps({"id":1})},admin)
    check("add item 1 PENDING item_no1",st==200 and r["data"]["item_no"]==1 and r["data"]["report_version_id"]==11 and r["data"]["state"]=="PENDING",r)
    st,r=call(f"/api/v1/report/batches/{bid}/items","POST",{"reportVersionId":12,"parametersJson":json.dumps({"id":2})},admin)
    check("add item 2 item_no2",st==200 and r["data"]["item_no"]==2,r)
    st,r=call(f"/api/v1/report/batches/{bid}/items",token=admin)
    check("items list 2 ordered PENDING",st==200 and r["data"]["total"]==2 and [x["item_no"] for x in r["data"]["items"]]==[1,2] and all(x["state"]=="PENDING" for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/report/batches/{bid}","PUT",{"name":"Phase132 批次V2","definitionJson":json.dumps({"format":"excel"})},admin)
    check("update batch revision 2",st==200 and r["data"]["revision"]==2 and r["data"]["name"]=="Phase132 批次V2",r)
    st,r=call(f"/api/v1/report/batches/{bid}/start","POST",{},admin)
    check("start -> RUNNING queued 2",st==200 and r["data"]["state"]=="RUNNING" and r["data"]["items"]==2 and r["data"]["queued"]==2 and r["data"]["batch"]["status"]=="RUNNING",r)
    st,r=call(f"/api/v1/report/batches/{bid}/items",token=admin)
    check("items now QUEUED",st==200 and all(x["state"]=="QUEUED" for x in r["data"]["items"]),r)
    st,_=call(f"/api/v1/report/batches/{bid}","PUT",{"name":"should fail"},admin)
    check("update while RUNNING 400",st==400,st)
    st,_=call(f"/api/v1/report/batches/{bid}","DELETE",None,admin)
    check("delete while RUNNING 400",st==400,st)
    st,_=call(f"/api/v1/report/batches/{bid}/start","POST",{},admin)
    check("start again RUNNING 400",st==400,st)
    st,r=call(f"/api/v1/report/batches/{bid}/state","POST",{"status":"COMPLETED"},admin)
    check("state COMPLETED 200",st==200 and r["data"]["status"]=="COMPLETED",r)
    st,_=call(f"/api/v1/report/batches/{bid}/items","POST",{"reportVersionId":13},admin)
    check("add item after COMPLETED 400",st==400,st)
    st,_=call(f"/api/v1/report/batches/{bid}/state","POST",{"status":"NOPE"},admin)
    check("state invalid 400",st==400,st)
    st,_=call("/api/v1/report/batches","POST",{"code":CODE+"B","name":"bad","definitionJson":"x"},admin)
    check("create invalid definition 400",st=400) if False else check("create invalid definition 400",st==400,st)
    st,_=call("/api/v1/report/batches/999999999",token=admin)
    check("missing batch 404",st==404,st)
    st,r=call(f"/api/v1/report/batches/{bid}","DELETE",None,admin)
    check("delete COMPLETED batch 200",st==200 and r["data"]["deleted"]==1,r)
    n=psql(f"SELECT (SELECT count(*) FROM rpt_batch WHERE batch_id={bid})||'|'||(SELECT count(*) FROM rpt_batch_item WHERE batch_id={bid})||'|'||(SELECT count(*) FROM rpt_batch_version WHERE batch_id={bid})")
    check("db batch/items/versions removed",n=="0|0|0",n)
finally:
    cleanup()
print(f"PHASE132 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
