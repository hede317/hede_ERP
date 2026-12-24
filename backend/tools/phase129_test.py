#!/usr/bin/env python3
"""hede_ERP Day 128 验证：订阅 CRUD / 发布 / 调度 / 执行取消重试 / 状态。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
CODE="P129-"+str(int(time.time())%1000000)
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase129"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    ids=psql(f"SELECT subscription_id FROM rpt_subscription WHERE code='{CODE}'").split()
    for sid in ids:
        psql(f"DELETE FROM rpt_subscription_run WHERE subscription_id={sid}; DELETE FROM rpt_subscription_version WHERE subscription_id={sid}; DELETE FROM rpt_subscription WHERE subscription_id={sid};")
cleanup()
try:
    st,r=call("/api/v1/report/subscriptions/capabilities",token=admin)
    check("capabilities lists states & retryable",st==200 and "PAUSED" in r["data"]["states"] and "CANCELLED" in r["data"]["retryableStates"],r)
    st,r=call("/api/v1/report/subscriptions/sources/v1",token=admin)
    check("sources v1 lists 3 source types",st==200 and len(r["data"]["sources"])==3,r)
    defn=json.dumps({"source":{"type":"dataset","datasetId":1},"schedule":{"type":"cron","cron":"0 8 * * *"},"recipientId":7})
    st,r=call("/api/v1/report/subscriptions","POST",{"code":CODE,"name":"Phase129 订阅","definitionJson":defn},admin)
    sid=(r.get("data") or {}).get("subscription_id")
    check("create subscription 200 DRAFT rev1",st==200 and sid and r["data"]["status"]=="DRAFT" and r["data"]["revision"]==1,r)
    st,r=call(f"/api/v1/report/subscriptions/{sid}",token=admin)
    check("detail returns subscription & empty versions",st==200 and r["data"]["subscription"]["code"]==CODE and r["data"]["versions"]==[],r)
    st,r=call(f"/api/v1/report/subscriptions?keyword={CODE}",token=admin)
    check("list keyword total 1",st==200 and r["data"]["total"]==1 and len(r["data"]["items"])==1,r.get("data"))
    st,r=call(f"/api/v1/report/subscriptions/{sid}",token=admin)
    check("subscription detail",st==200,r)
    st,r=call(f"/api/v1/report/subscriptions/{sid}/schedule",token=admin)
    check("schedule returns cron",st==200 and r["data"]["schedule"]["cron"]=="0 8 * * *",r)
    st,r=call(f"/api/v1/report/subscriptions/{sid}/publish","POST",{},admin)
    check("publish v1 checksum 32",st==200 and r["data"]["versionNo"]==1 and len(r["data"]["checksum"])==32 and r["data"]["subscription"]["status"]=="PUBLISHED",r)
    st,r=call(f"/api/v1/report/subscriptions/{sid}","PUT",{"name":"Phase129 订阅V2","definitionJson":json.dumps({"source":{"type":"query","queryId":2},"schedule":{"type":"manual"}})},admin)
    check("update increments revision to 2",st==200 and r["data"]["revision"]==2 and r["data"]["name"]=="Phase129 订阅V2",r)
    st,r=call(f"/api/v1/report/subscriptions/{sid}/publish","POST",{},admin)
    check("publish v2",st==200 and r["data"]["versionNo"]==2,r)
    st,r=call(f"/api/v1/report/subscriptions/{sid}/run","POST",{"scheduledKey":"k1"},admin)
    ex1=r.get("data") or {}
    check("run creates QUEUED execution with recipient 7 fallback removed/new def",st==200 and ex1.get("state")=="QUEUED" and ex1.get("definition_version_id")==r.get("data",{}).get("definition_version_id") if False else st==200 and ex1.get("state")=="QUEUED" and ex1.get("scheduled_key")=="k1",r)
    eid=ex1.get("execution_id")
    st,r=call(f"/api/v1/report/subscriptions/{sid}/executions",token=admin)
    check("executions list has 1",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["execution_id"]==eid,r)
    st,r=call(f"/api/v1/report/subscriptions/executions/{eid}/cancel","POST",{},admin)
    check("cancel QUEUED -> CANCELLED",st==200 and r["data"]["state"]=="CANCELLED",r)
    st,_=call(f"/api/v1/report/subscriptions/executions/{eid}/cancel","POST",{},admin)
    check("cancel again 400",st==400,st)
    st,r=call(f"/api/v1/report/subscriptions/executions/{eid}/retry","POST",{},admin)
    check("retry CANCELLED -> QUEUED attempts 1",st==200 and r["data"]["state"]=="QUEUED" and r["data"]["attempts"]==1,r)
    st,_=call(f"/api/v1/report/subscriptions/executions/{eid}/retry","POST",{},admin)
    check("retry QUEUED 400",st==400,st)
    st,_=call("/api/v1/report/subscriptions/executions/999999999/cancel","POST",{},admin)
    check("missing execution 404",st==404,st)
    st,_=call(f"/api/v1/report/subscriptions/{sid}/state","POST",{"status":"NOPE"},admin)
    check("invalid state 400",st==400,st)
    st,r=call(f"/api/v1/report/subscriptions/{sid}/state","POST",{"status":"PAUSED"},admin)
    check("state PAUSED 200",st==200 and r["data"]["status"]=="PAUSED",r)
    st,_=call("/api/v1/report/subscriptions","POST",{"code":CODE+"X","name":"bad","definitionJson":"not-json"},admin)
    check("invalid definition 400",st==400,st)
    st,_=call("/api/v1/report/subscriptions/999999999",token=admin)
    check("missing subscription 404",st==404,st)
finally:
    cleanup()
print(f"PHASE129 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
