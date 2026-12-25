#!/usr/bin/env python3
"""hede_ERP Day 154 验证：tg 工装/点检/领用归还/保养计划与记录/校准预警/适配；spc 控制图/数据点/能力分析。"""
import json, math, os, shutil, statistics, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
T1=9901551; T2=9901552; T3=9901553; T4=9901554
PL1=9901551; PL2=9901552; R1=9901551
C1=9901551; C2=9901552; C3=9901553
P1=9915501; P2=9915511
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
    else: F+=1; print("  FAIL ",n,str(d)[:600])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase155"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM spc_data_point WHERE chart_id IN ({C1},{C2},{C3});
DELETE FROM spc_control_chart WHERE chart_id IN ({C1},{C2},{C3});
DELETE FROM tg_tooling_event WHERE tooling_id IN ({T1},{T2},{T3},{T4});
DELETE FROM tg_tooling_fit WHERE tooling_id IN ({T1},{T2},{T3},{T4});
DELETE FROM tg_usage_record WHERE tooling_id IN ({T1},{T2},{T3},{T4});
DELETE FROM tg_maintenance_record WHERE tooling_id IN ({T1},{T2},{T3},{T4});
DELETE FROM tg_maintenance_plan WHERE tooling_id IN ({T1},{T2},{T3},{T4});
DELETE FROM tg_tooling WHERE tooling_id IN ({T1},{T2},{T3},{T4});""")
cleanup()
def close(a,b,tol=0.01): return a is not None and abs(float(a)-b)<=tol
try:
    # ================= TG =================
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingName":"x"},admin)
    check("tooling missing fields 400",st==400,st)
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingId":T1,"toolingCode":f"TL-{TAG}","toolingName":"扭力扳手","toolingType":"TORQUE","spec":"10-50N","locationId":4101,"warehouseId":41,"workshopId":11,"workshopName":"装配车间","totalLifeCount":100,"calibrationCycleDays":365,"nextCalibrationDate":"2099-01-01"},admin)
    d=r.get("data") or {}
    check("tooling create defaults",st==200 and d.get("tooling_id")==T1 and d.get("status")=="IN_STOCK" and int(d.get("control_enabled"))==0 and int(d.get("used_count"))==0 and int(d.get("cycle_total"))==0 and float(d.get("used_hours"))==0.0,r)
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingCode":f"TL-{TAG}","toolingName":"重复","toolingType":"TORQUE"},admin)
    check("tooling duplicate code 400",st==400,st)
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingId":T2,"toolingCode":f"TL2-{TAG}","toolingName":"焊枪","toolingType":"WELD","usedCount":20,"usedHours":3,"nextCalibrationDate":"2020-01-01","totalLifeCount":500,"locationId":4101},admin)
    check("tooling create T2",st==200 and int(r["data"]["used_count"])==20,r)
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingId":T3,"toolingCode":f"TL3-{TAG}","toolingName":"报废夹具","toolingType":"FIXTURE"},admin)
    st,r=call("/api/v1/mes/tg/tooling","POST",{"toolingId":T4,"toolingCode":f"TL4-{TAG}","toolingName":"待处置量具","toolingType":"GAUGE"},admin)
    st,r=call(f"/api/v1/mes/tg/tooling/list?keyword=TL-{TAG}",token=admin)
    check("tooling list keyword",st==200 and r["data"]["total"]>=1 and any(x["tooling_id"]==T1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/tg/tooling/list?keyword=TL{TAG}",token=admin)
    st,r=call(f"/api/v1/mes/tg/tooling/list?keyword=TL-{TAG}",token=admin)
    st,r=call("/api/v1/mes/tg/tooling/list?status=IN_STOCK",token=admin)
    check("tooling list status filter",st==200 and r["data"]["total"]>=4 and all(x["status"]=="IN_STOCK" for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}",token=admin)
    check("tooling detail",st==200 and r["data"]["tooling_code"]==f"TL-{TAG}",r)
    st,r=call("/api/v1/mes/tg/tooling","PUT",{"toolingId":T1,"spec":"5-60N","remark":"常用"},admin)
    check("tooling update",st==200 and r["data"]["spec"]=="5-60N" and r["data"]["remark"]=="常用",r)
    # calibration
    st,r=call("/api/v1/mes/tg/tooling/calibration/due",token=admin)
    check("calibration due lists T2 only",st==200 and any(x["tooling_id"]==T2 for x in r["data"]["items"]) and not any(x["tooling_id"]==T1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/tg/tooling/calibration/{T1}","PUT",{"calibrationResult":"PASS","calibrationCycleDays":365,"calibrationDate":"2026-12-01","calibrationRemark":"外校合格"},admin)
    d=r.get("data") or {}; tw=d.get("tooling") or {}
    check("calibration records and computes next date",st==200 and tw.get("last_calibration_date")=="2026-12-01" and tw.get("next_calibration_date")=="2027-12-01" and tw.get("calibration_result")=="PASS" and tw.get("calibrated_by")==1 and d["event"]["event_type"]=="CALIBRATION",r)
    # maintenance plans
    st,r=call("/api/v1/mes/tg/maintenance-plan","POST",{"toolingId":T1,"triggerType":"COUNT"},admin)
    check("plan missing planName 400",st==400,st)
    st,r=call("/api/v1/mes/tg/maintenance-plan","POST",{"planId":PL1,"toolingId":T1,"planName":"定期润滑","triggerType":"COUNT","triggerValue":10,"nextMaintainCount":10,"nextMaintainTime":"2099-01-01"},admin)
    d=r.get("data") or {}
    check("plan create default enabled",st==200 and d.get("plan_id")==PL1 and d.get("enabled")=="1" and int(d.get("next_maintain_count"))==10,r)
    st,r=call("/api/v1/mes/tg/maintenance-plan","POST",{"planId":PL2,"toolingId":T2,"planName":"小时保养","triggerType":"HOURS","triggerValue":2,"nextMaintainHours":2},admin)
    check("plan create PL2",st==200 and r["data"]["plan_id"]==PL2,r)
    st,r=call("/api/v1/mes/tg/maintenance-plan","POST",{"toolingId":99999999,"planName":"x","triggerType":"COUNT"},admin)
    check("plan missing tooling 404",st==404,st)
    st,r=call("/api/v1/mes/tg/maintenance-plan","PUT",{"planId":PL1,"remark":"按次数"},admin)
    check("plan update",st==200 and r["data"]["remark"]=="按次数",r)
    st,r=call("/api/v1/mes/tg/maintenance-plan/list?toolingId=9901551",token=admin)
    check("plan list filter",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["plan_id"]==PL1,r)
    st,r=call(f"/api/v1/mes/tg/maintenance-plan/{PL1}",token=admin)
    check("plan detail",st==200 and r["data"]["plan_name"]=="定期润滑",r)
    st,r=call("/api/v1/mes/tg/tooling/due",token=admin)
    check("tooling due includes T2 not T1",st==200 and any(x["tooling_id"]==T2 for x in r["data"]["items"]) and not any(x["tooling_id"]==T1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}/planned",token=admin)
    check("tooling planned plans",st==200 and r["data"]["total"]==1 and r["data"]["plans"][0]["plan_id"]==PL1,r)
    st,r=call("/api/v1/mes/tg/tooling/summary",token=admin)
    d=r.get("data") or {}
    check("tooling summary",st==200 and d["total"]>=4 and d["calibrationDue"]>=1 and any(x["status"]=="IN_STOCK" and int(x["count"])>=3 for x in d["byStatus"]) and len(d["byType"])>=3,r)
    st,r=call("/api/v1/mes/tg/tooling/locations",token=admin)
    check("tooling locations grouped",st==200 and any(x.get("location_id")==4101 and int(x["tooling_count"])>=2 for x in r["data"]["items"]),r)
    # fits
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}/fits","PUT",{"items":[{"materialId":8201,"processId":6101,"equipmentId":7101,"unitsPerCycle":12.5},{"materialId":8202,"processId":6101,"equipmentId":7101,"unitsPerCycle":8}]},admin)
    check("fits replace 2",st==200 and r["data"]["total"]==2 and float(r["data"]["items"][0]["units_per_cycle"])==12.5,r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}/fits","PUT",{"items":[{"materialId":8201,"processId":6101,"equipmentId":7101,"unitsPerCycle":0}]},admin)
    check("fits invalid units 400",st==400,st)
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}/fits","PUT",{"items":[{"materialId":8203,"processId":6101,"equipmentId":7101,"unitsPerCycle":5}]},admin)
    check("fits replace 1",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["material_id"]==8203,r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}/fits",token=admin)
    check("fits get",st==200 and r["data"]["total"]==1,r)
    # check
    st,r=call(f"/api/v1/mes/tg/tooling/check/{T1}",token=admin)
    d=r.get("data") or {}
    check("check T1 OK",st==200 and d["canCheckout"] and d["canMaintain"] and not d["calibrationDue"] and not d["maintenanceDue"] and d["result"]=="OK" and d["issues"]==[],r)
    st,r=call(f"/api/v1/mes/tg/tooling/check/{T2}",token=admin)
    d=r.get("data") or {}
    check("check T2 attention due calibration+maintenance",st==200 and d["calibrationDue"] and d["maintenanceDue"] and not d["canCheckout"] and d["result"]=="ATTENTION" and "CALIBRATION_DUE" in d["issues"] and "MAINTENANCE_DUE" in d["issues"],r)
    # checkout / return
    st,r=call(f"/api/v1/mes/tg/tooling/checkout/{T1}","PUT",{"woId":1,"woNo":f"WO-{TAG}","workstationId":5,"workstationName":"工位5"},admin)
    d=r.get("data") or {}
    check("checkout creates usage + event",st==200 and d["tooling"]["status"]=="IN_USE" and d["usage"]["status"]=="IN_USE" and d["usage"]["usage_id"] and d["event"]["event_type"]=="CHECKOUT" and d["event"]["prior_status"]=="IN_STOCK" and d["event"]["new_status"]=="IN_USE",r)
    uid=d["usage"]["usage_id"]
    st,r=call(f"/api/v1/mes/tg/tooling/checkout/{T1}","PUT",{},admin)
    check("checkout twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/tg/tooling/return/{T1}","PUT",{"usageCount":3,"usageHours":1.5,"remark":"归还"},admin)
    d=r.get("data") or {}
    check("return updates usage and tooling counters",st==200 and d["tooling"]["status"]=="IN_STOCK" and int(d["tooling"]["used_count"])==3 and float(d["tooling"]["used_hours"])==1.5 and d["usage"]["status"]=="RETURNED" and int(d["usage"]["usage_count"])==3 and d["usage"]["return_time"] and d["event"]["event_type"]=="RETURN" and int(d["event"]["cycle_delta"])==3,r)
    st,r=call(f"/api/v1/mes/tg/tooling/return/{T1}","PUT",{},admin)
    check("return not in use 400",st==400,st)
    st,r=call("/api/v1/mes/tg/usage-record/list?toolingId=9901551",token=admin)
    check("usage list filter",st==200 and r["data"]["total"]>=1 and any(x["usage_id"]==uid for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/tg/usage-record/{uid}",token=admin)
    check("usage detail",st==200 and r["data"]["usage_id"]==uid and r["data"]["status"]=="RETURNED",r)
    st,r=call("/api/v1/mes/tg/usage-record","POST",{"toolingId":T1,"woNo":"WO-MAN","status":"RETURNED","usageCount":2,"usageHours":0.5},admin)
    check("usage record manual create",st==200 and r["data"]["wo_no"]=="WO-MAN" and r["data"]["operator_name"]=="admin" and r["data"]["checkout_time"],r)
    uid2=r["data"]["usage_id"]
    st,r=call("/api/v1/mes/tg/usage-record","PUT",{"usageId":uid2,"remark":"手工补录"},admin)
    check("usage record update",st==200 and r["data"]["remark"]=="手工补录",r)
    st,r=call(f"/api/v1/mes/tg/usage-record/{uid2}","DELETE",token=admin)
    check("usage record delete soft",st==200 and psql(f"SELECT del_flag FROM tg_usage_record WHERE usage_id={uid2}")=="1",r)
    st,r=call(f"/api/v1/mes/tg/usage-record/{uid2}",token=admin)
    check("deleted usage 404",st==404,st)
    # maintain flow
    st,r=call(f"/api/v1/mes/tg/tooling/maintain/start/{T2}","PUT",{"reason":"计划保养"},admin)
    check("maintain start",st==200 and r["data"]["tooling"]["status"]=="MAINTENANCE" and r["data"]["event"]["event_type"]=="MAINTENANCE_START" and r["data"]["event"]["reason"]=="计划保养",r)
    st,r=call(f"/api/v1/mes/tg/tooling/maintain/start/{T2}","PUT",{},admin)
    check("maintain start twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/tg/tooling/maintain/complete/{T2}","PUT",{"planId":PL2,"maintainType":"PREVENTIVE","description":"更换润滑油","cost":120.5,"resetCount":True,"usedCountAfter":0,"usedHoursAfter":0,"nextMaintainHours":5,"nextMaintainTime":"2099-06-01"},admin)
    d=r.get("data") or {}; rec=d.get("record") or {}
    check("maintain complete creates record",st==200 and d["tooling"]["status"]=="IN_STOCK" and int(d["tooling"]["used_count"])==0 and float(d["tooling"]["used_hours"])==0.0 and d["tooling"]["last_maintain_time"] and rec.get("maintainer_name")=="admin" and int(rec.get("used_count_before"))==20 and int(rec.get("used_count_after"))==0 and rec.get("maintain_type")=="PREVENTIVE" and float(rec.get("cost"))==120.5 and d["event"]["event_type"]=="MAINTENANCE_COMPLETE",r)
    check("plan updated after maintenance",psql(f"SELECT next_maintain_hours||'|'||COALESCE(next_maintain_time::text,'')||'|'||COALESCE(last_maintain_time::text,'') FROM tg_maintenance_plan WHERE plan_id={PL2}").startswith("5.00|2099-06-01"),psql(f"SELECT next_maintain_hours,next_maintain_time,last_maintain_time FROM tg_maintenance_plan WHERE plan_id={PL2}"))
    rid=rec.get("record_id")
    st,r=call(f"/api/v1/mes/tg/tooling/maintain/complete/{T2}","PUT",{},admin)
    check("maintain complete not in maintenance 400",st==400,st)
    st,r=call(f"/api/v1/mes/tg/tooling/check/{T2}",token=admin)
    check("check T2 after maintenance only calibration due",st==200 and r["data"]["calibrationDue"] and not r["data"]["maintenanceDue"] and r["data"]["issues"]==["CALIBRATION_DUE"],r)
    st,r=call("/api/v1/mes/tg/maintenance-record/list?toolingId=9901552",token=admin)
    check("maintenance record list",st==200 and r["data"]["total"]>=1 and any(x["record_id"]==rid for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/tg/maintenance-record/{rid}",token=admin)
    check("maintenance record detail",st==200 and r["data"]["description"]=="更换润滑油",r)
    st,r=call("/api/v1/mes/tg/maintenance-record","POST",{"recordId":R1,"toolingId":T1,"planId":PL1,"maintainTime":"2026-12-10","maintainType":"MANUAL","description":"手动保养","cost":50,"nextMaintainCount":20},admin)
    d=r.get("data") or {}
    check("maintenance record create updates tooling/plan",st==200 and d.get("record_id")==R1 and d.get("maintainer_name")=="admin" and psql(f"SELECT last_maintain_time::date FROM tg_tooling WHERE tooling_id={T1}")=="2026-12-10" and psql(f"SELECT next_maintain_count FROM tg_maintenance_plan WHERE plan_id={PL1}")=="20",r)
    st,r=call("/api/v1/mes/tg/maintenance-record","PUT",{"recordId":R1,"description":"手动保养已复核"},admin)
    check("maintenance record update",st==200 and r["data"]["description"]=="手动保养已复核",r)
    st,r=call(f"/api/v1/mes/tg/maintenance-record/{R1}","DELETE",token=admin)
    check("maintenance record delete soft",st==200 and psql(f"SELECT del_flag FROM tg_maintenance_record WHERE record_id={R1}")=="1",r)
    st,r=call(f"/api/v1/mes/tg/maintenance-record/{R1}",token=admin)
    check("deleted record 404",st==404,st)
    # disposition & scrap
    st,r=call(f"/api/v1/mes/tg/tooling/{T4}/disposition","PUT",{"status":"LOCKED","reason":"待检"},admin)
    check("disposition lock",st==200 and r["data"]["tooling"]["status"]=="LOCKED" and r["data"]["tooling"]["block_reason"]=="待检" and r["data"]["event"]["event_type"]=="DISPOSITION",r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T4}/disposition","PUT",{"status":"INVALID"},admin)
    check("disposition invalid status 400",st==400,st)
    st,r=call(f"/api/v1/mes/tg/tooling/scrap/{T3}","PUT",{"reason":"精度报废"},admin)
    check("scrap tooling",st==200 and r["data"]["tooling"]["status"]=="SCRAPPED" and r["data"]["tooling"]["block_reason"]=="精度报废" and r["data"]["event"]["event_type"]=="SCRAP",r)
    st,r=call(f"/api/v1/mes/tg/tooling/scrap/{T3}","PUT",{},admin)
    check("scrap twice 400",st==400,st)
    st,r=call(f"/api/v1/mes/tg/tooling/check/{T3}",token=admin)
    check("check scrapped attention",st==200 and not r["data"]["canCheckout"] and "SCRAPPED" in r["data"]["issues"],r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}/events",token=admin)
    check("events list all",st==200 and r["data"]["total"]>=3 and any(x["event_type"]=="CHECKOUT" for x in r["data"]["items"]) and any(x["event_type"]=="CALIBRATION" for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T1}/events?eventType=CHECKOUT",token=admin)
    check("events filter type",st==200 and r["data"]["total"]==1 and r["data"]["items"][0]["event_type"]=="CHECKOUT",r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T4}","DELETE",token=admin)
    check("tooling delete soft",st==200 and psql(f"SELECT del_flag FROM tg_tooling WHERE tooling_id={T4}")=="1",r)
    st,r=call(f"/api/v1/mes/tg/tooling/{T4}",token=admin)
    check("deleted tooling 404",st==404,st)
    st,r=call(f"/api/v1/mes/tg/maintenance-plan/{PL1}","DELETE",token=admin)
    check("plan delete soft",st==200 and psql(f"SELECT del_flag FROM tg_maintenance_plan WHERE plan_id={PL1}")=="1",r)
    st,r=call(f"/api/v1/mes/tg/maintenance-plan/{PL1}",token=admin)
    check("deleted plan 404",st==404,st)

    # ================= SPC =================
    st,r=call("/api/v1/mes/spc/control-chart","POST",{"chartName":"无类型"},admin)
    check("chart missing type 400",st==400,st)
    st,r=call("/api/v1/mes/spc/control-chart","POST",{"chartId":C1,"chartName":f"焊接强度-{TAG}","chartType":"XBAR_R","pointId":701,"analysisPropertyCode":"XBAR_R","materialId":8201,"processId":6101,"usl":16,"lsl":8},admin)
    d=r.get("data") or {}
    check("chart create defaults",st==200 and d.get("chart_id")==C1 and d.get("status")=="ACTIVE" and int(d.get("sample_size"))==5 and float(d.get("usl"))==16.0,r)
    st,r=call("/api/v1/mes/spc/control-chart","POST",{"chartId":C2,"chartName":"单值控制图","chartType":"I_MR","pointId":702,"ucl":15,"cl":11.6,"lcl":8,"usl":18,"lsl":7},admin)
    check("chart create with limits",st==200 and float(r["data"]["ucl"])==15.0,r)
    st,r=call("/api/v1/mes/spc/control-chart","POST",{"chartId":C3,"chartName":"空图","chartType":"I_MR"},admin)
    check("chart create C3",st==200,r)
    st,r=call(f"/api/v1/mes/spc/control-chart/list?keyword={TAG}",token=admin)
    check("chart list keyword",st==200 and r["data"]["total"]>=1 and any(x["chart_id"]==C1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/spc/control-chart/list?chartType=XBAR_R",token=admin)
    check("chart list type filter",st==200 and all(x["chart_type"]=="XBAR_R" for x in r["data"]["items"]) and any(x["chart_id"]==C1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/spc/control-chart/{C1}",token=admin)
    check("chart detail",st==200 and r["data"]["chart_name"]==f"焊接强度-{TAG}",r)
    st,r=call("/api/v1/mes/spc/control-chart/analysis-properties/701",token=admin)
    check("analysis properties",st==200 and r["data"]["pointId"]==701 and r["data"]["total"]==7 and any(x["code"]=="XBAR_R" for x in r["data"]["items"]),r)
    psql(f"INSERT INTO spc_data_point(data_id,tenant_id,chart_id,sample_group,sample_index,value) VALUES ({P1},'000000',{C1},1,1,10),({P1+1},'000000',{C1},2,1,12),({P1+2},'000000',{C1},3,1,11),({P1+3},'000000',{C1},4,1,13),({P1+4},'000000',{C1},5,1,12);")
    psql(f"INSERT INTO spc_data_point(data_id,tenant_id,chart_id,sample_group,sample_index,value) VALUES ({P2},'000000',{C2},1,1,10),({P2+1},'000000',{C2},2,1,12),({P2+2},'000000',{C2},3,1,11),({P2+3},'000000',{C2},4,1,13),({P2+4},'000000',{C2},5,1,20);")
    st,r=call(f"/api/v1/mes/spc/data-point/list?chartId={C1}",token=admin)
    check("data-point list by chart filter",st==200 and r["data"]["total"]==5,r)
    st,r=call(f"/api/v1/mes/spc/data-point/by-chart/{C1}",token=admin)
    check("data-point by-chart ordered",st==200 and r["data"]["total"]==5 and int(r["data"]["items"][0]["data_id"])==P1 and float(r["data"]["items"][0]["value"])==10.0,r)
    st,r=call(f"/api/v1/mes/spc/data-point/{P1}",token=admin)
    check("data-point detail",st==200 and float(r["data"]["value"])==10.0 and int(r["data"]["chart_id"])==C1,r)
    vals1=[10.0,12.0,11.0,13.0,12.0]
    mean1=sum(vals1)/5; sd1=statistics.stdev(vals1); cp1=(16-8)/(6*sd1); cpk1=min(16-mean1,mean1-8)/(3*sd1)
    st,r=call(f"/api/v1/mes/spc/control-chart/analyze/{C1}","POST",{},admin)
    d=r.get("data") or {}
    check("analyze computes mean/std/limits",st==200 and d["count"]==5 and close(d["mean"],mean1) and close(d["std"],sd1) and close(d["ucl"],mean1+3*sd1) and close(d["cl"],mean1) and close(d["lcl"],mean1-3*sd1) and d["oocCount"]==0,r)
    check("analyze computes cp/cpk/grade/pp",close(d.get("cp"),cp1) and close(d.get("cpk"),cpk1) and d.get("cpkGrade")=="B" and d.get("pp") is not None and d.get("ppk") is not None,r)
    st,r=call(f"/api/v1/mes/spc/control-chart/{C1}",token=admin)
    check("chart persisted analysis",st==200 and close(r["data"]["cp"],cp1) and close(r["data"]["cpk"],cpk1) and r["data"]["cpk_grade"]=="B" and close(r["data"]["ucl"],mean1+3*sd1),r)
    st,r=call(f"/api/v1/mes/spc/control-chart/analyze/{C2}","POST",{},admin)
    d=r.get("data") or {}
    check("analyze flags OOC against configured limits",st==200 and d["count"]==5 and d["oocCount"]==1 and close(d["mean"],13.2),r)
    st,r=call(f"/api/v1/mes/spc/data-point/list?chartId={C2}&isOoc=1",token=admin)
    check("OOC point marked",st==200 and r["data"]["total"]==1 and int(r["data"]["items"][0]["data_id"])==P2+4 and r["data"]["items"][0]["ooc_rule"]=="RULE1_3SIGMA",r)
    st,r=call(f"/api/v1/mes/spc/data-point/list?chartId={C2}&isOoc=0",token=admin)
    check("non-OOC points marked",st==200 and r["data"]["total"]==4,r)
    st,r=call(f"/api/v1/mes/spc/control-chart/analyze/{C3}","POST",{},admin)
    check("analyze empty chart 400",st==400,st)
    st,r=call("/api/v1/mes/spc/control-chart","PUT",{"chartId":C1,"remark":"已复核","status":"INACTIVE"},admin)
    check("chart update",st==200 and r["data"]["remark"]=="已复核" and r["data"]["status"]=="INACTIVE",r)
    st,r=call(f"/api/v1/mes/spc/control-chart/{C2}","DELETE",token=admin)
    check("chart delete soft with points",st==200 and psql(f"SELECT del_flag FROM spc_control_chart WHERE chart_id={C2}")=="1" and psql(f"SELECT count(*) FROM spc_data_point WHERE chart_id={C2} AND del_flag='1'")=="5",r)
    st,r=call(f"/api/v1/mes/spc/control-chart/{C2}",token=admin)
    check("deleted chart 404",st==404,st)
    st,r=call(f"/api/v1/mes/spc/data-point/by-chart/{C2}",token=admin)
    check("deleted chart points hidden",st==200 and r["data"]["total"]==0,r)
    st,r=call(f"/api/v1/mes/spc/control-chart/{C3}","DELETE",token=admin)
    check("chart delete C3",st==200,r)
finally:
    cleanup()
print(f"PHASE155 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)