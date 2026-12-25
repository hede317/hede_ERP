#!/usr/bin/env python3
"""hede_ERP Day 166 验证：角色核心、菜单树与数据范围（CRUD/校验/启停用/菜单授权/部门树/数据范围/导出/删除保护）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
D1=9901671; D2=9901672; M1=9901671; M2=9901672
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
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase167"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_role_menu WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key LIKE 'p167_%' OR role_name LIKE 'P167%');")
    psql("DELETE FROM sys_role_dept WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key LIKE 'p167_%' OR role_name LIKE 'P167%');")
    psql("DELETE FROM sys_user_role WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key LIKE 'p167_%' OR role_name LIKE 'P167%');")
    psql("DELETE FROM sys_role WHERE role_key LIKE 'p167_%' OR role_name LIKE 'P167%';")
    psql(f"DELETE FROM sys_menu WHERE menu_id IN ({M1},{M2}); DELETE FROM sys_dept WHERE dept_id IN ({D1},{D2});")
admin=login("admin"); cleanup()
psql(f"INSERT INTO sys_dept(dept_id,tenant_id,parent_id,ancestors,dept_name,order_num,status,del_flag) VALUES ({D1},'000000',0,',0,','P167总部',1,'0','0'),({D2},'000000',{D1},',0,{D1},','P167子部',1,'0','0');")
psql(f"INSERT INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,menu_type,visible,status,perms,icon,is_frame,is_cache) VALUES ({M1},'P167目录',0,1,'/p167','','M','0','0','','#',1,0),({M2},'P167菜单',{M1},1,'index','p167/index','C','0','0','p167:test:list','#',1,0);")
roles=[]
try:
    base={"roleName":"P167角色甲","roleKey":"p167_alpha","roleSort":3,"dataScope":"2","status":"0","remark":"r1","menuIds":[M1,M2],"deptIds":[D1]}
    st,r=call("/api/v1/system/role","POST",{**base,"roleName":""},admin); check("create missing roleName 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","POST",{**base,"roleKey":"bad key!"},admin); check("create invalid roleKey 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","POST",{**base,"dataScope":"9"},admin); check("create invalid dataScope 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","POST",{**base,"menuIds":[999999999]},admin); check("create unknown menu 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","POST",{**base,"deptIds":[999999999]},admin); check("create unknown dept 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","POST",base,admin); R1=(r.get("data") or {}).get("roleId")
    if R1: roles.append(R1)
    row=psql(f"SELECT role_name||'|'||role_key||'|'||role_sort||'|'||data_scope||'|'||status FROM sys_role WHERE role_id={R1}") if R1 else ""
    ms=psql(f"SELECT string_agg(menu_id::text,',' ORDER BY menu_id) FROM sys_role_menu WHERE role_id={R1}") if R1 else ""
    ds=psql(f"SELECT string_agg(dept_id::text,',' ORDER BY dept_id) FROM sys_role_dept WHERE role_id={R1}") if R1 else ""
    check("create role + relations",st==200 and isinstance(R1,int) and row=="P167角色甲|p167_alpha|3|2|0" and ms==f"{M1},{M2}" and ds==str(D1),(st,r,row,ms,ds))
    st,r=call("/api/v1/system/role","POST",base,admin); check("create duplicate name/key 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/role/{R1}",token=admin); d=r.get("data") or {}
    check("role detail",st==200 and d.get("roleName")=="P167角色甲" and d.get("menuIds")==[M1,M2] and d.get("deptIds")==[D1] and d.get("dataScope")=="2",r)
    st,r=call("/api/v1/system/role/999999999",token=admin); check("role detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/role/list?roleKey=p167_alpha&status=0",token=admin); d=r.get("data") or {}
    check("role list filters camel",st==200 and d.get("total")==1 and d["items"][0].get("roleId")==R1 and d["items"][0].get("roleKey")=="p167_alpha",r)
    st,r=call("/api/v1/system/role/optionselect",token=admin); lst=r.get("data") or []
    check("role optionselect includes active",st==200 and any(x.get("roleId")==R1 for x in lst),r)
    st,r=call("/api/v1/system/role/changeStatus","PUT",{"roleId":R1,"status":"9"},admin); check("changeStatus invalid 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/changeStatus","PUT",{"roleId":999999999,"status":"0"},admin); check("changeStatus missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/role/changeStatus","PUT",{"roleId":R1,"status":"1"},admin)
    st2,opt=call("/api/v1/system/role/optionselect",token=admin)
    check("disable role works & optionselect excludes",st==200 and psql(f"SELECT status FROM sys_role WHERE role_id={R1}")=="1" and not any(x.get("roleId")==R1 for x in opt.get("data") or []),(st,r,opt))
    st,r=call("/api/v1/system/role/changeStatus","PUT",{"roleId":R1,"status":"0"},admin); check("enable role",st==200 and psql(f"SELECT status FROM sys_role WHERE role_id={R1}")=="0",(st,r))
    st,r=call("/api/v1/system/role/changeStatus","PUT",{"roleId":1,"status":"1"},admin); check("cannot disable admin role 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/1","DELETE",token=admin); check("cannot delete admin role 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/dataScope","PUT",{"roleId":1,"dataScope":"3"},admin); check("admin dataScope fixed 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","POST",{**base,"roleName":"P167角色乙","roleKey":"p167_beta","menuIds":[],"deptIds":[]},admin); R2=(r.get("data") or {}).get("roleId")
    if R2: roles.append(R2)
    st,r=call("/api/v1/system/role","PUT",{"roleId":R1,"roleName":"P167角色乙"},admin); check("update duplicate roleName 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","PUT",{"roleId":999999999,"roleName":"x"},admin); check("update missing role 404",st==404,(st,r))
    st,r=call("/api/v1/system/role","PUT",{"roleId":R1,"roleName":"P167角色甲改","roleKey":"p167_alpha2","roleSort":5,"dataScope":"3","remark":"r2","menuIds":[M2],"deptIds":[]},admin)
    row=psql(f"SELECT role_name||'|'||role_key||'|'||role_sort||'|'||data_scope||'|'||remark FROM sys_role WHERE role_id={R1}")
    ms=psql(f"SELECT COALESCE(string_agg(menu_id::text,','),'') FROM sys_role_menu WHERE role_id={R1}"); dc=psql(f"SELECT COUNT(*) FROM sys_role_dept WHERE role_id={R1}")
    check("update role fields & replace menu/dept",st==200 and r.get("data") is None and row=="P167角色甲改|p167_alpha2|5|3|r2" and ms==str(M2) and dc=="0",(st,r,row,ms,dc))
    st,r=call(f"/api/v1/system/role/{R1}",token=admin); d=r.get("data") or {}
    check("detail after update",st==200 and d.get("roleName")=="P167角色甲改" and d.get("menuIds")==[M2] and d.get("deptIds")==[],r)
    st,r=call("/api/v1/system/role/dataScope","PUT",{"roleId":R1,"dataScope":"9"},admin); check("dataScope invalid 400",st==400,(st,r))
    st,r=call("/api/v1/system/role/dataScope","PUT",{"roleId":999999999,"dataScope":"1"},admin); check("dataScope missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/role/dataScope","PUT",{"roleId":R1,"dataScope":"2","deptIds":[D1,D2]},admin)
    ds=psql(f"SELECT string_agg(dept_id::text,',' ORDER BY dept_id) FROM sys_role_dept WHERE role_id={R1}")
    check("dataScope custom writes role_dept",st==200 and r.get("data") is None and psql(f"SELECT data_scope FROM sys_role WHERE role_id={R1}")=="2" and ds==f"{D1},{D2}",(st,r,ds))
    st,r=call("/api/v1/system/role/dataScope","PUT",{"roleId":R1,"dataScope":"3"},admin)
    check("dataScope non-custom clears role_dept",st==200 and psql(f"SELECT COUNT(*) FROM sys_role_dept WHERE role_id={R1}")=="0",(st,r))
    st,r=call("/api/v1/system/role/dataScope","PUT",{"roleId":R1,"dataScope":"2","deptIds":[D1]},admin)
    st,r=call(f"/api/v1/system/role/deptTree/{R1}",token=admin); d=r.get("data") or {}
    root=next((x for x in d.get("depts") or [] if x.get("deptId")==D1),None)
    check("role deptTree nested & checkedKeys",st==200 and d.get("checkedKeys")==[D1] and root is not None and any(c.get("deptId")==D2 for c in root.get("children") or []),r)
    st,r=call("/api/v1/system/role/deptTree/999999999",token=admin); check("deptTree missing role 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/role/menuTree/{R1}",token=admin); d=r.get("data") or {}
    mroot=next((x for x in d.get("menus") or [] if x.get("menuId")==M1),None)
    check("role menuTree nested & checkedKeys",st==200 and d.get("checkedKeys")==[M2] and mroot is not None and any(c.get("menuId")==M2 for c in mroot.get("children") or []),r)
    st,r=call("/api/v1/system/role/menuTree/999999999",token=admin); check("menuTree missing role 404",st==404,(st,r))
    st,r=call("/api/v1/system/role/menuTree",token=admin); d=r.get("data") or {}
    check("all menuTree returns tree",st==200 and any(x.get("menuId")==M1 for x in d.get("menus") or []),r)
    st,r=call("/api/v1/system/role/export?roleName=P167","POST",{},admin); d=r.get("data") or {}
    check("role export rows",st==200 and d.get("total")==2 and any(x.get("roleId")==R1 for x in d.get("rows") or []),r)
    st,r=call(f"/api/v1/system/role/{R2}","DELETE",token=admin)
    check("delete role soft + clears relations",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT del_flag FROM sys_role WHERE role_id={R2}")=="2",(st,r))
    st,r=call(f"/api/v1/system/role/{R2}",token=admin); check("deleted role detail 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/role/{R1}","DELETE",token=admin)
    check("delete R1 clears role_menu/role_dept",st==200 and psql(f"SELECT COUNT(*) FROM sys_role_menu WHERE role_id={R1}")=="0" and psql(f"SELECT COUNT(*) FROM sys_role_dept WHERE role_id={R1}")=="0",(st,r))
finally:
    cleanup()
print(f"PHASE167 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)