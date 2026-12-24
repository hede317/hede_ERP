#!/usr/bin/env python3
"""hede_ERP Day 127 验证：数据集真实 CRUD / 版本 / 抽样 / 状态 / 版本差异。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
CODE="P128-"+str(int(time.time())%1000000)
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase128"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    ids=psql(f"SELECT dataset_id FROM rpt_dataset WHERE code='{CODE}'").split()
    for did in ids:
        psql(f"DELETE FROM rpt_dataset_version WHERE dataset_id={did}; DELETE FROM rpt_dataset WHERE dataset_id={did};")
cleanup()
try:
    st,r=call("/api/v1/report/datasets/providers",token=admin)
    check("providers 5 items",st==200 and r["data"]["total"]==5 and any(x["providerCode"]=="postgres" for x in r["data"]["items"]),r)
    d1=json.dumps({"columns":["id"],"sampleRows":[{"id":1},{"id":2}],"sql":"SELECT id FROM t"})
    st,r=call("/api/v1/report/datasets","POST",{"code":CODE,"name":"Phase128 数据集","providerCode":"postgres","descriptorJson":d1},admin)
    ds=r.get("data") or {}; did=ds.get("dataset_id")
    check("create dataset 200 DRAFT",st==200 and did and ds.get("status")=="DRAFT" and ds.get("provider_code")=="postgres",(st,ds))
    st,r=call(f"/api/v1/report/datasets/{did}",token=admin)
    check("detail returns dataset + 1 version",st==200 and r["data"]["dataset"]["code"]==CODE and len(r["data"]["versions"])==1,r)
    st,r=call(f"/api/v1/report/datasets?keyword={CODE}&providerCode=postgres",token=admin)
    check("list filters keyword/provider total 1",st==200 and r["data"]["total"]==1 and len(r["data"]["items"])==1,r.get("data"))
    st,r=call(f"/api/v1/report/datasets/{did}/sample","POST",{"limit":1},admin)
    check("sample returns 1 row & columns",st==200 and r["data"]["total"]==1 and r["data"]["columns"]==["id"] and len(r["data"]["rows"])==1,r)
    d2=json.dumps({"columns":["id","name"],"sampleRows":[{"id":1,"name":"a"},{"id":2,"name":"b"}],"sql":"SELECT id,name FROM t","filter":"active"})
    st,r=call(f"/api/v1/report/datasets/{did}/versions","POST",{"descriptorJson":d2},admin)
    v2=(r.get("data") or {}).get("version") or {}; v2id=v2.get("version_id")
    check("publish new version 2 sets PUBLISHED",st==200 and v2.get("version_no")==2 and len(v2.get("checksum",""))==32 and r["data"]["published"] is True,r)
    st,r=call(f"/api/v1/report/datasets/{did}",token=admin)
    vid1=r["data"]["versions"][1]["version_id"]
    check("dataset published_version_id updated",r["data"]["dataset"]["status"]=="PUBLISHED" and r["data"]["dataset"]["published_version_id"]==v2id,r["data"]["dataset"])
    st,r=call(f"/api/v1/report/datasets/versions/{v2id}",token=admin)
    check("version detail 200",st==200 and r["data"]["version_no"]==2 and r["data"]["dataset_id"]==did,r)
    st,r=call(f"/api/v1/report/datasets/versions/{v2id}/diff?otherVersionId={vid1}",token=admin)
    ch=r.get("data",{}).get("changes",{})
    check("diff v2 vs v1 added filter & changed columns/sql",st==200 and "filter" in ch.get("added",[]) and "columns" in ch.get("changed",[]) and "sql" in ch.get("changed",[]),r)
    st,r=call(f"/api/v1/report/datasets/{did}","PUT",{"name":"Phase128 数据集V2","providerCode":"duckdb"},admin)
    check("update name/provider 200",st==200 and r["data"]["name"]=="Phase128 数据集V2" and r["data"]["provider_code"]=="duckdb",r)
    st,r=call(f"/api/v1/report/datasets/{did}/state","PUT",{"status":"ARCHIVED"},admin)
    check("state ARCHIVED 200",st==200 and r["data"]["status"]=="ARCHIVED",r)
    st,_=call(f"/api/v1/report/datasets/{did}/state","PUT",{"status":"BAD"},admin)
    check("state invalid 400",st==400,st)
    st,r=call("/api/v1/report/datasets","POST",{"name":"no code"},admin)
    check("create missing code 400",st==400,st)
    st,_=call("/api/v1/report/datasets/999999999",token=admin)
    check("missing dataset 404",st==404,st)
    st,r=call(f"/api/v1/report/datasets/{did}","DELETE",None,admin)
    check("delete dataset 200",st==200 and r["data"]["deleted"]==1,r)
    n=psql(f"SELECT (SELECT count(*) FROM rpt_dataset WHERE dataset_id={did})||'|'||(SELECT count(*) FROM rpt_dataset_version WHERE dataset_id={did})")
    check("db dataset & versions removed",n=="0|0",n)
finally:
    cleanup()
print(f"PHASE128 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
