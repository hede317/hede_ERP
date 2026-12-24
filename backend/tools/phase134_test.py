#!/usr/bin/env python3
"""hede_ERP Day 133 验证：AI 流程执行生成节点运行、实例状态、停止/重试、测试运行、Webhook。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time())%1000000); KEY="p134-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase134"})
    return r["data"]["access_token"]
admin=login("admin")
fid=0; insts=set()
def cleanup():
    if fid:
        for iid in insts: psql(f"DELETE FROM ai_flow_node_run WHERE instance_id={iid}; DELETE FROM ai_flow_instance WHERE id={iid};")
        psql(f"DELETE FROM ai_flow_node_run WHERE flow_id={fid}; DELETE FROM ai_flow_instance WHERE flow_id={fid}; DELETE FROM ai_flow_version WHERE flow_id={fid}; DELETE FROM ai_flow WHERE id={fid};")
    for iid in psql(f"SELECT id FROM ai_flow_instance WHERE input_json LIKE '%{KEY}%'").split():
        psql(f"DELETE FROM ai_flow_node_run WHERE instance_id={iid}; DELETE FROM ai_flow_instance WHERE id={iid};")
cleanup()
try:
    cfg={"nodes":[{"id":"start","name":"开始","type":"START"},{"id":"code1","name":"脚本","type":"CODE"}]}
    st,r=call("/api/v1/ai/flow","POST",{"flowName":"P134 流程","flowKey":KEY,"description":"test","configJson":json.dumps(cfg)},admin)
    d=r.get("data") or {}; fid=d.get("id") or d.get("flowId") or 0
    check("create flow DRAFT v1",st==200 and fid and d.get("status")=="DRAFT" and d.get("version")==1,r)
    st,r=call("/api/v1/ai/flow/publish","POST",{"id":fid},admin)
    check("publish flow -> version 2",st==200 and r["data"]["status"]=="PUBLISHED" and r["data"]["version"]==2,r)
    st,r=call(f"/api/v1/ai/flow/{fid}/versions",token=admin)
    vids=[x["id"] for x in r["data"]["items"]]
    check("versions list has 1 row",st==200 and len(vids)==1,r)
    st,r=call(f"/api/v1/ai/flow/version/{vids[0]}",token=admin)
    check("version detail config nodes 2",st==200 and len(json.loads(r["data"]["config_json"])["nodes"])==2,r)
    st,_=call("/api/v1/ai/flow/version/999999999",token=admin)
    check("missing version 404",st==404,st)
    st,r=call("/api/v1/ai/flow/run","POST",{"flowId":fid,"input":{"q":KEY}},admin)
    inst=(r.get("data") or {}); iid=inst.get("id"); iid and insts.add(iid)
    check("run flow -> SUCCESS node_total 2",st==200 and iid and inst.get("status")=="SUCCESS" and inst.get("node_total")==2 and inst.get("node_success")==2 and inst.get("node_failed")==0,r)
    st,r=call(f"/api/v1/ai/flow/instance/{iid}",token=admin)
    nodes=r["data"].get("nodes",[])
    check("instance detail has 2 SUCCESS node runs",st==200 and len(nodes)==2 and all(n["status"]=="SUCCESS" for n in nodes) and nodes[0]["node_id"]=="start",r)
    st,r=call(f"/api/v1/ai/flow/instance/{iid}/nodes",token=admin)
    check("instance nodes endpoint 2 items",st==200 and len(r["data"]["items"])==2 and [x["node_id"] for x in r["data"]["items"]]==["start","code1"],r)
    st,_=call("/api/v1/ai/flow/stop","POST",{"instanceId":iid},admin)
    check("stop SUCCESS instance 400",st==400,st)
    st,r=call(f"/api/v1/ai/flow/instance/{iid}/retry","POST",{},admin)
    newid=(r.get("data",{}).get("run") or {}).get("id"); newid and insts.add(newid)
    check("retry SUCCESS creates new SUCCESS run",st==200 and r["data"]["retried"] is True and newid and (r["data"]["run"] or {}).get("status")=="SUCCESS",r)
    rc=psql(f"SELECT retry_count FROM ai_flow_node_run WHERE instance_id={iid} ORDER BY id LIMIT 1")
    check("old node runs retry_count incremented",rc=="1",rc)
    st,r=call("/api/v1/ai/flow/run-test","POST",{"input":{"x":1},"configJson":json.dumps({"nodes":[{"id":"n1","name":"节点1","type":"TOOL"}]})},admin)
    tid=(r.get("data") or {}).get("id"); tid and insts.add(tid)
    check("run-test standalone flow_id 0 TEST SUCCESS node_total1",st==200 and tid and r["data"]["flow_id"]==0 and r["data"]["trigger_type"]=="TEST" and r["data"]["node_total"]==1 and r["data"]["status"]=="SUCCESS",r)
    st,_=call("/api/v1/ai/flow/run-test","POST",{"configJson":"[]"},admin)
    check("run-test non-object config 400",st==400,st)
    st,_=call("/api/v1/ai/flow/run","POST",{"flowId":999999999},admin)
    check("run missing flow 404",st==404,st)
    st,_=call("/api/v1/ai/flow/webhook/no-such-key-"+TAG,"POST",{"x":1},admin)
    check("webhook unknown key 404",st==404,st)
    st,r=call(f"/api/v1/ai/flow/webhook/{KEY}","POST",{"x":KEY},admin)
    wid=(r.get("data") or {}).get("id"); wid and insts.add(wid)
    check("webhook creates WEBHOOK SUCCESS instance",st==200 and wid and r["data"]["trigger_type"]=="WEBHOOK" and r["data"]["status"]=="SUCCESS" and r["data"]["node_total"]==2,r)
    st,_=call("/api/v1/ai/flow/stop","POST",{"instanceId":999999999},admin)
    check("stop missing instance 404",st==404,st)
    st,_=call("/api/v1/ai/flow/offline","POST",{"flowId":fid},admin)
    st,r=call("/api/v1/ai/flow/run","POST",{"flowId":fid,"input":{}},admin)
    check("offline flow not runnable 400",st==400,st)
finally:
    cleanup()
print(f"PHASE134 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
