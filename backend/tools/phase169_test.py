#!/usr/bin/env python3
"""hede_ERP Day 168 验证：菜单树/角色菜单树/套餐菜单树/菜单列表与 getRouters（管理员与普通角色路由裁剪）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
D1=9901691; C1=9901692; C2=9901693; B1=9901694; DIS=9901695; PKG=9901691; DEPT=9901691; R1=9901691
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
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase169"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_role_menu WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key='p169_role');")
    psql("DELETE FROM sys_user_role WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p169_%');")
    psql("DELETE FROM sys_user_post WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p169_%');")
    psql("DELETE FROM sys_user WHERE user_name LIKE 'p169_%'; DELETE FROM sys_role WHERE role_key='p169_role';")
    psql(f"DELETE FROM sys_tenant_package WHERE package_id={PKG}; DELETE FROM sys_menu WHERE menu_id IN ({D1},{C1},{C2},{B1},{DIS}); DELETE FROM sys_dept WHERE dept_id={DEPT};")
admin=login("admin"); cleanup()
psql(f"INSERT INTO sys_menu(menu_id,menu_name,parent_id,order_num,path,component,query_param,is_frame,is_cache,menu_type,visible,status,perms,icon,remark) VALUES ({D1},'P169目录',0,1,'/p169','',NULL,1,0,'M','0','0','','#',''),({C1},'P169页面',{D1},1,'page','p169/page','',1,0,'C','0','0','p169:page:list','#',''),({C2},'P169隐藏页',{D1},2,'hidden','p169/hidden',NULL,1,0,'C','1','0','p169:hidden:list','#',''),({B1},'P169新增按钮',{C1},1,'','',NULL,1,0,'F','0','0','p169:page:add','#',''),({DIS},'P169停用页',0,2,'/p169-dis','p169/dis',NULL,1,0,'C','0','1','p169:dis:list','#','');")
psql(f"INSERT INTO sys_tenant_package(package_id,package_name,menu_ids,menu_check_strictly,status,del_flag) VALUES ({PKG},'P169套餐','[{D1},{C1}]',1,'0','0');")
psql(f"INSERT INTO sys_dept(dept_id,tenant_id,parent_id,ancestors,dept_name,order_num,status,del_flag) VALUES ({DEPT},'000000',0,',0,','P169部',1,'0','0');")
try:
    st,r=call("/api/v1/system/role","POST",{"roleName":"P169角色","roleKey":"p169_role","menuIds":[D1,C1,B1]},admin); role=(r.get("data") or {}).get("roleId") or R1
    st,r=call("/api/v1/system/menu/treeselect",token=admin); d=r.get("data") or {}; menus=d.get("menus") or []
    root=next((x for x in menus if x.get("menuId")==D1),None); kids={c.get("menuId") for c in (root or {}).get("children") or []}; c1=next((c for c in (root or {}).get("children") or [] if c.get("menuId")==C1),{})
    check("treeselect returns nested menu tree",st==200 and d.get("checkedKeys")==[] and root is not None and kids=={C1,C2} and any(b.get("menuId")==B1 for b in c1.get("children") or []) and any(x.get("menuId")==DIS for x in menus),r)
    st,r=call("/api/v1/system/menu/list?menuName=P169",token=admin); arr=r.get("data") or []
    names={x.get("menuName") for x in arr if isinstance(x,dict)}
    check("menu list keyword camel flat",st==200 and isinstance(arr,list) and {f"P169目录"}.issubset(names) and "P169页面" in names and all("menuName" in x for x in arr),r)
    st,r=call("/api/v1/system/menu/list?menuName=P169&status=1",token=admin); arr=r.get("data") or []
    check("menu list status filter",st==200 and [x.get("menuId") for x in arr]==[DIS],r)
    st,r=call(f"/api/v1/system/menu/roleMenuTreeselect/{role}",token=admin); d=r.get("data") or {}
    check("roleMenuTreeselect checkedKeys",st==200 and sorted(d.get("checkedKeys") or [])==[D1,C1,B1] and any(x.get("menuId")==D1 for x in d.get("menus") or []),r)
    st,r=call("/api/v1/system/menu/roleMenuTreeselect/999999999",token=admin); check("roleMenuTreeselect missing role 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/menu/tenantPackageMenuTreeselect/{PKG}",token=admin); d=r.get("data") or {}
    check("tenantPackageMenuTreeselect checkedKeys",st==200 and d.get("checkedKeys")==[D1,C1] and any(x.get("menuId")==D1 for x in d.get("menus") or []),r)
    st,r=call("/api/v1/system/menu/tenantPackageMenuTreeselect/999999999",token=admin); check("tenantPackageMenuTreeselect missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/menu/getRouters",token=admin); routes=r.get("data") or []
    rr=next((x for x in routes if x.get("path")=="/p169"),None); kids={c.get("path"):c for c in (rr or {}).get("children") or []}
    check("admin routers: Layout dir + visible child",st==200 and rr is not None and rr.get("component")=="Layout" and rr.get("alwaysShow") is True and rr.get("redirect")=="noRedirect" and (rr.get("meta") or {}).get("title")=="P169目录" and "page" in kids and kids["page"].get("component")=="p169/page" and (kids["page"].get("meta") or {}).get("title")=="P169页面" and "hidden" not in kids and not (kids["page"].get("children") or []),r)
    check("admin routers exclude disabled/F menus",not any(x.get("path")=="/p169-dis" for x in routes),routes)
    st,r=call("/api/v1/system/user","POST",{"userName":"p169_u1","nickName":"路由用户","password":"pass169","deptId":DEPT,"roleIds":[role]},admin); uid=(r.get("data") or {}).get("userId")
    tok=login("p169_u1","pass169")
    st,r=call("/api/v1/system/menu/getRouters",token=tok); routes=r.get("data") or []
    check("non-admin getRouters allowed by RBAC",st==200 and isinstance(routes,list),r if st!=200 else "")
    rr=next((x for x in routes if x.get("path")=="/p169"),None) if st==200 else None
    kids={c.get("path"):c for c in (rr or {}).get("children") or []}
    check("non-admin routers include authorized dir+page only",rr is not None and "page" in kids and "hidden" not in kids and not any(x.get("path")=="/p169-dis" for x in routes),routes)
finally:
    cleanup()
print(f"PHASE169 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
