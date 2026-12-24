#!/usr/bin/env python3
"""hede_ERP Day 125 验证：报表定义真实 CRUD / 版本发布 / 回滚 / 状态。
用法：python3 backend/tools/phase126_test.py
"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
CODE="P126-"+str(int(time.time())%1000000)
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase126"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    ids=psql(f"SELECT report_id FROM rpt_definition WHERE code='{CODE}'").split()
    for rid in ids:
        psql(f"DELETE FROM rpt_version WHERE report_id={rid}; DELETE FROM rpt_definition WHERE report_id={rid};")
cleanup()
try:
    st,r=call("/api/v1/report/definitions","POST",{"code":CODE,"name":"Phase126 报表","draftJson":"SELECT 1 AS value","kind":"SQL"},admin)
    d=r.get("data") or {}
    rid=d.get("report_id")
    check("create definition 200 & revision 1",st==200 and rid and d.get("draft_revision")==1 and d.get("status")=="DRAFT" and d.get("code")==CODE,(st,d))
    st,r=call("/api/v1/report/definitions/validate","POST",{"draftJson":"UPDATE t SET x=1"},admin)
    check("validate rejects non-select",st==200 and r.get("data",{}).get("valid") is False,r)
    st,r=call("/api/v1/report/definitions/validate","POST",{"draftJson":"SELECT 1 AS value"},admin)
    check("validate accepts select",st==200 and r.get("data",{}).get("valid") is True and r.get("data",{}).get("kind")=="SQL",r)
    st,r=call("/api/v1/report/definitions/preview","POST",{"draftJson":"SELECT 1 AS value"},admin)
    check("preview valid 200",st==200 and r.get("data",{}).get("preview") is True,r)
    st,r=call("/api/v1/report/definitions/preview","POST",{"draftJson":""},admin)
    check("preview invalid 400",st==400,st)
    st,r=call(f"/api/v1/report/definitions/{rid}",token=admin)
    check("detail 200",st==200 and (r.get("data") or {}).get("code")==CODE,r)
    st,r=call(f"/api/v1/report/definitions?keyword={CODE}",token=admin)
    data=r.get("data") or {}
    check("list keyword finds row",st==200 and data.get("total")==1 and len(data.get("items",[]))==1,(st,data.get("total")))
    st,r=call(f"/api/v1/report/definitions/{rid}","PUT",{"name":"Phase126 报表V2","draftJson":"SELECT 2 AS value"},admin)
    check("update 200 revision 2",st==200 and r["data"]["draft_revision"]==2 and r["data"]["name"]=="Phase126 报表V2",r)
    st,r=call(f"/api/v1/report/definitions/{rid}/publish","POST",{},admin)
    v1=r.get("data",{}).get("versionId")
    check("publish v1 200",st==200 and v1 and r["data"]["versionNo"]==1 and r["data"]["report"]["status"]=="PUBLISHED",r)
    st,r=call(f"/api/v1/report/definitions/{rid}/published",token=admin)
    check("published endpoint returns version",st==200 and r["data"]["publishedVersionId"]==v1 and r["data"]["publishedVersion"]["dsl_json"]=="SELECT 2 AS value",r)
    st,r=call(f"/api/v1/report/definitions/{rid}","PUT",{"draftJson":"SELECT 3 AS value"},admin)
    st,r=call(f"/api/v1/report/definitions/{rid}/publish","POST",{},admin)
    v2=r.get("data",{}).get("versionId")
    check("publish v2 200 versionNo 2",st==200 and v2!=v1 and r["data"]["versionNo"]==2,r)
    st,r=call(f"/api/v1/report/definitions/{rid}/versions",token=admin)
    check("versions list 2 rows desc",st==200 and len(r["data"]["items"])==2 and r["data"]["items"][0]["version_id"]==v2,r)
    st,r=call(f"/api/v1/report/definitions/{rid}/rollback","POST",{"versionId":v1},admin)
    check("rollback to v1 updates draft",st==200 and r["data"]["rolledBackTo"]==v1 and r["data"]["report"]["draft_json"]=="SELECT 2 AS value" and r["data"]["report"]["published_version_id"]==v1,r)
    st,r=call(f"/api/v1/report/definitions/{rid}/state-impact",token=admin)
    check("state-impact counts versions",st==200 and r["data"]["versionCount"]==2 and r["data"]["canArchive"] is True,r)
    st,r=call(f"/api/v1/report/definitions/{rid}/state","PUT",{"status":"DISABLED"},admin)
    check("state DISABLED 200",st==200 and r["data"]["status"]=="DISABLED",r)
    st,r=call(f"/api/v1/report/definitions/{rid}/state","PUT",{"status":"BOGUS"},admin)
    check("state invalid 400",st==400,st)
    st,_=call(f"/api/v1/report/definitions/999999999",token=admin)
    check("missing detail 404",st==404,st)
    st,_=call(f"/api/v1/report/definitions/{rid}","DELETE",None,admin)
    check("delete soft 200",st==200,st)
    st,after=call(f"/api/v1/report/definitions/{rid}",token=admin)
    check("deleted detail 404",st==404,st)
    st,r=call(f"/api/v1/report/definitions?keyword={CODE}",token=admin)
    check("deleted not in list",st==200 and r["data"]["total"]==0,r.get("data"))
    db=psql(f"SELECT del_flag||'|'||status FROM rpt_definition WHERE report_id={rid}")
    check("db row soft deleted",db=="1|ARCHIVED",db)
finally:
    cleanup()
print(f"PHASE126 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
