#!/usr/bin/env python3
"""hede_ERP Day 130 验证：报表资产 CRUD / 版本发布 / 元数据 / 文件 / 状态 / 删除。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
CODE="P131-"+str(int(time.time())%1000000)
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase131"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    ids=psql(f"SELECT asset_id FROM rpt_asset WHERE code='{CODE}'").split()
    for aid in ids:
        psql(f"DELETE FROM rpt_asset_version WHERE asset_id={aid}; DELETE FROM rpt_asset WHERE asset_id={aid};")
cleanup()
try:
    d1=json.dumps({"type":"card","title":"资产卡片","layout":{"w":4,"h":2}})
    st,r=call("/api/v1/report/assets","POST",{"code":CODE,"name":"Phase131 资产","definitionJson":d1},admin)
    aid=(r.get("data") or {}).get("asset_id")
    check("create asset 200 DRAFT rev1",st==200 and aid and r["data"]["status"]=="DRAFT" and r["data"]["revision"]==1,r)
    st,r=call(f"/api/v1/report/assets/{aid}",token=admin)
    check("detail returns asset & empty versions",st==200 and r["data"]["asset"]["code"]==CODE and r["data"]["versions"]==[],r)
    st,r=call(f"/api/v1/report/assets?keyword={CODE}",token=admin)
    check("list keyword total 1",st==200 and r["data"]["total"]==1 and len(r["data"]["items"])==1,r.get("data"))
    st,r=call(f"/api/v1/report/assets/{aid}/versions","POST",{},admin)
    v1=(r.get("data") or {}).get("version") or {}; v1id=v1.get("version_id")
    check("publish version 1 checksum 32 & asset PUBLISHED",st==200 and v1.get("version_no")==1 and len(v1.get("checksum",""))==32 and r["data"]["asset"]["status"]=="PUBLISHED" and r["data"]["asset"]["published_version_id"]==v1id,r)
    st,r=call(f"/api/v1/report/assets/versions/{v1id}/metadata",token=admin)
    check("version metadata 200",st==200 and r["data"]["versionId"]==v1id and r["data"]["assetId"]==aid and r["data"]["versionNo"]==1,r)
    st,r=call(f"/api/v1/report/assets/versions/{v1id}/file",token=admin)
    check("version file content + filename",st==200 and r["data"]["filename"]==f"{CODE}-v1.json" and json.loads(r["data"]["content"])["title"]=="资产卡片" and r["data"]["size"]>0,r)
    d2=json.dumps({"type":"chart","title":"资产卡片V2","layout":{"w":6,"h":3}})
    st,r=call(f"/api/v1/report/assets/{aid}","PUT",{"name":"Phase131 资产V2","definitionJson":d2},admin)
    check("update name/definition revision 2",st==200 and r["data"]["revision"]==2 and r["data"]["name"]=="Phase131 资产V2",r)
    st,r=call(f"/api/v1/report/assets/{aid}/versions","POST",{},admin)
    v2=(r.get("data") or {}).get("version") or {}
    check("publish version 2",st==200 and v2.get("version_no")==2 and v2.get("version_id")!=v1id,r)
    st,r=call(f"/api/v1/report/assets/{aid}",token=admin)
    check("detail versions desc [2,1]",st==200 and [v["version_no"] for v in r["data"]["versions"]]==[2,1],r)
    st,r=call(f"/api/v1/report/assets/versions/{v1id}",token=admin)
    check("version detail 200",st==200 and r["data"]["version_no"]==1,r)
    st,r=call(f"/api/v1/report/assets/{aid}/state","POST",{"status":"ARCHIVED"},admin)
    check("state ARCHIVED 200",st==200 and r["data"]["status"]=="ARCHIVED",r)
    st,_=call(f"/api/v1/report/assets/{aid}/state","POST",{"status":"BAD"},admin)
    check("state invalid 400",st==400,st)
    st,_=call("/api/v1/report/assets","POST",{"code":CODE+"B","name":"bad","definitionJson":"not-json"},admin)
    check("create invalid definition 400",st==400,st)
    st,_=call("/api/v1/report/assets","POST",{"name":"no code"},admin)
    check("create missing code 400",st==400,st)
    st,_=call("/api/v1/report/assets/999999999",token=admin)
    check("missing asset 404",st==404,st)
    st,_=call("/api/v1/report/assets/versions/999999999/file",token=admin)
    check("missing version file 404",st==404,st)
    st,r=call(f"/api/v1/report/assets/{aid}","DELETE",None,admin)
    check("delete asset 200",st==200 and r["data"]["deleted"]==1,r)
    n=psql(f"SELECT (SELECT count(*) FROM rpt_asset WHERE asset_id={aid})||'|'||(SELECT count(*) FROM rpt_asset_version WHERE asset_id={aid})")
    check("db asset & versions removed",n=="0|0",n)
finally:
    cleanup()
print(f"PHASE131 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
