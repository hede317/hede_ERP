#!/usr/bin/env python3
"""hede_ERP Day 162 验证：PDA SN 查询/绑定/解绑（主档与批次校验、成品批次挂接、幂等与数量上限、解绑不可删除）与 PDA 已发布排程任务（默认 7 天窗口、区间/分钟/31 天校验、工单过滤、fixed 保留状态、草稿方案排除）。"""
import datetime, json, os, shutil, subprocess, sys, urllib.error, urllib.request
from urllib.parse import quote
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
SN1=9901631; SN2=9901632; SN3=9901633; SN4=9901634; SN5=9901635; SN6=9901636
LOT1=9901631; LOT2=9901632; LOT3=9901633
P1=9901631; P2=9901632; T1="9901631-01"; T2="9901631-02"; T3="9901631-03"; T4="9901631-04"
TODAY=datetime.date.today()
def ts(d,h=8): return f"{d.strftime('%Y-%m-%d')}T{h:02d}:00:00+08:00"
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase163"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM lt_sn_binding WHERE sn_id IN ({SN1},{SN2},{SN3},{SN4},{SN5},{SN6});
DELETE FROM pro_sn WHERE sn_id IN ({SN1},{SN2},{SN3},{SN4},{SN5},{SN6});
DELETE FROM lt_lot WHERE lot_id IN ({LOT1},{LOT2},{LOT3});
DELETE FROM prd_schedule_v2_task WHERE task_key IN ('{T1}','{T2}','{T3}','{T4}');
DELETE FROM prd_schedule_v2_plan WHERE plan_id IN ({P1},{P2});""")
cleanup()
def sn(i,code,mat,identity,status="IN_PRODUCTION",handoff="NONE"):
    psql(f"INSERT INTO pro_sn(sn_id,tenant_id,sn_code,material_id,material_code,material_name,sn_status,identity_id,handoff_status,del_flag) VALUES ({i},'000000','{code}',{mat},'MC-{mat}','成品{mat}','{status}',{identity},'{handoff}','0');")
def lot(i,code,mat,qty):
    psql(f"INSERT INTO lt_lot(lot_id,tenant_id,lot_code,material_id,material_code,material_name,quantity,status,del_flag) VALUES ({i},'000000','{code}',{mat},'LC-{mat}','物料{mat}',{qty},'AVAILABLE','0');")
sn(SN1,"SN-P163-1",8801,7701); sn(SN2,"SN-P163-2",8801,7702); sn(SN3,"SN-P163-3",8802,7703); sn(SN4,"SN-P163-4",8801,0); sn(SN5,"SN-P163-5",8801,7705,"FINISHED"); sn(SN6,"SN-P163-6",8801,7706)
lot(LOT1,"LOT-P163-1",8801,2); lot(LOT2,"LOT-P163-2",8801,1); lot(LOT3,"LOT-P163-3",8802,5)
psql(f"INSERT INTO prd_schedule_v2_plan(plan_id,tenant_id,plan_version,status,start_at,end_at,request_json,snapshot_json,snapshot_hash,result_json,result_hash,created_at) VALUES ({P1},'000000',3,'PUBLISHED','{ts(TODAY,0)}','{ts(TODAY+datetime.timedelta(days=12),0)}','{{}}','{{}}','h1','{{}}','h2',now()),({P2},'000000',1,'DRAFT','{ts(TODAY,0)}','{ts(TODAY+datetime.timedelta(days=2),0)}','{{}}','{{}}','h1','{{}}','h2',now());")
tj=lambda tid,wo,fixed,status,start,end: json.dumps({"planId":P1,"planVersion":99,"taskId":tid,"woId":wo,"woNo":f"WO-{wo}","routingStepId":7001,"sequence":10,"processCode":"OP10","segment":1,"startAt":start,"endAt":end,"setupMinutes":10,"runMinutes":60,"resources":[],"status":status,"dispatchId":None,"fixed":fixed},ensure_ascii=False)
def task(tid,key,wo,start,end,status,tjson,plan=P1):
    psql(f"INSERT INTO prd_schedule_v2_task(tenant_id,plan_id,task_key,wo_id,routing_step_id,start_at,end_at,status,task_json) VALUES ('000000',{plan},'{key}',{wo},7001,'{start}','{end}','{status}','{tjson.replace(chr(39),chr(39)*2)}');")
task(T1,T1,9901631,ts(TODAY,8),ts(TODAY,10),"PLANNED",tj(T1,9901631,False,"PLANNED",ts(TODAY,8),ts(TODAY,10)))
task(T2,T2,9901631,ts(TODAY,11),ts(TODAY,12),"PLANNED",tj(T2,9901631,False,"PLANNED",ts(TODAY,11),ts(TODAY,12)),P2)
task(T3,T3,9901631,ts(TODAY,13),ts(TODAY,15),"RUNNING",tj(T3,9901631,True,"RUNNING",ts(TODAY,13),ts(TODAY,15)))
task(T4,T4,9901631,ts(TODAY+datetime.timedelta(days=9),8),ts(TODAY+datetime.timedelta(days=9),10),"PLANNED",tj(T4,9901631,False,"PLANNED",ts(TODAY+datetime.timedelta(days=9),8),ts(TODAY+datetime.timedelta(days=9),10)))
try:
    # ---------- SN ----------
    st,r=call("/api/v1/app/pda/mes/sn/query?sn=SN-P163-1",token=admin)
    check("sn query unbound -> null",st==200 and r.get("data") is None, r)
    st,r=call("/api/v1/app/pda/mes/sn/query?sn=",token=admin)
    check("sn query blank -> null",st==200 and r.get("data") is None, r)
    for path,method,body,label in [("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"","lotCode":"LOT-P163-1"},"bind blank sn 400"),("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-1","lotCode":""},"bind blank lot 400"),("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"X"*65,"lotCode":"LOT-P163-1"},"bind sn too long 400"),("/api/v1/app/pda/mes/sn/unbind","POST",{"snCode":""},"unbind blank 400")]:
        st,r=call(path,method,body,admin); check(label,st==400,(st,r))
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"NOPE-SN","lotCode":"LOT-P163-1"},admin)
    check("bind unknown sn ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "SN不存在" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-1","lotCode":"NOPE-LOT"},admin)
    check("bind unknown lot ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "批次不存在" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-3","lotCode":"LOT-P163-1"},admin)
    check("bind material mismatch ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "组件批次" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-4","lotCode":"LOT-P163-1"},admin)
    check("bind identity missing ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "正式SN物料不匹配" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-5","lotCode":"LOT-P163-1"},admin)
    check("bind frozen sn ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "交付已冻结" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-1","lotCode":"LOT-P163-1"},admin)
    check("bind ok",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="绑定成功" and (r.get("data") or {}).get("replayed") is None, r)
    check("bind persists pro_sn.product_lot_id",psql(f"SELECT product_lot_id FROM pro_sn WHERE sn_id={SN1}")==str(LOT1))
    b=psql(f"SELECT sn_id||'|'||sn_code||'|'||lot_id||'|'||lot_code||'|'||material_id FROM lt_sn_binding WHERE sn_id={SN1} AND del_flag='0'")
    check("bind row fields",b==f"{SN1}|SN-P163-1|{LOT1}|LOT-P163-1|8801", b)
    st,r=call("/api/v1/app/pda/mes/sn/query?sn=SN-P163-1",token=admin)
    d=r.get("data") or {}
    check("sn query bound",st==200 and d.get("snCode")=="SN-P163-1" and d.get("lotCode")=="LOT-P163-1" and d.get("materialCode")=="LC-8801" and d.get("materialName")=="物料8801" and d.get("bindingId") and d.get("boundTime"), r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-1","lotCode":"LOT-P163-1"},admin)
    check("bind idempotent same lot",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="SN 已绑定该成品批次" and psql(f"SELECT COUNT(*) FROM lt_sn_binding WHERE sn_id={SN1} AND del_flag='0'")=="1", r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-1","lotCode":"LOT-P163-2"},admin)
    check("bind same sn other lot rejected",st==200 and (r.get("data") or {}).get("ok") is False and "成品批次已确定" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-2","lotCode":"LOT-P163-1"},admin)
    check("bind second sn fills lot",st==200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("message")=="绑定成功" and psql(f"SELECT COUNT(*) FROM pro_sn WHERE product_lot_id={LOT1}")=="2", r)
    st,r=call("/api/v1/app/pda/mes/sn/bind","POST",{"snCode":"SN-P163-6","lotCode":"LOT-P163-1"},admin)
    check("bind exceeds lot quantity rejected",st==200 and (r.get("data") or {}).get("ok") is False and "超过实际批次数量" in (r.get("data") or {}).get("message","") and psql(f"SELECT product_lot_id FROM pro_sn WHERE sn_id={SN6}")=="", r)
    st,r=call("/api/v1/app/pda/mes/sn/unbind","POST",{"snCode":"SN-P163-3"},admin)
    check("unbind unbound sn ok=false",st==200 and (r.get("data") or {}).get("ok") is False and "SN 未绑定" in (r.get("data") or {}).get("message",""), r)
    st,r=call("/api/v1/app/pda/mes/sn/unbind","POST",{"snCode":"SN-P163-1"},admin)
    check("unbind bound rejected immutable",st==200 and (r.get("data") or {}).get("ok") is False and "不可删除" in (r.get("data") or {}).get("message","") and psql(f"SELECT COUNT(*) FROM lt_sn_binding WHERE sn_id={SN1} AND del_flag='0'")=="1", r)
    # ---------- schedule ----------
    st,r=call("/api/v1/app/pda/mes/schedule/tasks",token=admin)
    data=r.get("data") or []
    t1=next((x for x in data if x.get("taskId")==T1),None); t3=next((x for x in data if x.get("taskId")==T3),None)
    check("schedule default 7d published tasks",st==200 and len(data)==2 and t1 is not None and t3 is not None and t1.get("planVersion")==3 and t1.get("status")=="PUBLISHED" and t1.get("woId")==9901631 and t1.get("processCode")=="OP10" and t1.get("fixed") is False, r)
    check("schedule fixed keeps saved status",t3 is not None and t3.get("fixed") is True and t3.get("status")=="RUNNING", r)
    check("schedule excludes draft and outside window",all(x.get("taskId") not in (T2,T4) for x in data), data)
    st,r=call("/api/v1/app/pda/mes/schedule/tasks?woId=9901631",token=admin)
    check("schedule wo filter ok",st==200 and len(r.get("data") or [])==2, r)
    st,r=call("/api/v1/app/pda/mes/schedule/tasks?woId=999999999",token=admin)
    check("schedule unknown wo empty list",st==200 and r.get("data")==[], (st,r))
    st,r=call("/api/v1/app/pda/mes/schedule/tasks?woId=0",token=admin)
    check("schedule woId<=0 400",st==400, (st,r))
    s4=(TODAY+datetime.timedelta(days=9)).strftime("%Y-%m-%d")
    st,r=call(f"/api/v1/app/pda/mes/schedule/tasks?startAt={s4}T00:00",token=admin)
    d=r.get("data") or []
    check("schedule startAt only +7d includes T4",st==200 and len(d)==1 and d[0].get("taskId")==T4 and d[0].get("status")=="PUBLISHED", r)
    st,r=call(f"/api/v1/app/pda/mes/schedule/tasks?endAt={TODAY.strftime('%Y-%m-%d')}T16:00",token=admin)
    d=r.get("data") or []
    check("schedule endAt only covers 7d back",st==200 and len(d)==2 and {x.get("taskId") for x in d}=={T1,T3}, r)
    st,r=call(f"/api/v1/app/pda/mes/schedule/tasks?endAt={s4}T12:00",token=admin)
    d=r.get("data") or []
    check("schedule endAt window excludes earlier tasks",st==200 and len(d)==1 and d[0].get("taskId")==T4, r)
    st,r=call(f"/api/v1/app/pda/mes/schedule/tasks?startAt={TODAY.strftime('%Y-%m-%d')}T08:00&endAt={TODAY.strftime('%Y-%m-%d')}T16:00",token=admin)
    d=r.get("data") or []
    check("schedule explicit range",st==200 and len(d)==2 and {x.get("taskId") for x in d}=={T1,T3}, r)
    bad_urls=[f"startAt={TODAY.strftime('%Y-%m-%d')}T08:00:30", f"startAt={TODAY.strftime('%Y-%m-%d')}T08:00&endAt={TODAY.strftime('%Y-%m-%d')}T08:00", f"startAt={TODAY.strftime('%Y-%m-%d')}T00:00&endAt={(TODAY+datetime.timedelta(days=32)).strftime('%Y-%m-%d')}T00:00", "startAt=bad"]
    for i,bq in enumerate(bad_urls):
        st,r=call(f"/api/v1/app/pda/mes/schedule/tasks?{bq}",token=admin)
        check(f"schedule invalid range {i+1} 400",st==400,(st,r))
finally:
    cleanup()
print(f"PHASE163 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)