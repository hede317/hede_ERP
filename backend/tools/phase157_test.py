#!/usr/bin/env python3
"""hede_ERP Day 156 验证：PRO 流转卡（创建/继承工单工序/发布/过站/完工/关闭/条码/标签/操作员/阶段发布）与 SN 序列号（生成/手工/列表/导出/完工/报废/发货/追溯）。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
WO=9901571; PRC1=9901571; PRC2=9901572; WORKER=9901571; SK=9901571; C1=9901571; C2=9901572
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
    else: F+=1; print("  FAIL ",n,str(d)[:700])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase157"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM pro_sn WHERE sn_code LIKE 'SNTAG-%' OR sn_code LIKE 'MAN-%' OR sn_code LIKE 'CHILD-%' OR card_id IN ({C1},{C2});
DELETE FROM pro_stage_release WHERE card_id IN ({C1},{C2});
DELETE FROM pro_flow_card_step WHERE card_id IN ({C1},{C2});
DELETE FROM pro_flow_card WHERE card_id IN ({C1},{C2});
DELETE FROM pro_work_order_step WHERE mes_wo_id={WO};
DELETE FROM pro_work_order WHERE mes_wo_id={WO};
DELETE FROM sch_worker_skill WHERE worker_id={WORKER} OR skill_id={SK};
DELETE FROM sch_worker WHERE worker_id={WORKER};
DELETE FROM bd_process WHERE process_id IN ({PRC1},{PRC2});""")
cleanup()
def close(a,b,tol=0.01): return a is not None and abs(float(a)-b)<=tol
try:
    # fixtures
    psql(f"INSERT INTO bd_process(process_id,tenant_id,process_code,process_name,process_category,del_flag) VALUES ({PRC1},'000000','OP1-{TAG}','下料','PRODUCTION','0'),({PRC2},'000000','OP2-{TAG}','装配','PRODUCTION','0');")
    psql(f"INSERT INTO pro_work_order(mes_wo_id,tenant_id,wo_no,material_id,material_code,material_name,planned_qty,completed_qty,scrap_qty,wo_status,del_flag) VALUES ({WO},'000000','WO-{TAG}',8701,'M-001','壳体',5,0,0,'RELEASED','0');")
    psql(f"INSERT INTO pro_work_order_step(step_id,tenant_id,mes_wo_id,sequence_num,process_id,process_code,process_name,planned_qty,step_status,del_flag) VALUES (9901571,'000000',{WO},10,{PRC1},'OP1-{TAG}','下料',5,'PENDING','0'),(9901572,'000000',{WO},20,{PRC2},'OP2-{TAG}','装配',5,'PENDING','0');")
    psql(f"INSERT INTO sch_worker(worker_id,tenant_id,worker_code,user_name,skill_level,work_status,del_flag) VALUES ({WORKER},'000000','W-{TAG}','张三','SENIOR','ACTIVE','0');")
    psql(f"INSERT INTO sch_worker_skill(skill_id,tenant_id,worker_id,worker_name,process_id,process_code,process_name,skill_level,skill_score,certified,del_flag) VALUES ({SK},'000000',{WORKER},'张三',{PRC1},'OP1-{TAG}','下料','SENIOR',90,1,'0');")
    # ================= FLOW CARD =================
    st,r=call("/api/v1/mes/pro/flow-card","POST",{"cardId":C1,"mesWoId":WO},admin)
    d=r.get("data") or {}
    steps=d.get("steps") or []
    check("card create inherits work order and steps",st==200 and d.get("card_id")==C1 and d.get("card_no")=="FC-9901571" and d.get("barcode")=="FC-9901571" and d.get("wo_no")==f"WO-{TAG}" and int(d.get("material_id") or 0)==8701 and d.get("material_name")=="壳体" and close(d.get("planned_qty"),5.0) and d.get("card_status")=="CREATED" and d.get("stepCount")==2 and len(steps)==2 and steps[0]["process_name"]=="下料" and steps[0]["step_status"]=="PENDING" and int(steps[0]["sequence_num"])==10 and int(steps[0]["wo_step_id"])==9901571,r)
    S1=steps[0]["step_record_id"]; S2=steps[1]["step_record_id"]
    st,r=call("/api/v1/mes/pro/flow-card","POST",{"mesWoId":WO,"cardId":C2,"plannedQty":2,"steps":[{"processId":PRC1,"processCode":"OP1","processName":"下料","sequenceNum":1,"plannedQty":2},{"processId":PRC2,"processCode":"OP2","processName":"装配","sequenceNum":2,"plannedQty":2}]},admin)
    d2=r.get("data") or {}; steps2=d2.get("steps") or []
    check("card create explicit steps",st==200 and d2.get("card_id")==C2 and d2.get("stepCount")==2 and close(d2.get("planned_qty"),2.0) and steps2[0]["step_status"]=="PENDING" and steps2[0]["process_name"]=="下料" and int(steps2[0]["process_id"])==PRC1,r)
    S21=steps2[0]["step_record_id"]; S22=steps2[1]["step_record_id"]
    st,r=call("/api/v1/mes/pro/flow-card/list?keyword=FC-9901571",token=admin)
    check("card list keyword",st==200 and any(x["card_id"]==C1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/flow-card/export","POST",{"mesWoId":WO},admin)
    check("card export",st==200 and r["data"].get("exported") is True and r["data"]["total"]>=2 and any(x["card_id"]==C1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/flow-card/by-wo/{WO}",token=admin)
    check("card by-wo",st==200 and r["data"]["total"]>=2 and any(x["card_id"]==C1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/flow-card/by-barcode/FC-9901571",token=admin)
    check("card by-barcode",st==200 and r["data"]["card_id"]==C1 and len(r["data"].get("steps") or [])==2,r)
    st,r=call(f"/api/v1/mes/pro/flow-card/by-barcode/NOPE-{TAG}",token=admin)
    check("card by-barcode missing 404",st==404,st)
    st,r=call(f"/api/v1/mes/pro/flow-card/{C1}",token=admin)
    check("card detail",st==200 and r["data"]["stepCount"]==2,r)
    st,r=call(f"/api/v1/mes/pro/flow-card/{C1}/label",token=admin)
    check("card label",st==200 and r["data"]["barcode"]=="FC-9901571" and "CARD:FC-9901571" in (r["data"].get("qrText") or "") and r["data"].get("labelTitle")=="流转卡",r)
    st,r=call(f"/api/v1/mes/pro/flow-card/{C1}/steps/{S1}/operators",token=admin)
    check("card step operators",st==200 and r["data"]["total"]>=1 and any(int(x["worker_id"])==WORKER and x["user_name"]=="张三" and int(x["certified"])==1 for x in r["data"]["items"]),r)
    # release
    st,r=call(f"/api/v1/mes/pro/flow-card/release/{C1}","PUT",{},admin)
    check("card release",st==200 and r["data"]["card_status"]=="RELEASED",r)
    st,r=call(f"/api/v1/mes/pro/flow-card/release/{C1}","PUT",{},admin)
    check("card release twice 400",st==400,st)
    # entry/exit checks
    st,r=call("/api/v1/mes/pro/flow-card/entry","POST",{"cardId":C1,"stepId":S1,"result":"PASS","remark":"首件OK"},admin)
    check("card entry check",st==200 and r["data"]["step"]["entry_check_result"]=="PASS" and r["data"]["step"]["entry_check_remark"]=="首件OK",r)
    st,r=call("/api/v1/mes/pro/flow-card/entry","POST",{"cardId":C1,"stepId":S1,"result":"BAD"},admin)
    check("card entry invalid result 400",st==400,st)
    st,r=call("/api/v1/mes/pro/flow-card/entry","POST",{"cardId":C1,"stepId":999999,"result":"PASS"},admin)
    check("card entry unknown step 404",st==404,st)
    # start / complete step
    st,r=call("/api/v1/mes/pro/flow-card/start-step","PUT",{"cardId":C1,"stepId":S1,"operatorId":WORKER,"operatorName":"张三"},admin)
    check("card start step",st==200 and r["data"]["step"]["step_status"]=="IN_PROGRESS" and r["data"]["step"]["actual_start_time"] and r["data"]["step"]["operator_name"]=="张三" and r["data"]["card"]["card_status"]=="IN_PROGRESS" and int(r["data"]["card"]["current_step_id"])==int(S1) and int(r["data"]["card"]["current_step_seq"])==10,r)
    st,r=call("/api/v1/mes/pro/flow-card/start-step","PUT",{"cardId":C1,"stepId":S1},admin)
    check("card start step twice 400",st==400,st)
    st,r=call("/api/v1/mes/pro/flow-card/complete-step","PUT",{"cardId":C1,"stepId":S2},admin)
    check("card complete step pending 400",st==400,st)
    st,r=call("/api/v1/mes/pro/flow-card/complete-step","PUT",{"cardId":C1,"stepId":S1,"goodQty":4,"defectQty":0,"scrapQty":1},admin)
    check("card complete step with quantities",st==200 and r["data"]["step"]["step_status"]=="COMPLETED" and r["data"]["step"]["actual_end_time"] and close(r["data"]["step"]["good_qty"],4.0) and close(r["data"]["step"]["scrap_qty"],1.0) and close(r["data"]["card"]["completed_qty"],4.0) and close(r["data"]["card"]["scrap_qty"],1.0),r)
    st,r=call(f"/api/v1/mes/pro/flow-card/complete/{C1}","PUT",{},admin)
    check("card complete with pending step 400",st==400,st)
    st,r=call("/api/v1/mes/pro/flow-card/exit","POST",{"cardId":C1,"stepId":S1,"result":"PASS","remark":"转序"},admin)
    check("card exit check",st==200 and r["data"]["step"]["exit_check_result"]=="PASS" and r["data"]["step"]["exit_check_remark"]=="转序",r)
    # skip second step
    st,r=call("/api/v1/mes/pro/flow-card/skip","POST",{"cardId":C1,"stepId":S2},admin)
    check("card skip missing reason 400",st==400,st)
    st,r=call("/api/v1/mes/pro/flow-card/skip","POST",{"cardId":C1,"stepId":S2,"skipReason":"免检"},admin)
    check("card skip step",st==200 and r["data"]["step"]["step_status"]=="SKIPPED" and r["data"]["step"]["skip_reason"]=="免检",r)
    st,r=call("/api/v1/mes/pro/flow-card/start-step","PUT",{"cardId":C1,"stepId":S2},admin)
    check("card start skipped 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/flow-card/complete/{C1}","PUT",{},admin)
    check("card complete",st==200 and r["data"]["card"]["card_status"]=="COMPLETED" and close(r["data"]["card"]["completed_qty"],4.0) and r["data"]["stepCount"]==2,r)
    st,r=call(f"/api/v1/mes/pro/flow-card/close/{C1}","PUT",{},admin)
    check("card close",st==200 and r["data"]["card_status"]=="CLOSED",r)
    st,r=call(f"/api/v1/mes/pro/flow-card/close/{C1}","PUT",{},admin)
    check("card close twice 400",st==400,st)
    # C2: entry fail / exit / start / default qty / complete all / complete card
    st,r=call(f"/api/v1/mes/pro/flow-card/release/{C2}","PUT",{},admin)
    check("card2 release",st==200 and r["data"]["card_status"]=="RELEASED",r)
    st,r=call("/api/v1/mes/pro/flow-card/entry","POST",{"cardId":C2,"stepId":S21,"result":"FAIL","remark":"尺寸偏差"},admin)
    check("card2 entry FAIL recorded",st==200 and r["data"]["step"]["entry_check_result"]=="FAIL",r)
    st,r=call("/api/v1/mes/pro/flow-card/exit","POST",{"cardId":C2,"stepId":S21,"result":"PASS"},admin)
    check("card2 exit PASS",st==200 and r["data"]["step"]["exit_check_result"]=="PASS",r)
    st,r=call("/api/v1/mes/pro/flow-card/start-step","PUT",{"cardId":C2,"stepId":S21},admin)
    check("card2 start step",st==200 and r["data"]["step"]["step_status"]=="IN_PROGRESS",r)
    st,r=call("/api/v1/mes/pro/flow-card/complete-step","PUT",{"cardId":C2,"stepId":S21},admin)
    check("card2 default step qty",st==200 and r["data"]["step"]["step_status"]=="COMPLETED" and close(r["data"]["step"]["good_qty"],2.0) and close(r["data"]["card"]["completed_qty"],2.0),r)
    st,r=call("/api/v1/mes/pro/flow-card/start-step","PUT",{"cardId":C2,"stepId":S22},admin)
    check("card2 start second step",st==200 and r["data"]["card"]["current_step_seq"]==2,r)
    st,r=call("/api/v1/mes/pro/flow-card/complete-step","PUT",{"cardId":C2,"stepId":S22,"goodQty":1,"defectQty":1,"scrapQty":0},admin)
    check("card2 complete second step accumulate",st==200 and close(r["data"]["card"]["completed_qty"],3.0),r)
    st,r=call(f"/api/v1/mes/pro/flow-card/complete/{C2}","PUT",{},admin)
    check("card2 complete",st==200 and r["data"]["card"]["card_status"]=="COMPLETED",r)
    # stage release
    st,r=call(f"/api/v1/mes/pro/flow-card/{C1}/stage-release",token=admin)
    check("stage release initially null",st==200 and r["data"] is None,r)
    st,r=call(f"/api/v1/mes/pro/flow-card/{C1}/stage-release","POST",{"payload":{"line":"A","qty":5}},admin)
    d=r.get("data") or {}
    check("stage release post",st==200 and d.get("released") is True and d.get("card_id")==C1 and d.get("mes_wo_id")==WO and str(d.get("event_id") or "").isdigit() and len(str(d.get("content_hash") or "").strip())==32 and (d.get("payload") or {}).get("line")=="A",r)
    ev1=d.get("event_id"); h1=d.get("content_hash")
    st,r=call(f"/api/v1/mes/pro/flow-card/{C1}/stage-release","POST",{"payload":{"line":"B","qty":6}},admin)
    d=r.get("data") or {}
    check("stage release upsert updates",st==200 and int(d.get("event_id"))==int(ev1)+1 and d.get("content_hash")!=h1 and (d.get("payload") or {}).get("line")=="B",r)
    st,r=call(f"/api/v1/mes/pro/flow-card/{C1}/stage-release",token=admin)
    check("stage release get latest",st==200 and (r["data"].get("payload") or {}).get("line")=="B" and int(r["data"]["card_id"])==C1,r)
    st,r=call(f"/api/v1/mes/pro/flow-card/{C2}/stage-release","POST",{"contentHash":"a"*64,"payload":{"x":1}},admin)
    check("stage release custom hash",st==200 and r["data"]["content_hash"]=="a"*64 and int(r["data"]["event_id"])>int(ev1),r)
    # ================= SN =================
    st,r=call(f"/api/v1/mes/pro/sn/generate-options/{C1}",token=admin)
    d=r.get("data") or {}
    check("sn generate options",st==200 and d.get("cardId")==C1 and d.get("cardNo")=="FC-9901571" and close(d.get("plannedQty"),5.0) and d.get("generatedCount")==0 and close(d.get("remainingQty"),5.0) and d.get("canGenerate") is True,r)
    st,r=call("/api/v1/mes/pro/sn/generate","POST",{"cardId":C1,"count":2,"snPrefix":"SNTAG-"},admin)
    d=r.get("data") or {}; its=d.get("items") or []
    check("sn generate 2",st==200 and d.get("generated")==2 and len(its)==2 and its[0]["sn_code"]=="SNTAG-00001" and its[1]["sn_code"]=="SNTAG-00002" and its[0]["sn_status"]=="IN_PRODUCTION" and its[0]["source"]=="GENERATE" and int(its[0]["mes_wo_id"])==WO and int(its[0]["card_id"])==C1 and int(its[0]["material_id"])==8701 and its[0].get("production_date") and int(its[0]["identity_version"])==1 and its[0]["handoff_status"]=="NONE",r)
    SN1=its[0]["sn_id"]; SN2=its[1]["sn_id"]
    st,r=call(f"/api/v1/mes/pro/sn/generate-options/{C1}",token=admin)
    check("sn options after generate",st==200 and r["data"]["generatedCount"]==2 and close(r["data"]["remainingQty"],3.0),r)
    st,r=call("/api/v1/mes/pro/sn/generate","POST",{"cardId":C1,"count":4},admin)
    check("sn generate exceeds remaining 400",st==400,st)
    st,r=call("/api/v1/mes/pro/sn/generate","POST",{"cardId":C1},admin)
    d=r.get("data") or {}; its=d.get("items") or []
    check("sn generate default remaining 3",st==200 and d.get("generated")==3 and [x["sn_code"] for x in its]==["FC-9901571-00003","FC-9901571-00004","FC-9901571-00005"],r)
    st,r=call(f"/api/v1/mes/pro/sn/generate-options/{C1}",token=admin)
    check("sn options exhausted",st==200 and r["data"]["generatedCount"]==5 and close(r["data"]["remainingQty"],0.0) and r["data"]["canGenerate"] is False,r)
    st,r=call("/api/v1/mes/pro/sn/generate","POST",{"cardId":C1,"count":1},admin)
    check("sn generate none remaining 400",st==400,st)
    # manual sn
    st,r=call("/api/v1/mes/pro/sn","POST",{},admin)
    check("sn manual missing snCode 400",st==400,st)
    st,r=call("/api/v1/mes/pro/sn","POST",{"snCode":f"MAN-{TAG}"},admin)
    check("sn manual missing material 400",st==400,st)
    st,r=call("/api/v1/mes/pro/sn","POST",{"snCode":f"MAN-{TAG}","cardId":C1},admin)
    d=r.get("data") or {}; SNM=d.get("sn_id")
    check("sn manual create with card defaults",st==200 and d.get("sn_code")==f"MAN-{TAG}" and d.get("source")=="MANUAL" and d.get("sn_status")=="IN_PRODUCTION" and int(d.get("material_id") or 0)==8701 and int(d.get("mes_wo_id") or 0)==WO and d.get("card_no")=="FC-9901571",r)
    st,r=call("/api/v1/mes/pro/sn","POST",{"snCode":f"MAN-{TAG}","materialId":8701},admin)
    check("sn manual duplicate 400",st==400,st)
    st,r=call("/api/v1/mes/pro/sn","POST",{"snCode":f"CHILD-{TAG}","materialId":8702,"parentSnId":SN1,"parentSnCode":"SNTAG-00001"},admin)
    d=r.get("data") or {}; CHILD=d.get("sn_id")
    check("sn manual child create",st==200 and int(d.get("parent_sn_id"))==int(SN1) and d.get("parent_sn_code")=="SNTAG-00001",r)
    st,r=call("/api/v1/mes/pro/sn/list?keyword=SNTAG-",token=admin)
    check("sn list keyword",st==200 and r["data"]["total"]>=2 and all("SNTAG-" in x["sn_code"] for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/sn/list?cardId={C1}",token=admin)
    check("sn list card filter",st==200 and r["data"]["total"]>=5 and all(int(x["card_id"])==C1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/sn/export","POST",{"cardId":C1},admin)
    check("sn export",st==200 and r["data"].get("exported") is True and r["data"]["total"]>=5 and any(x["sn_id"]==SN1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/sn/{SN1}",token=admin)
    check("sn detail",st==200 and r["data"]["sn_code"]=="SNTAG-00001",r)
    st,r=call("/api/v1/mes/pro/sn/by-code/SNTAG-00002",token=admin)
    check("sn by-code",st==200 and r["data"]["sn_id"]==SN2,r)
    st,r=call(f"/api/v1/mes/pro/sn/by-code/NOPE-{TAG}",token=admin)
    check("sn by-code missing 404",st==404,st)
    # state transitions
    st,r=call(f"/api/v1/mes/pro/sn/ship/{SN1}","PUT",{},admin)
    check("sn ship from IN_PRODUCTION 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/sn/complete/{SN1}","PUT",{"currentStepSeq":2},admin)
    check("sn complete",st==200 and r["data"]["sn_status"]=="COMPLETED" and int(r["data"]["current_step_seq"])==2,r)
    st,r=call(f"/api/v1/mes/pro/sn/complete/{SN1}","PUT",{},admin)
    check("sn complete twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/sn/ship/{SN1}","PUT",{},admin)
    check("sn ship",st==200 and r["data"]["sn_status"]=="SHIPPED",r)
    st,r=call(f"/api/v1/mes/pro/sn/scrap/{SN1}","PUT",{},admin)
    check("sn scrap shipped 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/sn/scrap/{SN2}","PUT",{},admin)
    check("sn scrap",st==200 and r["data"]["sn_status"]=="SCRAPPED",r)
    st,r=call(f"/api/v1/mes/pro/sn/complete/{SN2}","PUT",{},admin)
    check("sn complete scrapped 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/sn/trace/{SN1}",token=admin)
    d=r.get("data") or {}
    check("sn trace",st==200 and d["sn"]["sn_id"]==SN1 and int(d["card"]["card_id"])==C1 and len(d["steps"])==2 and any(int(x["sn_id"])==int(CHILD) for x in d["children"]),r)
    st,r=call(f"/api/v1/mes/pro/sn/trace/{SNM}",token=admin)
    check("sn trace manual",st==200 and r["data"]["sn"]["sn_id"]==SNM and int(r["data"]["card"]["card_id"])==C1 and len(r["data"]["steps"])==2,r)
finally:
    cleanup()
print(f"PHASE157 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)