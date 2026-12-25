#!/usr/bin/env python3
"""hede_ERP Day 161 验证：PDA 保养待办（到期 ACTIVE 计划+逾期天数）、保养详情（计划/设备/最近 5 条记录）、执行（耗时校验、写记录、到期推进 next_date、提前不推进、异常提示）。"""
import datetime, json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
EQ=9901621; MP1=9901621; MP2=9901622; MP3=9901623
TODAY=datetime.date.today()
def ds(d): return d.strftime("%Y-%m-%d")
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase162"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM eq_maintenance_record WHERE plan_id IN ({MP1},{MP2},{MP3});
DELETE FROM eq_maintenance_plan WHERE plan_id IN ({MP1},{MP2},{MP3});
DELETE FROM eq_equipment WHERE equipment_id={EQ};""")
cleanup()
psql(f"INSERT INTO eq_equipment(equipment_id,tenant_id,equipment_code,equipment_name,equipment_type,workcenter_code,status,del_flag) VALUES ({EQ},'000000','EQ-P162','冲床72T','PRESS','WC-P162','NORMAL','0');")
psql(f"INSERT INTO eq_maintenance_plan(plan_id,tenant_id,plan_name,equipment_id,maintenance_type,cycle_days,next_date,content,responsible_name,status,del_flag) VALUES ({MP1},'000000','MP-P162-1',{EQ},'PREVENTIVE',7,'{ds(TODAY-datetime.timedelta(days=2))}','润滑与紧固','张工','ACTIVE','0'),({MP2},'000000','MP-P162-2',{EQ},'INSPECTION',30,'{ds(TODAY+datetime.timedelta(days=5))}','精度检查','李工','ACTIVE','0'),({MP3},'000000','MP-P162-3',{EQ},'PREVENTIVE',7,'{ds(TODAY-datetime.timedelta(days=1))}','停用计划','王工','INACTIVE','0');")
try:
    st,r=call("/api/v1/app/pda/mes/eq/maint/todo?keyword=MP-P162",token=admin)
    d=r.get("data") or {}; items=d.get("items") or []
    check("maint todo due active only",st==200 and d.get("total")==1 and len(items)==1 and items[0].get("id")==MP1 and items[0].get("overdueDays")==2 and items[0].get("equipmentCode")=="EQ-P162" and items[0].get("equipmentName")=="冲床72T" and items[0].get("equipmentStatus")=="NORMAL" and items[0].get("maintenanceType")=="PREVENTIVE" and items[0].get("nextDate","").startswith(ds(TODAY-datetime.timedelta(days=2))), r)
    st,r=call("/api/v1/app/pda/mes/eq/maint/todo?keyword=MP-P162-2",token=admin)
    check("maint todo excludes future",st==200 and (r.get("data") or {}).get("total")==0, r)
    st,r=call("/api/v1/app/pda/mes/eq/maint/todo?keyword=EQ-P162",token=admin)
    check("maint todo keyword by equipment",st==200 and (r.get("data") or {}).get("total")==1 and r["data"]["items"][0]["id"]==MP1, r)
    st,r=call(f"/api/v1/app/pda/mes/eq/maint/{MP1}",token=admin)
    d=r.get("data") or {}
    check("maint detail",st==200 and d.get("planId")==MP1 and d.get("planName")=="MP-P162-1" and d.get("cycleDays")==7 and d.get("content")=="润滑与紧固" and d.get("responsibleName")=="张工" and d.get("equipmentId")==EQ and d.get("equipmentCode")=="EQ-P162" and d.get("equipmentName")=="冲床72T" and d.get("equipmentStatus")=="NORMAL" and d.get("workcenterCode")=="WC-P162" and d.get("lastRecords")==[], r)
    st,r=call("/api/v1/app/pda/mes/eq/maint/999999999",token=admin)
    check("maint detail missing 404",st==404, st)
    for label,body in [("missing",{"result":"NORMAL"}),("zero",{"result":"NORMAL","durationMinutes":0}),("too many decimals",{"result":"NORMAL","durationMinutes":1.234}),("too large",{"result":"NORMAL","durationMinutes":100000000})]:
        st,r=call(f"/api/v1/app/pda/mes/eq/maint/{MP1}/execute","POST",body,admin)
        check(f"maint execute duration invalid {label} 400",st==400 and psql(f"SELECT COUNT(*) FROM eq_maintenance_record WHERE plan_id={MP1}")=="0", (st,r))
    st,r=call(f"/api/v1/app/pda/mes/eq/maint/{MP1}/execute","POST",{"result":"BAD","durationMinutes":10},admin)
    check("maint execute invalid result ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "NORMAL/ABNORMAL" in ((r.get("data") or {}).get("message") or ""), r)
    st,r=call(f"/api/v1/app/pda/mes/eq/maint/{MP3}/execute","POST",{"result":"NORMAL","durationMinutes":10},admin)
    check("maint execute inactive plan ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "停用" in ((r.get("data") or {}).get("message") or "") and psql(f"SELECT COUNT(*) FROM eq_maintenance_record WHERE plan_id={MP3}")=="0", r)
    # normal execute due plan -> advance today+7
    st,r=call(f"/api/v1/app/pda/mes/eq/maint/{MP1}/execute","POST",{"result":"NORMAL","durationMinutes":45.5,"remark":"已润滑"},admin)
    d=r.get("data") or {}; rec=d.get("record") or {}
    exp_nd=ds(TODAY+datetime.timedelta(days=7))
    check("maint execute NORMAL response",st==200 and d.get("ok") is True and d.get("message")=="保养已记录" and d.get("nextDate")==exp_nd and rec.get("result")=="NORMAL" and rec.get("executor_name")=="admin" and rec.get("content")=="润滑与紧固" and float(rec.get("duration_minutes") or 0)==45.5 and rec.get("remark")=="已润滑" and rec.get("equipment_id")==EQ and rec.get("maintenance_type")=="PREVENTIVE", r)
    check("maint execute advances next_date DB",psql(f"SELECT next_date FROM eq_maintenance_plan WHERE plan_id={MP1}")[:10]==exp_nd, psql(f"SELECT next_date FROM eq_maintenance_plan WHERE plan_id={MP1}"))
    st,r=call(f"/api/v1/app/pda/mes/eq/maint/{MP1}",token=admin)
    lr=(r.get("data") or {}).get("lastRecords") or []
    check("maint detail shows last record",st==200 and len(lr)==1 and lr[0].get("result")=="NORMAL" and lr[0].get("executorName")=="admin" and float(lr[0].get("durationMinutes") or 0)==45.5 and lr[0].get("content")=="润滑与紧固" and lr[0].get("remark")=="已润滑", r)
    st,r=call("/api/v1/app/pda/mes/eq/maint/todo?keyword=MP-P162",token=admin)
    check("maint todo excludes executed due plan",st==200 and (r.get("data") or {}).get("total")==0, r)
    # early execute future plan -> no advance, abnormal message
    st,r=call(f"/api/v1/app/pda/mes/eq/maint/{MP2}/execute","POST",{"result":"ABNORMAL","durationMinutes":20},admin)
    d=r.get("data") or {}
    check("maint execute future ABNORMAL no advance",st==200 and d.get("ok") is True and d.get("message")=="保养已记录：存在异常，请及时报修处理" and d.get("nextDate") is None and psql(f"SELECT next_date FROM eq_maintenance_plan WHERE plan_id={MP2}")[:10]==ds(TODAY+datetime.timedelta(days=5)), r)
finally:
    cleanup()
print(f"PHASE162 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)