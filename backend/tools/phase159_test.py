#!/usr/bin/env python3
"""hede_ERP Day 158 验证：QC 模板（CRUD/项目校验/启停/版本复制）+ IPQC 过程检验（工单/流转卡/工序来源、模板快照、明细自动判定、证据照片/视觉观察、复核状态机、人工判定）。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
from urllib.parse import quote
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
T1=9901591; T_IP=9901595; WO=9901591; CARD=9901591; STEP1=9901591; STEP2=9901592; PRC=9901591; MAT=8801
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
    else: F+=1; print("  FAIL ",n,str(d)[:900])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase159"})
    return r["data"]["access_token"]
admin=login("admin")
def close(a,b,tol=0.01): return a is not None and abs(float(a)-b)<=tol
def cleanup():
    psql(f"""DELETE FROM qc_ipqc_vision_observation WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE inspect_scope_key LIKE 'STEP:99%' OR inspect_scope_key LIKE 'MANUAL-%TAG%' OR ipqc_no LIKE 'IPQC-TAG%');
DELETE FROM qc_ipqc_evidence_review WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE inspect_scope_key LIKE 'STEP:99%' OR inspect_scope_key LIKE 'MANUAL-%TAG%' OR ipqc_no LIKE 'IPQC-TAG%');
DELETE FROM qc_ipqc_inspect_receipt WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE inspect_scope_key LIKE 'STEP:99%' OR inspect_scope_key LIKE 'MANUAL-%TAG%' OR ipqc_no LIKE 'IPQC-TAG%');
DELETE FROM qc_ipqc_evidence WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE inspect_scope_key LIKE 'STEP:99%' OR inspect_scope_key LIKE 'MANUAL-%TAG%' OR ipqc_no LIKE 'IPQC-TAG%');
DELETE FROM qc_inspect_detail WHERE check_type='IPQC' AND check_id IN (SELECT ipqc_id FROM qc_ipqc WHERE inspect_scope_key LIKE 'STEP:99%' OR inspect_scope_key LIKE 'MANUAL-%TAG%' OR ipqc_no LIKE 'IPQC-TAG%');
DELETE FROM qc_inspect_basis WHERE check_type='IPQC' AND check_id IN (SELECT ipqc_id FROM qc_ipqc WHERE inspect_scope_key LIKE 'STEP:99%' OR inspect_scope_key LIKE 'MANUAL-%TAG%' OR ipqc_no LIKE 'IPQC-TAG%');
DELETE FROM qc_ipqc WHERE inspect_scope_key LIKE 'STEP:99%' OR inspect_scope_key LIKE 'MANUAL-%TAG%' OR ipqc_no LIKE 'IPQC-TAG%';
DELETE FROM pro_flow_card_step WHERE card_id={CARD} OR step_record_id IN ({STEP1},{STEP2});
DELETE FROM pro_flow_card WHERE card_id={CARD};
DELETE FROM pro_work_order WHERE mes_wo_id={WO};
DELETE FROM qc_inspect_item WHERE template_id IN (SELECT template_id FROM qc_inspect_template WHERE template_code LIKE 'TQC-%');
DELETE FROM qc_inspect_basis WHERE template_id IN (SELECT template_id FROM qc_inspect_template WHERE template_code LIKE 'TQC-%');
DELETE FROM qc_inspect_detail WHERE template_id IN (SELECT template_id FROM qc_inspect_template WHERE template_code LIKE 'TQC-%');
DELETE FROM qc_inspect_template WHERE template_code LIKE 'TQC-%';""")
cleanup()
try:
    # ---- templates ----
    st,r=call("/api/v1/mes/qc/template","POST",{"templateCode":f"TQC-MISS-{TAG}","templateName":"无项目","templateType":"IQC"},admin)
    check("template create without items 400",st==400,st)
    st,r=call("/api/v1/mes/qc/template","POST",{"templateCode":f"TQC-BAD-{TAG}","templateName":"坏标准","templateType":"IQC","items":[{"itemCode":"D1","itemName":"尺寸","dataType":"QUANTITATIVE"}]},admin)
    check("template quantitative without standard 400",st==400,st)
    tpl_items=[{"itemCode":"DIM","itemName":"尺寸","dataType":"QUANTITATIVE","standardType":"LSL_USL","lslValue":9.5,"uslValue":10.5,"unit":"mm","criticality":"CRITICAL","seqNum":1},{"itemCode":"LOOK","itemName":"外观","dataType":"QUALITATIVE","criticality":"MAJOR","seqNum":2}]
    st,r=call("/api/v1/mes/qc/template","POST",{"templateId":T1,"templateCode":f"TQC-{TAG}","templateName":"进货检验模板","templateType":"IQC","materialId":8801,"materialCode":"M-8801","materialName":"壳体","items":tpl_items},admin)
    d=r.get("data") or {}; its=d.get("items") or []
    check("template create with items draft",st==200 and d.get("template_id")==T1 and d.get("status")=="DRAFT" and int(d.get("version_no") or 0)==1 and len(its)==2 and its[0]["item_code"]=="DIM" and close(its[0]["lsl_value"],9.5) and its[1]["data_type"]=="QUALITATIVE",r)
    st,r=call(f"/api/v1/mes/qc/template/{T1}",token=admin)
    check("template detail",st==200 and len(r["data"].get("items") or [])==2 and r["data"]["template_code"]==f"TQC-{TAG}",r)
    st,r=call(f"/api/v1/mes/qc/template/list?keyword=TQC-{TAG}",token=admin)
    check("template list keyword",st==200 and any(x["template_id"]==T1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/qc/template/activate/{T1}","PUT",{},admin)
    check("template activate",st==200 and r["data"]["status"]=="ACTIVE",r)
    st,r=call(f"/api/v1/mes/qc/template/activate/{T1}","PUT",{},admin)
    check("template activate twice 400",st==400,st)
    st,r=call("/api/v1/mes/qc/template","PUT",{"templateId":T1,"templateName":"进货检验模板V2","items":tpl_items+[{"itemCode":"PACK","itemName":"包装","dataType":"QUALITATIVE","seqNum":3}]},admin)
    check("template update replaces items and resets draft",st==200 and r["data"]["template_name"]=="进货检验模板V2" and r["data"]["status"]=="DRAFT" and len(r["data"].get("items") or [])==3,r)
    st,r=call(f"/api/v1/mes/qc/template/activate/{T1}","PUT",{},admin); check("template reactivate",st==200 and r["data"]["status"]=="ACTIVE",r)
    st,r=call(f"/api/v1/mes/qc/template/copy/{T1}","POST",{},admin)
    new_t=r.get("data")
    check("template copy returns new id",st==200 and isinstance(new_t,int) and new_t!=T1,r)
    st,r=call(f"/api/v1/mes/qc/template/{new_t}",token=admin)
    check("template copy new version draft with items",st==200 and r["data"]["template_code"]==f"TQC-{TAG}-V2" and int(r["data"]["version_no"])==2 and r["data"]["status"]=="DRAFT" and len(r["data"].get("items") or [])==3,r)
    st,r=call(f"/api/v1/mes/qc/template/{new_t}","DELETE",token=admin)
    check("template delete unreferenced",st==200 and r["data"].get("deleted")==1,r)
    st,r=call(f"/api/v1/mes/qc/template/{new_t}",token=admin); check("template deleted 404",st==404,st)
    # IPQC template
    st,r=call("/api/v1/mes/qc/template","POST",{"templateId":T_IP,"templateCode":f"TQC-IP-{TAG}","templateName":"过程巡检模板","templateType":"IPQC","materialId":MAT,"processId":PRC,"items":tpl_items},admin)
    check("ipqc template create",st==200 and r["data"]["template_id"]==T_IP,r)
    st,r=call(f"/api/v1/mes/qc/template/activate/{T_IP}","PUT",{},admin); check("ipqc template activate",st==200 and r["data"]["status"]=="ACTIVE",r)
    # ---- fixtures for IPCQ ----
    psql(f"INSERT INTO pro_work_order(mes_wo_id,tenant_id,wo_no,material_id,material_code,material_name,planned_qty,completed_qty,scrap_qty,wo_status,del_flag) VALUES ({WO},'000000','WO-TAG{TAG}',{MAT},'M-8801','壳体',5,0,0,'IN_PROGRESS','0');")
    psql(f"INSERT INTO pro_flow_card(card_id,tenant_id,card_no,mes_wo_id,wo_no,material_id,material_code,material_name,planned_qty,completed_qty,scrap_qty,aggregated_flag,card_status,barcode,del_flag) VALUES ({CARD},'000000','FC-TAG{TAG}',{WO},'WO-TAG{TAG}',{MAT},'M-8801','壳体',5,0,0,0,'IN_PROGRESS','BC-TAG{TAG}','0');")
    psql(f"INSERT INTO pro_flow_card_step(step_record_id,tenant_id,card_id,card_no,mes_wo_id,sequence_num,process_id,process_code,process_name,step_status,planned_qty,good_qty,defect_qty,scrap_qty,del_flag) VALUES ({STEP1},'000000',{CARD},'FC-TAG{TAG}',{WO},10,{PRC},'OP-TAG','精加工','IN_PROGRESS',5,5,0,0,'0'),({STEP2},'000000',{CARD},'FC-TAG{TAG}',{WO},20,{PRC},'OP-TAG','精加工','IN_PROGRESS',5,5,0,0,'0');")
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"materialId":MAT},admin)
    check("ipqc create missing stepRecordId 400",st==400,st)
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":999999,"stepRecordId":STEP1},admin)
    check("ipqc create source mismatch 400",st==400,st)
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"stepRecordId":STEP1,"remark":"首检"},admin)
    d=r.get("data") or {}; IP1=int(d.get("ipqc_id") or 0); dets=d.get("details") or []
    check("ipqc create from step + snapshot",st==200 and IP1>0 and str(d.get("ipqc_no","")).startswith("IPQC") and int(d.get("mes_wo_id") or 0)==WO and d.get("wo_no")==f"WO-TAG{TAG}" and d.get("process_name")=="精加工" and int(d.get("material_id") or 0)==MAT and close(d.get("inspection_qty"),5.0) and d.get("inspect_scope_key")==f"STEP:{STEP1}" and d.get("status")=="PENDING" and len(dets)==2 and dets[0]["item_code"]=="DIM" and dets[0]["judge_result"]=="PENDING" and dets[0]["standard_desc"].startswith("9.5 ~ 10.5"),r)
    D1=int(dets[0]["detail_id"]); D2=int(dets[1]["detail_id"])
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"stepRecordId":STEP1},admin)
    check("ipqc create idempotent same scope",st==200 and int(r["data"]["ipqc_id"])==IP1,r)
    check("qc_inspect_basis detail_count=2",psql(f"SELECT detail_count FROM qc_inspect_basis WHERE tenant_id='000000' AND check_type='IPQC' AND check_id={IP1}")=="2")
    st,r=call(f"/api/v1/mes/qc/ipqc/list?keyword=IPQC&pageSize=50",token=admin)
    check("ipqc list includes",st==200 and any(x["ipqc_id"]==IP1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}",token=admin)
    check("ipqc detail",st==200 and r["data"]["ipqc_id"]==IP1 and r["data"]["status"]=="PENDING",r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/details",token=admin)
    check("ipqc details list",st==200 and isinstance(r["data"],list) and len(r["data"])==2,r)
    st,r=call(f"/api/v1/mes/qc/ipqc/sources/work-orders?keyword=WO-TAG{TAG}",token=admin)
    check("ipqc sources work-orders",st==200 and any(int(x["mes_wo_id"])==WO for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/sources/cards?mesWoId={WO}",token=admin)
    check("ipqc sources cards",st==200 and any(int(x["card_id"])==CARD for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/sources/steps?mesWoId={WO}&cardId={CARD}",token=admin)
    check("ipqc sources steps",st==200 and len(r["data"]["items"])==2 and any(int(x["step_record_id"])==STEP1 for x in r["data"]["items"]),r)
    # invalid detail submission
    st,r=call(f"/api/v1/mes/qc/ipqc/inspect-details/{IP1}","PUT",{"details":[{"detailId":D1,"measuredValue":"10.0","sampleQty":2}]},admin)
    check("ipqc inspect-details missing item 400",st==400 and psql(f"SELECT status FROM qc_ipqc WHERE ipqc_id={IP1}")=="PENDING",(st,r))
    # valid pass
    st,r=call(f"/api/v1/mes/qc/ipqc/inspect-details/{IP1}","PUT",{"details":[{"detailId":D1,"measuredValue":"10.0,10.025","sampleQty":2,"remark":"实测两件"},{"detailId":D2,"measuredValue":"OK","sampleQty":2}],"remark":"首检合格","sampleQty":2},admin)
    d=r.get("data") or {}
    check("ipqc inspect-details pass",st==200 and d.get("status")=="COMPLETED" and d.get("inspect_result")=="QUALIFIED" and close(d.get("sample_qty"),2.0) and close(d.get("defect_qty"),0.0) and close(d.get("defect_rate"),0.0) and d.get("inspector_name")=="admin" and d.get("inspect_time"),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/details",token=admin)
    ds=r.get("data") or []
    check("ipqc detail judge PASS",st==200 and ds[0]["judge_result"]=="PASS" and ds[0]["measured_value"]=="10.0,10.025" and close(ds[0]["sample_qty"],2.0) and ds[1]["judge_result"]=="PASS",r)
    st,r=call(f"/api/v1/mes/qc/ipqc/inspect-details/{IP1}","PUT",{"details":[{"detailId":D1,"measuredValue":"10.0"},{"detailId":D2,"measuredValue":"OK"}]},admin)
    check("ipqc inspect-details twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/notification/recover","POST",{},admin)
    check("ipqc notification recover",st==200 and r["data"].get("status") in ("ENQUEUED","SKIPPED_NO_ERP"),r)
    # evidence
    P1=None; P2=None
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}/evidence","POST",{"commandId":f"CMD-E1-{TAG}","sha256":"b"*64,"ossId":77001,"objectKey":"qc/a.jpg","mediaType":"image/jpeg","byteSize":1234,"dispatchId":8801},admin)
    d=r.get("data") or {}; P1=int(d.get("photoId") or 0)
    check("evidence capture",st==200 and P1>0 and d.get("commandId")==f"CMD-E1-{TAG}" and d.get("ossId")=="77001" and d.get("sha256")=="b"*64,r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}/evidence","POST",{"commandId":f"CMD-E1-{TAG}","sha256":"b"*64},admin)
    check("evidence capture idempotent",st==200 and int(r["data"]["photoId"])==P1,r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/evidence",token=admin)
    check("evidence list",st==200 and isinstance(r["data"],list) and any(str(x["photoId"])==str(P1) for x in r["data"]),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/evidence/{P1}/file",token=admin)
    check("evidence file metadata",st==200 and r["data"].get("media_type")=="image/jpeg" and r["data"].get("sha256")=="b"*64 and r["data"].get("byte_size")==1234,r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/evidence/999999/file",token=admin)
    check("evidence file missing 404",st==404,st)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/evidence/{P1}/observation","POST",{"scenario":"SURFACE_DEFECT","modelVersion":"v1","includeOverlay":True},admin)
    d=r.get("data") or {}; OBS=int(d.get("observation_id") or 0)
    check("observation create with overlay",st==200 and OBS>0 and (d.get("result_json") or {}).get("scenario")=="SURFACE_DEFECT" and (d.get("result_json") or {}).get("modelVersion")=="v1" and int(d.get("overlay_byte_size") or 0)>0 and d.get("overlay_sha256"),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/evidence/{P1}/observations",token=admin)
    check("observations list",st==200 and isinstance(r["data"],list) and any(int(x["observation_id"])==OBS for x in r["data"]),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/evidence/{P1}/observations/{OBS}/overlay",token=admin)
    check("overlay bytes base64",st==200 and r["data"].get("contentType")=="image/png" and int(r["data"].get("byteSize") or 0)>0 and len(r["data"].get("base64") or "")>10 and r["data"].get("sha256"),r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}/evidence","POST",{"commandId":f"CMD-E2-{TAG}","sha256":"c"*64,"ossId":77002,"mediaType":"image/png","byteSize":4321},admin)
    P2=int((r.get("data") or {}).get("photoId") or 0); check("evidence capture second",st==200 and P2>0,r)
    # reviews
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/evidence-reviews","POST",{"assigneeUserId":1,"photoIds":[P1]},admin)
    d=r.get("data") or {}; RID=d.get("reviewId")
    check("review create OPEN rev1",st==200 and RID and d.get("state")=="OPEN" and int(d.get("revision"))==1 and d.get("photoIds")==[str(P1)],r)
    st,r=call("/api/v1/mes/qc/ipqc/evidence-reviews",token=admin)
    check("review list",st==200 and any(str(x.get("reviewId"))==str(RID) for x in (r["data"].get("items") or [])),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/evidence-reviews/{RID}",token=admin)
    check("review detail",st==200 and str(r["data"].get("reviewId"))==str(RID) and r["data"].get("state")=="OPEN",r)
    st,r=call(f"/api/v1/mes/qc/ipqc/evidence-reviews/{RID}","PUT",{"action":"CLOSE","revision":99},admin)
    check("review stale revision 400",st==400,st)
    st,r=call(f"/api/v1/mes/qc/ipqc/evidence-reviews/{RID}","PUT",{"action":"RETURN","revision":1,"opinion":"补充照片"},admin)
    check("review RETURN -> RETURNED rev2",st==200 and r["data"].get("state")=="RETURNED" and int(r["data"].get("revision"))==2 and r["data"].get("opinion")=="补充照片",r)
    st,r=call(f"/api/v1/mes/qc/ipqc/evidence-reviews/{RID}","PUT",{"action":"SUPPLEMENT","revision":2,"photoIds":[P1]},admin)
    check("review SUPPLEMENT without new photo 400",st==400,st)
    st,r=call(f"/api/v1/mes/qc/ipqc/evidence-reviews/{RID}","PUT",{"action":"SUPPLEMENT","revision":2,"photoIds":[P1,P2]},admin)
    check("review SUPPLEMENT -> OPEN rev3 two photos",st==200 and r["data"].get("state")=="OPEN" and int(r["data"].get("revision"))==3 and sorted(r["data"].get("photoIds") or [])==sorted([str(P1),str(P2)]),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/evidence-reviews/{RID}","PUT",{"action":"CLOSE","revision":3,"opinion":"复核通过"},admin)
    check("review CLOSE -> CLOSED rev4",st==200 and r["data"].get("state")=="CLOSED" and int(r["data"].get("revision"))==4,r)
    st,r=call(f"/api/v1/mes/qc/ipqc/evidence-reviews/{RID}","PUT",{"action":"CLOSE","revision":4},admin)
    check("review CLOSE closed 400",st==400,st)
    # second IPQC on step2: fail via details
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"stepRecordId":STEP2,"inspectionQty":4,"remark":"巡检2"},admin)
    d=r.get("data") or {}; IP2=int(d.get("ipqc_id") or 0); dd=d.get("details") or []
    check("ipqc2 create step2",st==200 and IP2>0 and IP2!=IP1 and close(d.get("inspection_qty"),4.0) and len(dd)==2,r)
    E1=int(dd[0]["detail_id"]); E2=int(dd[1]["detail_id"])
    st,r=call(f"/api/v1/mes/qc/ipqc/inspect-details/{IP2}","PUT",{"details":[{"detailId":E1,"measuredValue":"11.0","sampleQty":1},{"detailId":E2,"measuredValue":"OK","sampleQty":1}],"defectQty":1,"defectInfo":"尺寸超差","remark":"不合格处置"},admin)
    d=r.get("data") or {}
    check("ipqc inspect-details fail",st==200 and d.get("inspect_result")=="UNQUALIFIED" and close(d.get("sample_qty"),1.0) and close(d.get("defect_qty"),1.0) and close(d.get("defect_rate"),100.0) and (d.get("defect_info") or {}).get("text")=="尺寸超差",r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP2}/details",token=admin)
    check("ipqc2 detail judges FAIL/PASS",st==200 and r["data"][0]["judge_result"]=="FAIL" and r["data"][1]["judge_result"]=="PASS",r)
    # manual inspect on step2 with custom scope
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"stepRecordId":STEP2,"inspectScopeKey":f"MANUAL-{TAG}","inspectionQty":5,"remark":"人工检验"},admin)
    IP3=int((r.get("data") or {}).get("ipqc_id") or 0); check("ipqc3 manual create",st==200 and IP3>0,r)
    st,r=call(f"/api/v1/mes/qc/ipqc/inspect/{IP3}?inspectResult=QUALIFIED&sampleQty=5&defectQty=0&remark="+quote("人工判定"), "PUT", {}, admin)
    check("ipqc manual inspect query params",st==200 and r["data"].get("status")=="COMPLETED" and r["data"].get("inspect_result")=="QUALIFIED" and close(r["data"].get("sample_qty"),5.0) and r["data"].get("remark")=="人工判定",r)
    # template delete referenced blocked
    st,r=call(f"/api/v1/mes/qc/template/{T_IP}","DELETE",token=admin)
    check("template delete referenced 400",st==400,st)
    st,r=call(f"/api/v1/mes/qc/template/deactivate/{T_IP}","PUT",{},admin)
    check("template deactivate -> DRAFT",st==200 and r["data"]["status"]=="DRAFT",r)
finally:
    cleanup()
print(f"PHASE159 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)