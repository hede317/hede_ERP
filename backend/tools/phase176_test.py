#!/usr/bin/env python3
"""hede_ERP Day 175 验证：客户端管理真实 CRUD、必填与唯一校验、超时默认值与校验、状态切换、导出与逻辑删除。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
C1="p176_client1"; K1="p176_key1"; C2="p176_client2"; K2="p176_key2"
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
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase176"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_client WHERE client_id LIKE 'p176_%' OR client_key LIKE 'p176_%';")
admin=login("admin"); cleanup()
try:
    st,r=call("/api/v1/system/client","POST",{"clientId":"","clientKey":K1,"clientSecret":"s","grantType":"password","deviceType":"pc"},admin); check("client create missing clientId 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":"bad id!","clientKey":K1,"clientSecret":"s","grantType":"password","deviceType":"pc"},admin); check("client create invalid clientId 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":"","clientSecret":"s","grantType":"password","deviceType":"pc"},admin); check("client create missing clientKey 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":K1,"clientSecret":"","grantType":"password","deviceType":"pc"},admin); check("client create missing secret 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":K1,"clientSecret":"s","grantType":"","deviceType":"pc"},admin); check("client create missing grantType 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":K1,"clientSecret":"s","grantType":"password","deviceType":""},admin); check("client create missing deviceType 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":K1,"clientSecret":"s","grantType":"password","deviceType":"pc","status":"9"},admin); check("client create invalid status 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":K1,"clientSecret":"s","grantType":"password","deviceType":"pc","activeTimeout":0},admin); check("client create non-positive activeTimeout 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":K1,"clientSecret":"s1","grantType":"password","deviceType":"pc","appid":"wx1","appSecret":"sec1"},admin); ID1=(r.get("data") or {}).get("id")
    row=psql(f"SELECT client_id||'|'||client_key||'|'||client_secret||'|'||grant_type||'|'||device_type||'|'||active_timeout||'|'||timeout||'|'||status||'|'||del_flag||'|'||appid||'|'||app_secret FROM sys_client WHERE id={ID1}") if ID1 else ""
    check("client create row defaults",st==200 and isinstance(ID1,int) and row==f"{C1}|{K1}|s1|password|pc|1800|604800|0|0|wx1|sec1",(st,r,row))
    st,r=call("/api/v1/system/client","POST",{"clientId":C1,"clientKey":K1,"clientSecret":"s","grantType":"password","deviceType":"pc"},admin); check("client create duplicate clientId 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":"p176_c9","clientKey":K1,"clientSecret":"s","grantType":"password","deviceType":"pc"},admin); check("client create duplicate clientKey 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","POST",{"clientId":C2,"clientKey":K2,"clientSecret":"s2","grantType":"refresh_token","deviceType":"app","status":"1","activeTimeout":600,"timeout":1200},admin); ID2=(r.get("data") or {}).get("id")
    st,r=call(f"/api/v1/system/client/{ID1}",token=admin); d=r.get("data") or {}
    check("client detail camel",st==200 and d.get("clientId")==C1 and d.get("clientKey")==K1 and d.get("clientSecret")=="s1" and d.get("activeTimeout")==1800 and d.get("timeout")==604800 and d.get("appid")=="wx1" and d.get("appSecret")=="sec1",r)
    st,r=call("/api/v1/system/client/999999999",token=admin); check("client detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/client/list?clientId=p176&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("client list clientId filter paginated",st==200 and d.get("total")==2 and {x.get("id") for x in d["items"]}=={ID1,ID2},r)
    st,r=call("/api/v1/system/client/list?clientId=p176&status=1",token=admin); d=r.get("data") or {}
    check("client list status filter",st==200 and d.get("total")==1 and d["items"][0].get("id")==ID2,r)
    st,r=call("/api/v1/system/client/list?clientId=p176&deviceType=app",token=admin); d=r.get("data") or {}
    check("client list deviceType filter",st==200 and d.get("total")==1 and d["items"][0].get("id")==ID2,r)
    st,r=call("/api/v1/system/client/export?clientId=p176","POST",{},admin); d=r.get("data") or {}
    check("client export rows",st==200 and d.get("total")==2 and any(x.get("id")==ID1 for x in d.get("rows") or []),r)
    st,r=call("/api/v1/system/client","PUT",{"id":999999999,"clientSecret":"x"},admin); check("client update missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/client","PUT",{"id":ID2,"clientId":C1},admin); check("client update duplicate clientId 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","PUT",{"id":ID2,"clientKey":K1},admin); check("client update duplicate clientKey 400",st==400,(st,r))
    st,r=call("/api/v1/system/client","PUT",{"id":ID1,"clientSecret":"s1x","grantType":"authorization_code","deviceType":"h5","activeTimeout":300,"timeout":900,"status":"1","appid":"wx2","appSecret":"sec2"},admin)
    row=psql(f"SELECT client_secret||'|'||grant_type||'|'||device_type||'|'||active_timeout||'|'||timeout||'|'||status||'|'||appid||'|'||app_secret FROM sys_client WHERE id={ID1}")
    check("client update fields",st==200 and r.get("data") is None and row=="s1x|authorization_code|h5|300|900|1|wx2|sec2",(st,r,row))
    st,r=call("/api/v1/system/client/changeStatus","PUT",{"id":999999999,"status":"0"},admin); check("client changeStatus missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/client/changeStatus","PUT",{"id":ID1,"status":"9"},admin); check("client changeStatus invalid 400",st==400,(st,r))
    st,r=call("/api/v1/system/client/changeStatus","PUT",{"id":ID1,"status":"0"},admin); check("client changeStatus enable",st==200 and psql(f"SELECT status FROM sys_client WHERE id={ID1}")=="0",(st,r))
    st,r=call("/api/v1/system/client/list?clientId=p176&status=0",token=admin); d=r.get("data") or {}
    check("client list status 0 after change",st==200 and d.get("total")==1 and d["items"][0].get("id")==ID1,r)
    st,r=call(f"/api/v1/system/client/{ID1},{ID2}","DELETE",token=admin); d=r.get("data") or {}
    check("client delete batch soft",st==200 and d.get("deleted")==2 and psql(f"SELECT COUNT(*) FROM sys_client WHERE id IN ({ID1},{ID2}) AND del_flag='2' AND status='1'")=="2",(st,r,d))
    st,r=call(f"/api/v1/system/client/{ID1}",token=admin); check("deleted client detail 404",st==404,(st,r))
    st,r=call("/api/v1/system/client/list?clientId=p176",token=admin); d=r.get("data") or {}
    check("deleted clients excluded from list",st==200 and d.get("total")==0,r)
finally:
    cleanup()
print(f"PHASE176 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
