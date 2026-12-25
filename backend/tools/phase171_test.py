#!/usr/bin/env python3
"""hede_ERP Day 170 验证：部门管理（列表/详情/新增修改防环与祖先传播/选项/移动影响/删除保护与逻辑删除）。"""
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
    else: F+=1; print("  FAIL ",n,str(d)[:1600])
def login(u,p="admin123"):
    st,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase171"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_role_dept WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key='p171_role');")
    psql("DELETE FROM sys_role WHERE role_key='p171_role';")
    psql("DELETE FROM sys_user_role WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p171_%');")
    psql("DELETE FROM sys_user WHERE user_name LIKE 'p171_%';")
    psql("UPDATE sys_dept SET del_flag='2' WHERE dept_name LIKE 'P171%';")
    psql("DELETE FROM sys_dept WHERE dept_name LIKE 'P171%';")
admin=login("admin"); cleanup()
try:
    base={"deptName":"P171总部","parentId":0,"orderNum":1,"leader":1,"phone":"13817100001","email":"p171@test.com","status":"0","deptCode":"p171_root","remark":"root"}
    st,r=call("/api/v1/system/dept","POST",{**base,"deptName":""},admin); check("create missing deptName 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","POST",{**base,"status":"9"},admin); check("create invalid status 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","POST",{**base,"email":"bad"},admin); check("create bad email 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","POST",{**base,"parentId":999999999},admin); check("create unknown parent 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","POST",base,admin); d=r.get("data") or {}; P_ID=d.get("deptId")
    row=psql(f"SELECT ancestors||'|'||dept_name||'|'||COALESCE(leader::text,'')||'|'||dept_code||'|'||order_num FROM sys_dept WHERE dept_id={P_ID}") if P_ID else ""
    check("create root dept ancestors=0",st==200 and isinstance(P_ID,int) and d.get("ancestors")=="0" and row=="0|P171总部|1|p171_root|1",(st,r,row))
    st,r=call("/api/v1/system/dept","POST",{**base,"orderNum":2},admin); check("create sibling duplicate name 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","POST",{**base,"deptName":"P171编码重复","deptCode":"p171_root"},admin); check("create duplicate deptCode 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","POST",{"deptName":"P171一部","parentId":P_ID,"orderNum":1,"deptCode":"p171_c1","status":"0"},admin); C1=(r.get("data") or {}).get("deptId"); anc1=(r.get("data") or {}).get("ancestors")
    st,r=call("/api/v1/system/dept","POST",{"deptName":"P171二部","parentId":P_ID,"orderNum":2,"deptCode":"p171_c2","status":"0"},admin); C2=(r.get("data") or {}).get("deptId")
    st,r=call("/api/v1/system/dept","POST",{"deptName":"P171一组","parentId":C1,"orderNum":1,"deptCode":"p171_gc","status":"0"},admin); GC=(r.get("data") or {}).get("deptId"); anc_gc=(r.get("data") or {}).get("ancestors")
    check("create child/grandchild ancestors chain",isinstance(C1,int) and anc1==f"0,{P_ID}" and isinstance(GC,int) and anc_gc==f"0,{P_ID},{C1}",(anc1,anc_gc))
    st,r=call(f"/api/v1/system/dept/{P_ID}",token=admin); d=r.get("data") or {}
    check("dept detail camel root parentName null",st==200 and d.get("deptName")=="P171总部" and d.get("parentName") is None and d.get("deptCode")=="p171_root",r)
    st,r=call(f"/api/v1/system/dept/{C1}",token=admin); d=r.get("data") or {}
    check("dept detail child parentName",st==200 and d.get("parentName")=="P171总部" and d.get("ancestors")==f"0,{P_ID}",r)
    st,r=call("/api/v1/system/dept/999999999",token=admin); check("dept detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/dept/list?deptName=P171",token=admin); arr=r.get("data") or []
    check("dept list flat camel filter",st==200 and {x.get("deptId") for x in arr}=={P_ID,C1,C2,GC} and all("deptName" in x for x in arr),r)
    st,r=call("/api/v1/system/dept/optionselect",token=admin); arr=r.get("data") or []
    check("dept optionselect includes created",st==200 and any(x.get("deptId")==C1 and x.get("deptName")=="P171一部" for x in arr),r)
    st,r=call("/api/v1/system/dept/parent-options",token=admin); d=r.get("data") or {}
    check("dept parent-options wrapper",st==200 and d.get("total",0)>=4 and any(x.get("deptId")==P_ID for x in d.get("items") or []),r)
    st,r=call(f"/api/v1/system/dept/{P_ID}/move-impact",token=admin); d=r.get("data") or {}
    check("move-impact counts",st==200 and d.get("deptId")==P_ID and d.get("descendantCount")==3 and d.get("childrenCount")==3 and d.get("userCount")==0 and d.get("canMove") is True,r)
    st,r=call("/api/v1/system/dept/999999999/move-impact",token=admin); check("move-impact missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/dept","PUT",{"deptId":C1,"parentId":C1},admin); check("update parent self 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","PUT",{"deptId":P_ID,"parentId":GC},admin); check("update parent to descendant 400",st==400,(st,r))
    st,r=call("/api/v1/system/dept","PUT",{"deptId":C1,"deptName":"P171一部改","email":"c1@test.com","leader":2,"status":"1","orderNum":5},admin)
    row=psql(f"SELECT dept_name||'|'||email||'|'||leader||'|'||status||'|'||order_num FROM sys_dept WHERE dept_id={C1}")
    check("update dept fields",st==200 and r.get("data") is None and row=="P171一部改|c1@test.com|2|1|5",(st,r,row))
    st,r=call("/api/v1/system/dept","POST",{"deptName":"P171新根","parentId":0,"status":"0"},admin); Q=(r.get("data") or {}).get("deptId")
    st,r=call("/api/v1/system/dept","PUT",{"deptId":C1,"parentId":Q,"status":"0"},admin)
    a1=psql(f"SELECT ancestors FROM sys_dept WHERE dept_id={C1}"); agc=psql(f"SELECT ancestors FROM sys_dept WHERE dept_id={GC}")
    check("move dept updates own+descendant ancestors",st==200 and a1==f"0,{Q}" and agc==f"0,{Q},{C1}",(st,r,a1,agc))
    st,r=call("/api/v1/system/dept","PUT",{"deptId":C2,"deptName":"P171二部改"},admin); check("update dept without move",st==200 and psql(f"SELECT dept_name FROM sys_dept WHERE dept_id={C2}")=="P171二部改",(st,r))
    st,r=call("/api/v1/system/user","POST",{"userName":"p171_u1","nickName":"部门用户","password":"pass171","deptId":GC},admin); U=(r.get("data") or {}).get("userId")
    st,r=call("/api/v1/system/role","POST",{"roleName":"P171角色","roleKey":"p171_role","deptIds":[C2]},admin); R=(r.get("data") or {}).get("roleId")
    st,r=call(f"/api/v1/system/dept/{GC}","DELETE",token=admin); check("delete dept with user 400",st==400 and "用户" in (r.get("error") or ""),(st,r))
    st,r=call(f"/api/v1/system/dept/{C1}","DELETE",token=admin); check("delete dept with child 400",st==400 and "下级" in (r.get("error") or ""),(st,r))
    st,r=call(f"/api/v1/system/dept/{C2}","DELETE",token=admin); check("delete role-assigned dept 400",st==400 and "角色" in (r.get("error") or ""),(st,r))
    st,r=call(f"/api/v1/system/dept/{Q}/move-impact",token=admin); d=r.get("data") or {}
    check("move-impact after move sees descendants/users",st==200 and d.get("descendantCount")==2 and d.get("userCount")==1 and d.get("roleCount")==0,r)
    st,r=call(f"/api/v1/system/dept/{P_ID}/move-impact",token=admin); d=r.get("data") or {}
    check("move-impact counts role assignment on child",st==200 and d.get("descendantCount")==1 and d.get("roleCount")==1,r)
    call(f"/api/v1/system/role/{R}","DELETE",token=admin)
    st,r=call(f"/api/v1/system/user/{U}","DELETE",token=admin)
    st,r=call(f"/api/v1/system/dept/{GC}","DELETE",token=admin); check("delete dept after user removed",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT del_flag FROM sys_dept WHERE dept_id={GC}")=="2",(st,r))
    st,r=call(f"/api/v1/system/dept/{C1}","DELETE",token=admin); check("delete parent dept after child removed",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call(f"/api/v1/system/dept/{Q}","DELETE",token=admin); check("delete new root empty",st==200,(st,r))
    st,r=call(f"/api/v1/system/dept/{C2}","DELETE",token=admin); check("delete C2 after role removed",st==200,(st,r))
    st,r=call(f"/api/v1/system/dept/{P_ID}","DELETE",token=admin); check("delete old root empty",st==200,(st,r))
    st,r=call(f"/api/v1/system/dept/{P_ID}",token=admin); check("deleted dept detail 404",st==404,(st,r))
finally:
    cleanup()
print(f"PHASE171 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
