#!/usr/bin/env python3
"""hede_ERP Day 132 验证：工作流核心真实 CRUD（分类/流程/任务/模型等）与任务认领完成。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); CODE="P133-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase133"})
    return r["data"]["access_token"]
admin=login("admin")
cleanup_ids={"wf_category":[],"wf_bpmn_definition":[],"wf_bpmn_task":[],"wf_demo":[]}
def cleanup():
    for t,ids in cleanup_ids.items():
        for i in ids: psql(f"DELETE FROM {t} WHERE {dict(wf_category='category_id',wf_bpmn_definition='def_id',wf_bpmn_task='task_id',wf_demo='demo_id')[t]}={i};")
    psql(f"DELETE FROM wf_category WHERE code LIKE '{CODE}%'; DELETE FROM wf_bpmn_definition WHERE def_key LIKE '{CODE}%'; DELETE FROM wf_demo WHERE user_name LIKE '{CODE}%';")
cleanup()
try:
    st,r=call("/api/v1/workflow/category","POST",{"categoryName":"P133 分类","code":CODE,"appType":"OA","remark":"r1"},admin)
    cat=(r.get("data") or {}).get("category_id"); cat and cleanup_ids["wf_category"].append(cat)
    check("create category 200 real row",st==200 and cat and r["data"]["category_name"]=="P133 分类" and r["data"]["tenant_id"]=="000000" and r["data"]["del_flag"]=="0",r)
    st,r=call(f"/api/v1/workflow/category/{cat}",token=admin)
    check("get category detail",st==200 and r["data"]["category_id"]==cat and r["data"]["code"]==CODE,r)
    st,r=call("/api/v1/workflow/category/list",token=admin)
    check("category list contains item",st==200 and any(x["category_id"]==cat for x in r["data"]["items"]),r.get("data"))
    st,r=call("/api/v1/workflow/category","PUT",{"categoryId":cat,"categoryName":"P133 分类改","remark":"r2"},admin)
    check("update category name/remark",st==200 and r["data"]["category_name"]=="P133 分类改" and r["data"]["remark"]=="r2",r)
    st,_=call("/api/v1/workflow/category/999999999",token=admin)
    check("missing category detail 404",st==404,st)
    st2,r2=call("/api/v1/workflow/model","POST",{"defKey":CODE+"-BAD","name":"bad","bpmnJson":"not-json"},admin)
    check("invalid bpmnJson 400",st2==400,(st2,r2))
    st,r=call("/api/v1/workflow/model","POST",{"defKey":CODE+"-P1","name":"P133 流程","version":1,"bpmnJson":json.dumps({"nodes":[{"id":"start"}],"edges":[]}),"status":"DRAFT"},admin)
    did=(r.get("data") or {}).get("def_id"); did and cleanup_ids["wf_bpmn_definition"].append(did)
    check("create process bpmnJson stored",st==200 and did and json.loads(r["data"]["bpmn_json"])["nodes"][0]["id"]=="start" and r["data"]["status"]=="DRAFT",r)
    st,r=call("/api/v1/workflow/model","PUT",{"defId":did,"name":"P133 流程V2","bpmnJson":json.dumps({"nodes":[],"edges":[]})},admin)
    check("update process name & bpmn",st==200 and r["data"]["name"]=="P133 流程V2" and json.loads(r["data"]["bpmn_json"])["nodes"]==[],r)
    st,r=call("/api/v1/workflow/demo","POST",{"userName":CODE+"-u","nickName":"演示","status":"0"},admin)
    demo=(r.get("data") or {}).get("demo_id"); demo and cleanup_ids["wf_demo"].append(demo)
    check("create demo camelCase mapped",st==200 and demo and r["data"]["user_name"]==CODE+"-u" and r["data"]["nick_name"]=="演示",r)
    st,r=call(f"/api/v1/workflow/demo/{demo}","DELETE",None,admin)
    check("delete demo soft 200",st==200 and r["data"]["deleted"]==1,r)
    st,r=call("/api/v1/workflow/demo/list",token=admin)
    check("deleted demo hidden from list",st==200 and all(x["demo_id"]!=demo for x in r["data"]["items"]),r.get("data"))
    n=psql(f"SELECT del_flag FROM wf_demo WHERE demo_id={demo}")
    check("db demo del_flag=1",n=="1",n)
    st,r=call(f"/api/v1/workflow/category/{cat}","DELETE",None,admin)
    check("delete category soft 200",st==200 and r["data"]["deleted"]==1,r)
    n=psql(f"SELECT del_flag FROM wf_category WHERE category_id={cat}")
    check("db category del_flag=1",n=="1",n)
    psql("INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, task_name, status, create_time) VALUES ((SELECT COALESCE(MAX(task_id),0)+1 FROM wf_bpmn_task), '000000', 501, 'n1', 'P133 审批', 'PENDING', now())")
    t1=int(psql("SELECT MAX(task_id) FROM wf_bpmn_task WHERE node_id='n1' AND task_name='P133 审批'"))
    psql("INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, task_name, status, create_time) VALUES ((SELECT COALESCE(MAX(task_id),0)+1 FROM wf_bpmn_task), '000000', 501, 'n2', 'P133 认领', 'PENDING', now())")
    t2=int(psql("SELECT MAX(task_id) FROM wf_bpmn_task WHERE node_id='n2' AND task_name='P133 认领'"))
    cleanup_ids["wf_bpmn_task"] += [t1,t2]
    check("seed two tasks",t1>0 and t2>0,(t1,t2))
    st,r=call("/api/v1/workflow/task/complete","POST",{"taskId":t1,"decision":"APPROVE","comment":"同意"},admin)
    check("complete task sets COMPLETED/decision/comment",st==200 and r["data"]["status"]=="COMPLETED" and r["data"]["decision"]=="APPROVE" and r["data"]["comment"]=="同意" and r["data"]["complete_by"]==1,r)
    st,r=call("/api/v1/workflow/task/claim","POST",{"taskId":t2},admin)
    check("claim task sets CLAIMED/assignee",st==200 and r["data"]["status"]=="CLAIMED" and r["data"]["assignee_id"]==1 and r["data"]["assignee_name"],r)
    st,_=call("/api/v1/workflow/task/complete","POST",{"taskId":999999999},admin)
    check("complete missing task 404",st==404,st)
    st,r=call(f"/api/v1/workflow/task/{t2}/action-history",token=admin)
    check("task action-history 200",st==200, r)
finally:
    cleanup()
print(f"PHASE133 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
