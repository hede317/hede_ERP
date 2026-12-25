#!/usr/bin/env python3
"""hede_ERP Day 169 验证：菜单 CRUD 校验与级联删除（同级重名、类型/path/父级校验、防环、子菜单/角色占用保护、递归级联清理）。"""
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
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase170"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_role_menu WHERE role_id IN (SELECT role_id FROM sys_role WHERE role_key='p170_role');")
    psql("DELETE FROM sys_role WHERE role_key='p170_role';")
    psql("DELETE FROM sys_menu WHERE menu_name LIKE 'P170%';")
admin=login("admin"); cleanup()
try:
    base={"menuName":"P170目录","parentId":0,"orderNum":1,"menuType":"M","path":"/p170","component":"","isFrame":1,"isCache":0,"visible":"0","status":"0","perms":"","icon":"#","remark":"d"}
    st,r=call("/api/v1/system/menu","POST",{**base,"menuName":""},admin); check("create missing menuName 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",{**base,"menuType":"X"},admin); check("create invalid menuType 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",{**base,"path":""},admin); check("create M missing path 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",{**base,"parentId":999999999},admin); check("create unknown parent 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",{**base,"visible":"9"},admin); check("create invalid visible 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",base,admin); D=(r.get("data") or {}).get("menuId")
    check("create directory menu",st==200 and isinstance(D,int) and psql(f"SELECT menu_name||'|'||menu_type||'|'||path||'|'||COALESCE(remark,'') FROM sys_menu WHERE menu_id={D}")=="P170目录|M|/p170|d",(st,r))
    st,r=call("/api/v1/system/menu","POST",{**base,"orderNum":1},admin); check("create sibling duplicate name 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",{"menuName":"P170页面","parentId":D,"orderNum":1,"menuType":"C","path":"page","component":"p170/page","perms":"p170:page:list","isFrame":1,"isCache":0,"visible":"0","status":"0"},admin); C=(r.get("data") or {}).get("menuId")
    check("create child page",st==200 and isinstance(C,int),(st,r))
    st,r=call("/api/v1/system/menu","POST",{"menuName":"P170按钮","parentId":C,"orderNum":1,"menuType":"F","path":"","perms":"p170:page:add","isFrame":1,"isCache":0,"visible":"0","status":"0"},admin); B=(r.get("data") or {}).get("menuId")
    check("create button under page",st==200 and isinstance(B,int),(st,r))
    st,r=call("/api/v1/system/menu","POST",{"menuName":"P170按钮子","parentId":B,"menuType":"C","path":"x"},admin); check("create under F button 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",{"menuName":"P170页面2","parentId":D,"menuType":"C","path":"page2","component":"p170/page2"},admin); C2=(r.get("data") or {}).get("menuId")
    st,r=call(f"/api/v1/system/menu/{D}",token=admin); d=r.get("data") or {}
    check("menu detail camel",st==200 and d.get("menuName")=="P170目录" and d.get("menuType")=="M" and d.get("path")=="/p170" and d.get("parentId")==0,r)
    st,r=call("/api/v1/system/menu/999999999",token=admin); check("menu detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/menu","PUT",{"menuId":999999999,"menuName":"x"},admin); check("update missing menu 404",st==404,(st,r))
    st,r=call("/api/v1/system/menu","PUT",{"menuId":C2,"menuName":"P170页面"},admin); check("update duplicate sibling name 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","PUT",{"menuId":D,"parentId":D},admin); check("update parent self 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","PUT",{"menuId":D,"parentId":C},admin); check("update parent to descendant 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","PUT",{"menuId":C,"menuName":"P170页面改","orderNum":3,"path":"page-x","component":"p170/page-x","visible":"1","status":"0","perms":"p170:page:list2","icon":"form","remark":"c2"},admin)
    row=psql(f"SELECT menu_name||'|'||order_num||'|'||path||'|'||component||'|'||visible||'|'||perms||'|'||COALESCE(remark,'') FROM sys_menu WHERE menu_id={C}")
    check("update menu fields",st==200 and r.get("data") is None and row=="P170页面改|3|page-x|p170/page-x|1|p170:page:list2|c2",(st,r,row))
    st,r=call("/api/v1/system/menu","PUT",{"menuId":C,"status":"9"},admin); check("update invalid status 400",st==400,(st,r))
    st,r=call("/api/v1/system/role","POST",{"roleName":"P170角色","roleKey":"p170_role","menuIds":[B]},admin); R=(r.get("data") or {}).get("roleId")
    st,r=call(f"/api/v1/system/menu/{C}","DELETE",token=admin); check("delete menu with children 400",st==400 and "子菜单" in (r.get("error") or ""),(st,r))
    st,r=call(f"/api/v1/system/menu/{D}","DELETE",token=admin); check("delete dir with children 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/menu/{B}","DELETE",token=admin); check("delete role-assigned menu 400",st==400 and "角色" in (r.get("error") or ""),(st,r))
    st,r=call(f"/api/v1/system/menu/cascade/{D}","DELETE",token=admin); d=r.get("data") or {}
    found=psql(f"SELECT COUNT(*) FROM sys_menu WHERE menu_id IN ({D},{C},{C2},{B})")
    rm=psql(f"SELECT COUNT(*) FROM sys_role_menu WHERE role_id={R}")
    check("cascade delete subtree + clear role_menu",st==200 and d.get("deleted")==4 and found=="0" and rm=="0" and sorted(d.get("menuIds") or [])==sorted([D,C,C2,B]),(st,r,found,rm,d))
    st,r=call(f"/api/v1/system/menu/{D}",token=admin); check("cascade deleted detail 404",st==404,(st,r))
    st,r=call("/api/v1/system/menu/cascade/999999999","DELETE",token=admin); check("cascade unknown menu 400",st==400,(st,r))
    st,r=call("/api/v1/system/menu","POST",{"menuName":"P170临时页","parentId":0,"menuType":"C","path":"temp","component":"p170/temp"},admin); T=(r.get("data") or {}).get("menuId")
    st,r=call(f"/api/v1/system/menu/{T}","DELETE",token=admin); check("delete single unassigned menu",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT COUNT(*) FROM sys_menu WHERE menu_id={T}")=="0",(st,r))
finally:
    cleanup()
print(f"PHASE170 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
