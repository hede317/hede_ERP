#!/usr/bin/env python3
"""hede_ERP Day 126 验证：查询定义真实 CRUD / 预览 / 发布版本 / 状态。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
CODE="P127-"+str(int(time.time())%1000000)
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase127"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    ids=psql(f"SELECT query_id FROM rpt_query_definition WHERE code='{CODE}'").split()
    for qid in ids:
        psql(f"DELETE FROM rpt_query_version WHERE query_id={qid}; DELETE FROM rpt_query_definition WHERE query_id={qid};")
cleanup()
try:
    st,r=call("/api/v1/report/queries","POST",{"code":CODE,"name":"Phase127 查询","definitionJson":{"sql":"SELECT 1 AS value","dataset":"orders"}},admin)
    q=r.get("data") or {}; qid=q.get("query_id")
    check("create query 200 revision 1 DRAFT",st==200 and qid and q.get("revision")==1 and q.get("status")=="DRAFT",(st,q))
    st,r=call("/api/v1/report/queries/preview","POST",{"definitionJson":{"sql":"SELECT 1"}},admin)
    check("preview valid JSON 200",st==200 and r.get("data",{}).get("preview") is True,r)
    st,r=call("/api/v1/report/queries/preview","POST",{"definitionJson":""},admin)
    check("preview empty 400",st==400,st)
    st,r=call(f"/api/v1/report/queries/{qid}",token=admin)
    check("detail 200 code match",st==200 and r["data"]["code"]==CODE,r)
    st,r=call(f"/api/v1/report/queries?keyword={CODE}",token=admin)
    check("list keyword total 1",st==200 and r["data"]["total"]==1 and len(r["data"]["items"])==1,r.get("data"))
    st,r=call("/api/v1/report/queries/catalog",token=admin)
    check("catalog includes query",st==200 and any(x.get("code")==CODE for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/report/queries/{qid}","PUT",{"name":"Phase127 查询V2","definitionJson":{"sql":"SELECT 2 AS value"}},admin)
    check("update revision 2 name",st==200 and r["data"]["revision"]==2 and r["data"]["name"]=="Phase127 查询V2",r)
    st,r=call(f"/api/v1/report/queries/{qid}/publish","POST",{"dependencyJson":["orders","invoices"]},admin)
    v1=r.get("data",{}).get("versionId")
    check("publish v1 200 versionNo 1",st==200 and v1 and r["data"]["versionNo"]==1 and len(r["data"]["checksum"])==32,r)
    st,r=call(f"/api/v1/report/queries/{qid}","PUT",{"definitionJson":{"sql":"SELECT 3 AS value"}},admin)
    st,r=call(f"/api/v1/report/queries/{qid}/publish","POST",{},admin)
    v2=r.get("data",{}).get("versionId")
    check("publish v2 200 versionNo 2",st==200 and v2!=v1 and r["data"]["versionNo"]==2,r)
    st,r=call(f"/api/v1/report/queries/{qid}/versions",token=admin)
    items=r["data"]["items"]
    check("versions list 2 rows desc with deps",st==200 and len(items)==2 and items[0]["version_id"]==v2 and items[1]["dependency_json"]=="[\"orders\",\"invoices\"]",items)
    st,r=call(f"/api/v1/report/queries/{qid}/state","POST",{"status":"DISABLED"},admin)
    check("state DISABLED 200",st==200 and r["data"]["status"]=="DISABLED",r)
    st,r=call(f"/api/v1/report/queries/{qid}/state","POST",{"status":"BAD"},admin)
    check("state invalid 400",st==400,st)
    st,_=call(f"/api/v1/report/queries/999999999",token=admin)
    check("missing detail 404",st==404,st)
    st,r=call("/api/v1/report/queries","POST",{"name":"no code"},admin)
    check("create missing code 400",st==400,st)
    db=psql(f"SELECT status||'|'||revision FROM rpt_query_definition WHERE query_id={qid}").replace('\n','')
    check("db row persisted status/revision",db=="DISABLED|3",db)
finally:
    cleanup()
print(f"PHASE127 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
