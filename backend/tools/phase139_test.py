#!/usr/bin/env python3
"""hede_ERP Day 138 验证：工作流流程配置 CRUD、操作规则/自定义字段编辑、默认操作项与级联删除。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); MODEL="model-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase139"})
    return r["data"]["access_token"]
admin=login("admin")
cid=0
def cleanup():
    if cid:
        psql(f"DELETE FROM wf_operate_rule WHERE config_id={cid}; DELETE FROM wf_custom_rule WHERE config_id={cid}; DELETE FROM wf_flow_config WHERE id={cid};")
    psql(f"DELETE FROM wf_flow_config WHERE model_id='{MODEL}'")
cleanup()
try:
    st,_=call("/api/v1/workflow/flowConfig","POST",{"nodeKey":"n1"},admin)
    check("create flowConfig missing modelId 400",st==400,st)
    st,_=call("/api/v1/workflow/flowConfig","POST",{"modelId":MODEL},admin)
    check("create flowConfig missing nodeKey 400",st==400,st)
    st,r=call("/api/v1/workflow/flowConfig","POST",{"modelId":MODEL,"nodeKey":"n1","nodeName":"申请节点","formKey":"leaveForm","appType":"PC"},admin)
    d=r.get("data") or {}; cid=d.get("id") or 0
    check("create flowConfig 200 real row",st==200 and cid and d.get("model_id")==MODEL and d.get("node_key")=="n1" and d.get("node_name")=="申请节点" and d.get("app_type")=="PC",r)
    st,r=call(f"/api/v1/workflow/flowConfig/{cid}",token=admin)
    check("flowConfig detail",st==200 and r["data"]["id"]==cid and r["data"]["form_key"]=="leaveForm",r)
    st,r=call(f"/api/v1/workflow/flowConfig/list?modelId={MODEL}",token=admin)
    check("flowConfig list filters modelId",st==200 and [x["id"] for x in r["data"]["items"]]==[cid],r)
    st,r=call(f"/api/v1/workflow/flowConfig/list?nodeKey=n1&modelId={MODEL}",token=admin)
    check("flowConfig list combo modelId+nodeKey uses modelId",st==200 and r["data"]["total"]>=1 and any(x["id"]==cid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/workflow/flowConfig/list?nodeKey=zzz-"+TAG,token=admin)
    check("flowConfig list nodeKey filter empty",st==200 and r["data"]["total"]==0,r)
    st,r=call("/api/v1/workflow/flowConfig/list?appType=PC",token=admin)
    check("flowConfig list appType filter includes row",st==200 and any(x["id"]==cid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/workflow/flowConfig","PUT",{"id":cid,"nodeName":"申请节点V2"},admin)
    check("update flowConfig nodeName",st==200 and r["data"]["node_name"]=="申请节点V2",r)
    st,_=call("/api/v1/workflow/flowConfig/getConfigRule?configId=999999999",token=admin)
    check("getConfigRule missing 404",st==404,st)
    st,r=call(f"/api/v1/workflow/flowConfig/getConfigRule?configId={cid}",token=admin)
    d=r.get("data") or {}
    check("getConfigRule initial empty rules + defaultOperates list",st==200 and d["config"]["id"]==cid and d["operateRules"]==[] and d["customRules"]==[] and isinstance(d.get("defaultOperates"),list),r)
    st,_=call("/api/v1/workflow/flowConfig/editConfigRule","POST",{"configId":cid,"operateRules":[{"opeName":"缺类型"}]},admin)
    check("editConfigRule invalid operate rule 400",st==400,st)
    st,_=call("/api/v1/workflow/flowConfig/editConfigRule","POST",{"configId":cid,"customRules":[{"colName":"缺编码"}]},admin)
    check("editConfigRule invalid custom rule 400",st==400,st)
    check("validation failure leaves rules untouched",psql(f"SELECT COUNT(*) FROM wf_operate_rule WHERE config_id={cid}")=="0" and psql(f"SELECT COUNT(*) FROM wf_custom_rule WHERE config_id={cid}")=="0")
    ops=[{"opeType":"approve","opeName":"同意","isEnable":"0","sort":1},{"opeType":"reject","opeName":"驳回","isEnable":"1","sort":2}]
    cus=[{"colCode":"days","colName":"天数","javaType":"Integer","javaField":"days","attribute":"2","sort":1},{"colCode":"reason","colName":"事由","javaType":"String","javaField":"reason","attribute":"1","sort":2}]
    st,r=call("/api/v1/workflow/flowConfig/editConfigRule","POST",{"configId":cid,"operateRules":ops,"customRules":cus},admin)
    d=r.get("data") or {}
    check("editConfigRule saves 2 operate + 2 custom",st==200 and len(d["operateRules"])==2 and len(d["customRules"])==2 and [x["ope_type"] for x in d["operateRules"]]==["approve","reject"] and [x["col_code"] for x in d["customRules"]]==["days","reason"],r)
    check("operate rule sort/enable/name persisted",psql(f"SELECT string_agg(ope_type||':'||ope_name||':'||is_enable||':'||sort, ',' ORDER BY sort) FROM wf_operate_rule WHERE config_id={cid}")=="approve:同意:0:1,reject:驳回:1:2")
    check("custom rule javaType/attribute persisted",psql(f"SELECT string_agg(col_code||':'||java_type||':'||attribute||':'||sort, ',' ORDER BY sort) FROM wf_custom_rule WHERE config_id={cid}")=="days:Integer:2:1,reason:String:1:2")
    st,r=call("/api/v1/workflow/flowConfig/editConfigRule","POST",{"configId":cid,"operateRules":[{"opeType":"approve","opeName":"同意2"}],"customRules":[{"colCode":"days","colName":"天数2","attribute":"1"}],"defaultOperates":[]},admin)
    d=r.get("data") or {}
    check("editConfigRule replaces old rules",st==200 and len(d["operateRules"])==1 and len(d["customRules"])==1 and d["operateRules"][0]["ope_name"]=="同意2" and d["customRules"][0]["col_name"]=="天数2",r)
    check("old rule rows removed exact count 1",psql(f"SELECT COUNT(*) FROM wf_operate_rule WHERE config_id={cid}")=="1" and psql(f"SELECT COUNT(*) FROM wf_custom_rule WHERE config_id={cid}")=="1")
    st,r=call(f"/api/v1/workflow/flowConfig/getConfigRule?configId={cid}",token=admin)
    check("getConfigRule reflects persisted replacement",st==200 and len(r["data"]["operateRules"])==1 and r["data"]["customRules"][0]["col_code"]=="days",r)
    st,_=call("/api/v1/workflow/flowConfig/editConfigRule","POST",{"operateRules":[]},admin)
    check("editConfigRule missing configId 400",st==400,st)
    st,_=call("/api/v1/workflow/flowConfig/editConfigRule","POST",{"configId":999999999,"operateRules":[]},admin)
    check("editConfigRule missing config 404",st==404,st)
    st,r=call(f"/api/v1/workflow/flowConfig/{cid}","DELETE",None,admin)
    check("delete flowConfig cascades rules",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT COUNT(*) FROM wf_flow_config WHERE id={cid}")=="0" and psql(f"SELECT COUNT(*) FROM wf_operate_rule WHERE config_id={cid}")=="0" and psql(f"SELECT COUNT(*) FROM wf_custom_rule WHERE config_id={cid}")=="0",r)
    st,_=call(f"/api/v1/workflow/flowConfig/{cid}","DELETE",None,admin)
    check("delete missing flowConfig 404",st==404,st)
    st,_=call(f"/api/v1/workflow/flowConfig/getConfigRule?configId={cid}",token=admin)
    check("getConfigRule after delete 404",st==404,st)
finally:
    cleanup()
print(f"PHASE139 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
