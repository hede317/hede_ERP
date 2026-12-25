#!/usr/bin/env python3
"""hede_ERP Day 167 验证：角色授权用户（已分配/未分配分页筛选、单用户取消、批量取消、批量授权、幂等与校验）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
D=9901681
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
    else: F+=1; print("  FAIL ",n,str(d)[:1400])
def login(u,p="admin123"):
    st,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase168"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_user_role WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key='p168_role');")
    psql("DELETE FROM sys_user_role WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p168_%');")
    psql("DELETE FROM sys_user_post WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p168_%');")
    psql("DELETE FROM sys_user WHERE user_name LIKE 'p168_%'; DELETE FROM sys_role WHERE role_key='p168_role'; DELETE FROM sys_dept WHERE dept_id="+str(D)+";")
admin=login("admin"); cleanup()
psql(f"INSERT INTO sys_dept(dept_id,tenant_id,parent_id,ancestors,dept_name,order_num,status,del_flag) VALUES ({D},'000000',0,',0,','P168部',1,'0','0');")
users=[]; role=None
try:
    st,r=call("/api/v1/system/role","POST",{"roleName":"P168角色","roleKey":"p168_role","roleSort":9,"dataScope":"1"},admin); role=(r.get("data") or {}).get("roleId")
    for i,name in enumerate(["p168_u1","p168_u2","p168_u3"]):
        st,r=call("/api/v1/system/user","POST",{"userName":name,"nickName":"角色用户"+str(i+1),"password":"pass168","deptId":D,"email":f"{name}@test.com","phonenumber":f"1381680000{i+1}","sex":"0","status":"0"},admin)
        uid=(r.get("data") or {}).get("userId")
        if uid: users.append(uid)
    U1,U2,U3=users
    check("fixtures role + 3 users",isinstance(role,int) and len(users)==3,(role,users))
    st,r=call("/api/v1/system/role/authUser/allocatedList",token=admin); check("allocatedList missing roleId 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/authUser/allocatedList?roleId=999999999",token=admin); check("allocatedList unknown role 404",st==404,(st,r))
    st,r=call("/api/v1/system/role/authUser/unallocatedList?roleId=999999999",token=admin); check("unallocatedList unknown role 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/role/authUser/allocatedList?roleId={role}",token=admin); d=r.get("data") or {}
    check("allocatedList empty initially",st==200 and d.get("total")==0 and d.get("items")==[] and d.get("roleId")==role,r)
    st,r=call(f"/api/v1/system/role/authUser/unallocatedList?roleId={role}&pageNum=1&pageSize=5&userName=p168_",token=admin); d=r.get("data") or {}
    N0=(d.get("total") or 0)+4
    check("unallocatedList includes 3 users",st==200 and d.get("total")==3 and {x.get("userId") for x in d.get("items") or []}=={U1,U2,U3} and all(x.get("deptName")=="P168部" for x in d.get("items") or []),r)
    st,r=call(f"/api/v1/system/role/authUser/unallocatedList?roleId={role}&userName=p168_u2",token=admin); d=r.get("data") or {}
    check("unallocatedList userName filter",st==200 and d.get("total")==1 and d["items"][0].get("userId")==U2,r)
    st,r=call(f"/api/v1/system/role/authUser/unallocatedList?roleId={role}&phonenumber=13816800003",token=admin); d=r.get("data") or {}
    check("unallocatedList phonenumber filter",st==200 and d.get("total")==1 and d["items"][0].get("userId")==U3,r)
    st,r=call("/api/v1/system/role/authUser/selectAll","PUT",{"roleId":999999999,"userIds":[U1]},admin); check("selectAll unknown role 404",st==404,(st,r))
    st,r=call("/api/v1/system/role/authUser/selectAll","PUT",{"roleId":role,"userIds":[]},admin); check("selectAll empty userIds 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/authUser/selectAll","PUT",{"roleId":role,"userIds":[U1,999999999]},admin)
    check("selectAll unknown user 400 no partial insert",st==400 and psql(f"SELECT COUNT(*) FROM sys_user_role WHERE role_id={role}")=="0",(st,r))
    st,r=call("/api/v1/system/role/authUser/selectAll","PUT",{"roleId":role,"userIds":[U1,U2]},admin); d=r.get("data") or {}
    check("selectAll inserts",st==200 and d.get("inserted")==2 and psql(f"SELECT COUNT(*) FROM sys_user_role WHERE role_id={role}")=="2",r)
    st,r=call("/api/v1/system/role/authUser/selectAll","PUT",{"roleId":role,"userIds":[U1,U2]},admin); d=r.get("data") or {}
    check("selectAll idempotent inserts 0",st==200 and d.get("inserted")==0 and psql(f"SELECT COUNT(*) FROM sys_user_role WHERE role_id={role}")=="2",r)
    st,r=call(f"/api/v1/system/role/authUser/allocatedList?roleId={role}",token=admin); d=r.get("data") or {}
    check("allocatedList 2 users",st==200 and d.get("total")==2 and {x.get("userId") for x in d.get("items") or []}=={U1,U2},r)
    st,r=call(f"/api/v1/system/role/authUser/allocatedList?roleId={role}&userName=p168_u2",token=admin); d=r.get("data") or {}
    check("allocatedList keyword filter",st==200 and d.get("total")==1 and d["items"][0].get("userId")==U2,r)
    st,r=call(f"/api/v1/system/role/authUser/allocatedList?roleId={role}&pageNum=2&pageSize=1",token=admin); d=r.get("data") or {}
    check("allocatedList pagination",st==200 and d.get("total")==2 and len(d.get("items") or [])==1 and d["items"][0].get("userId")==U2,r)
    st,r=call(f"/api/v1/system/role/authUser/unallocatedList?roleId={role}&pageNum=1&pageSize=100",token=admin); d=r.get("data") or {}; uids={x.get("userId") for x in d.get("items") or []}
    check("unallocatedList now excludes U1/U2 includes U3",st==200 and d.get("total")==N0-2 and U1 not in uids and U2 not in uids and U3 in uids,r)
    st,r=call("/api/v1/system/role/authUser/cancel","PUT",{"roleId":role},admin); check("cancel missing userId 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/authUser/cancel","PUT",{"roleId":999999999,"userId":U1},admin); check("cancel unknown role 404",st==404,(st,r))
    st,r=call("/api/v1/system/role/authUser/cancel","PUT",{"roleId":role,"userId":U1},admin); d=r.get("data") or {}
    check("cancel single user",st==200 and d.get("removed")==1 and psql(f"SELECT COUNT(*) FROM sys_user_role WHERE role_id={role} AND user_id={U1}")=="0",r)
    st,r=call(f"/api/v1/system/role/authUser/allocatedList?roleId={role}",token=admin); d=r.get("data") or {}
    check("allocatedList after cancel",st==200 and d.get("total")==1 and d["items"][0].get("userId")==U2,r)
    st,r=call("/api/v1/system/role/authUser/cancel","PUT",{"roleId":role,"userId":U1},admin); d=r.get("data") or {}
    check("cancel again idempotent removed 0",st==200 and d.get("removed")==0,r)
    st,r=call("/api/v1/system/role/authUser/cancelAll","PUT",{"roleId":role,"userIds":[]},admin); check("cancelAll empty userIds 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/authUser/cancelAll","PUT",{"roleId":role,"userIds":[U2,U3]},admin); d=r.get("data") or {}
    check("cancelAll removes allocated only",st==200 and d.get("removed")==1 and psql(f"SELECT COUNT(*) FROM sys_user_role WHERE role_id={role}")=="0",r)
    st,r=call(f"/api/v1/system/role/authUser/allocatedList?roleId={role}",token=admin); d=r.get("data") or {}
    check("allocatedList empty after cancelAll",st==200 and d.get("total")==0,r)
    st,r=call(f"/api/v1/system/role/authUser/unallocatedList?roleId={role}",token=admin); d=r.get("data") or {}
    check("unallocatedList restored",st==200 and d.get("total")==N0,r)
finally:
    psql(f"DELETE FROM sys_user_role WHERE role_id={role}" if role else "SELECT 1")
    cleanup()
print(f"PHASE168 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)