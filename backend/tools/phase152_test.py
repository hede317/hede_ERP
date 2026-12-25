#!/usr/bin/env python3
"""hede_ERP Day 151 验证：标签模板/打印任务/补打 + 批次管理/SN绑定/FEFO投料/追溯。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]; LT=9901521
L1=9901521; L2=9901522; L3=9901523; SN=9901521; WO=9901521; MAT=95001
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
    else: F+=1; print("  FAIL ",n,str(d)[:320])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase152"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM mes_label_print_log WHERE template_id={LT} OR subject_code LIKE 'SUB%{TAG}';
DELETE FROM mes_label_print_task WHERE template_id={LT} OR subject_code LIKE 'SUB%{TAG}';
DELETE FROM mes_label_template WHERE template_id={LT};
DELETE FROM lt_sn_consumption WHERE local_sn_id={SN} OR identity_id={SN} OR component_lot_id IN ({L1},{L2},{L3});
DELETE FROM pro_product_lot_output WHERE lot_id IN ({L1},{L2},{L3}) OR mes_wo_id={WO};
DELETE FROM lt_lot_allocation WHERE lot_id IN ({L1},{L2},{L3});
DELETE FROM lt_wo_consumption WHERE wo_id={WO} OR lot_id IN ({L1},{L2},{L3});
DELETE FROM lt_sn_binding WHERE sn_id={SN} OR lot_id IN ({L1},{L2},{L3});
DELETE FROM lt_lot WHERE lot_id IN ({L1},{L2},{L3}) OR lot_code='SPLIT-{TAG}';
DELETE FROM pro_sn WHERE sn_id={SN};""")
cleanup()
psql(f"INSERT INTO pro_sn(sn_id,tenant_id,sn_code,material_id) VALUES ({SN},'000000','SN-{TAG}',{MAT});")
try:
    # ---------- label ----------
    st,r=call("/api/v1/mes/label/template","POST",{"templateName":"缺编码"},admin)
    check("template missing code 400",st==400,st)
    st,r=call("/api/v1/mes/label/template","POST",{"templateId":LT,"templateCode":f"LT-{TAG}","templateName":"SN标签","content":"SN:{sn} LOT:{lot}","printerHost":"127.0.0.1"},admin)
    t=r.get("data") or {}
    check("create template defaults",st==200 and t.get("template_id")==LT and t.get("template_revision")==1 and t.get("label_lang")=="TSPL" and t.get("width_mm")==60 and t.get("enabled")=="Y",r)
    st,r=call(f"/api/v1/mes/label/template/list?keyword=LT-{TAG}",token=admin)
    check("template list",st==200 and r["data"]["total"]==1,r)
    st,r=call(f"/api/v1/mes/label/template/{LT}/preview",token=admin)
    check("template preview renders",st==200 and r["data"]["preview"]=="SN:SN-DEMO-0001 LOT:SN-DEMO-0001",r)
    st,r=call("/api/v1/mes/label/template","PUT",{"templateId":LT,"content":"SN={sn}"},admin)
    check("template update bumps revision",st==200 and r["data"]["template_revision"]==2 and r["data"]["content"]=="SN={sn}",r)
    st,r=call(f"/api/v1/mes/label/template/{LT}/test-print","POST",{},admin)
    d=r.get("data") or {}
    check("test-print creates task+log",st==200 and d["task"]["status"]=="SUCCESS" and d["task"]["print_source"]=="TEST" and d["log"]["result"]=="SUCCESS" and d["log"]["rendered_payload"]=="SN=TEST-PRINT" and len((d["log"]["content_hash"] or "").strip())==32,r)
    st,r=call("/api/v1/mes/label/template/print-subject","POST",{"templateId":LT,"subjectType":"SN","subjectId":555,"subjectCode":f"SUB-{TAG}"},admin)
    d=r.get("data") or {}
    check("print-subject creates task+log",st==200 and d["log"]["subject_code"]==f"SUB-{TAG}" and d["log"]["rendered_payload"]==f"SN=SUB-{TAG}" and d["log"]["print_source"]=="MANUAL" and d["task"]["subject_id"]==555,r)
    log1=d["log"]["log_id"]; task1=d["task"]["task_id"]
    st,r=call(f"/api/v1/mes/label/template/subject-history?subjectCode=SUB-{TAG}",token=admin)
    check("subject history",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["log_id"]==log1,r)
    st,r=call("/api/v1/mes/label/template/reprint","POST",{"logId":log1,"reason":"补打测试"},admin)
    d=r.get("data") or {}
    check("reprint by log copies subject",st==200 and d["log"]["print_source"]=="REPRINT" and d["log"]["original_print_log_id"]==log1 and d["log"]["reprint_reason"]=="补打测试" and d["log"]["rendered_payload"]==f"SN=SUB-{TAG}",r)
    st,r=call("/api/v1/mes/label/template/subject-reprint","POST",{"templateId":LT,"subjectType":"SN","subjectId":556,"subjectCode":f"SUB2-{TAG}","originalPrintLogId":log1,"reprintReason":"二次补打"},admin)
    d=r.get("data") or {}
    check("subject-reprint creates REPRINT",st==200 and d["log"]["print_source"]=="REPRINT" and d["log"]["original_print_log_id"]==log1 and d["task"]["reprint_reason"]=="二次补打",r)
    st,r=call(f"/api/v1/mes/label/template/print-task/{task1}",token=admin)
    check("print-task detail",st==200 and r["data"]["task_id"]==task1 and r["data"]["status"]=="SUCCESS",r)
    st,r=call("/api/v1/mes/label/template","PUT",{"templateId":LT,"enabled":"N"},admin)
    st,r=call("/api/v1/mes/label/template/print-subject","POST",{"templateId":LT,"subjectCode":f"SUB3-{TAG}"},admin)
    check("disabled template print 400",st==400,st)
    st,r=call(f"/api/v1/mes/label/template/{LT}","DELETE",token=admin)
    check("delete template soft",st==200 and psql(f"SELECT del_flag FROM mes_label_template WHERE template_id={LT}")=="1",r)
    st,r=call(f"/api/v1/mes/label/template/{LT}",token=admin)
    check("deleted template 404",st==404,st)
    # ---------- lt lot ----------
    st,r=call("/api/v1/mes/lt/lot","POST",{"lotCode":"X","materialId":1},admin)
    check("lot missing quantity 400",st==400,st)
    st,r=call("/api/v1/mes/lt/lot","POST",{"lotId":L1,"lotCode":f"LOT1-{TAG}","materialId":MAT,"materialCode":"MAT-95001","materialName":"外壳","quantity":100,"producedDate":"2026-01-01","expiryDate":"2027-01-01","status":"IN_STOCK","qcStatus":"PASS"},admin)
    d=r.get("data") or {}
    check("create lot1 defaults",st==200 and d.get("lot_id")==L1 and float(d.get("quantity"))==100.0 and float(d.get("consumed_qty"))==0.0 and d.get("allocation_version")==1,r)
    st,r=call("/api/v1/mes/lt/lot","POST",{"lotId":L2,"lotCode":f"LOT2-{TAG}","materialId":MAT,"materialCode":"MAT-95001","materialName":"外壳","quantity":5,"producedDate":"2025-06-01","expiryDate":"2026-01-02","status":"IN_STOCK","qcStatus":"PENDING"},admin)
    check("create lot2",st==200,r)
    st,r=call("/api/v1/mes/lt/lot","POST",{"lotId":L3,"lotCode":f"LOT3-{TAG}","materialId":MAT,"materialCode":"MAT-95001","materialName":"外壳","quantity":50,"expiryDate":"2026-02-01","status":"IN_STOCK","qcStatus":"HOLD"},admin)
    check("create lot3 hold",st==200,r)
    st,r=call(f"/api/v1/mes/lt/lot/by-code/LOT1-{TAG}",token=admin)
    check("lot by-code",st==200 and r["data"]["lot_id"]==L1,r)
    st,r=call(f"/api/v1/mes/lt/lot/fefo/{MAT}",token=admin)
    items=r["data"]["items"]
    check("fefo orders earliest expiry first and excludes HOLD",st==200 and len(items)==2 and items[0]["lot_id"]==L2 and float(items[0]["available_qty"])==5.0 and items[1]["lot_id"]==L1,r)
    st,r=call(f"/api/v1/mes/lt/lot/list?keyword=LOT1-{TAG}",token=admin)
    check("lot list keyword",st==200 and r["data"]["total"]==1,r)
    # ---------- binding ----------
    st,r=call("/api/v1/mes/lt/binding","POST",{"lotId":L1},admin)
    check("binding missing snId 400",st==400,st)
    st,r=call("/api/v1/mes/lt/binding","POST",{"snId":SN,"lotId":L1},admin)
    b=r.get("data") or {}
    check("binding derives sn/lot/material",st==200 and b.get("sn_code")==f"SN-{TAG}" and b.get("lot_code")==f"LOT1-{TAG}" and b.get("material_id")==MAT and b.get("bound_by")==1 and b.get("bound_time"),r)
    bid=b.get("binding_id")
    st,r=call("/api/v1/mes/lt/binding","POST",{"snId":SN,"lotId":L1},admin)
    check("duplicate binding 400",st==400,st)
    st,r=call(f"/api/v1/mes/lt/binding/by-sn/{SN}",token=admin)
    check("binding by-sn",st==200 and r["data"]["binding_id"]==bid,r)
    st,r=call(f"/api/v1/mes/lt/binding/by-lot/{L1}",token=admin)
    check("binding by-lot",st==200 and r["data"]["total"]==1,r)
    st,r=call(f"/api/v1/mes/lt/binding/list?snCode=SN-{TAG}",token=admin)
    check("binding list filter",st==200 and r["data"]["total"]==1,r)
    # ---------- consumption ----------
    st,r=call("/api/v1/mes/lt/consumption","POST",{"woId":WO,"lotId":L1,"consumedQty":0},admin)
    check("consumption qty 0 400",st==400,st)
    st,r=call("/api/v1/mes/lt/consumption","POST",{"woId":WO,"woNo":f"WO-{TAG}","lotId":L1,"consumedQty":30,"remark":"首投"},admin)
    c1=r.get("data") or {}
    check("manual consumption",st==200 and c1.get("consumption_id") and float(c1.get("consumed_qty"))==30.0 and c1.get("lot_code")==f"LOT1-{TAG}" and c1.get("material_id")==MAT and c1.get("operator_name"),r)
    st,r=call(f"/api/v1/mes/lt/lot/{L1}",token=admin)
    check("lot consumed updated",st==200 and float(r["data"]["consumed_qty"])==30.0,r)
    st,r=call("/api/v1/mes/lt/consumption","POST",{"woId":WO,"lotId":L1,"consumedQty":80},admin)
    check("over-consume 400",st==400,st)
    st,r=call(f"/api/v1/mes/lt/consumption/pick-sources/{WO}/{MAT}/7001",token=admin)
    d=r.get("data") or {}
    check("pick-sources available totals",st==200 and d["total"]==2 and abs(d["totalAvailable"]-75.0)<1e-6 and d["items"][0]["lot_id"]==L2,r)
    st,r=call("/api/v1/mes/lt/consumption/pick","POST",{"woId":WO,"woNo":f"WO-{TAG}","materialId":MAT,"quantity":10,"processId":7001},admin)
    d=r.get("data") or {}
    check("fefo pick splits across lots",st==200 and abs(d["pickedTotal"]-10.0)<1e-6 and abs(d["shortfall"])<1e-6 and len(d["picked"])==2 and d["picked"][0]["lotId"]==L2 and abs(d["picked"][0]["quantity"]-5.0)<1e-6 and abs(d["picked"][1]["quantity"]-5.0)<1e-6,r)
    st,r=call(f"/api/v1/mes/lt/lot/{L2}",token=admin)
    check("lot2 fully consumed",st==200 and abs(float(r["data"]["consumed_qty"])-5.0)<1e-6,r)
    st,r=call(f"/api/v1/mes/lt/lot/{L1}",token=admin)
    check("lot1 consumed 35",st==200 and abs(float(r["data"]["consumed_qty"])-35.0)<1e-6,r)
    st,r=call("/api/v1/mes/lt/consumption/pick","POST",{"woId":WO,"materialId":MAT,"quantity":999},admin)
    check("pick insufficient 400",st==400,st)
    st,r=call(f"/api/v1/mes/lt/consumption/by-wo/{WO}",token=admin)
    check("consumption by-wo",st==200 and r["data"]["total"]==3,r)
    st,r=call(f"/api/v1/mes/lt/consumption/by-lot/{L1}",token=admin)
    check("consumption by-lot",st==200 and r["data"]["total"]==2,r)
    st,r=call(f"/api/v1/mes/lt/consumption/fefo/{WO}/{MAT}",token=admin)
    check("consumption fefo endpoint",st==200 and len(r["data"]["items"])==1 and r["data"]["items"][0]["lot_id"]==L1,r)
    # ---------- trace ----------
    st,r=call("/api/v1/mes/lt/trace/product-output","POST",{"lotId":L1,"mesWoId":WO,"quantity":20,"result":"OK"},admin)
    o=r.get("data") or {}
    check("trace product-output",st==200 and o.get("output_id") and float(o.get("quantity"))==20.0 and o.get("created_by")==1 and o.get("result")=="OK",r)
    st,r=call("/api/v1/mes/lt/trace/lot-allocation","POST",{"lotId":L1,"quantity":2,"sourceType":"MANUAL","sourceId":WO},admin)
    d=r.get("data") or {}
    check("trace lot-allocation hashes evidence",st==200 and d.get("allocation_id") and len((d.get("evidence_hash") or "").strip())==32 and d.get("source_type")=="MANUAL",r)
    st,r=call(f"/api/v1/mes/lt/lot/trace/{L1}",token=admin)
    d=r.get("data") or {}
    check("lot trace aggregates",st==200 and len(d["bindings"])==1 and len(d["consumptions"])==2 and len(d["allocations"])==3 and len(d["outputs"])==1,r)
    st,r=call("/api/v1/mes/lt/trace/sn-consumption","POST",{"localSnId":SN,"componentLotId":L1,"quantity":2,"woConsumptionId":c1["consumption_id"]},admin)
    e1=r.get("data") or {}
    check("sn-consumption create",st==200 and e1.get("entry_id") and e1.get("entry_type")=="CONSUME" and float(e1.get("quantity"))==2.0 and e1.get("component_material_id")==MAT and e1.get("created_by")==1,r)
    st,r=call("/api/v1/mes/lt/trace/sn-consumption/correct","POST",{"entryId":e1["entry_id"],"quantity":3},admin)
    d=r.get("data") or {}
    check("sn-consumption correct delta",st==200 and d.get("entry_type")=="CORRECT" and abs(float(d.get("quantity"))-1.0)<1e-6 and d.get("original_entry_id")==e1["entry_id"],r)
    st,r=call("/api/v1/mes/lt/trace/sn-consumption/correct","POST",{"entryId":e1["entry_id"],"quantity":4},admin)
    check("double adjust 400",st==400,st)
    st,r=call("/api/v1/mes/lt/trace/sn-consumption","POST",{"localSnId":SN,"componentLotId":L1,"quantity":4,"woConsumptionId":c1["consumption_id"]},admin)
    e2=r.get("data") or {}
    st,r=call("/api/v1/mes/lt/trace/sn-consumption/reverse","POST",{"entryId":e2["entry_id"]},admin)
    d=r.get("data") or {}
    check("sn-consumption reverse negates",st==200 and d.get("entry_type")=="REVERSE" and abs(float(d.get("quantity"))+4.0)<1e-6 and d.get("original_entry_id")==e2["entry_id"],r)
    # lot actions
    st,r=call(f"/api/v1/mes/lt/lot/quarantine/{L3}","PUT",{"reason":"待检"},admin)
    check("lot quarantine",st==200 and r["data"]["status"]=="QUARANTINE" and r["data"]["qc_status"]=="HOLD",r)
    st,r=call(f"/api/v1/mes/lt/lot/release/{L3}","PUT",{},admin)
    check("lot release",st==200 and r["data"]["status"]=="IN_STOCK" and r["data"]["qc_status"]=="PASS",r)
    st,r=call(f"/api/v1/mes/lt/lot/qc-status/{L3}","PUT",{"qcStatus":"PASS"},admin)
    check("lot qc-status",st==200 and r["data"]["qc_status"]=="PASS",r)
    st,r=call(f"/api/v1/mes/lt/lot/scrap/{L3}","PUT",{"reason":"报废"},admin)
    check("lot scrap",st==200 and r["data"]["status"]=="SCRAPPED" and r["data"]["qc_status"]=="FAIL",r)
    st,r=call(f"/api/v1/mes/lt/lot/fefo/{MAT}",token=admin)
    check("fefo excludes full+scrapped",st==200 and len(r["data"]["items"])==1 and r["data"]["items"][0]["lot_id"]==L1 and abs(float(r["data"]["items"][0]["available_qty"])-65.0)<1e-6,r)
    # split
    st,r=call("/api/v1/mes/lt/trace/split-production-lot","POST",{"sourceLotId":L1,"quantity":10,"newLotCode":f"SPLIT-{TAG}"},admin)
    d=r.get("data") or {}
    check("split production lot",st==200 and abs(float(d["sourceLot"]["quantity"])-90.0)<1e-6 and abs(float(d["sourceLot"]["consumed_qty"])-35.0)<1e-6 and d["sourceLot"]["allocation_version"]==2 and abs(float(d["newLot"]["quantity"])-10.0)<1e-6 and d["newLot"]["lot_code"]==f"SPLIT-{TAG}" and d["newLot"]["material_id"]==MAT,r)
    st,r=call("/api/v1/mes/lt/trace/split-production-lot","POST",{"sourceLotId":L1,"quantity":1000},admin)
    check("split over available 400",st==400,st)
    st,r=call(f"/api/v1/mes/lt/lot/{L1}","DELETE",token=admin)
    check("delete lot soft",st==200 and psql(f"SELECT del_flag FROM lt_lot WHERE lot_id={L1}")=="1",r)
    st,r=call(f"/api/v1/mes/lt/lot/{L1}",token=admin)
    check("deleted lot 404",st==404,st)
finally:
    cleanup()
print(f"PHASE152 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)