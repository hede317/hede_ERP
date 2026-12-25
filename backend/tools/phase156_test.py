#!/usr/bin/env python3
"""hede_ERP Day 155 验证：pro 第一批（MBOM、安灯、领料追溯、派工/报工/逆向/工装挂载周期、人员技能、参数限值、步骤校验规则、作业指引）。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request, urllib.parse
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
MB1=9901561; MB2=9901562; MB3=9901563; BOM=8601; BOM2=8602; BOM3=8603; BDL=9901561; PROC=9901561; PRC=6501
A1=9901561; A2=9901562; D1=9901561; D2=9901562; D3=9901563; D4=9901564; STEP=9901563; T5=9901565; T6=9901566
SK1=9901561; CR1=9901561; CR2=9901562; G1=9901561; G2=9901562
CONS1=9901561; CONS2=9901562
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
    else: F+=1; print("  FAIL ",n,str(d)[:600])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase156"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM pro_dispatch_report WHERE dispatch_id IN ({D1},{D2},{D3},{D4});
DELETE FROM tg_dispatch_tooling WHERE dispatch_id IN ({D1},{D2},{D3},{D4}) OR tooling_id IN ({T5},{T6});
DELETE FROM tg_tooling_event WHERE tooling_id IN ({T5},{T6});
DELETE FROM tg_tooling WHERE tooling_id IN ({T5},{T6});
DELETE FROM pro_dispatch WHERE dispatch_id IN ({D1},{D2},{D3},{D4});
DELETE FROM pro_andon WHERE andon_id IN ({A1},{A2});
DELETE FROM mes_mbom_line WHERE mbom_id IN ({MB1},{MB2},{MB3});
DELETE FROM mes_mbom WHERE mbom_id IN ({MB1},{MB2},{MB3});
DELETE FROM bd_bom_detail WHERE detail_id={BDL};
DELETE FROM sch_worker_skill WHERE worker_id=9001 OR skill_id={SK1};
DELETE FROM pro_parameter_limit WHERE process_id={PRC} AND point_id=1;
DELETE FROM pro_step_check_rule WHERE rule_id IN ({CR1},{CR2});
DELETE FROM pro_step_guide WHERE guide_id IN ({G1},{G2});
DELETE FROM pro_flow_card_step WHERE step_record_id={STEP};
DELETE FROM lt_wo_consumption WHERE consumption_id IN ({CONS1},{CONS2});
DELETE FROM bd_process WHERE process_id={PROC};""")
cleanup()
def close(a,b,tol=0.01): return a is not None and abs(float(a)-b)<=tol
try:
    # fixtures
    psql(f"INSERT INTO bd_process(process_id,tenant_id,process_code,process_name,process_category,del_flag) VALUES ({PROC},'000000','OP-{TAG}','焊接测试工序','PRODUCTION','0');")
    psql(f"INSERT INTO bd_bom_detail(detail_id,tenant_id,bom_id,child_material_id,quantity_per_parent,source_type,sort_order,status,del_flag) VALUES ({BDL},'000000',{BOM},8701,2,'SELF',1,1,'0');")
    psql(f"INSERT INTO pro_flow_card_step(step_record_id,tenant_id,card_id,card_no,mes_wo_id,wo_step_id,sequence_num,process_id,process_code,process_name,workcenter_id,workcenter_code,step_status,del_flag) VALUES ({STEP},'000000',51,'CARD-X',8801,1,10,{PRC},'OP-{TAG}','焊接','31','WC31','PENDING','0');")
    psql(f"INSERT INTO lt_wo_consumption(consumption_id,tenant_id,wo_id,lot_id,lot_code,material_id,consumed_qty,consumed_time,del_flag) VALUES ({CONS1},'000000',8801,9001,'LOT-{TAG}',8802,5,now(),'0'),({CONS2},'000000',8801,9002,'LOT-{TAG}',8802,3,now(),'0');")
    # ================= MBOM =================
    st,r=call("/api/v1/mes/pro/mbom","POST",{},admin)
    check("mbom missing bomId 400",st==400,st)
    st,r=call("/api/v1/mes/pro/mbom","POST",{"bomId":BOM,"lines":[{"childMaterialId":8701,"quantityPerParent":0}]},admin)
    check("mbom invalid line qty 400",st==400,st)
    st,r=call("/api/v1/mes/pro/mbom","POST",{"mbomId":MB1,"bomId":BOM,"routingId":6501,"mbomVersion":"1.0","remark":"试制","lines":[{"childMaterialId":8701,"quantityPerParent":2,"lossRate":0.02},{"childMaterialId":8702,"quantityPerParent":3,"processId":PRC}]},admin)
    d=r.get("data") or {}
    check("mbom create with lines",st==200 and d.get("mbom_id")==MB1 and d.get("mbom_status")=="DRAFT" and d.get("mbom_version")=="1.0" and d.get("lineCount")==2 and d["lines"][0]["child_material_id"]==8701 and float(d["lines"][0]["quantity_per_parent"])==2.0,r)
    st,r=call("/api/v1/mes/pro/mbom","POST",{"mbomId":MB2,"bomId":BOM2,"mbomVersion":"2.0","lines":[{"childMaterialId":8701,"quantityPerParent":1}]},admin)
    check("mbom create second",st==200 and r["data"]["lineCount"]==1,r)
    st,r=call("/api/v1/mes/pro/mbom","POST",{"mbomId":MB3,"bomId":BOM3,"mbomVersion":"3.0"},admin)
    check("mbom create empty",st==200 and r["data"]["lineCount"]==0,r)
    st,r=call("/api/v1/mes/pro/mbom/list?bomId=8601",token=admin)
    check("mbom list filter",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["mbom_id"]==MB1,r)
    st,r=call("/api/v1/mes/pro/mbom/byBom/8601",token=admin)
    check("mbom byBom",st==200 and r["data"]["total"]==1 and r["data"]["bomId"]==8601 and r["data"]["items"][0]["mbom_id"]==MB1,r)
    st,r=call(f"/api/v1/mes/pro/mbom/{MB1}",token=admin)
    check("mbom detail includes lines",st==200 and r["data"]["lineCount"]==2 and len(r["data"]["lines"])==2,r)
    st,r=call(f"/api/v1/mes/pro/mbom/verify/{MB1}",token=admin)
    check("mbom verify valid",st==200 and r["data"]["valid"] and r["data"]["issues"]==[] and r["data"]["lineCount"]==2 and close(r["data"]["totalQuantity"],5.0),r)
    st,r=call(f"/api/v1/mes/pro/mbom/verify/{MB3}",token=admin)
    check("mbom verify empty invalid",st==200 and not r["data"]["valid"] and "NO_LINES" in r["data"]["issues"],r)
    st,r=call(f"/api/v1/mes/pro/mbom/verify/{MB2}",token=admin)
    check("mbom verify total",st==200 and r["data"]["valid"] and close(r["data"]["totalQuantity"],1.0),r)
    st,r=call("/api/v1/mes/pro/mbom","PUT",{"mbomId":MB1,"remark":"改版","lines":[{"childMaterialId":8703,"quantityPerParent":4},{"childMaterialId":8704,"quantityPerParent":1}]},admin)
    check("mbom update replaces lines",st==200 and r["data"]["remark"]=="改版" and r["data"]["lineCount"]==2 and r["data"]["lines"][0]["child_material_id"]==8703 and close(r["data"]["lines"][0]["quantity_per_parent"],4.0),r)
    st,r=call(f"/api/v1/mes/pro/mbom/activate/{MB1}","PUT",{},admin)
    check("mbom activate",st==200 and r["data"]["mbom_status"]=="ACTIVE" and psql(f"SELECT mbom_status FROM mes_mbom WHERE mbom_id={MB1}")=="ACTIVE",r)
    st,r=call(f"/api/v1/mes/pro/mbom/erp-lines?bomId={BOM}",token=admin)
    check("mbom erp-lines",st==200 and r["data"]["total"]>=1 and any(int(x["detail_id"])==BDL for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/mbom/{MB2}","DELETE",token=admin)
    check("mbom delete soft with lines",st==200 and psql(f"SELECT del_flag FROM mes_mbom WHERE mbom_id={MB2}")=="1" and int(psql(f"SELECT count(*) FROM mes_mbom_line WHERE mbom_id={MB2} AND del_flag='1'"))==1,r)
    st,r=call(f"/api/v1/mes/pro/mbom/{MB2}",token=admin)
    check("deleted mbom 404",st==404,st)
    # ================= ANDON =================
    st,r=call("/api/v1/mes/pro/andon/call","POST",{},admin)
    check("andon missing callType 400",st==400,st)
    st,r=call("/api/v1/mes/pro/andon/call","POST",{"andonId":A1,"callType":"QUALITY","callReason":"尺寸超差","stationCode":"ST-01","mesWoId":8801,"woNo":"WO-AND"},admin)
    d=r.get("data") or {}
    check("andon call create",st==200 and d.get("andon_id")==A1 and d.get("andon_no")=="AND-9901561" and d.get("andon_status")=="OPEN" and d.get("caller_name")=="admin" and d.get("call_time") and d.get("caller_id")==1,r)
    st,r=call("/api/v1/mes/pro/andon/call","POST",{"andonId":A2,"callType":"EQUIPMENT","callReason":"误报测试","stationCode":"ST-02"},admin)
    check("andon call second",st==200 and r["data"]["andon_status"]=="OPEN",r)
    st,r=call("/api/v1/mes/pro/andon/list?keyword="+urllib.parse.quote("尺寸"),token=admin)
    check("andon list keyword",st==200 and any(x["andon_id"]==A1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/andon/list?andonStatus=OPEN&stationCode=ST-02",token=admin)
    check("andon list filters",st==200 and any(x["andon_id"]==A2 for x in r["data"]["items"]) and all(x["andon_status"]=="OPEN" for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/andon/stats",token=admin)
    d=r.get("data") or {}
    check("andon stats",st==200 and d["total"]>=2 and d["open"]>=2 and any(x["andon_status"]=="OPEN" for x in d["byStatus"]) and any(x["call_type"]=="QUALITY" for x in d["byType"]),r)
    st,r=call(f"/api/v1/mes/pro/andon/{A1}",token=admin)
    check("andon detail",st==200 and r["data"]["call_reason"]=="尺寸超差",r)
    st,r=call(f"/api/v1/mes/pro/andon/respond/{A1}","PUT",{},admin)
    check("andon respond",st==200 and r["data"]["andon_status"]=="RESPONDING" and r["data"]["responder_name"]=="admin" and r["data"]["respond_time"],r)
    st,r=call(f"/api/v1/mes/pro/andon/respond/{A1}","PUT",{},admin)
    check("andon respond twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/andon/resolve/{A1}","PUT",{"remark":"已调整"},admin)
    check("andon resolve",st==200 and r["data"]["andon_status"]=="RESOLVED" and r["data"]["resolve_time"] and r["data"]["duration_minutes"] is not None and r["data"]["remark"]=="已调整",r)
    st,r=call(f"/api/v1/mes/pro/andon/resolve/{A1}","PUT",{},admin)
    check("andon resolve twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/andon/cancel/{A2}","PUT",{"reason":"误报"},admin)
    check("andon cancel",st==200 and r["data"]["andon_status"]=="CANCELLED" and r["data"]["remark"]=="误报",r)
    st,r=call(f"/api/v1/mes/pro/andon/cancel/{A2}","PUT",{},admin)
    check("andon cancel twice 400",st==400,st)
    st,r=call("/api/v1/mes/pro/andon/stats",token=admin)
    d=r.get("data") or {}
    check("andon stats after resolve",st==200 and d["resolved"]>=1 and any(x["andon_status"]=="RESOLVED" for x in d["byStatus"]) and any(x["andon_status"]=="CANCELLED" for x in d["byStatus"]),r)
    # ================= TRACE CONSUMPTIONS =================
    st,r=call("/api/v1/mes/pro/trace/consumptions?woId=8801",token=admin)
    check("trace consumptions by wo",st==200 and r["data"]["total"]>=2 and all(int(x["wo_id"])==8801 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/trace/consumptions?lotCode=LOT-{TAG}",token=admin)
    check("trace consumptions by lotCode",st==200 and r["data"]["total"]>=2,r)
    st,r=call("/api/v1/mes/pro/trace/consumptions?woId=999999",token=admin)
    check("trace consumptions no match",st==200 and r["data"]["total"]==0,r)
    # ================= DISPATCH & TOOLING =================
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingId":T5,"toolingCode":f"DT-{TAG}","toolingName":"派工夹具","toolingType":"FIXTURE"},admin)
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingId":T6,"toolingCode":f"DT2-{TAG}","toolingName":"派工量具","toolingType":"GAUGE"},admin)
    st,r=call("/api/v1/mes/pro/dispatch","POST",{"mesWoId":8801},admin)
    check("dispatch missing processId 400",st==400,st)
    st,r=call("/api/v1/mes/pro/dispatch","POST",{"dispatchId":D1,"mesWoId":8801,"woNo":f"WO-{TAG}","processId":PRC,"processName":"焊接","plannedQty":10,"operatorId":77,"operatorName":"张师傅","sequenceNum":1},admin)
    d=r.get("data") or {}
    check("dispatch create defaults",st==200 and d.get("dispatch_id")==D1 and d.get("dispatch_no")=="DSP-9901561" and d.get("dispatch_status")=="PENDING" and int(d.get("report_version"))==0 and int(d.get("completion_pending"))==0 and int(d.get("operator_id"))==77,r)
    st,r=call("/api/v1/mes/pro/dispatch","POST",{"dispatchId":D2,"mesWoId":8801,"processId":PRC,"processName":"焊接"},admin)
    check("dispatch create D2",st==200 and r["data"]["dispatch_status"]=="PENDING",r)
    st,r=call("/api/v1/mes/pro/dispatch","POST",{"dispatchId":D3,"mesWoId":8801,"processId":PRC,"processName":"焊接"},admin)
    check("dispatch create D3",st==200,r)
    st,r=call("/api/v1/mes/pro/dispatch","POST",{"dispatchId":D4,"mesWoId":8801,"processId":PRC,"stepRecordId":STEP},admin)
    d=r.get("data") or {}
    check("dispatch create inherits step info",st==200 and int(d.get("card_id"))==51 and d.get("card_no")=="CARD-X" and d.get("process_name")=="焊接" and int(d.get("process_id"))==PRC and int(d.get("step_record_id"))==STEP,r)
    st,r=call("/api/v1/mes/pro/dispatch/list?keyword=DSP-9901561",token=admin)
    check("dispatch list keyword",st==200 and any(x["dispatch_id"]==D1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/dispatch/list?operatorId=77",token=admin)
    check("dispatch list operator filter",st==200 and any(x["dispatch_id"]==D1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/dispatch/by-operator/77",token=admin)
    check("dispatch by-operator",st==200 and r["data"]["total"]>=1 and any(x["dispatch_id"]==D1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/dispatch/by-step/{STEP}",token=admin)
    check("dispatch by-step",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["dispatch_id"]==D4,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}",token=admin)
    check("dispatch detail",st==200 and r["data"]["dispatch_no"]=="DSP-9901561",r)
    st,r=call(f"/api/v1/mes/pro/dispatch/tooling/options?keyword=DT-{TAG}",token=admin)
    check("dispatch tooling options",st==200 and any(x["tooling_id"]==T5 for x in r["data"]["items"]) and all(x["tooling_id"] not in (9901553,) for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/tooling",token=admin)
    check("dispatch tooling initially empty",st==200 and r["data"]["total"]==0,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/tooling","PUT",{"toolingId":T5,"equipmentId":701,"materialId":8802,"processId":PRC},admin)
    check("dispatch tooling put replaces",st==200 and r["data"]["binding"]["tooling_id"]==T5 and r["data"]["binding"]["active_dispatch_tooling_id"]==r["data"]["binding"]["binding_id"],r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/tooling","PUT",{"toolingId":T6,"equipmentId":702,"materialId":8802,"processId":PRC},admin)
    check("dispatch tooling put switch",st==200 and r["data"]["binding"]["tooling_id"]==T6,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/tooling",token=admin)
    check("dispatch tooling shows one active",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["tooling_id"]==T6,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/tooling","PUT",{},admin)
    check("dispatch tooling clear",st==200 and r["data"]["binding"] is None,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/tooling",token=admin)
    check("dispatch tooling cleared",st==200 and r["data"]["total"]==0,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D4}/tooling/mount","PUT",{"toolingId":T5,"equipmentId":701,"materialId":8802,"processId":PRC},admin)
    check("dispatch mount tooling",st==200 and r["data"]["tooling"]["status"]=="IN_USE" and r["data"]["event"]["event_type"]=="MOUNT" and r["data"]["binding"]["tooling_id"]==T5,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D4}/tooling/mount","PUT",{"toolingId":T5},admin)
    check("dispatch mount twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D4}/tooling/cycles","POST",{"cycles":5},admin)
    check("dispatch tooling cycles logs event",st==200 and int(r["data"]["tooling"]["cycle_total"])==5 and r["data"]["cycleDelta"]==5 and r["data"]["event"]["event_type"]=="CYCLE" and int(r["data"]["event"]["cycle_before"])==0 and int(r["data"]["event"]["cycle_after"])==5 and int(r["data"]["event"]["cycle_delta"])==5,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D4}/tooling/cycles","POST",{"cycles":0},admin)
    check("dispatch cycles zero 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D4}/tooling/unmount","PUT",{"toolingId":T5,"remark":"完成"},admin)
    check("dispatch unmount tooling",st==200 and r["data"]["tooling"]["status"]=="IN_STOCK" and r["data"]["binding"]["ended_at"] and r["data"]["event"]["event_type"]=="UNMOUNT",r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D4}/tooling/unmount","PUT",{},admin)
    check("dispatch unmount none 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D4}/tooling",token=admin)
    check("dispatch tooling ended hidden",st==200 and r["data"]["total"]==0,r)
    # preconditions / start / reports / reverse / complete / cancel
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/preconditions",token=admin)
    d=r.get("data") or {}
    check("preconditions before start",st==200 and d["canStart"] and not d["canComplete"] and d["status"]=="PENDING" and d["checks"][0]["passed"],r)
    st,r=call(f"/api/v1/mes/pro/dispatch/start/{D1}","PUT",{},admin)
    check("dispatch start",st==200 and r["data"]["dispatch_status"]=="IN_PROGRESS" and r["data"]["actual_start_time"],r)
    st,r=call(f"/api/v1/mes/pro/dispatch/start/{D1}","PUT",{},admin)
    check("dispatch start twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/preconditions",token=admin)
    check("preconditions in progress",st==200 and not r["data"]["canStart"] and r["data"]["canComplete"],r)
    st,r=call(f"/api/v1/mes/pro/dispatch/complete/{D3}","PUT",{},admin)
    check("dispatch complete pending 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/reports","POST",{"goodQty":4,"defectQty":1,"scrapQty":0,"expectedVersion":0,"batchCode":"B1"},admin)
    d=r.get("data") or {}; rp=d.get("report") or {}; dp=d.get("dispatch") or {}
    check("dispatch report create",st==200 and rp.get("event_type")=="REPORT" and rp.get("protocol_version")=="2" and rp.get("report_version")==1 and rp.get("expected_version")==0 and float(rp.get("good_qty"))==4.0 and float(rp.get("defect_qty"))==1.0 and len(str(rp.get("payload_hash") or "").strip())==32 and dp.get("report_version")==1 and float(dp.get("good_qty"))==4.0 and float(dp.get("defect_qty"))==1.0 and float(dp.get("completed_qty"))==5.0,r)
    rep1=rp.get("report_id")
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/reports","POST",{"goodQty":2,"expectedVersion":1},admin)
    d=r.get("data") or {}; rp2=d.get("report") or {}; dp=d.get("dispatch") or {}
    check("dispatch report second accumulates",st==200 and rp2.get("report_version")==2 and float(dp.get("good_qty"))==6.0 and float(dp.get("defect_qty"))==1.0 and float(dp.get("completed_qty"))==7.0,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/reports","POST",{"goodQty":1,"expectedVersion":1},admin)
    check("dispatch report stale version 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/reports",token=admin)
    check("dispatch reports list",st==200 and r["data"]["total"]==2,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/reports/{rep1}/reverse","POST",{"reason":"录错"},admin)
    d=r.get("data") or {}; rp=d.get("report") or {}; dp=d.get("dispatch") or {}
    check("dispatch report reverse",st==200 and rp.get("event_type")=="REVERSE" and rp.get("protocol_version")=="2" and int(rp.get("source_report_id"))==int(rep1) and float(rp.get("good_qty"))==-4.0 and float(rp.get("defect_qty"))==-1.0 and rp.get("report_version")==3 and float(dp.get("good_qty"))==2.0 and float(dp.get("defect_qty"))==0.0 and float(dp.get("completed_qty"))==2.0,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}/reports/{rep1}/reverse","POST",{},admin)
    check("dispatch reverse twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/complete/{D1}","PUT",{"goodQty":3,"defectQty":0},admin)
    check("dispatch complete",st==200 and r["data"]["dispatch_status"]=="COMPLETED" and r["data"]["actual_end_time"] and float(r["data"]["good_qty"])==3.0 and float(r["data"]["completed_qty"])==3.0,r)
    st,r=call(f"/api/v1/mes/pro/dispatch/complete/{D1}","PUT",{},admin)
    check("dispatch complete twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/cancel/{D2}","PUT",{"reason":"计划变更"},admin)
    check("dispatch cancel",st==200 and r["data"]["dispatch_status"]=="CANCELLED" and r["data"]["completion_reason"]=="计划变更",r)
    st,r=call(f"/api/v1/mes/pro/dispatch/cancel/{D2}","PUT",{},admin)
    check("dispatch cancel twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/dispatch/{D1}",token=admin)
    check("dispatch final detail",st==200 and r["data"]["dispatch_status"]=="COMPLETED" and int(r["data"]["report_version"])==3,r)
    # ================= OPERATOR SKILLS =================
    st,r=call("/api/v1/mes/pro/operator-skills","POST",{"workerId":9001},admin)
    check("skill missing processId 400",st==400,st)
    st,r=call("/api/v1/mes/pro/operator-skills","POST",{"skillId":SK1,"workerId":9001,"workerName":"张三","processId":PRC,"processCode":f"OP-{TAG}","processName":"焊接","certified":1,"skillLevel":"SENIOR","skillScore":90},admin)
    check("skill create",st==200 and r["data"]["skill_id"]==SK1 and r["data"]["worker_name"]=="张三" and int(r["data"]["certified"])==1,r)
    st,r=call("/api/v1/mes/pro/operator-skills","POST",{"workerId":9001,"processId":PRC},admin)
    check("skill duplicate 400",st==400,st)
    st,r=call("/api/v1/mes/pro/operator-skills?keyword="+urllib.parse.quote("张三"),token=admin)
    check("skill list keyword",st==200 and any(x["skill_id"]==SK1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/operator-skills/processes",token=admin)
    check("operator skill processes",st==200 and r["data"]["total"]>=1 and any(int(x["process_id"])==PROC for x in r["data"]["items"]),r)
    # ================= PARAMETER LIMITS =================
    st,r=call("/api/v1/mes/pro/parameter-limits","POST",{"processId":PRC},admin)
    check("limit missing pointId 400",st==400,st)
    st,r=call("/api/v1/mes/pro/parameter-limits","POST",{"processId":PRC,"pointId":1,"lowerLimit":10,"upperLimit":5},admin)
    check("limit lower>upper 400",st==400,st)
    st,r=call("/api/v1/mes/pro/parameter-limits","POST",{"processId":PRC,"pointId":1,"lowerLimit":0.5,"upperLimit":5.5},admin)
    d=r.get("data") or {}
    check("limit create defaults",st==200 and d.get("limit_id") and close(d.get("lower_limit"),0.5) and close(d.get("upper_limit"),5.5) and int(d.get("max_age_seconds"))==3600 and int(d.get("enabled"))==1,r)
    lid=d.get("limit_id")
    st,r=call("/api/v1/mes/pro/parameter-limits","POST",{"processId":PRC,"pointId":1,"upperLimit":6.5,"maxAgeSeconds":600},admin)
    check("limit upsert same record",st==200 and int(r["data"]["limit_id"])==int(lid) and close(r["data"]["upper_limit"],6.5) and int(r["data"]["max_age_seconds"])==600 and close(r["data"]["lower_limit"],0.5),r)
    st,r=call("/api/v1/mes/pro/parameter-limits?processId=6501",token=admin)
    check("limit list filter",st==200 and r["data"]["total"]==1 and int(r["data"]["items"][0]["limit_id"])==int(lid),r)
    # ================= STEP CHECK RULE =================
    st,r=call("/api/v1/mes/pro/step-check-rule","POST",{"processId":PRC,"checkType":"FIRST"},admin)
    check("check rule missing stage 400",st==400,st)
    st,r=call("/api/v1/mes/pro/step-check-rule","POST",{"ruleId":CR1,"processId":PRC,"checkType":"FIRST_ARTICLE","checkStage":"ENTRY","errorMsg":"首件未检验"},admin)
    check("check rule create defaults",st==200 and r["data"]["rule_id"]==CR1 and r["data"]["enabled"]=="1" and int(r["data"]["sort_order"])==0,r)
    st,r=call("/api/v1/mes/pro/step-check-rule","POST",{"ruleId":CR2,"processId":PRC,"checkType":"TOOLING","checkStage":"EXIT","sortOrder":2},admin)
    check("check rule create CR2",st==200 and int(r["data"]["sort_order"])==2,r)
    st,r=call("/api/v1/mes/pro/step-check-rule/list?processId=6501",token=admin)
    check("check rule list filter",st==200 and r["data"]["total"]==2,r)
    st,r=call("/api/v1/mes/pro/step-check-rule/export","POST",{"processId":PRC},admin)
    check("check rule export",st==200 and r["data"]["total"]==2 and r["data"].get("exported") is True,r)
    st,r=call(f"/api/v1/mes/pro/step-check-rule/{CR1}",token=admin)
    check("check rule detail",st==200 and r["data"]["error_msg"]=="首件未检验",r)
    st,r=call("/api/v1/mes/pro/step-check-rule","PUT",{"ruleId":CR1,"errorMsg":"首件检验未通过","enabled":"0"},admin)
    check("check rule update",st==200 and r["data"]["error_msg"]=="首件检验未通过" and r["data"]["enabled"]=="0",r)
    st,r=call(f"/api/v1/mes/pro/step-check-rule/{CR2}","DELETE",token=admin)
    check("check rule delete soft",st==200 and psql(f"SELECT del_flag FROM pro_step_check_rule WHERE rule_id={CR2}")=="1",r)
    st,r=call(f"/api/v1/mes/pro/step-check-rule/{CR2}",token=admin)
    check("deleted check rule 404",st==404,st)
    # ================= STEP GUIDE =================
    st,r=call("/api/v1/mes/pro/step-guide","POST",{},admin)
    check("guide missing processId 400",st==400,st)
    st,r=call("/api/v1/mes/pro/step-guide","POST",{"guideId":G1,"processId":PRC,"guideType":"IMAGE","guideTitle":"焊接图示","guideContent":"控制电流 80A","sopId":123,"sortOrder":1},admin)
    check("guide create",st==200 and r["data"]["guide_id"]==G1 and r["data"]["enabled"]=="1" and r["data"]["guide_title"]=="焊接图示",r)
    st,r=call("/api/v1/mes/pro/step-guide","POST",{"guideId":G2,"processId":PRC,"guideTitle":"安全提示","guideContent":"佩戴护目镜"},admin)
    check("guide create defaults",st==200 and r["data"]["guide_type"]=="TEXT",r)
    st,r=call("/api/v1/mes/pro/step-guide/list?processId=6501",token=admin)
    check("guide list filter",st==200 and r["data"]["total"]==2,r)
    st,r=call("/api/v1/mes/pro/step-guide/export","POST",{"processId":PRC},admin)
    check("guide export",st==200 and r["data"]["total"]==2 and r["data"].get("exported") is True,r)
    st,r=call(f"/api/v1/mes/pro/step-guide/{G1}",token=admin)
    check("guide detail",st==200 and r["data"]["guide_content"]=="控制电流 80A",r)
    st,r=call("/api/v1/mes/pro/step-guide","PUT",{"guideId":G1,"guideTitle":"焊接图示V2"},admin)
    check("guide update",st==200 and r["data"]["guide_title"]=="焊接图示V2",r)
    st,r=call(f"/api/v1/mes/pro/step-guide/{G2}","DELETE",token=admin)
    check("guide delete soft",st==200 and psql(f"SELECT del_flag FROM pro_step_guide WHERE guide_id={G2}")=="1",r)
    st,r=call(f"/api/v1/mes/pro/step-guide/{G2}",token=admin)
    check("deleted guide 404",st==404,st)
finally:
    cleanup()
print(f"PHASE156 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)