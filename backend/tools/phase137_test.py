#!/usr/bin/env python3
"""hede_ERP Day 136 验证：工作流流程/待办/已办/抄送列表、实例详情、流程变量与操作历史。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); KEY="p137-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase137"})
    return r["data"]["access_token"]
admin=login("admin")
def_id=0; inst_id=0; t1=t2=t3=0
def mk_task(iid, node, name, assignee, status, complete_by=None, comment=""):
    cb="NULL" if complete_by is None else str(complete_by)
    psql(f"INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, task_name, assignee_id, status, complete_by, comment, create_time) VALUES ((SELECT COALESCE(MAX(task_id),0)+1 FROM wf_bpmn_task), '000000', {iid}, '{node}', '{name}', {assignee}, '{status}', {cb}, '{comment}', now())")
    return int(psql(f"SELECT MAX(task_id) FROM wf_bpmn_task WHERE instance_id={iid}"))
def cleanup():
    if def_id:
        psql(f"DELETE FROM wf_bpmn_task WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE def_id={def_id}); DELETE FROM wf_copy WHERE instance_id IN (SELECT CAST(instance_id AS text) FROM wf_bpmn_instance WHERE def_id={def_id}); DELETE FROM wf_bpmn_instance WHERE def_id={def_id}; DELETE FROM wf_bpmn_definition WHERE def_id={def_id};")
cleanup()
try:
    def_id=int(psql("SELECT COALESCE(MAX(def_id),0)+1 FROM wf_bpmn_definition"))
    psql(f"INSERT INTO wf_bpmn_definition (def_id, tenant_id, def_key, name, version, bpmn_json, status, create_by, create_time, update_time, del_flag) VALUES ({def_id}, '000000', '{KEY}', 'P137 查询流程', 1, '{{\"nodes\":[]}}', 'ACTIVE', 1, now(), now(), '0')")
    st,r=call(f"/api/v1/workflow/process/start/{def_id}","POST",{"businessKey":"bk-"+TAG,"variables":{"amount":10,"tag":KEY}},admin)
    inst_id=(r.get("data") or {}).get("instance_id") or 0
    t1=mk_task(inst_id,"n1","P137 待我审批",1,"PENDING")
    t2=mk_task(inst_id,"n2","P137 待认领", "NULL","PENDING")
    t3=mk_task(inst_id,"n3","P137 已办任务",1,"COMPLETED",complete_by=1,comment="ok")
    psql(f"INSERT INTO wf_copy (title, process_id, process_name, instance_id, task_id, user_id, originator_id, originator_name, state, create_time) VALUES ('抄送我的-{KEY}', '{def_id}', 'P137 查询流程', '{inst_id}', '{t1}', 1, 2, 'bob', '0', now())")
    psql(f"INSERT INTO wf_copy (title, process_id, process_name, instance_id, task_id, user_id, originator_id, originator_name, state, create_time) VALUES ('我发起的抄送-{KEY}', '{def_id}', 'P137 查询流程', '{inst_id}', '{t2}', 2, 1, 'admin', '0', now())")
    st,r=call("/api/v1/workflow/process/list",token=admin)
    items=r["data"]["items"]; mine=[x for x in items if x["instance_id"]==inst_id]
    check("process/list returns instance with process_name",st==200 and len(mine)==1 and mine[0]["process_name"]=="P137 查询流程",r.get("data"))
    st,r=call(f"/api/v1/workflow/process/list?businessKey=bk-{TAG}",token=admin)
    check("process/list businessKey filter exact",st==200 and [x["instance_id"] for x in r["data"]["items"]]==[inst_id],r)
    st,r=call(f"/api/v1/workflow/process/list?keyword=P137%20%E6%9F%A5%E8%AF%A2",token=admin)
    check("process/list keyword filter joins def name",st==200 and any(x["instance_id"]==inst_id for x in r["data"]["items"]),r)
    st,r=call("/api/v1/workflow/process/list?status=RUNNING",token=admin)
    check("process/list status filter",st==200 and all(x["status"]=="RUNNING" for x in r["data"]["items"]) and any(x["instance_id"]==inst_id for x in r["data"]["items"]),r)
    st,r=call("/api/v1/workflow/process/ownList",token=admin)
    check("process/ownList contains starter instance",st==200 and any(x["instance_id"]==inst_id for x in r["data"]["items"]),r)
    st,r=call("/api/v1/workflow/process/getProcesss",token=admin)
    check("process/getProcesss lists instances",st==200 and any(x["instance_id"]==inst_id for x in r["data"]["items"]),r)
    st,r=call("/api/v1/workflow/process/todoList",token=admin)
    tids=[x["task_id"] for x in r["data"]["items"]]
    check("todoList has assigned pending task",st==200 and t1 in tids and t3 not in tids,r)
    st,r=call("/api/v1/workflow/process/claimList",token=admin)
    tids=[x["task_id"] for x in r["data"]["items"]]
    check("claimList has unassigned pending task",st==200 and t2 in tids and t1 not in tids,r)
    st,r=call("/api/v1/workflow/process/finishedList",token=admin)
    tids=[x["task_id"] for x in r["data"]["items"]]
    check("finishedList has completed task",st==200 and t3 in tids and t1 not in tids,r)
    st,r=call("/api/v1/workflow/process/copyList",token=admin)
    check("copyList by originator_id",st==200 and any(x["title"]=="我发起的抄送-"+KEY for x in r["data"]["items"]) and all(x["title"]!="抄送我的-"+KEY for x in r["data"]["items"]),r)
    st,r=call("/api/v1/workflow/process/myCopyList",token=admin)
    check("myCopyList by user_id",st==200 and any(x["title"]=="抄送我的-"+KEY for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/workflow/process/detail?instanceId={inst_id}",token=admin)
    d=r.get("data") or {}
    check("process/detail returns instance+tasks+definition+copies",st==200 and d["instance"]["instance_id"]==inst_id and len(d["tasks"])==3 and d["definition"]["def_id"]==def_id and len(d["copies"])==2,r)
    st,r=call(f"/api/v1/workflow/process/detailbydataid?businessKey=bk-{TAG}",token=admin)
    check("detailbydataid by businessKey",st==200 and (r.get("data") or {}).get("instance",{}).get("instance_id")==inst_id,r)
    st,_=call("/api/v1/workflow/process/detail?instanceId=999999999",token=admin)
    check("process/detail missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/process/iscompleted?instanceId={inst_id}",token=admin)
    check("iscompleted RUNNING -> false",st==200 and r["data"]["completed"] is False and r["data"]["status"]=="RUNNING",r)
    psql(f"UPDATE wf_bpmn_instance SET status='COMPLETED', end_time=now() WHERE instance_id={inst_id}")
    st,r=call(f"/api/v1/workflow/process/iscompleted?instanceId={inst_id}",token=admin)
    check("iscompleted COMPLETED -> true",st==200 and r["data"]["completed"] is True,r)
    st,_=call("/api/v1/workflow/process/iscompleted?instanceId=999999999",token=admin)
    check("iscompleted missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/instance/detail?instanceId={inst_id}",token=admin)
    check("instance/detail returns tasks and definition",st==200 and (r.get("data") or {}).get("instance",{}).get("instance_id")==inst_id and len(r["data"]["tasks"])==3,r)
    st,_=call("/api/v1/workflow/instance/detail?instanceId=999999999",token=admin)
    check("instance/detail missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/task/processVariables/{t1}",token=admin)
    check("task processVariables returns instance variables",st==200 and (r.get("data") or {}).get("variables",{}).get("amount")==10 and r["data"]["taskId"]==t1,r)
    st,_=call("/api/v1/workflow/task/processVariables/999999999",token=admin)
    check("task processVariables missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/task/{t1}/action-history",token=admin)
    d=r.get("data") or {}; its=d.get("items",[])
    check("task action-history returns timeline item",st==200 and d.get("taskId")==t1 and len(its)==1 and its[0]["taskId"]==t1 and its[0]["status"]=="PENDING" and its[0]["nodeId"]=="n1",r)
    st,_=call("/api/v1/workflow/task/999999999/action-history",token=admin)
    check("task action-history missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/task/diagram/{inst_id}",token=admin)
    check("task/diagram/{instanceId} returns its 3 task nodes",st==200 and len((r.get("data") or {}).get("nodes",[]))==3,r)
    st,r=call(f"/api/v1/workflow/process/bpmnXml/{def_id}",token=admin)
    check("process/bpmnXml returns stored XML",st==200 and (r.get("data") or {}).get("defKey")==KEY and json.loads(r["data"]["bpmnXml"])["nodes"]==[],r)
    st,_=call("/api/v1/workflow/process/bpmnXml/999999999",token=admin)
    check("process/bpmnXml missing 404",st==404,st)
finally:
    cleanup()
print(f"PHASE137 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
