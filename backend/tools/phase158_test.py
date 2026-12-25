#!/usr/bin/env python3
"""hede_ERP Day 157 验证：PRO 工单全生命周期/进度重建/固件，WIP v2 汇总，正反向追溯，完工清单重投/取消申请/重冻结。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
WO1=9901581; WO2=9901582; WO3=9901583; C=9901581
LOT=9901581; OUTLOT=9901582; SN1=9901581; SN2=9901582; SN3=9901583
M1=9901581; M2=9901582; M3=9901583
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
    else: F+=1; print("  FAIL ",n,str(d)[:800])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase158"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM pro_completion_manifest_line WHERE manifest_id IN ({M1},{M2},{M3}) OR manifest_id IN (SELECT manifest_id FROM pro_completion_manifest WHERE tenant_id='000000' AND mes_wo_id={WO1});
DELETE FROM pro_completion_material_allocation WHERE manifest_id IN ({M1},{M2},{M3}) OR manifest_id IN (SELECT manifest_id FROM pro_completion_manifest WHERE tenant_id='000000' AND mes_wo_id={WO1});
DELETE FROM pro_completion_manifest WHERE manifest_id IN ({M1},{M2},{M3}) OR (tenant_id='000000' AND mes_wo_id={WO1});
DELETE FROM lt_sn_consumption WHERE entry_id=9901581 OR local_sn_id IN ({SN1},{SN2},{SN3}) OR component_lot_id={LOT};
DELETE FROM pro_sn WHERE sn_id IN ({SN1},{SN2},{SN3}) OR sn_code LIKE 'SNT-%' OR sn_code LIKE 'SNO-%' OR sn_code LIKE 'SNC-%';
DELETE FROM pro_product_lot_output WHERE output_id=9901581 OR mes_wo_id={WO1};
DELETE FROM lt_wo_consumption WHERE consumption_id=9901581 OR wo_id={WO1};
DELETE FROM lt_lot WHERE lot_id IN ({LOT},{OUTLOT});
DELETE FROM pro_flow_card_step WHERE card_id={C};
DELETE FROM pro_flow_card WHERE card_id={C};
DELETE FROM pro_work_order_step WHERE mes_wo_id IN ({WO1},{WO2},{WO3});
DELETE FROM pro_work_order_bom_line WHERE mes_wo_id IN ({WO1},{WO2},{WO3});
DELETE FROM pro_work_order WHERE mes_wo_id IN ({WO1},{WO2},{WO3});""")
cleanup()
def close(a,b,tol=0.01): return a is not None and abs(float(a)-b)<=tol
try:
    # ================= WORK ORDER =================
    st,r=call("/api/v1/mes/pro/work","POST",{},admin)
    check("work missing woNo 400",st==400,st)
    st,r=call("/api/v1/mes/pro/work","POST",{"mesWoId":WO1,"woNo":f"WO-{TAG}","materialId":8701,"materialCode":"M-001","materialName":"整机","plannedQty":5,"workshopId":31,"workshopName":"装配车间","steps":[{"processId":9901581,"processCode":"OP1","processName":"下料","sequenceNum":1,"plannedQty":2},{"processId":9901582,"processCode":"OP2","processName":"装配","sequenceNum":2,"plannedQty":3}],"bomLines":[{"childMaterialId":8702,"childMaterialCode":"C1","childMaterialName":"外壳","quantityPerParent":2,"lossRate":0.01,"totalQuantity":10.1,"processId":9901581,"sequenceNum":1}]},admin)
    d=r.get("data") or {}; sts=d.get("steps") or []; bls=d.get("bomLines") or []
    check("work create with steps and bom",st==200 and d.get("mes_wo_id")==WO1 and d.get("wo_no")==f"WO-{TAG}" and d.get("wo_status")=="CREATED" and d.get("source_type")=="MANUAL" and close(d.get("planned_qty"),5.0) and d.get("stepCount")==2 and len(sts)==2 and sts[0]["process_name"]=="下料" and sts[0]["step_status"]=="PENDING" and close(sts[0]["planned_qty"],2.0) and d.get("bomLineCount")==1 and int(bls[0]["child_material_id"])==8702 and close(bls[0]["total_quantity"],10.1),r)
    W1S1=sts[0]["step_id"]; W1S2=sts[1]["step_id"]
    st,r=call("/api/v1/mes/pro/work","POST",{"mesWoId":WO2,"woNo":f"WO2-{TAG}","materialId":8701,"plannedQty":1,"steps":[{"processId":9901581,"processName":"下料","sequenceNum":1,"plannedQty":1}]},admin)
    check("work create WO2",st==200 and r["data"]["mes_wo_id"]==WO2 and r["data"]["stepCount"]==1,r)
    st,r=call(f"/api/v1/mes/pro/work/list?keyword=WO-{TAG}",token=admin)
    check("work list keyword",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["mes_wo_id"]==WO1,r)
    st,r=call("/api/v1/mes/pro/work/export","POST",{"keyword":f"WO-{TAG}"},admin)
    check("work export",st==200 and r["data"].get("exported") is True and r["data"]["total"]==1 and r["data"]["items"][0]["mes_wo_id"]==WO1,r)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}",token=admin)
    check("work detail",st==200 and r["data"]["stepCount"]==2 and r["data"]["bomLineCount"]==1 and r["data"]["cards"]==[],r)
    st,r=call("/api/v1/mes/pro/work","PUT",{"mesWoId":WO1,"remark":"更新备注","priority":2},admin)
    check("work update",st==200 and r["data"]["remark"]=="更新备注" and int(r["data"]["priority"])==2,r)
    st,r=call(f"/api/v1/mes/pro/work/{WO2}","DELETE",token=admin)
    check("work delete CREATED",st==200 and r["data"]["deleted"] is True and psql(f"SELECT del_flag FROM pro_work_order WHERE mes_wo_id={WO2}")=="1" and int(psql(f"SELECT count(*) FROM pro_work_order_step WHERE mes_wo_id={WO2} AND del_flag='1'"))==1,r)
    st,r=call(f"/api/v1/mes/pro/work/{WO2}",token=admin)
    check("deleted work 404",st==404,st)
    # release
    st,r=call(f"/api/v1/mes/pro/work/release/{WO1}","PUT",{"releasePackageCode":"PKG-1"},admin)
    check("work release",st==200 and r["data"]["wo_status"]=="RELEASED" and r["data"]["release_package_code"]=="PKG-1",r)
    st,r=call(f"/api/v1/mes/pro/work/release/{WO1}","PUT",{},admin)
    check("work release twice 400",st==400,st)
    # firmware
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/step/{W1S1}/firmware","PUT",{"firmwareSource":"FW-1.2","stepFlashConfig":"{\"addr\":\"0x1000\"}"},admin)
    check("work step firmware",st==200 and r["data"]["firmware_source"]=="FW-1.2" and "0x1000" in r["data"]["step_flash_config"],r)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/step/{W1S1}/firmware","PUT",{},admin)
    check("work step firmware missing 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/step/999999/firmware","PUT",{"firmwareSource":"x"},admin)
    check("work step firmware missing step 404",st==404,st)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/submit","POST",{},admin)
    check("work submit before steps finished 400",st==400,st)
    # proc
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/proc",token=admin)
    check("work proc",st==200 and r["data"]["mesWoId"]==WO1 and isinstance(r["data"].get("items"),list) and "processInstanceId" in r["data"],r)
    # flow card for progress rebuild
    st,r=call("/api/v1/mes/pro/flow-card","POST",{"cardId":C,"mesWoId":WO1},admin)
    d=r.get("data") or {}; steps=d.get("steps") or []
    check("work flow card inherits steps",st==200 and d.get("card_id")==C and d.get("stepCount")==2 and close(d.get("planned_qty"),5.0) and steps[0]["process_name"]=="下料" and close(steps[0]["planned_qty"],2.0),r)
    CS1=steps[0]["step_record_id"]; CS2=steps[1]["step_record_id"]
    call(f"/api/v1/mes/pro/flow-card/release/{C}","PUT",{},admin)
    call("/api/v1/mes/pro/flow-card/start-step","PUT",{"cardId":C,"stepId":CS1},admin)
    st,r=call("/api/v1/mes/pro/flow-card/complete-step","PUT",{"cardId":C,"stepId":CS1,"goodQty":2,"scrapQty":0},admin)
    check("card step1 complete",st==200 and r["data"]["step"]["step_status"]=="COMPLETED" and close(r["data"]["card"]["completed_qty"],2.0),r)
    # rebuild partial
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/progress/rebuild","POST",{},admin)
    d=r.get("data") or {}; sts=d.get("steps") or []
    check("work progress rebuild partial",st==200 and d.get("rebuilt") is True and d.get("updatedSteps")==2 and close(d.get("completed_qty"),2.0) and d.get("wo_status")=="IN_PROGRESS" and d.get("actual_start_date") and sts[0]["step_status"]=="COMPLETED" and close(sts[0]["completed_qty"],2.0) and sts[1]["step_status"]=="PENDING" and close(sts[1]["completed_qty"],0.0),r)
    # wip v2 active
    st,r=call("/api/v1/mes/pro/wip/v2",token=admin)
    d=r.get("data") or {}; its=d.get("items") or []
    check("wip v2 summary and items",st==200 and int(d["summary"]["woCount"])>=1 and int(d["summary"]["activeWoCount"])>=1 and any(int(x["mes_wo_id"])==WO1 and int(x["step_count"])==2 and int(x["completed_step_count"])==1 and int(x["in_progress_step_count"])==0 for x in its) and any(x["woStatus"]=="IN_PROGRESS" for x in d["byStatus"]) and any(x["workshopName"]=="装配车间" for x in d["byWorkshop"]),r)
    st,r=call("/api/v1/mes/pro/wip/v2?workshopId=31",token=admin)
    check("wip v2 workshop filter",st==200 and any(int(x["mes_wo_id"])==WO1 for x in r["data"]["items"]) and all(int(x.get("workshop_id") or 0)==31 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/pro/wip/v2?workshopId=999999",token=admin)
    check("wip v2 no match",st==200 and r["data"]["total"]==0,r)
    # finish step2, card, rebuild full, submit, close
    call("/api/v1/mes/pro/flow-card/start-step","PUT",{"cardId":C,"stepId":CS2},admin)
    st,r=call("/api/v1/mes/pro/flow-card/complete-step","PUT",{"cardId":C,"stepId":CS2,"goodQty":3,"scrapQty":0},admin)
    check("card step2 complete",st==200 and close(r["data"]["card"]["completed_qty"],5.0),r)
    st,r=call(f"/api/v1/mes/pro/flow-card/complete/{C}","PUT",{},admin)
    check("card complete",st==200 and r["data"]["card"]["card_status"]=="COMPLETED",r)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/progress/rebuild","POST",{},admin)
    d=r.get("data") or {}; sts=d.get("steps") or []
    check("work progress rebuild full",st==200 and close(d.get("completed_qty"),5.0) and d.get("wo_status")=="COMPLETED" and d.get("actual_end_date") and all(x["step_status"]=="COMPLETED" for x in sts),r)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}/submit","POST",{"completedQty":5,"scrapQty":0},admin)
    check("work submit",st==200 and r["data"]["wo_status"]=="COMPLETED" and close(r["data"]["completed_qty"],5.0) and r["data"]["actual_end_date"],r)
    st,r=call(f"/api/v1/mes/pro/work/close/{WO1}","PUT",{},admin)
    check("work close",st==200 and r["data"]["wo_status"]=="CLOSED",r)
    st,r=call(f"/api/v1/mes/pro/work/close/{WO1}","PUT",{},admin)
    check("work close twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/work/cancel/{WO1}","PUT",{},admin)
    check("work cancel closed 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}","DELETE",token=admin)
    check("work delete closed 400",st==400,st)
    # cancel path on WO3
    st,r=call("/api/v1/mes/pro/work","POST",{"mesWoId":WO3,"woNo":f"WO3-{TAG}","materialId":8701,"plannedQty":1,"steps":[{"processId":9901581,"processName":"下料","sequenceNum":1,"plannedQty":1}]},admin)
    check("work create WO3",st==200 and r["data"]["mes_wo_id"]==WO3,r)
    st,r=call(f"/api/v1/mes/pro/work/cancel/{WO3}","PUT",{},admin)
    check("work cancel",st==200 and r["data"]["wo_status"]=="CANCELLED" and r["data"]["actual_end_date"],r)
    st,r=call(f"/api/v1/mes/pro/work/{WO3}","DELETE",token=admin)
    check("work delete cancelled",st==200 and r["data"]["deleted"] is True,r)
    # ================= TRACE FIXTURES =================
    psql(f"INSERT INTO lt_lot(lot_id,tenant_id,lot_code,material_id,material_code,material_name,quantity,consumed_qty,status,allocation_version,del_flag) VALUES ({LOT},'000000','LOT-{TAG}',8702,'C1','外壳',100,1,'IN_STOCK',1,'0'),({OUTLOT},'000000','OUTLOT-{TAG}',8701,'M-001','整机',5,0,'IN_STOCK',1,'0');")
    psql(f"INSERT INTO lt_wo_consumption(consumption_id,tenant_id,wo_id,wo_no,lot_id,lot_code,material_id,material_code,consumed_qty,consumed_time,del_flag) VALUES (9901581,'000000',{WO1},'WO-{TAG}',{LOT},'LOT-{TAG}',8702,'C1',1,now(),'0');")
    psql(f"INSERT INTO pro_sn(sn_id,tenant_id,sn_code,mes_wo_id,wo_no,card_id,card_no,material_id,material_code,material_name,sn_status,parent_sn_id,parent_sn_code,current_step_seq,product_lot_id,identity_id,identity_version,handoff_status,del_flag) VALUES ({SN1},'000000','SNT-{TAG}',{WO1},'WO-{TAG}',{C},'FC-{C:06}',8701,'M-001','整机','COMPLETED',NULL,NULL,2,{OUTLOT},{SN1},1,'NONE','0'),({SN2},'000000','SNO-{TAG}',{WO1},'WO-{TAG}',{C},'FC-{C:06}',8701,'M-001','整机','COMPLETED',NULL,NULL,2,{OUTLOT},{SN2},1,'NONE','0'),({SN3},'000000','SNC-{TAG}',{WO1},'WO-{TAG}',{C},'FC-{C:06}',8702,'C1','外壳','COMPLETED',{SN1},'SNT-{TAG}',1,NULL,{SN3},1,'NONE','0');")
    psql(f"INSERT INTO lt_sn_consumption(entry_id,tenant_id,command_id,line_no,identity_id,local_sn_id,component_material_id,component_lot_id,quantity,wo_consumption_id,operation_ref,entry_type,policy_version,created_by) VALUES (9901581,'000000','CMD-T',1,{SN1},{SN1},8702,{LOT},1,9901581,'ASSEMBLE','CONSUME',1,1);")
    psql(f"INSERT INTO pro_product_lot_output(output_id,tenant_id,command_id,line_no,mes_wo_id,card_id,step_record_id,lot_id,source_allocation_id,material_id,quantity,result,source_version,created_by) VALUES (9901581,'000000','OUT-T',1,{WO1},{C},0,{OUTLOT},0,8701,1,'OK',1,1);")
    st,r=call(f"/api/v1/mes/pro/trace/backward?snCode=SNT-{TAG}",token=admin)
    d=r.get("data") or {}
    check("trace backward by snCode",st==200 and d["sn"]["sn_id"]==SN1 and int(d["card"]["card_id"])==C and len(d["steps"])==2 and any(int(x["consumption_id"])==9901581 for x in d["consumptions"]) and any(int(x["lot_id"])==LOT for x in d["lots"]) and len(d["snConsumptions"])==1 and d["parents"]==[],r)
    st,r=call(f"/api/v1/mes/pro/trace/backward?snId={SN3}",token=admin)
    check("trace backward parents",st==200 and len(r["data"]["parents"])==1 and int(r["data"]["parents"][0]["sn_id"])==SN1,r)
    st,r=call("/api/v1/mes/pro/trace/backward",token=admin)
    check("trace backward missing params 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/trace/forward?lotId={LOT}",token=admin)
    d=r.get("data") or {}
    check("trace forward lot",st==200 and d["source"]=="LOT" and int(d["lot"]["lot_id"])==LOT and len(d["consumptions"])==1 and any(int(x["mes_wo_id"])==WO1 for x in d["workOrders"]) and any(int(x["output_id"])==9901581 for x in d["outputLots"]) and any(int(x["sn_id"])==SN1 for x in d["sns"]) and any(int(x["sn_id"])==SN2 for x in d["sns"]) and len(d["snConsumptions"])==1,r)
    st,r=call(f"/api/v1/mes/pro/trace/forward?lotCode=LOT-{TAG}",token=admin)
    check("trace forward lotCode",st==200 and r["data"]["source"]=="LOT" and int(r["data"]["lot"]["lot_id"])==LOT,r)
    st,r=call(f"/api/v1/mes/pro/trace/forward?snCode=SNT-{TAG}",token=admin)
    check("trace forward sn children",st==200 and r["data"]["source"]=="SN" and any(int(x["sn_id"])==SN3 for x in r["data"]["children"]) and len(r["data"]["steps"])==2,r)
    st,r=call(f"/api/v1/mes/pro/trace/forward?woId={WO1}",token=admin)
    check("trace forward wo",st==200 and r["data"]["source"]=="WO" and any(int(x["card_id"])==C for x in r["data"]["cards"]) and any(int(x["sn_id"])==SN1 for x in r["data"]["sns"]) and len(r["data"]["consumptions"])==1,r)
    st,r=call("/api/v1/mes/pro/trace/forward?lotId=999999",token=admin)
    check("trace forward unknown lot 404",st==404,st)
    st,r=call("/api/v1/mes/pro/trace/forward",token=admin)
    check("trace forward missing params 400",st==400,st)
    # ================= COMPLETION MANIFEST =================
    HA="a"*64; HB="b"*64; HC="c"*64
    psql(f"INSERT INTO pro_completion_manifest(manifest_id,revision,tenant_id,mes_wo_id,erp_wo_id,material_id,line_count,good_qty,scrap_qty,content_hash,material_line_count,status) VALUES ({M1},1,'000000',{WO1},7001,8701,1,5,0,'{HA}',0,'FAILED'),({M2},2,'000000',{WO1},7001,8701,1,5,0,'{HB}',0,'FROZEN'),({M3},3,'000000',{WO1},7001,8701,1,5,0,'{HC}',0,'POSTED');")
    st,r=call(f"/api/v1/mes/pro/completion-manifest/{M2}/retry-posting","POST",{},admin)
    check("manifest retry FROZEN 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/completion-manifest/{M1}/retry-posting","POST",{},admin)
    check("manifest retry FAILED -> POSTED",st==200 and r["data"]["status"]=="POSTED" and r["data"].get("retried") is True and psql(f"SELECT status FROM pro_completion_manifest WHERE manifest_id={M1}")=="POSTED",r)
    st,r=call(f"/api/v1/mes/pro/completion-manifest/{M1}/retry-posting","POST",{},admin)
    check("manifest retry POSTED 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/completion-manifest/{M3}/request-cancel","POST",{},admin)
    check("manifest cancel POSTED 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/completion-manifest/{M2}/request-cancel","POST",{},admin)
    check("manifest request-cancel",st==200 and r["data"]["status"]=="CANCEL_REQUESTED" and r["data"].get("cancelRequested") is True,r)
    st,r=call(f"/api/v1/mes/pro/completion-manifest/{M2}/request-cancel","POST",{},admin)
    check("manifest request-cancel twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/pro/completion-manifest/work-order/{WO1}/refreeze","POST",{},admin)
    d=r.get("data") or {}; lines=d.get("lines") or []; allocs=d.get("materialAllocations") or []
    check("manifest refreeze",st==200 and d.get("refrozen") is True and d.get("status")=="FROZEN" and d.get("revision")==4 and d.get("mes_wo_id")==WO1 and int(d.get("material_id") or 0)==8701 and close(d.get("good_qty"),5.0) and close(d.get("scrap_qty"),0.0) and d.get("line_count")==3 and len(lines)==3 and any(x["sn_code"]==f"SNT-{TAG}" for x in lines) and len(str(d.get("content_hash") or "").strip())==32 and d.get("material_line_count")==1 and len(allocs)==1 and int(allocs[0]["material_id"])==8702 and close(allocs[0]["quantity"],10.1) and len(str(allocs[0]["evidence_hash"] or "").strip())==32,r)
    NEWMID=d.get("manifest_id")
    st,r=call(f"/api/v1/mes/pro/completion-manifest/work-order/{WO1}/refreeze","POST",{},admin)
    d2=r.get("data") or {}
    check("manifest refreeze revision increments",st==200 and d2.get("revision")==5 and int(d2.get("manifest_id"))>int(NEWMID) and len(d2.get("lines") or [])==3,r)
    st,r=call(f"/api/v1/mes/pro/work/{WO1}",token=admin)
    check("work detail lists manifests",st==200 and len(r["data"]["manifests"])>=5,r)
finally:
    cleanup()
print(f"PHASE158 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)