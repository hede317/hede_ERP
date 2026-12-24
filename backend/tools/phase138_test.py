#!/usr/bin/env python3
"""hede_ERP Day 137 验证：加签/多人加签/跳转/人工任务/退回列表/发起人去重/结束活动及流程按数据启动与表单绑定。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); KEY="p138-"+TAG; DATA="data-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase138"})
    return r["data"]["access_token"]
admin=login("admin")
def_id=0; inst_id=0; t1=0
def cleanup():
    if def_id:
        psql(f"DELETE FROM wf_copy WHERE instance_id IN (SELECT CAST(instance_id AS text) FROM wf_bpmn_instance WHERE def_id={def_id}); DELETE FROM wf_bpmn_task WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE def_id={def_id}); DELETE FROM wf_bpmn_instance WHERE def_id={def_id}; DELETE FROM wf_deploy_form WHERE deploy_id='{def_id}'; DELETE FROM wf_bpmn_definition WHERE def_id={def_id};")
cleanup()
try:
    def_id=int(psql("SELECT COALESCE(MAX(def_id),0)+1 FROM wf_bpmn_definition"))
    psql(f"INSERT INTO wf_bpmn_definition (def_id, tenant_id, def_key, name, version, bpmn_json, status, create_by, create_time, update_time, del_flag) VALUES ({def_id}, '000000', '{KEY}', 'P138 高级动作流程', 1, '{{\"nodes\":[{{\"id\":\"n1\"}}],\"edges\":[]}}', 'ACTIVE', 1, now(), now(), '0')")
    st,r=call(f"/api/v1/workflow/process/startByDataId/{DATA}/{KEY}/orderService","POST",{"variables":{"orderId":DATA}},admin)
    d=r.get("data") or {}; inst_id=d.get("instance_id") or 0
    check("startByDataId defKey -> RUNNING businessKey",st==200 and inst_id and d.get("business_key")==DATA and d.get("def_id")==def_id and d.get("status")=="RUNNING",r)
    check("startByDataId echoes serviceName/variables",d.get("serviceName")=="orderService" and d.get("dataId")==DATA and psql(f"SELECT variables->>'orderId' FROM wf_bpmn_instance WHERE instance_id={inst_id}")==DATA,r)
    st,r=call(f"/api/v1/workflow/process/startByDataId/{DATA}-2/{def_id}/svc","POST",{"variables":{}},admin)
    inst2=(r.get("data") or {}).get("instance_id") or 0
    check("startByDataId numeric def id",st==200 and inst2 and r["data"]["def_id"]==def_id,r)
    if inst2: psql(f"UPDATE wf_bpmn_instance SET status='CANCELLED' WHERE instance_id={inst2}")
    st,_=call(f"/api/v1/workflow/process/startByDataId/{DATA}-3/no-such-flow-{TAG}/svc","POST",{},admin)
    check("startByDataId missing flow 404",st==404,st)
    st,r=call("/api/v1/workflow/process/ddtobpmn","POST",{"bpmnJson":json.dumps({"nodes":[{"id":"a"},{"id":"b"}],"edges":[{"from":"a","to":"b"}]})},admin)
    d=r.get("data") or {}
    check("ddtobpmn valid -> counts",st==200 and d.get("converted") is True and d.get("nodeCount")==2 and d.get("edgeCount")==1,r)
    st,_=call("/api/v1/workflow/process/ddtobpmn","POST",{"bpmnJson":"not-json"},admin)
    check("ddtobpmn invalid json 400",st==400,st)
    st,_=call("/api/v1/workflow/process/ddtobpmn","POST",{},admin)
    check("ddtobpmn missing body 400",st==400,st)
    st,_=call("/api/v1/workflow/task/userTask","POST",{"instanceId":999999999,"assigneeId":1},admin)
    check("userTask missing instance 404",st==404,st)
    st,_=call("/api/v1/workflow/task/userTask","POST",{"instanceId":inst_id},admin)
    check("userTask missing assignee 400",st==400,st)
    st,r=call("/api/v1/workflow/task/userTask","POST",{"instanceId":inst_id,"nodeId":"n1","taskName":"P138 人工任务","assigneeId":1},admin)
    d=r.get("data") or {}; t1=d.get("task_id") or 0
    check("userTask creates PENDING task",st==200 and t1 and d.get("status")=="PENDING" and d.get("node_id")=="n1" and d.get("assignee_id")==1,r)
    st,r=call("/api/v1/workflow/task/addSign","POST",{"taskId":t1,"assigneeId":5},admin)
    d=r.get("data") or {}; add_id=d.get("task_id") or 0
    check("addSign creates PENDING add task",st==200 and add_id and add_id!=t1 and d.get("node_id")=="n1_add" and d.get("assignee_id")==5 and "加签" in d.get("task_name","") and d.get("status")=="PENDING",r)
    st,_=call("/api/v1/workflow/task/addSign","POST",{"taskId":999999999,"assigneeId":5},admin)
    check("addSign missing task 404",st==404,st)
    st,_=call("/api/v1/workflow/task/addSign","POST",{"taskId":t1},admin)
    check("addSign missing assignee 400",st==400,st)
    st,r=call("/api/v1/workflow/task/multiInstanceAddSign","POST",{"taskId":t1,"assigneeIds":[6,7]},admin)
    d=r.get("data") or {}; items=d.get("items",[])
    check("multiInstanceAddSign creates 2 tasks",st==200 and d.get("created")==2 and sorted(x.get("assignee_id") for x in items)==[6,7],r)
    st,r=call("/api/v1/workflow/task/jump","POST",{"taskId":t1,"targetNodeId":"n9"},admin)
    d=r.get("data") or {}
    check("jump updates node_id and clears completion",st==200 and d.get("node_id")=="n9" and d.get("status")=="PENDING" and d.get("complete_time") is None,r)
    st,_=call("/api/v1/workflow/task/jump","POST",{"taskId":t1},admin)
    check("jump missing target 400",st==400,st)
    st,_=call("/api/v1/workflow/task/jump","POST",{"taskId":999999999,"targetNodeId":"x"},admin)
    check("jump missing task 404",st==404,st)
    st,r=call("/api/v1/workflow/task/returnList","POST",{"taskId":t1},admin)
    d=r.get("data") or {}
    check("returnList by taskId returns instance tasks",st==200 and d.get("instanceId")==inst_id and d.get("total")==4 and any(x["task_id"]==t1 for x in d.get("items",[])),r)
    st,_=call("/api/v1/workflow/task/returnList","POST",{"instanceId":999999999},admin)
    check("returnList missing instance 404",st==404,st)
    st,r=call(f"/api/v1/workflow/task/isFirstInitiator/{DATA}","POST",{},admin)
    d=r.get("data") or {}
    check("isFirstInitiator true for starter",st==200 and d.get("firstInitiator") is True and d.get("starterId")==1 and d.get("instanceId")==inst_id,r)
    st,_=call(f"/api/v1/workflow/task/isFirstInitiator/no-such-data-{TAG}","POST",{},admin)
    check("isFirstInitiator missing data 404",st==404,st)
    st,_=call("/api/v1/workflow/form/addDeployForm","POST",{"formKey":"x"},admin)
    check("addDeployForm missing deployId 400",st==400,st)
    st,_=call("/api/v1/workflow/form/addDeployForm","POST",{"deployId":str(def_id)},admin)
    check("addDeployForm missing formKey 400",st==400,st)
    st,r=call("/api/v1/workflow/form/addDeployForm","POST",{"deployId":str(def_id),"formKey":"leaveForm","nodeKey":"n1","formName":"请假表单","nodeName":"申请","content":json.dumps({"fields":["days"]}),"tableName":"biz_leave"},admin)
    d=r.get("data") or {}
    check("addDeployForm inserts binding row",st==200 and d.get("deploy_id")==str(def_id) and d.get("form_key")=="leaveForm" and d.get("node_key")=="n1" and d.get("form_name")=="请假表单",r)
    st,r=call("/api/v1/workflow/form/addDeployForm","POST",{"deployId":str(def_id),"formKey":"leaveForm","nodeKey":"n1","formName":"请假表单V2"},admin)
    check("addDeployForm upserts same key",st==200 and r["data"]["form_name"]=="请假表单V2" and psql(f"SELECT COUNT(*) FROM wf_deploy_form WHERE deploy_id='{def_id}' AND form_key='leaveForm' AND node_key='n1'")=="1",r)
    st,r=call(f"/api/v1/workflow/deploy/form/{def_id}",token=admin)
    check("deploy/form lists bound forms",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["form_key"]=="leaveForm",r)
    st,r=call(f"/api/v1/workflow/process/getProcessForm?deployId={def_id}&nodeKey=n1",token=admin)
    check("getProcessForm by deployId+nodeKey",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["form_name"]=="请假表单V2",r)
    st,r=call(f"/api/v1/workflow/process/getProcessForm?instanceId={inst_id}",token=admin)
    check("getProcessForm by instanceId resolves def",st==200 and r["data"]["total"]==1 and r["data"]["deployId"]==str(def_id),r)
    st,r=call(f"/api/v1/workflow/process/getProcessForm?deployId={def_id}&nodeKey=other",token=admin)
    check("getProcessForm nodeKey filter empty",st==200 and r["data"]["total"]==0,r)
    st,r=call(f"/api/v1/workflow/task/deleteActivityAndJoin/{inst_id}","POST",{},admin)
    d=r.get("data") or {}
    check("deleteActivityAndJoin cancels tasks & stops instance",st==200 and d.get("cancelledTasks")==4 and d.get("status")=="STOPPED" and psql(f"SELECT COUNT(*) FROM wf_bpmn_task WHERE instance_id={inst_id} AND status='CANCELLED'")=="4",r)
    st,_=call("/api/v1/workflow/task/deleteActivityAndJoin/999999999","POST",{},admin)
    check("deleteActivityAndJoin missing instance 404",st==404,st)
finally:
    cleanup()
print(f"PHASE138 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
