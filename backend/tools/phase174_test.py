#!/usr/bin/env python3
"""hede_ERP Day 173 验证：参数配置 CRUD/按 key 查询/按 key 更新/导出/缓存刷新；通知公告 CRUD/过滤/状态；APP 最新公告与协议同意记录。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
K1="p174_cfg.one"; K2="p174_cfg.two"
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
    else: F+=1; print("  FAIL ",n,str(d)[:1600])
def login(u,p="admin123"):
    st,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase174"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_config WHERE config_key LIKE 'p174_%';")
    psql("DELETE FROM sys_notice WHERE notice_title LIKE 'P174%';")
    psql("DELETE FROM app_user_agreement WHERE agreement_key LIKE 'p174_%';")
admin=login("admin"); cleanup()
try:
    # ---------- CONFIG ----------
    st,r=call("/api/v1/system/config","POST",{"configName":"","configKey":K1,"configValue":"v1"},admin); check("config create missing name 400",st==400,(st,r))
    st,r=call("/api/v1/system/config","POST",{"configName":"P174参数一","configKey":"bad key!","configValue":"v1"},admin); check("config create invalid key 400",st==400,(st,r))
    st,r=call("/api/v1/system/config","POST",{"configName":"P174参数一","configKey":K1,"configValue":""},admin); check("config create missing value 400",st==400,(st,r))
    st,r=call("/api/v1/system/config","POST",{"configName":"P174参数一","configKey":K1,"configValue":"v1","configType":"X"},admin); check("config create invalid type 400",st==400,(st,r))
    st,r=call("/api/v1/system/config","POST",{"configName":"P174参数一","configKey":K1,"configValue":"v1","configType":"N","remark":"c1"},admin); C1=(r.get("data") or {}).get("configId")
    row=psql(f"SELECT config_name||'|'||config_key||'|'||config_value||'|'||config_type||'|'||COALESCE(remark,'') FROM sys_config WHERE config_id={C1}") if C1 else ""
    check("config create row",st==200 and isinstance(C1,int) and row==f"P174参数一|{K1}|v1|N|c1",(st,r,row))
    st,r=call("/api/v1/system/config","POST",{"configName":"P174重复","configKey":K1,"configValue":"x"},admin); check("config create duplicate key 400",st==400,(st,r))
    st,r=call("/api/v1/system/config","POST",{"configName":"P174参数二","configKey":K2,"configValue":"v2","configType":"Y"},admin); C2=(r.get("data") or {}).get("configId")
    st,r=call(f"/api/v1/system/config/{C1}",token=admin); d=r.get("data") or {}
    check("config detail",st==200 and d.get("configKey")==K1 and d.get("configValue")=="v1" and d.get("remark")=="c1",r)
    st,r=call("/api/v1/system/config/999999999",token=admin); check("config detail missing 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/config/configKey/{K1}",token=admin); d=r.get("data") or {}
    check("config get by key",st==200 and d.get("configId")==C1 and d.get("configValue")=="v1",r)
    st,r=call("/api/v1/system/config/configKey/p174_missing",token=admin); check("config get by key missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/config/list?configKey=p174&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("config list keyword paginated",st==200 and d.get("total")==2 and {x.get("configId") for x in d["items"]}=={C1,C2},r)
    st,r=call("/api/v1/system/config/list?configType=Y&configKey=p174",token=admin); d=r.get("data") or {}
    check("config list type filter",st==200 and d.get("total")==1 and d["items"][0].get("configId")==C2,r)
    st,r=call("/api/v1/system/config/export?configKey=p174","POST",{},admin); d=r.get("data") or {}
    check("config export rows",st==200 and d.get("total")==2 and any(x.get("configId")==C1 for x in d.get("rows") or []),r)
    st,r=call("/api/v1/system/config","PUT",{"configId":999999999,"configValue":"x"},admin); check("config update missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/config","PUT",{"configId":C1,"configKey":K2},admin); check("config update duplicate key 400",st==400,(st,r))
    st,r=call("/api/v1/system/config","PUT",{"configId":C1,"configName":"P174参数一改","configValue":"v1x","configType":"Y","remark":"c1x"},admin)
    row=psql(f"SELECT config_name||'|'||config_value||'|'||config_type||'|'||remark FROM sys_config WHERE config_id={C1}")
    check("config update fields",st==200 and r.get("data") is None and row=="P174参数一改|v1x|Y|c1x",(st,r,row))
    st,r=call("/api/v1/system/config/updateByKey","PUT",{"configKey":"p174_missing","configValue":"x"},admin); check("config updateByKey missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/config/updateByKey","PUT",{"configKey":K1,"configValue":""},admin); check("config updateByKey empty value 400",st==400,(st,r))
    st,r=call("/api/v1/system/config/updateByKey","PUT",{"configKey":K1,"configValue":"v1bykey"},admin)
    check("config updateByKey updates row",st==200 and r.get("data") is None and psql(f"SELECT config_value FROM sys_config WHERE config_id={C1}")=="v1bykey",(st,r))
    st,r=call(f"/api/v1/system/config/configKey/{K1}",token=admin); check("config get by key after updateByKey",st==200 and (r.get("data") or {}).get("configValue")=="v1bykey",r)
    st,r=call("/api/v1/system/config/refreshCache","DELETE",token=admin); check("config refreshCache",st==200 and (r.get("data") or {}).get("refreshed") is True,(st,r))
    st,r=call(f"/api/v1/system/config/{C2}","DELETE",token=admin); check("config delete single",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT COUNT(*) FROM sys_config WHERE config_id={C2}")=="0",(st,r))
    st,r=call(f"/api/v1/system/config/{C1}","DELETE",token=admin); check("config delete last",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call(f"/api/v1/system/config/{C1}",token=admin); check("deleted config detail 404",st==404,(st,r))
    # ---------- NOTICE ----------
    st,r=call("/api/v1/system/notice","POST",{"noticeTitle":"","noticeType":"1"},admin); check("notice create missing title 400",st==400,(st,r))
    st,r=call("/api/v1/system/notice","POST",{"noticeTitle":"P174公告一","noticeType":""},admin); check("notice create missing type 400",st==400,(st,r))
    st,r=call("/api/v1/system/notice","POST",{"noticeTitle":"P174公告一","noticeType":"1","status":"9"},admin); check("notice create invalid status 400",st==400,(st,r))
    st,r=call("/api/v1/system/notice","POST",{"noticeTitle":"P174公告一","noticeType":"1","noticeContent":"中文内容ABC","status":"0","remark":"n1"},admin); N1=(r.get("data") or {}).get("noticeId")
    row=psql(f"SELECT notice_title||'|'||notice_type||'|'||convert_from(notice_content,'UTF8')||'|'||status||'|'||remark FROM sys_notice WHERE notice_id={N1}") if N1 else ""
    check("notice create row with bytea content",st==200 and isinstance(N1,int) and row=="P174公告一|1|中文内容ABC|0|n1",(st,r,row))
    st,r=call("/api/v1/system/notice","POST",{"noticeTitle":"P174公告二","noticeType":"2","noticeContent":"第二篇","status":"1"},admin); N2=(r.get("data") or {}).get("noticeId")
    st,r=call(f"/api/v1/system/notice/{N1}",token=admin); d=r.get("data") or {}
    check("notice detail content decoded",st==200 and d.get("noticeTitle")=="P174公告一" and d.get("noticeContent")=="中文内容ABC" and d.get("status")=="0" and d.get("noticeType")=="1",r)
    st,r=call("/api/v1/system/notice/999999999",token=admin); check("notice detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/notice/list?noticeTitle=P174&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("notice list keyword paginated desc",st==200 and d.get("total")==2 and [x.get("noticeId") for x in d["items"]]==[N2,N1],r)
    st,r=call("/api/v1/system/notice/list?noticeTitle=P174&status=0",token=admin); d=r.get("data") or {}
    check("notice list status filter",st==200 and d.get("total")==1 and d["items"][0].get("noticeId")==N1,r)
    st,r=call("/api/v1/system/notice/list?noticeTitle=P174&noticeType=2",token=admin); d=r.get("data") or {}
    check("notice list type filter",st==200 and d.get("total")==1 and d["items"][0].get("noticeId")==N2,r)
    st,r=call("/api/v1/app/notice/latest",token=admin); d=r.get("data") or {}
    check("app latest notice returns active N1",st==200 and d.get("noticeId")==N1 and d.get("noticeContent")=="中文内容ABC",r)
    st,r=call("/api/v1/system/notice","PUT",{"noticeId":N1,"noticeTitle":"P174公告一改","noticeContent":"内容改XYZ"},admin)
    row=psql(f"SELECT notice_title||'|'||convert_from(notice_content,'UTF8')||'|'||status FROM sys_notice WHERE notice_id={N1}")
    check("notice update partial keeps status",st==200 and r.get("data") is None and row=="P174公告一改|内容改XYZ|0",(st,r,row))
    st,r=call("/api/v1/app/notice/latest",token=admin); d=r.get("data") or {}
    check("app latest reflects updated content",st==200 and d.get("noticeTitle")=="P174公告一改" and d.get("noticeContent")=="内容改XYZ",r)
    st,r=call("/api/v1/system/notice","PUT",{"noticeId":N1,"status":"1"},admin); check("notice update status close",st==200 and psql(f"SELECT status FROM sys_notice WHERE notice_id={N1}")=="1",(st,r))
    st,r=call("/api/v1/app/notice/latest",token=admin); check("app latest null when no active notice",st==200 and r.get("data") is None,r)
    st,r=call("/api/v1/system/notice","PUT",{"noticeId":999999999,"noticeTitle":"x"},admin); check("notice update missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/notice","POST",{"noticeTitle":"P174公告三","noticeType":"1","noticeContent":"最新公告","status":"0"},admin); N3=(r.get("data") or {}).get("noticeId")
    st,r=call("/api/v1/app/notice/latest",token=admin); d=r.get("data") or {}
    check("app latest returns newest active N3",st==200 and d.get("noticeId")==N3 and d.get("noticeContent")=="最新公告",r)
    st,r=call(f"/api/v1/system/notice/{N2},{N3}","DELETE",token=admin); d=r.get("data") or {}
    check("notice delete batch",st==200 and d.get("deleted")==2 and psql(f"SELECT COUNT(*) FROM sys_notice WHERE notice_id IN ({N2},{N3})")=="0",(st,r))
    st,r=call(f"/api/v1/system/notice/{N1}","DELETE",token=admin); check("notice delete last",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call(f"/api/v1/system/notice/{N1}",token=admin); check("deleted notice detail 404",st==404,(st,r))
    # ---------- APP AGREEMENT ----------
    st,r=call("/api/v1/app/agreement/agree","POST",{"agreementKey":"p174_term","agreementVersion":"v1"},admin); check("app agreement agree v1",st==200,(st,r))
    st,r=call("/api/v1/app/agreement/agreed?agreementKey=p174_term",token=admin); arr=r.get("data") or []
    check("app agreed returns v1 camel",st==200 and len(arr)==1 and arr[0].get("agreementKey")=="p174_term" and arr[0].get("agreementVersion")=="v1" and "agreeTime" in arr[0],r)
    st,r=call("/api/v1/app/agreement/agree","POST",{"agreementKey":"p174_term","agreementVersion":"v2"},admin); check("app agreement agree v2",st==200,(st,r))
    st,r=call("/api/v1/app/agreement/agreed?agreementKey=p174_term",token=admin); arr=r.get("data") or []
    check("app agreed updated v2 single record",st==200 and len(arr)==1 and arr[0].get("agreementVersion")=="v2",r)
    st,r=call("/api/v1/app/agreement/agreed?agreementKey=p174_other",token=admin); arr=r.get("data") or []
    check("app agreed filters by key",st==200 and arr==[],r)
    st,r=call("/api/v1/app/agreement/agreed",token=admin); arr=r.get("data") or []
    check("app agreed all includes p174_term",st==200 and any(x.get("agreementKey")=="p174_term" for x in arr),r)
finally:
    cleanup()
print(f"PHASE174 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
