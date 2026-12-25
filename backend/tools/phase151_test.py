#!/usr/bin/env python3
"""hede_ERP Day 150 验证：flash 测试项/测试记录、烧录执行记录、资源池与自动报表。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]; TI=9901501; POOL=9901501; FR1=9901501; FR2=9901502; FR3=9901503; TR1=9901501; TR2=9901502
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase151"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"DELETE FROM mes_test_record WHERE test_record_id IN ({TR1},{TR2}) OR sn_code IN ('SN1-{TAG}','SN2-{TAG}'); DELETE FROM mes_test_item WHERE test_item_id={TI}; DELETE FROM mes_flash_record WHERE flash_record_id IN ({FR1},{FR2},{FR3}) OR sn_code IN ('SN3-{TAG}','SN4-{TAG}'); DELETE FROM mes_resource_pool WHERE pool_id={POOL};")
cleanup()
try:
    st,r=call("/api/v1/mes/flash/test-item","POST",{"itemCode":"X"},admin)
    check("test-item missing fields 400",st==400,st)
    st,r=call("/api/v1/mes/flash/test-item","POST",{"testItemId":TI,"itemCode":f"TEMP-{TAG}","itemName":"温度测试","materialId":9001,"contentRefId":8001,"dataType":"NUMBER","unit":"℃","lowerLimit":0,"upperLimit":50,"sortOrder":1},admin)
    d=r.get("data") or {}
    check("create test item",st==200 and d.get("test_item_id")==TI and d.get("is_required")=="1" and float(d.get("upper_limit"))==50.0,r)
    st,r=call(f"/api/v1/mes/flash/test-item/by-material?materialId=9001",token=admin)
    check("test item by material",st==200 and any(x["test_item_id"]==TI for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/flash/test-item","PUT",{"testItemId":TI,"upperLimit":60},admin)
    check("update test item",st==200 and float(r["data"]["upper_limit"])==60.0,r)
    st,r=call(f"/api/v1/mes/flash/test-item/list?keyword=TEMP-{TAG}",token=admin)
    check("test item list",st==200 and r["data"]["total"]>=1,r)
    # 测试记录
    st,r=call("/api/v1/mes/flash/test-record/begin","POST",{"mesWoId":8801},admin)
    check("test-record begin missing snId 400",st==400,st)
    st,r=call("/api/v1/mes/flash/test-record/begin","POST",{"testRecordId":TR1,"snId":7001,"snCode":f"SN1-{TAG}","mesWoId":8801,"testItemId":TI,"testMode":"MANUAL","equipmentId":6001,"equipmentCode":"ST1"},admin)
    tr=r.get("data") or {}
    check("begin test record pending",st==200 and tr.get("test_record_id")==TR1 and str(tr.get("test_no","")).startswith("TR-") and tr.get("result")=="PENDING" and tr.get("item_code")==f"TEMP-{TAG}" and tr.get("data_type")=="NUMBER" and tr.get("test_time") is not None,r)
    st,r=call(f"/api/v1/mes/flash/test-record/test-no/{tr.get('test_no')}",token=admin)
    check("test record by test no",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["test_record_id"]==TR1,r)
    st,r=call("/api/v1/mes/flash/test-record/test-no/NOT-EXIST",token=admin)
    check("test record test-no missing 404",st==404,st)
    st,r=call("/api/v1/mes/flash/test-record/report","POST",{"testRecordId":TR1,"numericValue":55},admin)
    check("report within limits PASS",st==200 and r["data"]["result"]=="PASS" and float(r["data"]["numeric_value"])==55.0,r)
    st,r=call("/api/v1/mes/flash/test-record/begin","POST",{"testRecordId":TR2,"snId":7001,"snCode":f"SN2-{TAG}","mesWoId":8801,"testItemId":TI},admin)
    st,r=call("/api/v1/mes/flash/test-record/report","POST",{"testRecordId":TR2,"numericValue":99},admin)
    check("report out of limits FAIL",st==200 and r["data"]["result"]=="FAIL",r)
    st,r=call("/api/v1/mes/flash/test-record/report","POST",{"snId":7004,"snCode":f"SN3-{TAG}","mesWoId":8801,"itemCode":"VISUAL","itemName":"外观","dataType":"TEXT","textValue":"OK"},admin)
    check("report without id creates record",st==200 and r["data"]["result"]=="PASS" and r["data"]["test_no"].startswith("TR-"),r)
    st,r=call("/api/v1/mes/flash/test-record/summary",token=admin)
    d=r.get("data") or {}
    check("test summary counts",st==200 and d["total"]>=3 and d["passed"]>=2 and d["failed"]>=1 and "passRate" in d,r)
    st,r=call(f"/api/v1/mes/flash/test-record/list?snCode=SN1-{TAG}",token=admin)
    check("test record list",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["test_record_id"]==TR1,r)
    st,r=call(f"/api/v1/mes/flash/test-record/{TR2}",token=admin)
    check("test record detail",st==200 and r["data"]["result"]=="FAIL",r)
    st,r=call(f"/api/v1/mes/flash/test-record/{TR2}","DELETE",token=admin)
    check("delete test record soft",st==200 and psql(f"SELECT del_flag FROM mes_test_record WHERE test_record_id={TR2}")=="1",r)
    st,r=call(f"/api/v1/mes/flash/test-record/{TR2}",token=admin)
    check("deleted test record 404",st==404,st)
    # 烧录记录
    st,r=call("/api/v1/mes/flash/flash","POST",{"mesWoId":8801},admin)
    check("flash record missing snId 400",st==400,st)
    st,r=call("/api/v1/mes/flash/flash","POST",{"flashRecordId":FR1,"snId":7002,"snCode":f"SN4-{TAG}","mesWoId":8801,"equipmentId":6001,"equipmentCode":"ST1","contentRefType":"FIRMWARE","contentRefId":1,"contentVersion":"1.0"},admin)
    fr=r.get("data") or {}
    check("create flash record pending",st==200 and fr.get("flash_record_id")==FR1 and str(fr.get("flash_no","")).startswith("FL-") and fr.get("result")=="PENDING" and fr.get("flash_mode")=="MANUAL" and fr.get("retry_count")==0,r)
    st,r=call("/api/v1/mes/flash/flash/pending",token=admin)
    check("flash pending includes",st==200 and any(x["flash_record_id"]==FR1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/flash/flash/sn-options",token=admin)
    check("flash sn-options includes",st==200 and any(x["sn_code"]==f"SN4-{TAG}" for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/flash/flash/confirm","POST",{"flashRecordId":FR1,"result":"PASS"},admin)
    check("flash confirm PASS",st==200 and r["data"]["result"]=="PASS" and r["data"]["operator_name"],r)
    st,r=call("/api/v1/mes/flash/flash","PUT",{"flashRecordId":FR1,"remark":"已确认"},admin)
    check("flash update",st==200 and r["data"]["remark"]=="已确认",r)
    st,r=call("/api/v1/mes/flash/flash","POST",{"flashRecordId":FR2,"snId":7005,"snCode":f"SN5-{TAG}","mesWoId":8801,"equipmentCode":"ST2"},admin)
    st,r=call("/api/v1/mes/flash/report/flash/auto","POST",{"flashRecordId":FR3,"snId":7003,"snCode":f"SN6-{TAG}","mesWoId":8801,"equipmentCode":"ST3"},admin)
    check("report flash auto generates AUTO record",st==200 and r["data"]["generated"] is True and r["data"]["record"]["flash_mode"]=="AUTO",r)
    st,r=call(f"/api/v1/mes/flash/flash/list?snCode=SN4-{TAG}",token=admin)
    check("flash record list",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["flash_record_id"]==FR1,r)
    st,r=call("/api/v1/mes/flash/report/test/auto","POST",{"snId":7006,"snCode":f"SN7-{TAG}","mesWoId":8801,"itemCode":"AUTO","itemName":"自动测试","dataType":"TEXT"},admin)
    check("report test auto generates PASS test record",st==200 and r["data"]["generated"] is True and r["data"]["record"]["result"]=="PASS" and r["data"]["record"]["test_mode"]=="AUTO",r)
    st,r=call("/api/v1/mes/flash/report/station/pending",token=admin)
    d=r.get("data") or {}
    check("station pending groups",st==200 and d["total"]>=1 and d["stations"].get("ST2",0)>=1,r)
    st,r=call(f"/api/v1/mes/flash/flash/{FR3}","DELETE",token=admin)
    check("delete flash record soft",st==200 and psql(f"SELECT del_flag FROM mes_flash_record WHERE flash_record_id={FR3}")=="1",r)
    st,r=call(f"/api/v1/mes/flash/flash/{FR3}",token=admin)
    check("deleted flash record 404",st==404,st)
    # 资源池
    st,r=call("/api/v1/mes/flash/pool","POST",{"poolName":"缺编码"},admin)
    check("pool missing poolCode 400",st==400,st)
    st,r=call("/api/v1/mes/flash/pool","POST",{"poolId":POOL,"poolCode":f"POOL-{TAG}","poolName":"烧录设备池","resourceType":"DEVICE","source":"LOCAL"},admin)
    p=r.get("data") or {}
    check("create pool defaults",st==200 and p.get("pool_id")==POOL and p.get("alloc_strategy")=="FIFO" and p.get("status")=="ENABLED" and p.get("used_count")==0 and p.get("total_count")==0,r)
    st,r=call(f"/api/v1/mes/flash/pool/import/{POOL}","POST",{"count":5},admin)
    check("pool import increments total",st==200 and r["data"]["imported"]==5 and r["data"]["totalCount"]==5 and r["data"]["pool"]["total_count"]==5,r)
    st,r=call("/api/v1/mes/flash/pool/allocate","POST",{"poolId":POOL,"count":2},admin)
    check("pool allocate",st==200 and r["data"]["allocated"]==2 and r["data"]["remaining"]==3 and r["data"]["pool"]["used_count"]==2,r)
    st,r=call("/api/v1/mes/flash/pool/allocate","POST",{"poolId":POOL,"count":10},admin)
    check("pool allocate insufficient 400",st==400,st)
    st,r=call(f"/api/v1/mes/flash/pool/list?keyword=POOL-{TAG}",token=admin)
    check("pool list",st==200 and r["data"]["total"]>=1,r)
    st,r=call(f"/api/v1/mes/flash/pool/{POOL}","DELETE",token=admin)
    check("delete pool soft",st==200 and psql(f"SELECT del_flag FROM mes_resource_pool WHERE pool_id={POOL}")=="1",r)
    st,r=call(f"/api/v1/mes/flash/pool/{POOL}",token=admin)
    check("deleted pool 404",st==404,st)
finally:
    cleanup()
print(f"PHASE151 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)