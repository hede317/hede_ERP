#!/usr/bin/env python3
"""hede_ERP Day 140 验证：MES 设备域真实化（设备台账/IoT 绑定/点检/保养收尾/事件核验恢复转工单）。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]; INC="INC-"+TAG; BID="BND-"+TAG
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase141"})
    return r["data"]["access_token"]
admin=login("admin")
eid=0; did=0; wid=0; rid=0
def cleanup():
    if INC: psql(f"DELETE FROM eq_equipment_recovery_audit WHERE incident_id='{INC}'; DELETE FROM pro_work_order WHERE wo_no='WO-INC-{INC}'; DELETE FROM eq_equipment_incident WHERE incident_id='{INC}';")
    if eid:
        psql(f"DELETE FROM eq_inspection_record WHERE equipment_id={eid}; DELETE FROM eq_iot_binding_audit WHERE binding_id='{BID}'; DELETE FROM eq_iot_binding WHERE equipment_id={eid}; DELETE FROM eq_equipment WHERE equipment_id={eid};")
    if did: psql(f"DELETE FROM iot_device WHERE device_id={did};")
    if rid: psql(f"DELETE FROM eq_maintenance_record WHERE record_id={rid};")
cleanup()
try:
    # 设备台账 CRUD
    st,r=call("/api/v1/mes/eq/equipment","POST",{"equipmentName":f"D140设备{TAG}","equipmentType":"CNC","location":"一车间"},admin)
    eq=(r.get("data") or {}); eid=eq.get("equipment_id",0)
    check("create equipment 200",st==200 and eid>0 and eq.get("tenant_id")=="000000" and eq.get("status")=="ACTIVE",r)
    check("auto equipment code",str(eq.get("equipment_code","")).startswith("EQ-"),eq.get("equipment_code"))
    st,r=call(f"/api/v1/mes/eq/equipment/list?keyword=D140%E8%AE%BE%E5%A4%87{TAG}",token=admin)
    items=(r.get("data") or {}).get("items",[])
    check("list keyword finds equipment",st==200 and any(x["equipment_id"]==eid for x in items),r)
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}",token=admin)
    check("get equipment detail",st==200 and r["data"]["equipment_name"]==f"D140设备{TAG}",r)
    st,r=call("/api/v1/mes/eq/equipment","PUT",{"equipmentId":eid,"location":"二车间","workcenterId":88,"workcenterCode":"WC88"},admin)
    check("update equipment",st==200 and r["data"]["location"]=="二车间",r)
    check("update persisted",psql(f"SELECT location FROM eq_equipment WHERE equipment_id={eid}")=="二车间")
    st,r=call("/api/v1/mes/eq/equipment/summary",token=admin)
    d=r.get("data") or {}
    check("summary counts",st==200 and d.get("total",0)>=1 and d.get("active",0)>=1 and isinstance(d.get("byStatus"),list),r)
    st,r=call("/api/v1/mes/eq/equipment/workcenters",token=admin)
    check("workcenters includes WC88",st==200 and any(x.get("workcenter_code")=="WC88" for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/eq/equipment/export","POST",{},admin)
    check("equipment export returns items",st==200 and r["data"].get("total",0)>=1 and len(r["data"].get("items",[]))>=1,r)
    # 点检
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/inspect","POST",{"results":{"temperature":42},"overallPass":"1","stationCode":"ST1"},admin)
    check("inspect creates record",st==200 and r["data"].get("record_id",0)>0 and r["data"].get("equipment_id")==eid,r)
    check("inspect persisted",psql(f"SELECT COUNT(*) FROM eq_inspection_record WHERE equipment_id={eid}")=="1")
    check("equipment last_inspection updated",psql(f"SELECT last_inspection IS NOT NULL FROM eq_equipment WHERE equipment_id={eid}")=="t")
    # IoT 绑定 / 解绑
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/iotLink","PUT",{"iotDeviceId":99999999},admin)
    check("iotLink unknown device 404",st==404,st)
    did=int(psql("SELECT COALESCE(MAX(device_id),0)+1 FROM iot_device"))
    psql(f"INSERT INTO iot_device (device_id,tenant_id,device_code,device_name,product_id,protocol_type,connection_status,mes_binding_version) VALUES ({did},'000000','DEV-{TAG}','D140设备',0,'MQTT','ONLINE',1)")
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/iotLink","PUT",{"iotDeviceId":did},admin)
    check("iotLink binds device",st==200 and (r["data"]["equipment"].get("iot_device_id")==did) and r["data"]["binding"].get("binding_state")=="ACTIVE",r)
    check("binding persisted",psql(f"SELECT COUNT(*) FROM eq_iot_binding WHERE equipment_id={eid} AND iot_device_id={did} AND binding_state='ACTIVE'")=="1")
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/iotStatus",token=admin)
    check("iotStatus bound",st==200 and r["data"].get("bound") is True and (r["data"].get("device") or {}).get("device_id")==did,r)
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/iotLatest",token=admin)
    check("iotLatest returns envelope",st==200 and "latest" in r["data"] and r["data"].get("deviceId")==did,r)
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/bindings",token=admin)
    blist=r["data"]["items"]; bid=blist[0]["binding_id"] if blist else BID
    check("bindings list",st==200 and len(blist)>=1,blist)
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/bindings/{bid}/unbind","POST",{"reason":"D140解绑"},admin)
    check("unbind 200 and state UNBOUND",st==200 and r["data"]["binding"].get("binding_state")=="UNBOUND",r)
    check("unbind audit persisted",psql(f"SELECT COUNT(*) FROM eq_iot_binding_audit WHERE binding_id='{bid}' AND action_type='UNBIND'")=="1")
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/iotStatus",token=admin)
    check("iotStatus unbound",st==200 and r["data"].get("bound") is False,r)
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/currentWorkOrder",token=admin)
    check("currentWorkOrder 200",st==200 and "workOrder" in r["data"],r)
    # 保养记录收尾
    rid=int(psql("SELECT COALESCE(MAX(record_id),0)+1 FROM eq_maintenance_record"))
    psql(f"INSERT INTO eq_maintenance_record (record_id,tenant_id,equipment_id,maintenance_type,result) VALUES ({rid},'000000',{eid},'ROUTINE','OPEN')")
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/finishMaintenance","PUT",{"remark":"完成"},admin)
    check("finishMaintenance completes record",st==200 and r["data"]["record"].get("result")=="COMPLETED" and r["data"]["equipment"].get("status")=="ACTIVE",r)
    # 设备事件
    st,r=call("/api/v1/mes/eq/incident/NOPE-404",token=admin)
    check("missing incident 404",st==404,st)
    psql(f"INSERT INTO eq_equipment_incident (incident_id,tenant_id,alert_id,action_type,event_hash,occurred_at,equipment_id,iot_device_id,binding_id,alert_type,work_order_state,candidate_work_order_ids,recovery_state,verification_passed,version,create_time,update_time) VALUES ('{INC}','000000',1,'ALERT','h',now(),{eid},0,'b','TEMP','NONE','[]','OPEN','0',1,now(),now())")
    psql(f"UPDATE eq_equipment SET status='FAULT' WHERE equipment_id={eid}")
    st,r=call(f"/api/v1/mes/eq/incident/{INC}",token=admin)
    check("incident detail",st==200 and r["data"]["incident_id"]==INC,r)
    st,r=call(f"/api/v1/mes/eq/incident/{INC}/resume","POST",{},admin)
    check("resume before verify 400",st==400,st)
    st,r=call(f"/api/v1/mes/eq/incident/{INC}/verify","POST",{"evidence":"现场检查通过"},admin)
    check("verify incident",st==200 and r["data"]["incident"].get("verification_passed")=="1" and r["data"]["incident"].get("verified_by")=="admin",r)
    st,r=call(f"/api/v1/mes/eq/incident/{INC}/verify","POST",{},admin)
    check("verify idempotent audit once",st==200 and psql(f"SELECT COUNT(*) FROM eq_equipment_recovery_audit WHERE incident_id='{INC}' AND action_type='VERIFY'")=="1",r)
    st,r=call(f"/api/v1/mes/eq/incident/{INC}/work-order","POST",{},admin)
    wo=(r.get("data") or {}).get("workOrder") or {}
    check("incident creates work order",st==200 and r["data"].get("created") is True and wo.get("equipment_id")==eid and wo.get("wo_status")=="DRAFT",r)
    check("incident mes_wo_id persisted",psql(f"SELECT mes_wo_id FROM eq_equipment_incident WHERE incident_id='{INC}'")==str(wo.get("mes_wo_id")))
    st,r=call(f"/api/v1/mes/eq/incident/{INC}/work-order","POST",{},admin)
    check("work-order idempotent",st==200 and r["data"].get("created") is False,r)
    st,r=call(f"/api/v1/mes/eq/incident/{INC}/resume","POST",{},admin)
    check("resume incident after verify",st==200 and r["data"]["incident"].get("recovery_state")=="RESUMED",r)
    check("equipment restored ACTIVE",psql(f"SELECT status FROM eq_equipment WHERE equipment_id={eid}")=="ACTIVE")
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}/incidents",token=admin)
    check("equipment incidents list",st==200 and r["data"]["total"]>=1,r)
    # 删除
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}","DELETE",token=admin)
    check("delete equipment soft",st==200 and r["data"].get("deleted")==1 and psql(f"SELECT del_flag FROM eq_equipment WHERE equipment_id={eid}")=="1",r)
    st,r=call(f"/api/v1/mes/eq/equipment/{eid}",token=admin)
    check("deleted equipment hidden 404",st==404,st)
finally:
    cleanup()
print(f"PHASE141 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)