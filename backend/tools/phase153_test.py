#!/usr/bin/env python3
"""hede_ERP Day 152 验证：NCR 缺陷代码/缺陷明细、不合格单审核处置签字、隔离批次、返工与报废结算、8D 报告。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
CP=9901531; CC=9901532; N1=9901531; N2=9901532; DF1=9901531; RW1=9901531; REP=9901531; SL=9901531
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
    else: F+=1; print("  FAIL ",n,str(d)[:400])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase153"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM pro_ncr_disposition_settlement WHERE ncr_id IN ({N1},{N2}) OR disposition_line_key LIKE '%{TAG}';
DELETE FROM pro_ncr_isolated_lot WHERE ncr_id IN ({N1},{N2});
DELETE FROM ncr_8d_report WHERE ncr_id IN ({N1},{N2}) OR report_id={REP};
DELETE FROM ncr_rework_order WHERE ncr_id IN ({N1},{N2});
DELETE FROM ncr_defect WHERE ncr_id IN ({N1},{N2}) OR defect_id={DF1};
DELETE FROM ncr_order WHERE ncr_id IN ({N1},{N2}) OR ncr_code LIKE '%{TAG}';
DELETE FROM ncr_defect_code WHERE code_id IN ({CP},{CC}) OR code LIKE '%{TAG}';
DELETE FROM lt_lot WHERE lot_id={SL};""")
cleanup()
psql(f"INSERT INTO lt_lot(lot_id,tenant_id,lot_code,material_id,material_code,material_name,quantity,consumed_qty,status,qc_status,allocation_version) VALUES ({SL},'000000','LOT-NCR-{TAG}',5001,'M5','外壳',50,0,'IN_STOCK','PASS',1);")
try:
    # defect-code
    st,r=call("/api/v1/mes/ncr/defect-code","POST",{"name":"缺编码"},admin)
    check("defect-code missing code 400",st==400,st)
    st,r=call("/api/v1/mes/ncr/defect-code","POST",{"codeId":CP,"code":f"DC-{TAG}","name":"外观类","level":1,"sortOrder":1},admin)
    d=r.get("data") or {}
    check("defect-code create parent defaults",st==200 and d.get("code_id")==CP and d.get("parent_id")==0 and d.get("enabled")=="1" and d.get("level")==1,r)
    st,r=call("/api/v1/mes/ncr/defect-code","POST",{"codeId":CC,"parentId":CP,"code":"SCRATCH","name":"划伤","level":2},admin)
    d=r.get("data") or {}
    check("defect-code create child",st==200 and d.get("parent_id")==CP and d.get("level")==2,r)
    st,r=call(f"/api/v1/mes/ncr/defect-code/list?keyword=DC-{TAG}",token=admin)
    check("defect-code list",st==200 and r["data"]["total"]==1,r)
    st,r=call("/api/v1/mes/ncr/defect-code/tree",token=admin)
    roots=r["data"]["items"]; found=None
    for x in roots:
        if x.get("code_id")==CP: found=x
    check("defect-code tree nests child",st==200 and found is not None and len(found.get("children",[]))==1 and found["children"][0]["code_id"]==CC,r)
    st,r=call(f"/api/v1/mes/ncr/defect-code/{CC}",token=admin)
    check("defect-code detail",st==200 and r["data"]["name"]=="划伤",r)
    st,r=call("/api/v1/mes/ncr/defect-code/","PUT",{"codeId":CC,"name":"划痕"},admin) if False else (0,{})
    st,r=call("/api/v1/mes/ncr/defect-code","PUT",{"codeId":CC,"name":"划痕"},admin)
    check("defect-code update",st==200 and r["data"]["name"]=="划痕",r)
    st,r=call(f"/api/v1/mes/ncr/defect-code/{CC}","DELETE",token=admin)
    check("defect-code delete soft",st==200 and psql(f"SELECT del_flag FROM ncr_defect_code WHERE code_id={CC}")=="1",r)
    st,r=call(f"/api/v1/mes/ncr/defect-code/{CC}",token=admin)
    check("deleted defect-code 404",st==404,st)
    # order
    st,r=call("/api/v1/mes/ncr/order","POST",{"defectQty":5},admin)
    check("order missing sourceType 400",st==400,st)
    st,r=call("/api/v1/mes/ncr/order","POST",{"ncrId":N1,"sourceType":"PROCESS","woId":9001,"woNo":f"WO-{TAG}","materialId":5001,"materialCode":"M5","materialName":"外壳","lotId":SL,"lotCode":f"LOT-NCR-{TAG}","defectQty":12,"processName":"装配"},admin)
    o=r.get("data") or {}
    check("order create defaults",st==200 and o.get("ncr_id")==N1 and o.get("ncr_code")=="NCR-9901531" and o.get("status")=="OPEN" and o.get("created_time") and o.get("review_by") is None,r)
    st,r=call("/api/v1/mes/ncr/order","POST",{"ncrId":N2,"ncrCode":f"NCR2-{TAG}","sourceType":"IPQC","defectQty":3,"woNo":f"WO2-{TAG}"},admin)
    check("order create explicit code",st==200 and r["data"]["ncr_code"]==f"NCR2-{TAG}",r)
    st,r=call(f"/api/v1/mes/ncr/order/list?keyword=WO-{TAG}",token=admin)
    check("order list keyword",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["ncr_id"]==N1,r)
    st,r=call(f"/api/v1/mes/ncr/order/{N1}",token=admin)
    check("order detail",st==200 and r["data"]["status"]=="OPEN",r)
    st,r=call(f"/api/v1/mes/ncr/order/review/{N1}","PUT",{"remark":"确认不合格"},admin)
    check("order review",st==200 and r["data"]["status"]=="REVIEWED" and r["data"]["review_by"]==1 and r["data"]["review_time"] and r["data"]["remark"]=="确认不合格",r)
    st,r=call(f"/api/v1/mes/ncr/order/review/{N1}","PUT",{},admin)
    check("order review twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/ncr/order/dispose/{N1}","PUT",{},admin)
    check("dispose missing disposition 400",st==400,st)
    st,r=call(f"/api/v1/mes/ncr/order/dispose/{N1}","PUT",{"disposition":"REWORK","remark":"返工处理"},admin)
    check("order dispose",st==200 and r["data"]["status"]=="DISPOSED" and r["data"]["disposition"]=="REWORK" and r["data"]["disposition_by"]==1 and r["data"]["disposition_time"],r)
    st,r=call(f"/api/v1/mes/ncr/order/dispose/{N1}","PUT",{"disposition":"SCRAP"},admin)
    check("order dispose twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/ncr/order/dispose/{N1}/sign","PUT",{"signatureId":8801},admin)
    check("order dispose sign closes",st==200 and r["data"]["status"]=="CLOSED" and r["data"]["disposition_signature_id"]==8801 and r["data"]["closed_time"],r)
    # isolation lots
    st,r=call(f"/api/v1/mes/ncr/order/{N1}/isolation-lots","PUT",{"lotId":SL,"quantity":12},admin)
    d=r.get("data") or {}
    check("isolation replace lots quarantines",st==200 and d.get("total")==1 and d["items"][0]["lot_id"]==SL and d["items"][0]["ncr_id"]==N1 and float(d["items"][0]["quantity"])==12.0,r)
    lot_status=psql(f"SELECT status||'/'||qc_status FROM lt_lot WHERE lot_id={SL}")
    check("isolation quarantines lot",lot_status=="QUARANTINE/HOLD",lot_status)
    check("isolation rows in db",psql(f"SELECT count(*) FROM pro_ncr_isolated_lot WHERE ncr_id={N1}")=="1","")
    st,r=call(f"/api/v1/mes/ncr/order/{N1}/isolation-lots","PUT",{"lots":[{"lotId":SL,"quantity":8}]},admin)
    check("isolation replace list",st==200 and r["data"]["total"]==1 and float(r["data"]["items"][0]["quantity"])==8.0,r)
    # settlements
    st,r=call(f"/api/v1/mes/ncr/order/{N1}/recover-production-scrap","POST",{"mesWoId":9001,"erpWoId":7001,"materialId":5001},admin)
    check("scrap settlement missing quantity 400",st==400,st)
    st,r=call(f"/api/v1/mes/ncr/order/{N1}/recover-production-scrap","POST",{"quantity":2,"mesWoId":9001,"erpWoId":7001,"materialId":5001,"dispositionLineKey":f"SCRAP-{TAG}"},admin)
    d=r.get("data") or {}
    check("scrap settlement",st==200 and d.get("settlement_id") and d.get("outcome")=="SCRAP" and float(d.get("quantity"))==2.0 and d.get("disposition_line_key")==f"SCRAP-{TAG}" and d.get("create_by")==1 and d.get("source_version")==1,r)
    st,r=call(f"/api/v1/mes/ncr/order/{N1}/settle-production-rework","POST",{"quantity":10,"mesWoId":9001,"erpWoId":7001,"materialId":5001,"reworkWoId":9101,"dispositionLineKey":f"REWORK-{TAG}"},admin)
    d=r.get("data") or {}
    check("rework settlement",st==200 and d.get("outcome")=="REWORK" and float(d.get("quantity"))==10.0 and d.get("rework_wo_id")==9101,r)
    # defect
    st,r=call("/api/v1/mes/ncr/defect","POST",{"ncrId":99999999,"defectCode":"X","defectQty":1},admin)
    check("defect unknown ncr 400",st==400,st)
    st,r=call("/api/v1/mes/ncr/defect","POST",{"defectId":DF1,"ncrId":N1,"defectCodeId":CP,"defectQty":12,"defectCause":"来料不良"},admin)
    d=r.get("data") or {}
    check("defect create derives code/name",st==200 and d.get("defect_id")==DF1 and d.get("defect_code")==f"DC-{TAG}" and d.get("defect_name")=="外观类" and float(d.get("defect_qty"))==12.0,r)
    st,r=call(f"/api/v1/mes/ncr/defect/list?ncrId={N1}",token=admin)
    check("defect list by ncr",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["defect_id"]==DF1,r)
    # rework (routes only expose list/detail; seed fixture via DB)
    psql(f"INSERT INTO ncr_rework_order(rework_id,tenant_id,rework_code,ncr_id,original_wo_id,original_wo_no,rework_wo_id,rework_wo_no,rework_qty,rework_reason,status) VALUES ({RW1},'000000','RW-9901531',{N1},9001,'WO-{TAG}',9101,'RW-WO-1',10,'返工','OPEN');")
    st,r=call(f"/api/v1/mes/ncr/rework/list?ncrId={N1}",token=admin)
    check("rework list",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["rework_id"]==RW1,r)
    st,r=call(f"/api/v1/mes/ncr/rework/{RW1}",token=admin)
    check("rework detail",st==200 and r["data"]["rework_code"]=="RW-9901531" and float(r["data"]["rework_qty"])==10.0,r)
    st,r=call("/api/v1/mes/ncr/rework/99999999",token=admin)
    check("rework missing 404",st==404,st)
    # 8d
    st,r=call("/api/v1/mes/ncr/8d","PUT",{},admin)
    check("8d missing ncrId 400",st==400,st)
    st,r=call("/api/v1/mes/ncr/8d","PUT",{"reportId":REP,"ncrId":N2,"d1Team":"品质组","d2Problem":"毛刺","d3Interim":"隔离","d4RootCause":"刀具磨损","d5Permanent":"更换刀具","d6Implement":"已执行","d7Prevent":"点检"},admin)
    d=r.get("data") or {}
    check("8d create draft",st==200 and d.get("report_id")==REP and d.get("status")=="DRAFT" and d.get("d1_team")=="品质组" and d.get("d8_recognize") is None,r)
    st,r=call(f"/api/v1/mes/ncr/8d/complete/{REP}","PUT",{},admin)
    check("8d complete missing d8 400",st==400,st)
    st,r=call("/api/v1/mes/ncr/8d","PUT",{"ncrId":N2,"d8Recognize":"表彰团队"},admin)
    check("8d update d8",st==200 and r["data"]["d8_recognize"]=="表彰团队",r)
    st,r=call(f"/api/v1/mes/ncr/8d/complete/{REP}","PUT",{},admin)
    check("8d complete closes ncr",st==200 and r["data"]["status"]=="COMPLETED" and r["data"]["completed_by"]==1 and r["data"]["completed_time"] and psql(f"SELECT status FROM ncr_order WHERE ncr_id={N2}")=="CLOSED",r)
    st,r=call(f"/api/v1/mes/ncr/8d/complete/{REP}","PUT",{},admin)
    check("8d complete idempotent",st==200 and r["data"]["status"]=="COMPLETED",r)
    st,r=call(f"/api/v1/mes/ncr/8d/{N2}",token=admin)
    check("8d by ncr id",st==200 and r["data"]["report_id"]==REP,r)
    st,r=call(f"/api/v1/mes/ncr/8d/by-code?ncrCode=NCR2-{TAG}",token=admin)
    check("8d by ncr code",st==200 and r["data"]["report"]["report_id"]==REP and r["data"]["order"]["ncr_id"]==N2,r)
    st,r=call("/api/v1/mes/ncr/8d/by-code?ncrCode=NOPE",token=admin)
    check("8d by code missing 404",st==404,st)
    psql(f"UPDATE ncr_order SET closed_time=now() WHERE ncr_id={N2};")
    st,r=call(f"/api/v1/mes/ncr/order/{N1}","DELETE",token=admin)
    check("delete order soft",st==200 and psql(f"SELECT del_flag FROM ncr_order WHERE ncr_id={N1}")=="1",r)
    st,r=call(f"/api/v1/mes/ncr/order/{N1}",token=admin)
    check("deleted order 404",st==404,st)
finally:
    cleanup()
print(f"PHASE153 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)