#!/usr/bin/env python3
"""hede_ERP Day 163 验证：PDA 报工（待办/详情/装机信息/门禁预检/开工幂等/完工数量校验与落库/分次报工幂等/事件列表/冲正幂等）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
D1=9901641; D2=9901642; D3=9901643; D4=9901644; D5=9901645
TL=9901641; B=9901641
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase164"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM pro_dispatch_report WHERE dispatch_id IN ({D1},{D2},{D3},{D4},{D5});
DELETE FROM tg_dispatch_tooling WHERE dispatch_id IN ({D1},{D2},{D3},{D4},{D5});
DELETE FROM tg_tooling WHERE tooling_id={TL};
DELETE FROM pro_dispatch WHERE dispatch_id IN ({D1},{D2},{D3},{D4},{D5});""")
cleanup()
def disp(i,no,status,planned,ver=0,wo=None,suffix=""):
    psql(f"INSERT INTO pro_dispatch(dispatch_id,tenant_id,dispatch_no,mes_wo_id,wo_no,process_id,process_code,process_name,workcenter_code,operator_id,operator_name,planned_qty,good_qty,defect_qty,scrap_qty,completed_qty,dispatch_status,report_version,completion_pending,create_time,remark,del_flag) VALUES ({i},'000000','{no}',{i+100},'{wo or 'WO-'+no}',7001,'OP10','冲压','WC-P164',1,'admin',{planned},0,0,0,0,'{status}',{ver},0,now(),'P164{suffix}','0');")
disp(D1,"DSP-P164-1","PENDING",10,0,"WO-P164-A")
disp(D2,"DSP-P164-2","IN_PROGRESS",5,0,"WO-P164-B")
disp(D3,"DSP-P164-3","COMPLETED",3,0,"WO-P164-C")
disp(D4,"DSP-P164-4","IN_PROGRESS",4,1,"WO-P164-D")
disp(D5,"DSP-P164-5","IN_PROGRESS",10,0,"WO-P164-E")
psql(f"INSERT INTO tg_tooling(tooling_id,tenant_id,tooling_code,tooling_name,tooling_type,status,del_flag) VALUES ({TL},'000000','TL-P164','模具A','MOLD','IN_USE','0');")
psql(f"INSERT INTO tg_dispatch_tooling(binding_id,tenant_id,dispatch_id,tooling_id,equipment_id,material_id,process_id,mounted_at) VALUES ({B},'000000',{D1},{TL},5001,8801,7001,now());")
try:
    st,r=call("/api/v1/app/pda/mes/report/todo?keyword=P164",token=admin)
    d=r.get("data") or {}; items=d.get("items") or []
    ids={x.get("dispatchId") for x in items}
    check("report todo excludes completed and includes active",st==200 and d.get("total")==4 and ids=={D1,D2,D4,D5}, r)
    first=next((x for x in items if x.get("dispatchId")==D1),{})
    check("report todo VO fields",first.get("dispatchNo")=="DSP-P164-1" and first.get("woNo")=="WO-P164-A" and first.get("processCode")=="OP10" and first.get("processName")=="冲压" and first.get("workcenterCode")=="WC-P164" and first.get("operatorName")=="admin" and float(first.get("plannedQty"))==10.0 and float(first.get("goodQty"))==0.0 and first.get("dispatchStatus")=="PENDING" and first.get("reportVersion")==0 and first.get("completionPending") is False, first)
    st,r=call("/api/v1/app/pda/mes/report/todo?keyword=DSP-P164-1",token=admin)
    d=r.get("data") or {}
    check("report todo keyword dispatchNo",st==200 and d.get("total")==1 and d["items"][0].get("dispatchId")==D1, r)
    st,r=call("/api/v1/app/pda/mes/report/todo?keyword=WO-P164-E",token=admin)
    check("report todo keyword woNo",st==200 and (r.get("data") or {}).get("total")==1 and r["data"]["items"][0].get("dispatchId")==D5, r)
    st,r=call("/api/v1/app/pda/mes/report/todo?keyword=P164&pageNum=2&pageSize=1",token=admin)
    d=r.get("data") or {}
    check("report todo paging",st==200 and d.get("total")==4 and len(d.get("items") or [])==1 and d.get("pageNum")==2 and d.get("pageSize")==1, r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D1}",token=admin)
    d=r.get("data") or {}
    check("report detail",st==200 and d.get("dispatchId")==D1 and d.get("dispatchNo")=="DSP-P164-1" and d.get("dispatchStatus")=="PENDING" and float(d.get("plannedQty"))==10.0, r)
    st,r=call("/api/v1/app/pda/mes/report/999999999",token=admin)
    check("report detail missing 400",st==400 and "派工单不存在" in (r.get("error") or ""), (st,r))
    st,r=call(f"/api/v1/app/pda/mes/report/{D1}/tooling",token=admin)
    d=r.get("data") or {}
    check("report tooling bound",st==200 and d.get("required") is True and len(d.get("bindings") or [])==1 and d["bindings"][0].get("bindingId")==B and d["bindings"][0].get("toolingCode")=="TL-P164" and d["bindings"][0].get("toolingName")=="模具A" and d["bindings"][0].get("equipmentId")==5001 and d["bindings"][0].get("toolingStatus")=="IN_USE", r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D2}/tooling",token=admin)
    check("report tooling empty",st==200 and (r.get("data") or {}).get("required") is False and (r.get("data") or {}).get("bindings")==[], r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D1}/preconditions",token=admin)
    d=r.get("data") or {}
    check("report preconditions pending passed",st==200 and d.get("passed") is True and d.get("failures")==[] and d.get("sopPushed") is False and d.get("stepRecordId") is None, r)
    # start
    st,r=call(f"/api/v1/app/pda/mes/report/{D1}/start","POST",{"operatorId":42,"equipmentId":5001,"toolingId":TL,"batchCode":"B-P164"},admin)
    check("report start ok",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="已开工", r)
    db=psql(f"SELECT dispatch_status||'|'||operator_id||'|'||(actual_start_time IS NOT NULL) FROM pro_dispatch WHERE dispatch_id={D1}")
    check("report start DB state",db=="IN_PROGRESS|42|true", db)
    st,r=call(f"/api/v1/app/pda/mes/report/{D1}/start","POST",{},admin)
    check("report start idempotent",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="已在进行中", r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D3}/start","POST",{},admin)
    check("report start completed rejected",st==200 and (r.get("data") or {}).get("ok") is False and "当前状态不允许开工" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/report/999999999/start","POST",{},admin)
    check("report start missing 400",st==400, (st,r))
    # complete
    st,r=call(f"/api/v1/app/pda/mes/report/{D2}/complete","POST",{"defectQty":1},admin)
    check("report complete missing goodQty 400",st==400, (st,r))
    st,r=call(f"/api/v1/app/pda/mes/report/{D2}/complete","POST",{"goodQty":-1},admin)
    check("report complete negative rejected",st==200 and (r.get("data") or {}).get("ok") is False and "不能为负数" in (r.get("data") or {}).get("message",""), r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D2}/complete","POST",{"goodQty":0},admin)
    check("report complete zero rejected",st==200 and (r.get("data") or {}).get("ok") is False and "合计必须大于0" in (r.get("data") or {}).get("message",""), r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D2}/complete","POST",{"goodQty":5,"defectQty":1},admin)
    check("report complete exceeds planned rejected",st==200 and (r.get("data") or {}).get("ok") is False and "不能超过派工计划数量" in (r.get("data") or {}).get("message","") and psql(f"SELECT dispatch_status FROM pro_dispatch WHERE dispatch_id={D2}")=="IN_PROGRESS", r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D2}/complete","POST",{"goodQty":3,"defectQty":1},admin)
    check("report complete ok",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="报工完成", r)
    db=psql(f"SELECT dispatch_status||'|'||good_qty||'|'||defect_qty||'|'||scrap_qty||'|'||completed_qty||'|'||(actual_end_time IS NOT NULL) FROM pro_dispatch WHERE dispatch_id={D2}")
    check("report complete DB state",db=="COMPLETED|3.0000|1.0000|0.0000|4.0000|true", db)
    st,r=call(f"/api/v1/app/pda/mes/report/{D2}/complete","POST",{"goodQty":1},admin)
    check("report complete idempotent",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="已完成", r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D4}/complete","POST",{"goodQty":1},admin)
    check("report complete with split events rejected",st==200 and (r.get("data") or {}).get("ok") is False and "分次报工事件" in (r.get("data") or {}).get("message",""), r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D3}/complete","POST",{"goodQty":1},admin)
    check("report complete already completed",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="已完成", r)
    # split report + idempotency
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports","POST",{"goodQty":4},admin)
    check("report submit missing commandId 400",st==400, (st,r))
    body1={"commandId":"CMD-P164-1","expectedVersion":0,"goodQty":4,"defectQty":1,"scrapQty":0,"remark":"首报"}
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports","POST",body1,admin)
    d=r.get("data") or {}; rep1=str(d.get("reportId") or "")
    check("report submit result VO",st==200 and rep1.isdigit() and d.get("commandId")=="CMD-P164-1" and d.get("eventType")=="REPORT" and d.get("reportVersion")=="1" and float(d.get("goodQty"))==4.0 and float(d.get("defectQty"))==1.0 and float(d.get("scrapQty"))==0.0 and float(d.get("reportedQty"))==5.0 and float(d.get("remainingQty"))==5.0 and d.get("dispatchStatus")=="IN_PROGRESS" and d.get("completionPending") is False and d.get("reportedAt"), r)
    db=psql(f"SELECT report_version||'|'||completed_qty||'|'||good_qty FROM pro_dispatch WHERE dispatch_id={D5}")
    check("report submit DB state",db=="1|5.0000|4.0000", db)
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports","POST",body1,admin)
    d=r.get("data") or {}
    check("report submit replay idempotent",st==200 and str(d.get("reportId"))==rep1 and d.get("reportVersion")=="1" and psql(f"SELECT COUNT(*) FROM pro_dispatch_report WHERE dispatch_id={D5} AND command_id='CMD-P164-1'")=="1", r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports",token=admin)
    lst=r.get("data") or []
    check("report list",st==200 and isinstance(lst,list) and len(lst)==1 and str(lst[0].get("reportId"))==rep1 and lst[0].get("commandId")=="CMD-P164-1" and lst[0].get("eventType")=="REPORT" and float(lst[0].get("goodQty"))==4.0 and float(lst[0].get("defectQty"))==1.0 and lst[0].get("sourceReportId") is None and lst[0].get("toolingCycles")==[], r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports","POST",{"commandId":"CMD-P164-2","expectedVersion":1,"goodQty":2,"defectQty":0,"scrapQty":0},admin)
    d=r.get("data") or {}
    check("report submit second event",st==200 and d.get("reportVersion")=="2" and float(d.get("goodQty"))==2.0 and float(d.get("reportedQty"))==7.0 and float(d.get("remainingQty"))==3.0, r)
    # reverse
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports/{rep1}/reverse","POST",{},admin)
    check("report reverse missing commandId 400",st==400, (st,r))
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports/{rep1}/reverse","POST",{"commandId":"REV-P164-1","expectedVersion":2,"remark":"冲正首报"},admin)
    d=r.get("data") or {}; rev1=str(d.get("reportId") or "")
    check("report reverse result",st==200 and rev1.isdigit() and rev1!=rep1 and d.get("eventType")=="REVERSE" and str(d.get("sourceReportId"))==rep1 and d.get("reportVersion")=="3" and float(d.get("goodQty"))==-4.0 and float(d.get("defectQty"))==-1.0 and float(d.get("reportedQty"))==2.0 and float(d.get("remainingQty"))==8.0 and d.get("dispatchStatus")=="IN_PROGRESS", r)
    db=psql(f"SELECT report_version||'|'||good_qty||'|'||defect_qty||'|'||completed_qty FROM pro_dispatch WHERE dispatch_id={D5}")
    check("report reverse DB state",db=="3|2.0000|0.0000|2.0000", db)
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports/{rep1}/reverse","POST",{"commandId":"REV-P164-1"},admin)
    d=r.get("data") or {}
    check("report reverse replay idempotent",st==200 and str(d.get("reportId"))==rev1 and psql(f"SELECT COUNT(*) FROM pro_dispatch_report WHERE dispatch_id={D5} AND source_report_id={rep1} AND event_type='REVERSE'")=="1", r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports",token=admin)
    lst=r.get("data") or []
    check("report list includes reverse",st==200 and len(lst)==3 and [x.get("eventType") for x in lst]==["REPORT","REPORT","REVERSE"], r)
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/reports/999999999/reverse","POST",{"commandId":"REV-NOPE"},admin)
    check("report reverse missing source 404",st==404, (st,r))
    st,r=call(f"/api/v1/app/pda/mes/report/{D5}/complete","POST",{"goodQty":1},admin)
    check("report complete after split rejected",st==200 and (r.get("data") or {}).get("ok") is False and "分次报工事件" in (r.get("data") or {}).get("message",""), r)
finally:
    cleanup()
print(f"PHASE164 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)