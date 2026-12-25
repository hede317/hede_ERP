#!/usr/bin/env python3
"""hede_ERP Day 159 验证：IQC/OQC 检验单（建单+模板快照+明细自动判定+人工检验）+ PDA 三检与 AQL（待办/详情/提交/幂等回执/证据回执/AQL抽样方案）。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
from urllib.parse import quote
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
TI=9901601; TO=9901602; TP=9901603
WO=9901601; CARD=9901601; STEP1=9901611; STEP2=9901612; PRC=9901601
MAT_IQC=8811; MAT_OQC=8812; MAT_IPQC=8813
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
    else: F+=1; print("  FAIL ",n,str(d)[:1000])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase160"})
    return r["data"]["access_token"]
admin=login("admin")
def close(a,b,tol=0.01): return a is not None and abs(float(a)-b)<=tol
MARK=f"P160-{TAG}"
def cleanup():
    psql(f"""DELETE FROM qc_ipqc_vision_observation WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE step_record_id IN ({STEP1},{STEP2}) OR remark LIKE 'P160-%');
DELETE FROM qc_ipqc_evidence_review WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE step_record_id IN ({STEP1},{STEP2}) OR remark LIKE 'P160-%');
DELETE FROM qc_ipqc_inspect_receipt WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE step_record_id IN ({STEP1},{STEP2}) OR remark LIKE 'P160-%');
DELETE FROM qc_ipqc_evidence WHERE ipqc_id IN (SELECT ipqc_id FROM qc_ipqc WHERE step_record_id IN ({STEP1},{STEP2}) OR remark LIKE 'P160-%');
DELETE FROM qc_inspect_detail WHERE (check_type='IPQC' AND check_id IN (SELECT ipqc_id FROM qc_ipqc WHERE step_record_id IN ({STEP1},{STEP2}) OR remark LIKE 'P160-%')) OR (check_type='IQC' AND check_id IN (SELECT iqc_id FROM qc_iqc WHERE remark LIKE 'P160-%')) OR (check_type='OQC' AND check_id IN (SELECT oqc_id FROM qc_oqc WHERE remark LIKE 'P160-%'));
DELETE FROM qc_inspect_basis WHERE (check_type='IPQC' AND check_id IN (SELECT ipqc_id FROM qc_ipqc WHERE step_record_id IN ({STEP1},{STEP2}) OR remark LIKE 'P160-%')) OR (check_type='IQC' AND check_id IN (SELECT iqc_id FROM qc_iqc WHERE remark LIKE 'P160-%')) OR (check_type='OQC' AND check_id IN (SELECT oqc_id FROM qc_oqc WHERE remark LIKE 'P160-%'));
DELETE FROM qc_ipqc WHERE step_record_id IN ({STEP1},{STEP2}) OR remark LIKE 'P160-%';
DELETE FROM qc_iqc WHERE remark LIKE 'P160-%';
DELETE FROM qc_oqc WHERE remark LIKE 'P160-%';
DELETE FROM pro_flow_card_step WHERE step_record_id IN ({STEP1},{STEP2});
DELETE FROM pro_flow_card WHERE card_id={CARD};
DELETE FROM pro_work_order WHERE mes_wo_id={WO};
DELETE FROM qc_inspect_item WHERE template_id IN (SELECT template_id FROM qc_inspect_template WHERE template_code LIKE 'TQC-%');
DELETE FROM qc_inspect_basis WHERE template_id IN (SELECT template_id FROM qc_inspect_template WHERE template_code LIKE 'TQC-%');
DELETE FROM qc_inspect_detail WHERE template_id IN (SELECT template_id FROM qc_inspect_template WHERE template_code LIKE 'TQC-%');
DELETE FROM qc_inspect_template WHERE template_code LIKE 'TQC-%';""")
cleanup()
def mk_tpl(tid,code,typ,mat,items,proc=None):
    body={"templateId":tid,"templateCode":code,"templateName":f"{typ}模板-{TAG}","templateType":typ,"materialId":mat,"materialCode":f"M-{mat}","materialName":f"物料{mat}","items":items}
    if proc: body["processId"]=proc
    st,r=call("/api/v1/mes/qc/template","POST",body,admin)
    assert st==200, (st,r)
    st,r=call(f"/api/v1/mes/qc/template/activate/{tid}","PUT",{},admin)
    assert st==200, (st,r)
Q_ITEMS=[{"itemCode":"DIM","itemName":"尺寸","dataType":"QUANTITATIVE","standardType":"LSL_USL","lslValue":4.5,"uslValue":5.5,"unit":"mm","criticality":"CRITICAL","seqNum":1},{"itemCode":"LOOK","itemName":"外观","dataType":"QUALITATIVE","criticality":"MAJOR","seqNum":2}]
O_ITEMS=[{"itemCode":"DIM","itemName":"长度","dataType":"QUANTITATIVE","standardType":"LSL_USL","lslValue":19.0,"uslValue":21.0,"unit":"cm","criticality":"CRITICAL","seqNum":1},{"itemCode":"PACK","itemName":"包装","dataType":"QUALITATIVE","criticality":"MINOR","seqNum":2}]
try:
    mk_tpl(TI,f"TQC-I-{TAG}","IQC",MAT_IQC,Q_ITEMS)
    mk_tpl(TO,f"TQC-O-{TAG}","OQC",MAT_OQC,O_ITEMS)
    mk_tpl(TP,f"TQC-P-{TAG}","IPQC",MAT_IPQC,Q_ITEMS,PRC)
    # ================= IQC =================
    st,r=call("/api/v1/mes/qc/iqc","POST",{"materialId":MAT_IQC,"materialCode":f"M-{MAT_IQC}","materialName":"来料件","vendorId":7001,"vendorName":"供应商A","quantity":10,"sampleQty":3,"remark":MARK},admin)
    d=r.get("data") or {}; IQ1=int(d.get("iqc_id") or 0); dets=d.get("details") or []
    check("iqc create auto no + snapshot",st==200 and IQ1>0 and str(d.get("iqc_no","")).startswith("IQC") and d.get("status")=="PENDING" and d.get("inspect_result")=="PENDING" and close(d.get("quantity"),10.0) and close(d.get("sample_qty"),3.0) and len(dets)==2 and dets[0]["item_code"]=="DIM" and dets[0]["judge_result"]=="PENDING" and dets[1]["item_code"]=="LOOK",r)
    IQ_NO=d.get("iqc_no"); ID1=int(dets[0]["detail_id"]); ID2=int(dets[1]["detail_id"])
    st,r=call(f"/api/v1/mes/qc/iqc/list?keyword={quote(str(IQ_NO))}",token=admin)
    check("iqc list keyword",st==200 and any(int(x["iqc_id"])==IQ1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/qc/iqc/{IQ1}",token=admin)
    check("iqc detail",st==200 and int(r["data"]["iqc_id"])==IQ1 and r["data"]["vendor_name"]=="供应商A",r)
    st,r=call(f"/api/v1/mes/qc/iqc/{IQ1}/details",token=admin)
    check("iqc details",st==200 and isinstance(r["data"],list) and len(r["data"])==2 and r["data"][0]["standard_desc"].startswith("4.5 ~ 5.5"),r)
    st,r=call(f"/api/v1/mes/qc/iqc/inspect-details/{IQ1}","PUT",{"details":[{"detailId":ID1,"measuredValue":"5.0","sampleQty":2}]},admin)
    check("iqc inspect-details missing item 400",st==400 and psql(f"SELECT status FROM qc_iqc WHERE iqc_id={IQ1}")=="PENDING",(st,r))
    st,r=call(f"/api/v1/mes/qc/iqc/inspect-details/{IQ1}","PUT",{"details":[{"detailId":ID1,"measuredValue":"5.0,5.1","sampleQty":2},{"detailId":ID2,"measuredValue":"OK","sampleQty":2}],"sampleQty":2,"remark":"来料合格"},admin)
    d=r.get("data") or {}
    check("iqc inspect-details pass",st==200 and d.get("status")=="COMPLETED" and d.get("inspect_result")=="QUALIFIED" and close(d.get("sample_qty"),2.0) and close(d.get("defect_qty"),0.0) and d.get("inspector_name")=="admin",r)
    st,r=call(f"/api/v1/mes/qc/iqc/{IQ1}/details",token=admin)
    check("iqc detail judges PASS",st==200 and r["data"][0]["judge_result"]=="PASS" and r["data"][1]["judge_result"]=="PASS" and r["data"][0]["measured_value"]=="5.0,5.1",r)
    st,r=call(f"/api/v1/mes/qc/iqc/inspect-details/{IQ1}","PUT",{"details":[{"detailId":ID1,"measuredValue":"5.0"},{"detailId":ID2,"measuredValue":"OK"}]},admin)
    check("iqc inspect twice 400",st==400,st)
    # IQC manual unqualified
    st,r=call("/api/v1/mes/qc/iqc","POST",{"materialId":MAT_IQC,"materialName":"来料件2","vendorName":"供应商B","quantity":8,"remark":MARK},admin)
    IQ2=int((r.get("data") or {}).get("iqc_id") or 0); check("iqc2 create",st==200 and IQ2>0,r)
    st,r=call(f"/api/v1/mes/qc/iqc/inspect/{IQ2}?inspectResult=UNQUALIFIED&sampleQty=4&remark="+quote("外观不良"),"PUT",{},admin)
    check("iqc manual unqualified requires defectQty 400",st==400,st)
    st,r=call(f"/api/v1/mes/qc/iqc/inspect/{IQ2}?inspectResult=UNQUALIFIED&sampleQty=4&defectQty=1&defectInfo="+quote("外观不良")+"&remark="+quote("退货"),"PUT",{},admin)
    d=r.get("data") or {}
    check("iqc manual inspect UNQUALIFIED",st==200 and d.get("status")=="COMPLETED" and d.get("inspect_result")=="UNQUALIFIED" and close(d.get("sample_qty"),4.0) and close(d.get("defect_qty"),1.0) and (d.get("defect_info") or {}).get("text")=="外观不良" and d.get("remark")=="退货",r)
    # IQC detail judge fail
    st,r=call("/api/v1/mes/qc/iqc","POST",{"materialId":MAT_IQC,"materialName":"来料件3","quantity":6,"remark":MARK},admin)
    d=r.get("data") or {}; IQ3=int(d.get("iqc_id") or 0); dd=d.get("details") or []
    F1=int(dd[0]["detail_id"]); F2=int(dd[1]["detail_id"])
    st,r=call(f"/api/v1/mes/qc/iqc/inspect-details/{IQ3}","PUT",{"details":[{"detailId":F1,"measuredValue":"6.0","sampleQty":1},{"detailId":F2,"measuredValue":"OK","sampleQty":1}],"defectQty":1},admin)
    d=r.get("data") or {}
    check("iqc detail judge fail -> UNQUALIFIED",st==200 and d.get("inspect_result")=="UNQUALIFIED" and close(d.get("defect_qty"),1.0),r)
    st,r=call(f"/api/v1/mes/qc/iqc/{IQ3}/details",token=admin)
    check("iqc3 detail first FAIL second PASS",st==200 and r["data"][0]["judge_result"]=="FAIL" and r["data"][1]["judge_result"]=="PASS",r)
    # ================= OQC =================
    st,r=call("/api/v1/mes/qc/oqc","POST",{"soId":5501,"materialId":MAT_OQC,"materialCode":f"M-{MAT_OQC}","materialName":"成品","quantity":20,"remark":MARK},admin)
    d=r.get("data") or {}; OQ1=int(d.get("oqc_id") or 0); od=d.get("details") or []
    check("oqc create auto no + snapshot",st==200 and OQ1>0 and str(d.get("oqc_no","")).startswith("OQC") and int(d.get("so_id") or 0)==5501 and d.get("status")=="PENDING" and close(d.get("quantity"),20.0) and len(od)==2 and od[0]["item_code"]=="DIM" and od[1]["item_code"]=="PACK",r)
    OQ_NO=d.get("oqc_no"); OD1=int(od[0]["detail_id"]); OD2=int(od[1]["detail_id"])
    st,r=call(f"/api/v1/mes/qc/oqc/list?keyword={quote(str(OQ_NO))}",token=admin)
    check("oqc list keyword",st==200 and any(int(x["oqc_id"])==OQ1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/qc/oqc/{OQ1}",token=admin)
    check("oqc detail",st==200 and int(r["data"]["oqc_id"])==OQ1,r)
    st,r=call(f"/api/v1/mes/qc/oqc/{OQ1}/details",token=admin)
    check("oqc details",st==200 and isinstance(r["data"],list) and len(r["data"])==2 and r["data"][0]["standard_desc"].startswith("19 ~ 21"),r)
    st,r=call(f"/api/v1/mes/qc/oqc/inspect-details/{OQ1}","PUT",{"details":[{"detailId":OD1,"measuredValue":"20.0","sampleQty":1},{"detailId":OD2,"measuredValue":"MAYBE","sampleQty":1}]},admin)
    check("oqc qualitative invalid 400",st==400 and psql(f"SELECT status FROM qc_oqc WHERE oqc_id={OQ1}")=="PENDING",(st,r))
    st,r=call(f"/api/v1/mes/qc/oqc/inspect-details/{OQ1}","PUT",{"details":[{"detailId":OD1,"measuredValue":"20.0,20.5","sampleQty":2},{"detailId":OD2,"measuredValue":"OK","sampleQty":2}],"sampleQty":2},admin)
    d=r.get("data") or {}
    check("oqc inspect-details pass",st==200 and d.get("status")=="COMPLETED" and d.get("inspect_result")=="QUALIFIED" and close(d.get("defect_qty"),0.0),r)
    st,r=call("/api/v1/mes/qc/oqc","POST",{"soId":5502,"materialId":MAT_OQC,"materialName":"成品2","quantity":10,"remark":MARK},admin)
    OQ2=int((r.get("data") or {}).get("oqc_id") or 0)
    st,r=call(f"/api/v1/mes/qc/oqc/inspect/{OQ2}?inspectResult=UNQUALIFIED&sampleQty=5&defectQty=1","PUT",{},admin)
    d=r.get("data") or {}
    check("oqc manual inspect UNQUALIFIED qty1",st==200 and OQ2>0 and d.get("inspect_result")=="UNQUALIFIED" and close(d.get("defect_qty"),1.0) and close(d.get("sample_qty"),5.0),r)
    # ================= PDA fixtures =================
    psql(f"INSERT INTO pro_work_order(mes_wo_id,tenant_id,wo_no,material_id,material_code,material_name,planned_qty,completed_qty,scrap_qty,wo_status,del_flag) VALUES ({WO},'000000','WO-P160-{TAG}',{MAT_IPQC},'M-8813','PDA件',6,0,0,'IN_PROGRESS','0');")
    psql(f"INSERT INTO pro_flow_card(card_id,tenant_id,card_no,mes_wo_id,wo_no,material_id,material_code,material_name,planned_qty,completed_qty,scrap_qty,aggregated_flag,card_status,barcode,del_flag) VALUES ({CARD},'000000','FC-P160-{TAG}',{WO},'WO-P160-{TAG}',{MAT_IPQC},'M-8813','PDA件',6,0,0,0,'IN_PROGRESS','BC-P160-{TAG}','0');")
    psql(f"INSERT INTO pro_flow_card_step(step_record_id,tenant_id,card_id,card_no,mes_wo_id,sequence_num,process_id,process_code,process_name,step_status,planned_qty,good_qty,defect_qty,scrap_qty,del_flag) VALUES ({STEP1},'000000',{CARD},'FC-P160-{TAG}',{WO},10,{PRC},'OP-P','PDA工序','IN_PROGRESS',6,6,0,0,'0'),({STEP2},'000000',{CARD},'FC-P160-{TAG}',{WO},20,{PRC},'OP-P','PDA工序','IN_PROGRESS',6,6,0,0,'0');")
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"stepRecordId":STEP1,"remark":MARK},admin)
    d=r.get("data") or {}; IP1=int(d.get("ipqc_id") or 0); pd=d.get("details") or []
    check("pda ipqc fixture create",st==200 and IP1>0 and len(pd)==2 and close(d.get("inspection_qty"),6.0),r)
    PD1=int(pd[0]["detail_id"]); PD2=int(pd[1]["detail_id"])
    # ---- PDA IPQC ----
    st,r=call("/api/v1/app/pda/mes/qc/ipqc/todo?keyword=IPQC",token=admin)
    item=next((x for x in (r.get("data") or {}).get("items",[]) if int(x.get("id") or 0)==IP1),None)
    check("pda ipqc todo item",st==200 and item is not None and str(item.get("code","")).startswith("IPQC") and item.get("materialName")=="PDA件" and "·" in (item.get("subInfo") or "") and close(item.get("quantity"),6.0) and item.get("status")=="PENDING",r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}",token=admin)
    d=r.get("data") or {}
    check("pda ipqc detail camel",st==200 and int(d.get("id") or 0)==IP1 and d.get("domain")=="ipqc" and d.get("woNo")==f"WO-P160-{TAG}" and d.get("processName")=="PDA工序" and len(d.get("details") or [])==2,r)
    cmd=f"PDA-IP-{TAG}"
    body={"commandId":cmd,"details":[{"detailId":PD1,"measuredValue":"5.0,5.05","sampleQty":2},{"detailId":PD2,"measuredValue":"OK","sampleQty":2}],"sampleQty":2,"remark":"PDA巡检合格","photoOssIds":"11,12"}
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}/inspect","POST",body,admin)
    d=r.get("data") or {}
    check("pda ipqc inspect by details",st==200 and d.get("ok") is True and d.get("message")=="检验完成: QUALIFIED" and d.get("inspectResult")=="QUALIFIED" and (d.get("row") or {}).get("status")=="COMPLETED" and close((d.get("row") or {}).get("defect_rate"),0.0) and (d.get("row") or {}).get("photo_oss_ids")=="11,12",r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}/inspect","POST",body,admin)
    d=r.get("data") or {}
    check("pda ipqc inspect idempotent replay",st==200 and d.get("replayed") is True and d.get("message")=="检验完成: QUALIFIED" and d.get("commandId")==cmd,r)
    check("pda inspect receipt single row",psql(f"SELECT COUNT(*) FROM qc_ipqc_inspect_receipt WHERE tenant_id='000000' AND ipqc_id={IP1} AND command_id='{cmd}'")=="1")
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}/inspect/receipts/{cmd}",token=admin)
    d=r.get("data") or {}
    check("pda inspect receipt query",st==200 and d.get("ok") is True and d.get("commandId")==cmd and d.get("message")=="检验完成: QUALIFIED" and d.get("acceptedAt"),r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP1}/inspect/receipts/NOPE-{TAG}",token=admin)
    check("pda inspect receipt missing 404",st==404,st)
    st,r=call("/api/v1/app/pda/mes/qc/ipqc/todo?keyword=IPQC",token=admin)
    check("pda todo excludes completed",st==200 and all(int(x.get("id") or 0)!=IP1 for x in (r.get("data") or {}).get("items",[])),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP1}/details",token=admin)
    check("pda inspect persisted details PASS",st==200 and r["data"][0]["judge_result"]=="PASS" and r["data"][1]["judge_result"]=="PASS" and r["data"][0]["measured_value"]=="5.0,5.05",r)
    # ---- PDA IPQC manual + evidence receipt ----
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"stepRecordId":STEP2,"inspectScopeKey":f"PDA-EVID-{TAG}","inspectionQty":6,"remark":MARK},admin)
    IP2=int((r.get("data") or {}).get("ipqc_id") or 0); check("pda ipqc2 create",st==200 and IP2>0 and IP2!=IP1,r)
    ecmd=f"PDA-EV-{TAG}"
    ebody={"commandId":ecmd,"sha256":"d"*64,"ossId":78101,"objectKey":"pda/e.jpg","mediaType":"image/jpeg","byteSize":2048,"dispatchId":9901601,"snCode":"SN-P160"}
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP2}/evidence","POST",ebody,admin)
    d=r.get("data") or {}; PH=int(d.get("photoId") or 0)
    check("pda evidence capture",st==200 and PH>0 and d.get("commandId")==ecmd and d.get("ossId")=="78101" and d.get("sha256")=="d"*64,r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP2}/evidence","POST",ebody,admin)
    check("pda evidence idempotent same photo",st==200 and int(r["data"]["photoId"])==PH,r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP2}/evidence/receipts/{ecmd}",token=admin)
    d=r.get("data") or {}
    check("pda evidence receipt query",st==200 and int(d.get("photoId") or 0)==PH and d.get("commandId")==ecmd and d.get("sha256")=="d"*64,r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP2}/evidence/receipts/NOPE-{TAG}",token=admin)
    check("pda evidence receipt missing 404",st==404,st)
    mcmd=f"PDA-MAN-{TAG}"
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP2}/inspect","POST",{"commandId":mcmd,"inspectResult":"QUALIFIED","sampleQty":6,"defectQty":0,"remark":"PDA人工合格","photoOssIds":str(PH)},admin)
    d=r.get("data") or {}
    check("pda ipqc manual inspect",st==200 and d.get("ok") is True and d.get("inspectResult")=="QUALIFIED" and (d.get("row") or {}).get("status")=="COMPLETED" and close((d.get("row") or {}).get("sample_qty"),6.0) and close((d.get("row") or {}).get("defect_rate"),0.0),r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP2}/inspect","POST",{"commandId":mcmd,"inspectResult":"QUALIFIED","sampleQty":6,"defectQty":0},admin)
    check("pda ipqc manual replay",st==200 and (r.get("data") or {}).get("replayed") is True,r)
    # ---- PDA IPQC defective: defect_rate 33.33 ----
    st,r=call("/api/v1/mes/qc/ipqc","POST",{"mesWoId":WO,"cardId":CARD,"stepRecordId":STEP2,"inspectScopeKey":f"PDA-NG-{TAG}","inspectionQty":6,"remark":MARK},admin)
    IP3=int((r.get("data") or {}).get("ipqc_id") or 0)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP3}/inspect","POST",{"inspectResult":"UNQUALIFIED","sampleQty":3,"defectQty":1,"defectInfo":"划伤","remark":"PDA不合格"},admin)
    d=r.get("data") or {}
    check("pda ipqc manual UNQUALIFIED defect_rate 33.33",st==200 and IP3>0 and d.get("ok") is True and d.get("inspectResult")=="UNQUALIFIED" and close((d.get("row") or {}).get("defect_rate"),33.33) and close((d.get("row") or {}).get("defect_qty"),1.0),r)
    st,r=call(f"/api/v1/mes/qc/ipqc/{IP3}/details",token=admin)
    check("pda ipqc3 template snapshot stays PENDING",st==200 and isinstance(r["data"],list) and len(r["data"])==2 and all(x.get("judge_result")=="PENDING" for x in r["data"]),r)
    st,r=call(f"/api/v1/app/pda/mes/qc/ipqc/{IP3}",token=admin)
    check("pda ipqc detail defectRate 33.33",st==200 and close((r.get("data") or {}).get("defectRate"),33.33) and (r.get("data") or {}).get("inspectResult")=="UNQUALIFIED",r)
    # ---- PDA IQC ----
    st,r=call("/api/v1/mes/qc/iqc","POST",{"materialId":MAT_IQC,"materialCode":f"M-{MAT_IQC}","materialName":"PDA来料","vendorName":"PDA供应商","quantity":12,"remark":MARK},admin)
    d=r.get("data") or {}; IPQ=int(d.get("iqc_id") or 0); iq_no=str(d.get("iqc_no") or ""); iqd=d.get("details") or []
    check("pda iqc fixture",st==200 and IPQ>0 and len(iqd)==2,r)
    iq1=int(iqd[0]["detail_id"]); iq2=int(iqd[1]["detail_id"])
    st,r=call(f"/api/v1/app/pda/mes/qc/iqc/todo?keyword={quote(iq_no)}",token=admin)
    item=next((x for x in (r.get("data") or {}).get("items",[]) if int(x.get("id") or 0)==IPQ),None)
    check("pda iqc todo",st==200 and item is not None and item.get("code")==iq_no and item.get("subInfo")=="PDA供应商" and item.get("materialName")=="PDA来料" and close(item.get("quantity"),12.0),r)
    st,r=call(f"/api/v1/app/pda/mes/qc/iqc/{IPQ}",token=admin)
    d=r.get("data") or {}
    check("pda iqc detail",st==200 and int(d.get("id") or 0)==IPQ and d.get("domain")=="iqc" and d.get("vendorName")=="PDA供应商" and len(d.get("details") or [])==2,r)
    st,r=call(f"/api/v1/app/pda/mes/qc/iqc/{IPQ}/inspect","POST",{"details":[{"detailId":iq1,"measuredValue":"5.0","sampleQty":1},{"detailId":iq2,"measuredValue":"OK","sampleQty":1}],"sampleQty":1,"remark":"PDA来料OK"},admin)
    d=r.get("data") or {}
    check("pda iqc inspect details",st==200 and d.get("ok") is True and d.get("inspectResult")=="QUALIFIED" and (d.get("row") or {}).get("status")=="COMPLETED",r)
    # ---- PDA OQC ----
    st,r=call("/api/v1/mes/qc/oqc","POST",{"soId":5503,"materialId":MAT_OQC,"materialName":"PDA成品","quantity":30,"remark":MARK},admin)
    d=r.get("data") or {}; OPQ=int(d.get("oqc_id") or 0); oq_no=str(d.get("oqc_no") or "")
    check("pda oqc fixture",st==200 and OPQ>0 and len(d.get("details") or [])==2,r)
    st,r=call(f"/api/v1/app/pda/mes/qc/oqc/todo?keyword={quote(oq_no)}",token=admin)
    item=next((x for x in (r.get("data") or {}).get("items",[]) if int(x.get("id") or 0)==OPQ),None)
    check("pda oqc todo",st==200 and item is not None and item.get("subInfo")=="SO:5503" and close(item.get("quantity"),30.0),r)
    st,r=call(f"/api/v1/app/pda/mes/qc/oqc/{OPQ}",token=admin)
    d=r.get("data") or {}
    check("pda oqc detail",st==200 and int(d.get("id") or 0)==OPQ and d.get("domain")=="oqc" and int(d.get("soId") or 0)==5503 and len(d.get("details") or [])==2,r)
    st,r=call(f"/api/v1/app/pda/mes/qc/oqc/{OPQ}/inspect","POST",{"inspectResult":"UNQUALIFIED","sampleQty":3,"defectQty":1,"defectInfo":"包装破损","remark":"PDA出货不合格"},admin)
    d=r.get("data") or {}
    check("pda oqc manual UNQUALIFIED",st==200 and d.get("ok") is True and d.get("inspectResult")=="UNQUALIFIED" and (d.get("row") or {}).get("defect_qty")==1.0 and (d.get("row") or {}).get("defect_rate") is None,r)
    # ---- PDA AQL ----
    st,r=call("/api/v1/app/pda/mes/qc/aql/plan?lotSize=1000&level=II&aql=2.5",token=admin)
    d=r.get("data") or {}
    check("aql plan anchor J/80/5/6",st==200 and d.get("codeLetter")=="J" and d.get("sampleSize")==80 and d.get("acceptQty")==5 and d.get("rejectQty")==6 and d.get("wholeLot") is False and d.get("standardSampleSize")==80 and d.get("suggestResult") is None,r)
    st,r=call("/api/v1/app/pda/mes/qc/aql/plan?lotSize=10&level=II&aql=0.65&defectQty=0",token=admin)
    d=r.get("data") or {}
    check("aql whole lot truncation B/10/0/1",st==200 and d.get("codeLetter")=="B" and d.get("sampleSize")==10 and d.get("standardSampleSize")==50 and d.get("acceptQty")==0 and d.get("rejectQty")==1 and d.get("wholeLot") is True and d.get("suggestResult")=="QUALIFIED",r)
    st,r=call("/api/v1/app/pda/mes/qc/aql/plan?lotSize=10&level=II&aql=0.65&defectQty=1",token=admin)
    check("aql defect suggestion UNQUALIFIED",st==200 and (r.get("data") or {}).get("suggestResult")=="UNQUALIFIED",r)
    st,r=call("/api/v1/app/pda/mes/qc/aql/plan?lotSize=100&aql=3.3",token=admin)
    check("aql unsupported 400",st==400,st)
    st,r=call("/api/v1/app/pda/mes/qc/aql/plan?lotSize=1&aql=2.5",token=admin)
    check("aql lotSize<2 400",st==400,st)
    st,r=call("/api/v1/app/pda/mes/qc/aql/plan?lotSize=100&aql=2.5&level=IV",token=admin)
    check("aql invalid level 400",st==400,st)
finally:
    cleanup()
print(f"PHASE160 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)