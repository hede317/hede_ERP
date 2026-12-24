#!/usr/bin/env python3
"""hede_ERP Day 135 验证：流程模型保存/部署/最新版/历史/XML/导出与部署状态切换。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); KEY="p136-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase136"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup(): psql(f"DELETE FROM wf_bpmn_definition WHERE def_key LIKE '{KEY}%';")
cleanup()
try:
    st,_=call("/api/v1/workflow/model/save","POST",{"name":"缺key"},admin)
    check("save missing defKey 400",st==400,st)
    st,_=call("/api/v1/workflow/model/save","POST",{"defKey":KEY,"name":"坏JSON","bpmnJson":"not-json"},admin)
    check("save invalid bpmnJson 400",st==400,st)
    st,r=call("/api/v1/workflow/model/save","POST",{"defKey":KEY,"name":"P136 流程","version":1,"bpmnJson":json.dumps({"nodes":[{"id":"start"}],"edges":[]})},admin)
    d1=r.get("data") or {}; id1=d1.get("def_id") or 0
    check("save creates DRAFT v1",st==200 and id1 and d1.get("status")=="DRAFT" and d1.get("version")==1 and d1.get("def_key")==KEY,r)
    st,r=call("/api/v1/workflow/model/deploy","POST",{"modelId":id1},admin)
    check("deploy v1 first -> ACTIVE",st==200 and (r.get("data") or {}).get("status")=="ACTIVE",r)
    st,r=call("/api/v1/workflow/model/save","POST",{"defId":id1,"name":"P136 流程改名","bpmnJson":json.dumps({"nodes":[{"id":"start"},{"id":"approve"}],"edges":[]})},admin)
    d=r.get("data") or {}
    check("save with defId updates row",st==200 and d.get("name")=="P136 流程改名" and len(json.loads(d.get("bpmn_json"))["nodes"])==2,r)
    st,r=call("/api/v1/workflow/model/save","POST",{"defKey":KEY,"name":"P136 流程V2","version":2,"bpmnJson":json.dumps({"nodes":[{"id":"start"},{"id":"end"}],"edges":[]}),"status":"DRAFT"},admin)
    d2=r.get("data") or {}; id2=d2.get("def_id") or 0
    check("save second version v2",st==200 and id2 and id2!=id1 and d2.get("version")==2,r)
    st,r=call("/api/v1/workflow/model/deploy","POST",{"modelId":id2},admin)
    d=r.get("data") or {}
    check("deploy v2 -> ACTIVE deployed true",st==200 and d.get("status")=="ACTIVE" and d.get("deployed") is True and d.get("def_id")==id2,r)
    st,r=call(f"/api/v1/workflow/model/{id1}",token=admin)
    check("deploy suspends previous ACTIVE v1",st==200 and r["data"]["status"]=="SUSPENDED",r)
    check("db v2 ACTIVE v1 SUSPENDED",psql(f"SELECT string_agg(def_id||':'||status, ',' ORDER BY version) FROM wf_bpmn_definition WHERE def_key='{KEY}'")==f"{id1}:SUSPENDED,{id2}:ACTIVE")
    st,_=call("/api/v1/workflow/model/deploy","POST",{"modelId":999999999},admin)
    check("deploy missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/model/bpmnXml/{id2}",token=admin)
    d=r.get("data") or {}
    check("model bpmnXml returns stored definition",st==200 and d.get("definitionId")==id2 and d.get("defKey")==KEY and json.loads(d.get("bpmnXml"))["nodes"][1]["id"]=="end",r)
    st,_=call("/api/v1/workflow/model/bpmnXml/999999999",token=admin)
    check("model bpmnXml missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/model/historyList?defKey={KEY}",token=admin)
    items=(r.get("data") or {}).get("items",[])
    check("historyList filters defKey ordered version desc",st==200 and [x["def_id"] for x in items]==[id2,id1],r)
    st,r=call("/api/v1/workflow/model/latest","POST",{"defKey":KEY},admin)
    check("latest by defKey -> v2",st==200 and (r.get("data") or {}).get("def_id")==id2,r)
    st,r=call("/api/v1/workflow/model/latest","POST",{"modelId":id1},admin)
    check("latest by modelId -> max version v2",st==200 and (r.get("data") or {}).get("def_id")==id2,r)
    st,_=call("/api/v1/workflow/model/latest","POST",{"defKey":KEY+"-none"},admin)
    check("latest missing 404",st==404,st)
    st,r=call("/api/v1/workflow/model/export","POST",{"modelId":id2},admin)
    d=r.get("data") or {}
    check("export returns fileName + definition",st==200 and d.get("fileName")==f"{KEY}-v2.bpmn.json" and d.get("definition",{}).get("def_id")==id2,r)
    st,r=call("/api/v1/workflow/deploy/list",token=admin)
    ids=[x["def_id"] for x in r["data"]["items"]]
    check("deploy/list includes v1 & v2",st==200 and id1 in ids and id2 in ids,r)
    st,r=call("/api/v1/workflow/deploy/publishList",token=admin)
    ids=[x["def_id"] for x in r["data"]["items"]]
    check("deploy/publishList only ACTIVE v2",st==200 and id2 in ids and id1 not in ids,r)
    st,_=call("/api/v1/workflow/deploy/changeState","PUT",{"definitionId":id1,"status":"BOGUS"},admin)
    check("changeState invalid 400",st==400,st)
    st,r=call("/api/v1/workflow/deploy/changeState","PUT",{"definitionId":id1,"status":"ACTIVE"},admin)
    check("changeState v1 ACTIVE and suspends v2",st==200 and r["data"]["status"]=="ACTIVE" and psql(f"SELECT status FROM wf_bpmn_definition WHERE def_id={id2}")=="SUSPENDED",r)
    st,r=call(f"/api/v1/workflow/deploy/bpmnXml/{id1}",token=admin)
    check("deploy bpmnXml works",st==200 and (r.get("data") or {}).get("defKey")==KEY,r)
    st,r=call(f"/api/v1/workflow/deploy/{id1}","DELETE",None,admin)
    check("delete deploy soft-deletes v1",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT del_flag FROM wf_bpmn_definition WHERE def_id={id1}")=="1",r)
    st,r=call("/api/v1/workflow/deploy/publishList",token=admin)
    ids=[x["def_id"] for x in r["data"]["items"]]
    check("deleted v1 removed from publishList",st==200 and id1 not in ids,r)
finally:
    cleanup()
print(f"PHASE136 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
