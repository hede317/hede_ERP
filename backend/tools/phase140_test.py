#!/usr/bin/env python3
"""hede_ERP Day 139 验证：工作流租户隔离（跨租户读取/修改/删除/任务动作防护）与同租户 CRUD 回归。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); OTHER="999999"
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase140"})
    return r["data"]["access_token"]
admin=login("admin")
cat=0; demo=0; def_id=0; inst=0; task=0; own_cat=0
def cleanup():
    if cat: psql(f"DELETE FROM wf_category WHERE category_id={cat}")
    if demo: psql(f"DELETE FROM wf_demo WHERE demo_id={demo}")
    if def_id:
        psql(f"DELETE FROM wf_bpmn_task WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE def_id={def_id}); DELETE FROM wf_bpmn_instance WHERE def_id={def_id}; DELETE FROM wf_bpmn_definition WHERE def_id={def_id};")
    if own_cat: psql(f"DELETE FROM wf_category WHERE category_id={own_cat}")
cleanup()
try:
    cat=int(psql("SELECT COALESCE(MAX(category_id),0)+1 FROM wf_category"))
    psql(f"INSERT INTO wf_category (category_id, tenant_id, category_name, code, del_flag) VALUES ({cat}, '{OTHER}', 'OTHER租户分类', 'ot-{TAG}', '0')")
    demo=int(psql("SELECT COALESCE(MAX(demo_id),0)+1 FROM wf_demo"))
    psql(f"INSERT INTO wf_demo (demo_id, tenant_id, user_name, nick_name, status, del_flag) VALUES ({demo}, '{OTHER}', 'ot-{TAG}', '隔离', '0', '0')")
    def_id=int(psql("SELECT COALESCE(MAX(def_id),0)+1 FROM wf_bpmn_definition"))
    psql(f"INSERT INTO wf_bpmn_definition (def_id, tenant_id, def_key, name, version, bpmn_json, status, del_flag) VALUES ({def_id}, '{OTHER}', 'ot-{TAG}', 'OTHER流程', 1, '{{\"nodes\":[]}}', 'ACTIVE', '0')")
    inst=int(psql("SELECT COALESCE(MAX(instance_id),0)+1 FROM wf_bpmn_instance"))
    psql(f"INSERT INTO wf_bpmn_instance (instance_id, tenant_id, def_id, def_key, business_key, current_node_id, status, variables) VALUES ({inst}, '{OTHER}', {def_id}, 'ot-{TAG}', 'otdata-{TAG}', 'start', 'RUNNING', '{{\"secret\":true}}')")
    task=int(psql("SELECT COALESCE(MAX(task_id),0)+1 FROM wf_bpmn_task"))
    psql(f"INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, task_name, assignee_id, status) VALUES ({task}, '{OTHER}', {inst}, 'n1', 'OTHER任务', 1, 'PENDING')")
    st,_=call(f"/api/v1/workflow/category/{cat}",token=admin)
    check("cross-tenant category GET 404",st==404,st)
    st,_=call("/api/v1/workflow/category","PUT",{"categoryId":cat,"categoryName":"越权改"},admin)
    check("cross-tenant category PUT 404",st==404,st)
    check("cross-tenant category unchanged",psql(f"SELECT category_name FROM wf_category WHERE category_id={cat}")=="OTHER租户分类")
    st,_=call(f"/api/v1/workflow/category/{cat}","DELETE",None,admin)
    check("cross-tenant category DELETE 404",st==404,st)
    check("cross-tenant category still del_flag=0",psql(f"SELECT del_flag FROM wf_category WHERE category_id={cat}")=="0")
    st,_=call(f"/api/v1/workflow/demo/{demo}",token=admin)
    check("cross-tenant demo GET 404",st==404,st)
    st,_=call(f"/api/v1/workflow/demo/{demo}","DELETE",None,admin)
    check("cross-tenant demo DELETE 404",st==404,st)
    check("cross-tenant demo still exists",psql(f"SELECT COUNT(*) FROM wf_demo WHERE demo_id={demo}")=="1")
    st,_=call(f"/api/v1/workflow/model/{def_id}",token=admin)
    check("cross-tenant model GET 404",st==404,st)
    st,_=call("/api/v1/workflow/model/deploy","POST",{"modelId":def_id},admin)
    check("cross-tenant model deploy 404",st==404,st)
    check("cross-tenant model still ACTIVE",psql(f"SELECT status FROM wf_bpmn_definition WHERE def_id={def_id}")=="ACTIVE")
    st,_=call(f"/api/v1/workflow/model/bpmnXml/{def_id}",token=admin)
    check("cross-tenant model bpmnXml 404",st==404,st)
    st,_=call(f"/api/v1/workflow/process/bpmnXml/{def_id}",token=admin)
    check("cross-tenant process bpmnXml 404",st==404,st)
    st,_=call(f"/api/v1/workflow/process/start/{def_id}","POST",{},admin)
    check("cross-tenant process start 404",st==404,st)
    st,_=call(f"/api/v1/workflow/task/{task}/action-history",token=admin)
    check("cross-tenant task action-history 404",st==404,st)
    st,_=call(f"/api/v1/workflow/task/processVariables/{task}",token=admin)
    check("cross-tenant task processVariables 404",st==404,st)
    st,_=call("/api/v1/workflow/task/complete","POST",{"taskId":task,"decision":"AGREE"},admin)
    check("cross-tenant task complete 404",st==404,st)
    check("cross-tenant task still PENDING",psql(f"SELECT status FROM wf_bpmn_task WHERE task_id={task}")=="PENDING")
    st,_=call("/api/v1/workflow/task/delete","DELETE",{"taskIds":[task]},admin)
    check("cross-tenant task delete reports 0 and row remains",st==200 and psql(f"SELECT COUNT(*) FROM wf_bpmn_task WHERE task_id={task}")=="1",st)
    st,_=call("/api/v1/workflow/instance/updateState","POST",{"instanceId":inst,"status":"COMPLETED"},admin)
    check("cross-tenant instance updateState 404",st==404,st)
    check("cross-tenant instance still RUNNING",psql(f"SELECT status FROM wf_bpmn_instance WHERE instance_id={inst}")=="RUNNING")
    st,_=call(f"/api/v1/workflow/process/detail?instanceId={inst}",token=admin)
    check("cross-tenant process detail 404",st==404,st)
    st,r=call("/api/v1/workflow/process/list",token=admin)
    check("cross-tenant instance hidden from list",st==200 and all(x["instance_id"]!=inst for x in r["data"]["items"]),r.get("data"))
    st,r=call("/api/v1/workflow/category/list",token=admin)
    check("cross-tenant category hidden from list",st==200 and all(x["category_id"]!=cat for x in r["data"]["items"]),r.get("data"))
    # same-tenant CRUD regression
    code="own-"+TAG
    st,r=call("/api/v1/workflow/category","POST",{"categoryName":"同租户分类","code":code},admin)
    own_cat=(r.get("data") or {}).get("category_id") or 0
    check("same-tenant category create",st==200 and own_cat and r["data"]["tenant_id"]=="000000",r)
    st,r=call(f"/api/v1/workflow/category/{own_cat}",token=admin)
    check("same-tenant category GET 200",st==200 and r["data"]["code"]==code,r)
    st,r=call("/api/v1/workflow/category","PUT",{"categoryId":own_cat,"categoryName":"同租户改"},admin)
    check("same-tenant category PUT 200",st==200 and r["data"]["category_name"]=="同租户改",r)
    st,r=call(f"/api/v1/workflow/category/{own_cat}","DELETE",None,admin)
    check("same-tenant category DELETE 200 soft",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT del_flag FROM wf_category WHERE category_id={own_cat}")=="1",r)
    st,r=call("/api/v1/workflow/category","POST",{"categoryName":"同租户分类2","code":code+"-2"},admin)
    own_cat2=(r.get("data") or {}).get("category_id") or 0
    st,_=call(f"/api/v1/workflow/category/{own_cat2}","DELETE",None,admin)
    check("same-tenant second category cleanup",st==200 and psql(f"SELECT del_flag FROM wf_category WHERE category_id={own_cat2}")=="1")
finally:
    cleanup()
print(f"PHASE140 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
