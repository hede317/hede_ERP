#!/usr/bin/env python3
"""hede_ERP Day 160 验证：PDA 设备点检（todo / 点检详情 / 提交：落记录+last_inspection+不合格置 FAULT 并触发安灯 / 合格结束保养）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
EQ1=9901611; EQ2=9901612; TAG="P161"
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase161"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM eq_inspection_record WHERE equipment_id IN ({EQ1},{EQ2});
DELETE FROM pro_andon WHERE equipment_id IN ({EQ1},{EQ2});
DELETE FROM eq_equipment WHERE equipment_id IN ({EQ1},{EQ2});""")
cleanup()
ITEMS=json.dumps([{"item":"温度","standard":"<60℃","actual":None,"pass":None},{"item":"异响","standard":"无异常","actual":None,"pass":None}],ensure_ascii=False)
psql(f"INSERT INTO eq_equipment(equipment_id,tenant_id,equipment_code,equipment_name,equipment_type,workcenter_code,status,inspection_items,del_flag) VALUES ({EQ1},'000000','EQ-P161-001','注塑机A','CNC','WC-P161','NORMAL','{ITEMS}','0'),({EQ2},'000000','EQ-P161-002','冲压机B','PRESS','WC-P161','MAINTENANCE','{ITEMS}','0');")
try:
    st,r=call("/api/v1/app/pda/mes/eq/todo?keyword=EQ-P161",token=admin)
    d=r.get("data") or {}; items=d.get("items") or []
    check("eq todo keyword list",st==200 and d.get("total")==2 and len(items)==2 and items[0].get("equipmentId")==EQ1 and items[0].get("equipmentCode")=="EQ-P161-001" and items[0].get("status")=="NORMAL" and items[0].get("lastInspectionTime") is None and items[0].get("overallPass") is None, r)
    st,r=call("/api/v1/app/pda/mes/eq/todo?keyword=EQ-P161&pageNum=2&pageSize=1",token=admin)
    d=r.get("data") or {}; items=d.get("items") or []
    check("eq todo paging",st==200 and d.get("total")==2 and len(items)==1 and items[0].get("equipmentId")==EQ2 and d.get("pageNum")==2 and d.get("pageSize")==1, r)
    st,r=call("/api/v1/app/pda/mes/eq/todo?keyword=NOPE-P161",token=admin)
    check("eq todo no match",st==200 and (r.get("data") or {}).get("total")==0 and (r.get("data") or {}).get("items")==[], r)
    st,r=call(f"/api/v1/app/pda/mes/eq/{EQ1}/inspection",token=admin)
    d=r.get("data") or {}
    check("eq inspection detail",st==200 and d.get("equipmentId")==EQ1 and d.get("equipmentName")=="注塑机A" and d.get("status")=="NORMAL" and d.get("workcenterCode")=="WC-P161" and len(d.get("items") or [])==2 and d["items"][0].get("item")=="温度" and d.get("lastInspection") is None, r)
    st,r=call("/api/v1/app/pda/mes/eq/999999999/inspection",token=admin)
    check("eq inspection missing 404",st==404, st)
    st,r=call(f"/api/v1/app/pda/mes/eq/{EQ1}/inspection/submit","POST",{"results":[{"item":"温度","pass":False}]},admin)
    check("eq submit missing overallPass 400",st==400 and psql(f"SELECT COUNT(*) FROM eq_inspection_record WHERE equipment_id={EQ1}")=="0", (st,r))
    st,r=call(f"/api/v1/app/pda/mes/eq/{EQ1}/inspection/submit","POST",{"overallPass":True},admin)
    check("eq submit missing results 400",st==400, (st,r))
    # fail -> FAULT + andon
    res=[{"item":"温度","standard":"<60℃","actual":"75℃","pass":False},{"item":"异响","standard":"无异常","actual":"正常","pass":True}]
    st,r=call(f"/api/v1/app/pda/mes/eq/{EQ1}/inspection/submit","POST",{"results":res,"overallPass":False,"remark":"温度过高"},admin)
    d=r.get("data") or {}; ad=d.get("andon") or {}
    check("eq submit fail response",st==200 and d.get("ok") is True and d.get("message")=="点检已提交" and d.get("equipmentStatus")=="FAULT" and ad.get("call_type")=="EQUIPMENT" and ad.get("andon_status")=="CALLED" and ad.get("equipment_id")==EQ1 and "不合格项[1]项" in (ad.get("call_reason") or "") and ad.get("station_code")=="WC-P161", r)
    check("eq submit fail DB state",psql(f"SELECT status FROM eq_equipment WHERE equipment_id={EQ1}")=="FAULT")
    rec=psql(f"SELECT overall_pass||'|'||station_code||'|'||remark||'|'||results FROM eq_inspection_record WHERE equipment_id={EQ1} ORDER BY record_id DESC LIMIT 1")
    check("eq submit fail record",rec.startswith("N|WC-P161|温度过高|") and '"pass":false' in rec.replace(" ",""), rec)
    li=json.loads(psql(f"SELECT last_inspection::text FROM eq_equipment WHERE equipment_id={EQ1}"))
    check("eq submit last_inspection snapshot",li.get("overallPass") is False and li.get("remark")=="温度过高" and li.get("inspectorName")=="admin" and isinstance(li.get("inspectTime"),str) and len(li.get("results") or [])==2, li)
    st,r=call("/api/v1/app/pda/mes/eq/todo?keyword=EQ-P161-001",token=admin)
    it=(r.get("data") or {}).get("items",[{}])[0]
    check("eq todo reflects last inspection",st==200 and it.get("status")=="FAULT" and it.get("overallPass") is False and isinstance(it.get("lastInspectionTime"),str), r)
    # pass on MAINTENANCE -> finish maintenance NORMAL
    st,r=call(f"/api/v1/app/pda/mes/eq/{EQ2}/inspection/submit","POST",{"results":[{"item":"温度","pass":True},{"item":"异响","pass":True}],"overallPass":True,"remark":"正常"},admin)
    d=r.get("data") or {}
    check("eq submit pass ends maintenance",st==200 and d.get("ok") is True and d.get("equipmentStatus")=="NORMAL" and d.get("andon") is None, r)
    check("eq submit pass DB state",psql(f"SELECT status FROM eq_equipment WHERE equipment_id={EQ2}")=="NORMAL" and psql(f"SELECT COUNT(*) FROM pro_andon WHERE equipment_id={EQ2}")=="0")
    rec=psql(f"SELECT overall_pass||'|'||remark FROM eq_inspection_record WHERE equipment_id={EQ2} ORDER BY record_id DESC LIMIT 1")
    check("eq submit pass record",rec=="Y|正常", rec)
    # pass on FAULT keeps FAULT
    st,r=call(f"/api/v1/app/pda/mes/eq/{EQ1}/inspection/submit","POST",{"results":[{"item":"温度","pass":True}],"overallPass":True},admin)
    d=r.get("data") or {}
    check("eq submit pass keeps FAULT",st==200 and d.get("equipmentStatus")=="FAULT" and psql(f"SELECT status FROM eq_equipment WHERE equipment_id={EQ1}")=="FAULT", r)
finally:
    cleanup()
print(f"PHASE161 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)