#!/usr/bin/env python3
"""hede_ERP Day 148 验证：DC 采集点、采集数据记录与执行上下文绑定/关闭。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]; POINT=9901481; B1=9901481; B2=9901482; EQ=9901481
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase149"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"DELETE FROM dc_data_record WHERE point_id={POINT}; DELETE FROM dc_execution_context_close WHERE binding_id IN ({B1},{B2}); DELETE FROM dc_execution_context WHERE point_id={POINT}; DELETE FROM dc_collection_point WHERE point_id={POINT};")
cleanup()
try:
    st,r=call("/api/v1/mes/dc/collection-point","POST",{"pointName":"缺编码"},admin)
    check("point missing pointCode 400",st==400,st)
    st,r=call("/api/v1/mes/dc/collection-point","POST",{"pointId":POINT,"pointCode":f"CP-{TAG}","pointName":f"温度采集{TAG}","pointType":"IOT","equipmentId":EQ,"iotDeviceId":7001,"iotPropertyCode":"TEMP","unit":"℃","frequency":5,"remark":"phase149"},admin)
    pt=r.get("data") or {}
    check("create collection point",st==200 and pt.get("point_id")==POINT and pt.get("status")=="ACTIVE" and pt.get("data_type")=="NUMBER" and pt.get("point_code")==f"CP-{TAG}",r)
    st,r=call(f"/api/v1/mes/dc/collection-point/list?keyword=CP-{TAG}",token=admin)
    check("point list keyword",st==200 and r["data"]["total"]>=1 and any(x["point_id"]==POINT for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/dc/collection-point/{POINT}",token=admin)
    check("point detail",st==200 and r["data"]["iot_property_code"]=="TEMP",r)
    st,r=call("/api/v1/mes/dc/collection-point","PUT",{"pointId":POINT,"frequency":10},admin)
    check("point update",st==200 and r["data"]["frequency"]==10,r)
    # 执行上下文
    st,r=call("/api/v1/mes/dc/execution-context","POST",{"pointId":POINT},admin)
    check("context missing fields 400",st==400,st)
    st,r=call("/api/v1/mes/dc/execution-context","POST",{"bindingId":B1,"pointId":POINT,"equipmentId":EQ+99,"mesWoId":701,"cardId":801,"stepRecordId":901,"batchCode":f"B-{TAG}","snCode":f"S-{TAG}"},admin)
    check("context equipment mismatch 400",st==400,st)
    st,r=call("/api/v1/mes/dc/execution-context","POST",{"bindingId":B1,"pointId":POINT,"equipmentId":EQ,"mesWoId":701,"cardId":801,"stepRecordId":901,"batchCode":f"B-{TAG}","snCode":f"S-{TAG}"},admin)
    check("create execution context binding",st==200 and r["data"]["binding_id"]==B1 and r["data"]["valid_to"] is None and r["data"]["batch_code"]==f"B-{TAG}" and r["data"]["valid_from"] is not None,r)
    st,r=call("/api/v1/mes/dc/execution-context","POST",{"bindingId":B2,"pointId":POINT,"equipmentId":EQ,"mesWoId":702,"cardId":802,"stepRecordId":902,"batchCode":f"B2-{TAG}","snCode":f"S2-{TAG}"},admin)
    check("new binding auto-closes previous",st==200 and r["data"]["binding_id"]==B2 and psql(f"SELECT valid_to IS NOT NULL FROM dc_execution_context WHERE binding_id={B1}")=="t",r)
    st,r=call(f"/api/v1/mes/dc/execution-context?pointId={POINT}",token=admin)
    check("execution-context lists active only",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["binding_id"]==B2,r)
    st,r=call(f"/api/v1/mes/dc/execution-context?pointId={POINT}&includeClosed=true",token=admin)
    check("execution-context includeClosed",st==200 and r["data"]["total"]==2,r)
    # 数据记录
    st,r=call("/api/v1/mes/dc/data-record","POST",{},admin)
    check("data-record missing pointId 400",st==400,st)
    st,r=call("/api/v1/mes/dc/data-record","POST",{"pointId":99999999,"numericValue":1},admin)
    check("data-record unknown point 404",st==404,st)
    st,r=call("/api/v1/mes/dc/data-record","POST",{"pointId":POINT,"numericValue":36.5,"contextBindingId":B2,"remark":"采集1"},admin)
    rec=r.get("data") or {}; rec_id=rec.get("record_id",0)
    check("data-record create with bound context",st==200 and rec_id>0 and rec.get("point_code")==f"CP-{TAG}" and rec.get("equipment_id")==EQ and rec.get("batch_code")==f"B2-{TAG}" and rec.get("sn_code")==f"S2-{TAG}" and rec.get("context_state")=="BOUND" and rec.get("context_binding_id")==B2 and rec.get("data_quality")=="GOOD" and rec.get("collect_time") is not None,r)
    st,r=call("/api/v1/mes/dc/data-record","POST",{"pointId":POINT,"numericValue":37.0,"contextBindingId":B1},admin)
    check("data-record closed context 400",st==400,st)
    st,r=call(f"/api/v1/mes/dc/data-record/list?pointId={POINT}",token=admin)
    check("data-record list by point",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["record_id"]==rec_id,r)
    st,r=call(f"/api/v1/mes/dc/data-record/list?keyword=B2-{TAG}",token=admin)
    check("data-record list keyword batch",st==200 and r["data"]["total"]==1,r)
    st,r=call(f"/api/v1/mes/dc/data-record/{rec_id}",token=admin)
    check("data-record detail",st==200 and float(r["data"]["numeric_value"])==36.5,r)
    st,r=call("/api/v1/mes/dc/data-record/99999999",token=admin)
    check("data-record missing 404",st==404,st)
    # 关闭上下文
    st,r=call(f"/api/v1/mes/dc/execution-context/{B2}/close","POST",{"reason":"工单完成"},admin)
    check("close execution context",st==200 and r["data"]["closed"] is True and r["data"]["binding"]["valid_to"] is not None and r["data"]["close"]["reason"]=="工单完成" and r["data"]["close"]["binding_id"]==B2,r)
    st,r=call(f"/api/v1/mes/dc/execution-context/{B2}/close","POST",{},admin)
    check("close idempotent",st==200 and r["data"]["alreadyClosed"] is True and r["data"]["closed"] is False,r)
    st,r=call(f"/api/v1/mes/dc/execution-context/{B2}/close","POST",{},admin)
    st,r=call(f"/api/v1/mes/dc/execution-context/99999999/close","POST",{},admin)
    check("close missing binding 404",st==404,st)
    st,r=call(f"/api/v1/mes/dc/data-record","POST",{"pointId":POINT,"numericValue":38},admin)
    check("data-record after close succeeds unbound",st==200 and r["data"]["context_state"] is None,r)
    st,r=call(f"/api/v1/mes/dc/collection-point/{POINT}","DELETE",token=admin)
    check("delete collection point soft",st==200 and psql(f"SELECT del_flag FROM dc_collection_point WHERE point_id={POINT}")=="1",r)
    st,r=call(f"/api/v1/mes/dc/collection-point/{POINT}",token=admin)
    check("deleted point detail 404",st==404,st)
finally:
    cleanup()
print(f"PHASE149 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)