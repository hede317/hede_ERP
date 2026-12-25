#!/usr/bin/env python3
"""hede_ERP Day 177 验证：在线用户真实会话列表/筛选/分页/强制下线/租户隔离；操作日志与登录日志真实查询（多条件/日期/分页）、导出、按ID删除、清空（含备份恢复验证）。"""
import base64, json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
def psql(sql):
    b="/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    return subprocess.run([b,DB,"-At","-q","-c",sql],capture_output=True,text=True,timeout=60).stdout.strip()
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
    else: F+=1; print("  FAIL ",n,str(d)[:1800])
def login(u,tenant="000000",p="admin123",client="phase178"):
    st,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":tenant,"username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":client})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def jti_of(token):
    seg=token.split(".")[1]; seg+="="*(-len(seg)%4)
    return json.loads(base64.urlsafe_b64decode(seg).decode()).get("jti")
def restore_backups():
    for tbl,bk in (("sys_logininfor","p177_bk_login"),("sys_oper_log","p177_bk_oper")):
        if psql(f"SELECT to_regclass('public.{bk}') IS NOT NULL")=="t":
            try:
                psql(f"INSERT INTO {tbl} SELECT * FROM {bk} ON CONFLICT DO NOTHING;")
            finally:
                psql(f"DROP TABLE IF EXISTS {bk};")
def cleanup_fixtures():
    restore_backups()
    psql("DELETE FROM sys_oper_log WHERE tenant_id='000000' AND (title LIKE 'P177_OP_%' OR oper_name='p177_tester');")
    psql("DELETE FROM sys_logininfor WHERE tenant_id='000000' AND user_name='p177_login';")
admin=login("admin"); t2=login("t2admin","100001")
cleanup_fixtures()
BASE_OP=int(psql("SELECT COALESCE(MAX(oper_id),0) FROM sys_oper_log")); BASE_LI=int(psql("SELECT COALESCE(MAX(info_id),0) FROM sys_logininfor"))
psql(f"""INSERT INTO sys_oper_log(oper_id,tenant_id,title,business_type,method,request_method,operator_type,oper_name,dept_name,oper_url,oper_ip,oper_location,oper_param,json_result,status,error_msg,oper_time,cost_time) VALUES
({BASE_OP+1},'000000','P177_OP_1',1,'p177.m1','GET',1,'p177_tester','测试部','/p177/1','10.9.9.1','内网','a=1','{{}}',0,'',now()-interval '3 hour',12),
({BASE_OP+2},'000000','P177_OP_2',2,'p177.m2','POST',1,'p177_tester','测试部','/p177/2','10.9.9.2','内网','b=2','{{}}',1,'P177 err',now()-interval '2 hour',34),
({BASE_OP+3},'000000','P177_OP_3',2,'p177.m3','DELETE',1,'p177_tester','测试部','/p177/3','10.9.9.3','内网','c=3','{{}}',1,'P177 err2',now()-interval '1 hour',56);""")
psql(f"""INSERT INTO sys_logininfor(info_id,tenant_id,user_name,client_key,device_type,ipaddr,login_location,browser,os,status,msg,login_time) VALUES
({BASE_LI+1},'000000','p177_login','ck1','PC','10.8.8.1','内网','Chrome','macOS','0','P177 fixture success',now()-interval '2 hour'),
({BASE_LI+2},'000000','p177_login','ck2','PC','10.8.8.2','内网','Chrome','macOS','1','P177 fixture fail',now()-interval '1 hour');""")
try:
    # ---------- ONLINE ----------
    adm2=login("admin",client="phase178-b"); jti2=jti_of(adm2)
    st,r=call("/api/v1/monitor/online/list?pageNum=1&pageSize=50",token=admin); d=r.get("data") or {}; items=d.get("items") or []
    me=next((x for x in items if x.get("tokenId")==jti2), None)
    check("online list returns real sessions camel fields",st==200 and d.get("total",0)>=2 and me and me.get("userName")=="admin" and me.get("tenantId")=="000000" and me.get("ipaddr") and me.get("loginTime") and me.get("lastAccessTime") and me.get("expireTime"),r)
    check("online list tenant scoped",all(x.get("tenantId")=="000000" for x in items),items[:2])
    st,r=call("/api/v1/monitor/online/list?userName=admin&pageSize=50",token=admin); d=r.get("data") or {}
    check("online list filter userName",st==200 and d.get("total",0)>=2 and all(x.get("userName")=="admin" for x in d["items"]),r)
    st,r=call("/api/v1/monitor/online/list?userName=p177_no_such_user",token=admin); d=r.get("data") or {}
    check("online list filter no match",st==200 and d.get("total")==0 and d.get("items")==[],r)
    st,r=call("/api/v1/monitor/online/list?pageNum=1&pageSize=1",token=admin); d=r.get("data") or {}
    check("online list pagination",st==200 and len(d.get("items") or [])==1 and d.get("total",0)>=2 and d.get("pageSize")==1,r)
    st,r=call("/api/v1/monitor/online/list?pageSize=50",token=t2); d=r.get("data") or {}; t2items=d.get("items") or []
    t2me=next((x for x in t2items if x.get("userName")=="t2admin"), None)
    check("online list tenant 100001 isolated",st==200 and len(t2items)>=1 and all(x.get("tenantId")=="100001" for x in t2items) and t2me and t2me.get("tokenId"),r)
    st,r=call(f"/api/v1/monitor/online/{t2me.get('tokenId') if t2me else 'x'}","DELETE",token=admin); check("online kick cross-tenant 404",st==404,(st,r))
    st,r=call("/api/v1/monitor/online/p177-no-such-jti","DELETE",token=admin); check("online kick missing 404",st==404,(st,r))
    st,r=call(f"/api/v1/monitor/online/{jti2}","DELETE",token=admin); check("online kick session 200",st==200 and (r.get("data") or {}).get("deleted")==1 and (r.get("data") or {}).get("tokenId")==jti2,(st,r))
    st,r=call("/api/v1/system/user/getInfo",token=adm2); check("kicked token rejected",st in (401,403),(st,r))
    st,r=call("/api/v1/monitor/online/list?userName=admin&pageSize=50",token=admin); d=r.get("data") or {}
    check("kicked session removed from online list",all(x.get("tokenId")!=jti2 for x in d.get("items") or []),r)
    adm3=login("admin",client="phase178-c"); jti3=jti_of(adm3)
    st,r=call(f"/api/v1/monitor/online/myself/{jti3}","DELETE",token=admin); check("online myself kick 200",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call("/api/v1/system/user/getInfo",token=adm3); check("myself kicked token rejected",st in (401,403),(st,r))
    # ---------- OPERLOG ----------
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}; its=d.get("items") or []
    it0=its[0] if its else {}
    check("operlog list real rows camel fields",st==200 and d.get("total")==3 and len(its)==3 and it0.get("operId")==BASE_OP+3 and it0.get("title")=="P177_OP_3" and it0.get("operName")=="p177_tester" and it0.get("businessType")==2 and it0.get("status")==1 and it0.get("costTime")==56 and it0.get("requestMethod")=="DELETE" and it0.get("operIp")=="10.9.9.3" and it0.get("operTime"),r)
    st,r=call("/api/v1/monitor/operlog/list?operName=p177_tester",token=admin); d=r.get("data") or {}; check("operlog filter operName",st==200 and d.get("total")==3,r)
    st,r=call("/api/v1/monitor/operlog/list?operIp=10.9.9",token=admin); d=r.get("data") or {}; check("operlog filter operIp",st==200 and d.get("total")==3,r)
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP&status=1",token=admin); d=r.get("data") or {}; check("operlog filter status",st==200 and d.get("total")==2 and all(x.get("status")==1 for x in d["items"]),r)
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP&businessType=1",token=admin); d=r.get("data") or {}; check("operlog filter businessType",st==200 and d.get("total")==1 and d["items"][0].get("operId")==BASE_OP+1,r)
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP&beginTime=2000-01-01&endTime=2099-12-31",token=admin); d=r.get("data") or {}; check("operlog date range",st==200 and d.get("total")==3,r)
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP&beginTime=2099-01-01",token=admin); d=r.get("data") or {}; check("operlog future date empty",st==200 and d.get("total")==0,r)
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP&params%5BbeginTime%5D=2000-01-01&params%5BendTime%5D=2099-12-31",token=admin); d=r.get("data") or {}; check("operlog params[beginTime] range",st==200 and d.get("total")==3,r)
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP&pageNum=2&pageSize=1",token=admin); d=r.get("data") or {}; check("operlog pagination",st==200 and d.get("total")==3 and len(d.get("items") or [])==1 and d["items"][0].get("operId")==BASE_OP+2,r)
    st,r=call("/api/v1/monitor/operlog/list?businessType=abc",token=admin); check("operlog invalid businessType 400",st==400,(st,r))
    st,r=call("/api/v1/monitor/operlog/list?beginTime=notadate",token=admin); check("operlog invalid date 400",st==400,(st,r))
    st,r=call("/api/v1/monitor/operlog/export","POST",{"title":"P177_OP"},admin); d=r.get("data") or {}
    check("operlog export body filter",st==200 and d.get("fileName")=="operlog_export.json" and d.get("total")==3 and len(d.get("rows") or [])==3 and "operId" in (d.get("columns") or []),r)
    st,r=call("/api/v1/monitor/operlog/export?operName=p177_tester&status=1","POST",{},admin); d=r.get("data") or {}
    check("operlog export query filter",st==200 and d.get("total")==2 and all(x.get("status")==1 for x in d["rows"]),r)
    st,r=call(f"/api/v1/monitor/operlog/{BASE_OP+1}","DELETE",token=admin); check("operlog delete single",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP",token=admin); d=r.get("data") or {}; check("operlog deleted row removed",st==200 and d.get("total")==2,r)
    st,r=call(f"/api/v1/monitor/operlog/{BASE_OP+2},{BASE_OP+3}","DELETE",token=admin); check("operlog delete multi",st==200 and (r.get("data") or {}).get("deleted")==2,(st,r))
    st,r=call("/api/v1/monitor/operlog/list?title=P177_OP",token=admin); d=r.get("data") or {}; check("operlog list empty after delete",st==200 and d.get("total")==0,r)
    # ---------- LOGININFOR ----------
    st,r=call("/api/v1/monitor/logininfor/list?userName=p177_login&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}; its=d.get("items") or []; it0=its[0] if its else {}
    check("logininfor list real rows camel fields",st==200 and d.get("total")==2 and len(its)==2 and it0.get("infoId")==BASE_LI+2 and it0.get("userName")=="p177_login" and it0.get("ipaddr")=="10.8.8.2" and it0.get("status")=="1" and it0.get("msg")=="P177 fixture fail" and it0.get("loginTime") and it0.get("browser")=="Chrome" and it0.get("clientKey")=="ck2",r)
    st,r=call("/api/v1/monitor/logininfor/list?ipaddr=10.8.8",token=admin); d=r.get("data") or {}; check("logininfor filter ipaddr",st==200 and d.get("total")==2,r)
    st,r=call("/api/v1/monitor/logininfor/list?userName=p177_login&status=1",token=admin); d=r.get("data") or {}; check("logininfor filter status",st==200 and d.get("total")==1 and d["items"][0].get("infoId")==BASE_LI+2,r)
    st,r=call("/api/v1/monitor/logininfor/list?status=9",token=admin); check("logininfor invalid status 400",st==400,(st,r))
    st,r=call("/api/v1/monitor/logininfor/list?userName=p177_login&beginTime=2000-01-01&endTime=2099-12-31",token=admin); d=r.get("data") or {}; check("logininfor date range",st==200 and d.get("total")==2,r)
    st,r=call("/api/v1/monitor/logininfor/list?userName=p177_login&beginTime=2099-01-01",token=admin); d=r.get("data") or {}; check("logininfor future date empty",st==200 and d.get("total")==0,r)
    st,r=call("/api/v1/monitor/logininfor/list?userName=p177_login&pageNum=2&pageSize=1",token=admin); d=r.get("data") or {}; check("logininfor pagination",st==200 and d.get("total")==2 and len(d.get("items") or [])==1 and d["items"][0].get("infoId")==BASE_LI+1,r)
    st,r=call("/api/v1/monitor/logininfor/export","POST",{"userName":"p177_login"},admin); d=r.get("data") or {}
    check("logininfor export body filter",st==200 and d.get("fileName")=="logininfor_export.json" and d.get("total")==2 and len(d.get("rows") or [])==2 and "infoId" in (d.get("columns") or []),r)
    st,r=call("/api/v1/monitor/logininfor/export?userName=p177_login&status=0","POST",{},admin); d=r.get("data") or {}
    check("logininfor export query filter",st==200 and d.get("total")==1 and d["rows"][0].get("infoId")==BASE_LI+1,r)
    st,r=call("/api/v1/monitor/logininfor/list?userName=admin&pageNum=1&pageSize=1",token=admin); d=r.get("data") or {}; it0=(d.get("items") or [{}])[0]
    check("logininfor records latest admin login",st==200 and d.get("total",0)>=1 and it0.get("userName")=="admin" and it0.get("status")=="0" and it0.get("infoId"),r)
    st,r=call(f"/api/v1/monitor/logininfor/{BASE_LI+1}","DELETE",token=admin); check("logininfor delete single",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call("/api/v1/monitor/logininfor/list?userName=p177_login",token=admin); d=r.get("data") or {}; check("logininfor deleted row removed",st==200 and d.get("total")==1,r)
    st,r=call(f"/api/v1/monitor/logininfor/{BASE_LI+2}","DELETE",token=admin); check("logininfor delete last",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call("/api/v1/monitor/logininfor/list?userName=p177_login",token=admin); d=r.get("data") or {}; check("logininfor list empty after delete",st==200 and d.get("total")==0,r)
    # ---------- CLEAN (backup + restore on tenant 100001) ----------
    pre_li=int(psql("SELECT COUNT(*) FROM sys_logininfor WHERE tenant_id='100001'")); pre_op=int(psql("SELECT COUNT(*) FROM sys_oper_log WHERE tenant_id='100001'"))
    psql("DROP TABLE IF EXISTS p177_bk_login; CREATE TABLE p177_bk_login AS SELECT * FROM sys_logininfor WHERE tenant_id='100001';")
    psql("DROP TABLE IF EXISTS p177_bk_oper; CREATE TABLE p177_bk_oper AS SELECT * FROM sys_oper_log WHERE tenant_id='100001';")
    admin_li_pre=int(psql("SELECT COUNT(*) FROM sys_logininfor WHERE tenant_id='000000'"))
    admin_op_pre=int(psql("SELECT COUNT(*) FROM sys_oper_log WHERE tenant_id='000000'"))
    st,r=call("/api/v1/monitor/logininfor/clean","DELETE",token=t2); d=r.get("data") or {}
    check("logininfor clean tenant scoped deleted count",st==200 and d.get("deleted")==pre_li,(st,r,pre_li))
    st,r=call("/api/v1/monitor/logininfor/list?pageSize=1",token=t2); d=r.get("data") or {}
    check("logininfor clean empties own tenant",st==200 and d.get("total")==0,r)
    st,r=call("/api/v1/monitor/logininfor/list?pageSize=1",token=admin); d=r.get("data") or {}
    check("logininfor clean keeps other tenant",st==200 and d.get("total",0)>=admin_li_pre,r)
    st,r=call("/api/v1/monitor/operlog/clean","DELETE",token=t2); d=r.get("data") or {}
    check("operlog clean tenant scoped",st==200 and d.get("deleted",0)>=pre_op,(st,r,pre_op))
    st,r=call("/api/v1/monitor/operlog/list?pageSize=5",token=t2); d=r.get("data") or {}
    check("operlog clean clears prior own rows",st==200 and d.get("total",99)<=1,r)
    st,r=call("/api/v1/monitor/operlog/list?pageSize=1",token=admin); d=r.get("data") or {}
    check("operlog clean keeps other tenant",st==200 and d.get("total",0)>=admin_op_pre,r)
    restore_backups()
    post_li=int(psql("SELECT COUNT(*) FROM sys_logininfor WHERE tenant_id='100001'")); post_op=int(psql("SELECT COUNT(*) FROM sys_oper_log WHERE tenant_id='100001'"))
    check("backup restored tenant 100001 logs",post_li>=pre_li and post_op>=pre_op,(pre_li,post_li,pre_op,post_op))
finally:
    cleanup_fixtures()
print(f"PHASE178 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
