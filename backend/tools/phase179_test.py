#!/usr/bin/env python3
"""hede_ERP Day 178 验证：当前用户社交绑定列表（sys_social 真实查询、租户/用户/逻辑删除隔离、camel 字段）；取消授权（软删除、归属与租户校验、重复取消 404）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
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
    else: F+=1; print("  FAIL ",n,str(d)[:1800])
def login(u,tenant="000000",p="admin123",client="phase179"):
    st,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":tenant,"username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":client})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_social WHERE auth_id LIKE 'p179_%';")
admin=login("admin"); t2=login("t2admin","100001")
cleanup()
B=int(psql("SELECT COALESCE(MAX(id),0) FROM sys_social"))+1
psql(f"""INSERT INTO sys_social(id,user_id,tenant_id,auth_id,source,access_token,expire_in,refresh_token,open_id,user_name,nick_name,email,avatar,union_id,scope,token_type,create_time,del_flag) VALUES
({B},1,'000000','p179_gh','github','at1',7200,'rt1','gh-open','ghuser','GH Nick','gh@example.com','https://avatar.test/gh.png','gh-union','user:email','bearer',now()-interval '3 day','0'),
({B+1},1,'000000','p179_wx','wechat','at2',3600,'rt2','wx-open','wxuser','WX Nick','wx@example.com','https://avatar.test/wx.png','wx-union','snsapi_login','bearer',now()-interval '2 day','0'),
({B+2},1,'000000','p179_del','github','at3',3600,NULL,'del-open','deluser','Deleted','del@example.com','','del-union','','bearer',now()-interval '1 day','2'),
({B+3},999,'000000','p179_other','github','at4',3600,NULL,'other-open','other','Other','other@example.com','','','','bearer',now(),'0'),
({B+4},1,'100001','p179_t2other','github','at5',3600,NULL,'t2other-open','t2other','T2Other','','','','','bearer',now(),'0');""")
try:
    st,r=call("/api/v1/system/social/list",token=admin); arr=r.get("data") or []
    check("social list returns current user's active bindings as array",st==200 and isinstance(arr,list) and [x.get("id") for x in arr]==[B,B+1],r)
    g=next((x for x in arr if x.get("id")==B),{})
    check("social list camel fields match VO",g.get("userId")==1 and g.get("tenantId")=="000000" and g.get("authId")=="p179_gh" and g.get("source")=="github" and g.get("accessToken")=="at1" and g.get("expireIn")==7200 and g.get("refreshToken")=="rt1" and g.get("openId")=="gh-open" and g.get("userName")=="ghuser" and g.get("nickName")=="GH Nick" and g.get("email")=="gh@example.com" and g.get("avatar")=="https://avatar.test/gh.png" and g.get("unionId")=="gh-union" and g.get("scope")=="user:email" and g.get("tokenType")=="bearer" and g.get("createTime"),g)
    st,r=call("/api/v1/system/social/list",token=t2); arr=r.get("data") or []
    check("social list tenant scoped initially empty",st==200 and arr==[],r)
    psql(f"INSERT INTO sys_social(id,user_id,tenant_id,auth_id,source,access_token,expire_in,open_id,user_name,nick_name,create_time,del_flag) VALUES ({B+5},6,'100001','p179_t2','gitee','at6',1800,'gitee-open','t2user','T2 User',now(),'0');")
    st,r=call("/api/v1/system/social/list",token=t2); arr=r.get("data") or []
    check("social list t2 sees own binding",st==200 and len(arr)==1 and arr[0].get("id")==B+5 and arr[0].get("authId")=="p179_t2" and arr[0].get("source")=="gitee" and arr[0].get("userId")==6 and arr[0].get("tenantId")=="100001",r)
    st,r=call("/api/v1/system/social/list",token=admin); arr=r.get("data") or []
    check("admin list unchanged by t2 binding",st==200 and [x.get("id") for x in arr]==[B,B+1],r)
    st,r=call("/api/v1/system/social/list"); check("social list unauthenticated rejected",st in (401,403),(st,r))
    st,r=call("/api/v1/auth/unlock/abc","DELETE",token=admin); check("unlock invalid id 404",st==404,(st,r))
    st,r=call("/api/v1/auth/unlock/999999999","DELETE",token=admin); check("unlock missing id 404",st==404,(st,r))
    st,r=call(f"/api/v1/auth/unlock/{B+3}","DELETE",token=admin); check("unlock other user's binding 404",st==404 and psql(f"SELECT del_flag FROM sys_social WHERE id={B+3}")=="0",(st,r))
    st,r=call(f"/api/v1/auth/unlock/{B+5}","DELETE",token=admin); check("unlock cross-tenant binding 404",st==404 and psql(f"SELECT del_flag FROM sys_social WHERE id={B+5}")=="0",(st,r))
    st,r=call(f"/api/v1/auth/unlock/{B}","DELETE",token=admin); d=r.get("data") or {}
    check("unlock own binding soft deletes",st==200 and d.get("unlocked") is True and str(d.get("socialId"))==str(B) and d.get("deleted")==1 and psql(f"SELECT del_flag||'|'||COALESCE(update_by::text,'') FROM sys_social WHERE id={B}")=="2|1",(st,r))
    st,r=call("/api/v1/system/social/list",token=admin); arr=r.get("data") or []
    check("unlocked binding hidden from list",st==200 and [x.get("id") for x in arr]==[B+1],r)
    st,r=call(f"/api/v1/auth/unlock/{B}","DELETE",token=admin); check("unlock already deleted binding 404",st==404,(st,r))
    st,r=call(f"/api/v1/auth/unlock/{B+1}","DELETE",token=admin); check("unlock second own binding 200",st==200 and (r.get("data") or {}).get("unlocked") is True,(st,r))
    st,r=call("/api/v1/system/social/list",token=admin); arr=r.get("data") or []
    check("admin list empty after unlocking all",st==200 and arr==[],r)
    st,r=call("/api/v1/system/social/list",token=t2); arr=r.get("data") or []
    check("t2 binding unaffected by admin unlocks",st==200 and len(arr)==1 and arr[0].get("id")==B+5,(st,r))
    st,r=call(f"/api/v1/auth/unlock/{B+5}","DELETE",token=t2); check("t2 unlock own binding 200",st==200 and (r.get("data") or {}).get("unlocked") is True,(st,r))
    st,r=call("/api/v1/system/social/list",token=t2); arr=r.get("data") or []
    check("t2 list empty after unlock",st==200 and arr==[],r)
    st,r=call(f"/api/v1/auth/unlock/{B+3}","DELETE"); check("unlock unauthenticated rejected",st in (401,403),(st,r))
finally:
    cleanup()
print(f"PHASE179 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
