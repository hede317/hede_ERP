#!/usr/bin/env python3
"""hede_ERP Day 129 验证：报表目录 CRUD / 树防环 / 删除保护 与 ACL 真实读写替换。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); CODE="P130-"+TAG; RID=990000+int(TAG)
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase130"})
    return r["data"]["access_token"]
admin=login("admin")
created=[]
def cleanup():
    psql(f"DELETE FROM rpt_acl WHERE resource_id={RID}; DELETE FROM rpt_definition WHERE code='{CODE}';")
    for cid in created: psql(f"DELETE FROM rpt_catalog WHERE catalog_id={cid};")
cleanup()
try:
    st,r=call("/api/v1/report/catalogs",token=admin)
    check("catalog list 200 items",st==200 and isinstance(r["data"]["items"],list) and r["data"]["total"]==len(r["data"]["items"]),r)
    base_total=r["data"]["total"]
    st,_=call("/api/v1/report/catalogs","POST",{"name":"  "},admin)
    check("create empty name 400",st==400,st)
    st,r=call("/api/v1/report/catalogs","POST",{"name":"P130 父目录","sortOrder":5},admin)
    parent=(r.get("data") or {}).get("catalog_id"); created.append(parent)
    check("create parent 200 ACTIVE sort5",st==200 and parent and r["data"]["status"]=="ACTIVE" and r["data"]["sort_order"]==5,r)
    st,r=call("/api/v1/report/catalogs","POST",{"name":"P130 子目录","parentId":parent,"sortOrder":1},admin)
    child=(r.get("data") or {}).get("catalog_id"); created.append(child)
    check("create child 200 parent_id",st==200 and child and r["data"]["parent_id"]==parent,r)
    st,r=call("/api/v1/report/catalogs",token=admin)
    check("list total +2 & order sort",st==200 and r["data"]["total"]==base_total+2,r.get("data"))
    st,r=call(f"/api/v1/report/catalogs/{parent}",token=admin)
    check("parent detail has 1 child",st==200 and r["data"]["catalog"]["name"]=="P130 父目录" and len(r["data"]["children"])==1 and r["data"]["children"][0]["catalog_id"]==child,r)
    st,r=call(f"/api/v1/report/catalogs/{child}","PUT",{"name":"P130 子目录改","sortOrder":9},admin)
    check("update child name/sort",st==200 and r["data"]["name"]=="P130 子目录改" and r["data"]["sort_order"]==9,r)
    st,_=call(f"/api/v1/report/catalogs/{parent}","PUT",{"parentId":child},admin)
    check("move parent under child 400 cycle",st==400,st)
    st,_=call(f"/api/v1/report/catalogs/{parent}","PUT",{"parentId":parent},admin)
    check("self parent 400 cycle",st==400,st)
    st,_=call(f"/api/v1/report/catalogs/{parent}","DELETE",None,admin)
    check("delete parent with child 400",st==400,st)
    st,r=call("/api/v1/report/definitions","POST",{"code":CODE,"name":"P130 报表","catalogId":child},admin)
    did=(r.get("data") or {}).get("report_id")
    check("create definition in child catalog",st==200 and did,r)
    st,_=call(f"/api/v1/report/catalogs/{child}","DELETE",None,admin)
    check("delete child with active definition 400",st==400,st)
    st,_=call(f"/api/v1/report/definitions/{did}","DELETE",None,admin)
    st,r=call(f"/api/v1/report/catalogs/{child}","DELETE",None,admin)
    check("delete child after def soft-deleted 200",st==200 and r["data"]["deleted"]==1,r)
    created.remove(child)
    st,r=call(f"/api/v1/report/catalogs/{parent}","DELETE",None,admin)
    check("delete parent 200",st==200 and r["data"]["deleted"]==1,r)
    created.remove(parent)
    st,_=call("/api/v1/report/catalogs/999999999",token=admin)
    check("missing catalog 404",st==404,st)
    st,_=call("/api/v1/report/acl/bogus/1",token=admin)
    check("acl invalid type 400",st==400,st)
    st,r=call(f"/api/v1/report/acl/report/{RID}",token=admin)
    check("acl initial empty 200",st==200 and r["data"]["total"]==0 and r["data"]["items"]==[],r)
    st,r=call(f"/api/v1/report/acl/report/{RID}","PUT",{"items":[{"subjectType":"role","subjectId":2,"action":"read"},{"subjectType":"user","subjectId":1,"action":"manage"}]},admin)
    check("acl put 2 grants replaced",st==200 and r["data"]["total"]==2 and r["data"]["replaced"] is True,r)
    st,r=call(f"/api/v1/report/acl/report/{RID}",token=admin)
    acts=sorted(x["action"] for x in r["data"]["items"])
    check("acl get returns 2 actions",st==200 and acts==["manage","read"],r)
    st,r=call(f"/api/v1/report/acl/report/{RID}","PUT",{"grants":[{"subjectType":"all","subjectId":0,"action":"read"}]},admin)
    check("acl replace with 1 all-read",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["subject_type"]=="all",r)
    st,_=call(f"/api/v1/report/acl/report/{RID}","PUT",{"items":[{"subjectType":"role","subjectId":2,"action":"hack"}]},admin)
    check("acl invalid action 400",st==400,st)
    st,r=call(f"/api/v1/report/acl/report/{RID}",token=admin)
    check("acl unchanged after failed put",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["action"]=="read",r)
    st,_=call(f"/api/v1/report/acl/report/{RID}","PUT",{"items":[{"subjectType":"role","subjectId":0,"action":"read"}]},admin)
    check("acl subjectId required 400",st==400,st)
finally:
    cleanup()
print(f"PHASE130 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
