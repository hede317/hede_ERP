#!/usr/bin/env python3
"""hede_ERP Day 134 验证：工作流任务动作、流程启动、实例状态与删除。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); KEY="p135-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase135"})
    return r["data"]["access_token"]
admin=login("admin")
def_id=0; inst_id=0; task_id=0
def mk_task(iid, node="approve"):
    psql(f"INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, task_name, assignee_id, status, create_time) VALUES ((SELECT COALESCE(MAX(task_id),0)+1 FROM wf_bpmn_task), '000000', {iid}, '{node}', '审批', 1, 'PENDING', now())")
    return int(psql(f"SELECT MAX(task_id) FROM wf_bpmn_task WHERE instance_id={iid}"))
def cleanup():
    if def_id:
        psql(f"DELETE FROM wf_bpmn_task WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE def_id={def_id}); DELETE FROM wf_bpmn_instance WHERE def_id={def_id}; DELETE FROM wf_bpmn_definition WHERE def_id={def_id};")
cleanup()
try:
    def_id=int(psql("SELECT COALESCE(MAX(def_id),0)+1 FROM wf_bpmn_definition"))
    psql(f"INSERT INTO wf_bpmn_definition (def_id, tenant_id, def_key, name, version, bpmn_json, status, create_by, create_time, update_time, del_flag) VALUES ({def_id}, '000000', '{KEY}', 'P135审批流程', 1, '{{\"nodes\":[]}}', 'DRAFT', 1, now(), now(), '0')")
    st,r=call(f"/api/v1/workflow/process/start/{def_id}","POST",{"businessKey":"biz-"+TAG,"variables":{"amount":10}},admin)
    d=r.get("data") or {}; inst_id=d.get("instance_id") or 0
    check("start process -> RUNNING instance",st==200 and inst_id and d.get("status")=="RUNNING" and d.get("current_node_id")=="start" and d.get("def_key")==KEY and d.get("business_key")=="biz-"+TAG,r)
    check("start businessKey persisted",psql(f"SELECT business_key FROM wf_bpmn_instance WHERE instance_id={inst_id}")=="biz-"+TAG)
    st,r=call(f"/api/v1/workflow/process/start/{def_id}","POST",{},admin)
    inst2=(r.get("data") or {}).get("instance_id") or 0
    check("start default businessKey biz-{id}",st==200 and inst2 and r["data"]["business_key"]==f"biz-{inst2}",r)
    if inst2: psql(f"UPDATE wf_bpmn_instance SET status='CANCELLED' WHERE instance_id={inst2}")
    st,_=call("/api/v1/workflow/process/start/999999999","POST",{},admin)
    check("start missing def 404",st==404,st)
    st,_=call("/api/v1/workflow/instance/updateState","POST",{"instanceId":999999999,"status":"COMPLETED"},admin)
    check("updateState missing 404",st==404,st)
    task_id=mk_task(inst_id)
    st,r=call("/api/v1/workflow/task/claim","POST",{"taskId":task_id},admin)
    d=r.get("data") or {}
    check("claim -> CLAIMED assignee 1",st==200 and d.get("status")=="CLAIMED" and d.get("assignee_id")==1,r)
    st,r=call("/api/v1/workflow/task/unClaim","POST",{"taskId":task_id},admin)
    d=r.get("data") or {}
    check("unClaim -> PENDING assignee null",st==200 and d.get("status")=="PENDING" and d.get("assignee_id") is None,r)
    st,r=call("/api/v1/workflow/task/transfer","POST",{"taskId":task_id,"assigneeId":2,"comment":"转办"},admin)
    d=r.get("data") or {}
    check("transfer -> CLAIMED assignee 2",st==200 and d.get("status")=="CLAIMED" and d.get("assignee_id")==2 and d.get("comment")=="转办",r)
    st,_=call("/api/v1/workflow/task/transfer","POST",{"taskId":task_id},admin)
    check("transfer missing assignee 400",st==400,st)
    st,r=call("/api/v1/workflow/task/delegate","POST",{"taskId":task_id,"assigneeId":3},admin)
    d=r.get("data") or {}
    check("delegate -> DELEGATED assignee 3",st==200 and d.get("status")=="DELEGATED" and d.get("assignee_id")==3,r)
    st,r=call("/api/v1/workflow/task/return","POST",{"taskId":task_id,"comment":"退回修改"},admin)
    d=r.get("data") or {}
    check("return -> RETURNED with complete_time",st==200 and d.get("status")=="RETURNED" and d.get("complete_time") is not None and d.get("comment")=="退回修改",r)
    st,r=call("/api/v1/workflow/task/resubmit","POST",{"taskId":task_id},admin)
    d=r.get("data") or {}
    check("resubmit -> PENDING cleared",st==200 and d.get("status")=="PENDING" and d.get("decision") is None and d.get("complete_time") is None,r)
    st,r=call("/api/v1/workflow/task/reject","POST",{"taskId":task_id,"decision":"REJECT","comment":"不同意"},admin)
    d=r.get("data") or {}
    check("reject -> REJECTED",st==200 and d.get("status")=="REJECTED" and d.get("decision")=="REJECT",r)
    st,r=call("/api/v1/workflow/task/refuse","POST",{"taskId":task_id,"comment":"拒绝"},admin)
    d=r.get("data") or {}
    check("refuse -> REJECTED",st==200 and d.get("status")=="REJECTED" and d.get("comment")=="拒绝",r)
    st,r=call("/api/v1/workflow/task/complete","POST",{"taskId":task_id,"decision":"AGREE","comment":"同意"},admin)
    d=r.get("data") or {}
    check("complete -> COMPLETED complete_by 1",st==200 and d.get("status")=="COMPLETED" and d.get("complete_by")==1 and d.get("decision")=="AGREE",r)
    st,_=call("/api/v1/workflow/task/complete","POST",{"taskId":999999999},admin)
    check("task action missing 404",st==404,st)
    st,_=call("/api/v1/workflow/instance/updateState","POST",{"instanceId":inst_id,"status":"BOGUS"},admin)
    check("updateState invalid status 400",st==400,st)
    st,r=call("/api/v1/workflow/instance/updateState","POST",{"instanceId":inst_id,"status":"SUSPENDED"},admin)
    d=r.get("data") or {}
    check("updateState SUSPENDED clears end_time",st==200 and d.get("status")=="SUSPENDED" and d.get("end_time") is None,r)
    st,r=call("/api/v1/workflow/instance/updateState","POST",{"instanceId":inst_id,"status":"COMPLETED"},admin)
    d=r.get("data") or {}
    check("updateState COMPLETED sets end_time",st==200 and d.get("status")=="COMPLETED" and d.get("end_time") is not None,r)
    psql(f"UPDATE wf_bpmn_instance SET status='RUNNING', end_time=NULL WHERE instance_id={inst_id}")
    st,r=call("/api/v1/workflow/instance/stopProcessInstance","POST",{"taskId":task_id},admin)
    d=r.get("data") or {}
    check("stopProcessInstance by taskId -> STOPPED",st==200 and d.get("status")=="STOPPED" and d.get("end_time") is not None,r)
    psql(f"UPDATE wf_bpmn_instance SET status='RUNNING', end_time=NULL WHERE instance_id={inst_id}")
    st,r=call("/api/v1/workflow/task/recallProcess","POST",{"taskId":task_id},admin)
    d=r.get("data") or {}
    check("recallProcess by taskId -> STOPPED",st==200 and d.get("instance_id")==inst_id and d.get("status")=="STOPPED",r)
    st,_=call("/api/v1/workflow/instance/stopProcessInstance","POST",{"instanceId":999999999},admin)
    check("stopProcessInstance missing 404",st==404,st)
    st,_=call("/api/v1/workflow/process/ddtobpmn","POST",{},admin)
    check("unknown process POST action 400",st==400,st)
    psql(f"UPDATE wf_bpmn_instance SET status='RUNNING', end_time=NULL WHERE instance_id={inst_id}")
    st,r=call(f"/api/v1/workflow/process/instance/{inst_id}","DELETE",None,admin)
    check("process/instance/{ids} -> CANCELLED",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT status FROM wf_bpmn_instance WHERE instance_id={inst_id}")=="CANCELLED",r)
    task_id=mk_task(inst_id,"approve2")
    st,r=call("/api/v1/workflow/task/delete","DELETE",{"taskIds":[task_id]},admin)
    check("task/delete removes row",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT COUNT(*) FROM wf_bpmn_task WHERE task_id={task_id}")=="0",r)
    st,r=call("/api/v1/workflow/instance/delete","DELETE",{"instanceIds":[inst_id]},admin)
    check("instance/delete -> CANCELLED",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT status FROM wf_bpmn_instance WHERE instance_id={inst_id}")=="CANCELLED",r)
finally:
    cleanup()
print(f"PHASE135 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
