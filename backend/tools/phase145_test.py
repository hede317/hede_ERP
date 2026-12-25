#!/usr/bin/env python3
"""hede_ERP Day 144 验证：设备备件库存流水/低库存补货申请/ERP 同步与备件退库确认。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase145"})
    return r["data"]["access_token"]
admin=login("admin")
sid=0; ret_id=0; req_id=0
def cleanup():
    if sid:
        psql(f"DELETE FROM eq_spare_stock_log WHERE spare_id={sid}; DELETE FROM eq_spare_erp_sync WHERE spare_id={sid}; DELETE FROM eq_repair_spare WHERE spare_id={sid};")
        psql(f"DELETE FROM eq_spare_return_line WHERE spare_id={sid};")
    if ret_id: psql(f"DELETE FROM eq_spare_return WHERE return_id={ret_id};")
    psql(f"DELETE FROM pu_purchase_requisition_line WHERE requisition_id IN (SELECT requisition_id FROM pu_purchase_requisition WHERE remark='补货{TAG}'); DELETE FROM pu_purchase_requisition WHERE remark='补货{TAG}';")
    if sid: psql(f"DELETE FROM eq_spare_part WHERE spare_id={sid};")
cleanup()
try:
    st,r=call("/api/v1/mes/eq/spare-part","POST",{"spareName":f"轴承{TAG}","spec":"6204","unit":"个","category":"MECH","safetyStock":5,"currentStock":0,"materialId":9001},admin)
    sp=r.get("data") or {}; sid=sp.get("spare_id",0)
    check("create spare part",st==200 and sid>0 and str(sp.get("spare_code","")).startswith("SP-") and sp.get("unit")=="个",r)
    st,r=call("/api/v1/mes/eq/spare-part","POST",{"spec":"无名称"},admin)
    check("create spare missing name 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/spare-part/{sid}",token=admin)
    check("spare detail",st==200 and r["data"]["spare_name"]==f"轴承{TAG}",r)
    st,r=call("/api/v1/mes/eq/spare-part/list?keyword=%E8%BD%B4%E6%89%BF",token=admin)
    check("spare list filter",st==200 and any(x["spare_id"]==sid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/spare-part","PUT",{"spareId":sid,"model":"ZZ","safetyStock":5},admin)
    check("spare update",st==200 and r["data"]["model"]=="ZZ",r)
    # 入库 / 出库 / 库存不足
    st,r=call("/api/v1/mes/eq/spare-part/stock","POST",{"spareId":sid,"quantity":10,"transactionType":"IN","refType":"PURCHASE"},admin)
    d=r.get("data") or {}
    check("stock IN 10",st==200 and float(d["spare"]["current_stock"])==10.0 and d["log"]["transaction_type"]=="IN" and float(d["log"]["after_qty"])==10.0 and d["erpSync"]["sync_status"]=="PENDING",r)
    st,r=call("/api/v1/mes/eq/spare-part/stock","POST",{"spareId":sid,"quantity":4,"transactionType":"OUT","refType":"REPAIR"},admin)
    check("stock OUT 4",st==200 and float(r["data"]["spare"]["current_stock"])==6.0 and float(r["data"]["log"]["after_qty"])==6.0,r)
    st,r=call("/api/v1/mes/eq/spare-part/stock","POST",{"spareId":sid,"quantity":100,"transactionType":"OUT"},admin)
    check("stock OUT insufficient 400",st==400 and abs(float(psql(f"SELECT current_stock FROM eq_spare_part WHERE spare_id={sid}") or 0)-6.0)<1e-6,r)
    st,r=call("/api/v1/mes/eq/spare-part/stock","POST",{"spareId":sid,"quantity":0},admin)
    check("stock zero quantity 400",st==400,st)
    st,r=call("/api/v1/mes/eq/spare-part/stock","POST",{"spareId":sid,"quantity":1,"transactionType":"BAD"},admin)
    check("stock invalid type 400",st==400,st)
    # 流水与导出
    st,r=call(f"/api/v1/mes/eq/spare-part/stock-log?spareId={sid}",token=admin)
    check("stock-log list",st==200 and r["data"]["total"]>=2 and all(x["spare_id"]==sid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/spare-part/stock-log/export","POST",{},admin)
    check("stock-log export",st==200 and r["data"]["total"]>=2 and r["data"]["fileName"]=="spare-stock-log.csv",r)
    # 低库存 + 补货申请
    call("/api/v1/mes/eq/spare-part","PUT",{"spareId":sid,"currentStock":3},admin)
    st,r=call("/api/v1/mes/eq/spare-part/lowStock",token=admin)
    check("lowStock includes spare",st==200 and any(x["spare_id"]==sid for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/spare-part/purchase-request","POST",{"spareIds":[sid],"remark":f"补货{TAG}"},admin)
    rq=r.get("data") or {}; req_id=(rq.get("requisition") or {}).get("requisition_id",0)
    lines=rq.get("lines") or []
    check("purchase-request creates requisition + line",st==200 and req_id>0 and len(lines)==1 and float(lines[0]["shortage_quantity"])==2.0 and (rq.get("requisition") or {}).get("status")=="DRAFT",r)
    check("purchase requisition persisted",psql(f"SELECT COUNT(*) FROM pu_purchase_requisition_line WHERE requisition_id={req_id}")=="1")
    # 仓库回填 / 同步重试
    st,r=call("/api/v1/mes/eq/spare-part/backfill-warehouse","POST",{"warehouseId":77},admin)
    check("backfill warehouse",st==200 and r["data"]["updated"]>=1 and psql(f"SELECT warehouse_id FROM eq_spare_part WHERE spare_id={sid}")=="77",r)
    st,r=call(f"/api/v1/mes/eq/spare-part/erp-sync?spareId={sid}",token=admin)
    syncs=r["data"]["items"]
    check("erp-sync list",st==200 and len(syncs)>=2 and all(x["spare_id"]==sid for x in syncs),r)
    sync_id=syncs[0]["sync_id"]
    st,r=call(f"/api/v1/mes/eq/spare-part/erp-sync/{sync_id}/retry","POST",{},admin)
    check("erp-sync retry marks SYNCED",st==200 and r["data"]["sync_status"]=="SYNCED" and r["data"]["retry_count"]==1 and r["data"]["last_publish_time"] is not None,r)
    st,r=call("/api/v1/mes/eq/spare-part/erp-sync/99999999/retry","POST",{},admin)
    check("erp-sync missing 404",st==404,st)
    # 编码重生成与快照同步
    st,r=call(f"/api/v1/mes/eq/spare-part/{sid}/regenerate-code","PUT",{},admin)
    new_code=r.get("data",{}).get("spare_code","")
    check("regenerate code",st==200 and new_code==f"SP-{sid:05}",r)
    psql(f"INSERT INTO eq_repair_spare (id,tenant_id,repair_id,spare_id,spare_code,spare_name,quantity) VALUES ((SELECT COALESCE(MAX(id),0)+1 FROM eq_repair_spare),'000000',999999,{sid},'OLD-CODE','OLD-NAME',1)")
    st,r=call(f"/api/v1/mes/eq/spare-part/{sid}/synchronize-code-snapshots","PUT",{},admin)
    check("synchronize snapshots",st==200 and r["data"]["repairSpareUpdated"]>=1 and psql(f"SELECT spare_code FROM eq_repair_spare WHERE spare_id={sid}")==new_code,r)
    # 备件退库
    st,r=call("/api/v1/mes/eq/spare-return","POST",{"warehouseId":77,"returnType":"NORMAL","remark":f"退库{TAG}","items":[{"spareId":sid,"spareCode":new_code,"spareName":f"轴承{TAG}","returnQty":2}]},admin)
    ret=(r.get("data") or {}).get("return") or {}; ret_id=ret.get("return_id",0)
    check("create spare-return DRAFT",st==200 and ret_id>0 and str(ret.get("return_no","")).startswith("SR-") and float(ret.get("total_qty",0))==2.0 and ret.get("status")=="DRAFT" and len(r["data"].get("lines") or [])==1,r)
    st,r=call(f"/api/v1/mes/eq/spare-return/{ret_id}",token=admin)
    check("spare-return detail includes lines",st==200 and r["data"].get("lineCount")==1 and len(r["data"].get("lines",[]))==1,r)
    st,r=call(f"/api/v1/mes/eq/spare-return/{ret_id}/confirm","PUT",{},admin)
    check("confirm spare-return",st==200 and r["data"]["return"]["status"]=="CONFIRMED" and r["data"]["return"].get("confirm_time") is not None and r["data"]["lineCount"]==1,r)
    check("confirm increases stock and logs RETURN_IN",abs(float(psql(f"SELECT current_stock FROM eq_spare_part WHERE spare_id={sid}") or 0)-5.0)<1e-6 and psql(f"SELECT COUNT(*) FROM eq_spare_stock_log WHERE spare_id={sid} AND transaction_type='RETURN_IN'")=="1")
    st,r=call(f"/api/v1/mes/eq/spare-return/{ret_id}/confirm","PUT",{},admin)
    check("confirm idempotent",st==200 and abs(float(psql(f"SELECT current_stock FROM eq_spare_part WHERE spare_id={sid}") or 0)-5.0)<1e-6,r)
    st,r=call("/api/v1/mes/eq/spare-return","POST",{"items":[{"spareId":sid,"returnQty":0}]},admin)
    check("spare-return invalid qty 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/spare-return/list?keyword=%E9%80%80%E5%BA%93{TAG}",token=admin)
    check("spare-return list",st==200 and any(x["return_id"]==ret_id for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/spare-part/export","POST",{},admin)
    check("spare export",st==200 and r["data"]["total"]>=1 and r["data"]["fileName"]=="spare-part.csv",r)
    st,r=call(f"/api/v1/mes/eq/spare-return/{ret_id}","DELETE",token=admin)
    check("delete spare-return soft",st==200 and psql(f"SELECT del_flag FROM eq_spare_return WHERE return_id={ret_id}")=="1",r)
    st,r=call(f"/api/v1/mes/eq/spare-part/{sid}","DELETE",token=admin)
    check("delete spare-part soft",st==200 and psql(f"SELECT del_flag FROM eq_spare_part WHERE spare_id={sid}")=="1",r)
finally:
    cleanup()
print(f"PHASE145 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)