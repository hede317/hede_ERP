#!/usr/bin/env python3
"""hede_ERP Day 164 验证：系统用户安全与资料接口（重置密码/停用启用/授权角色岗位/部门树/用户下拉/可创建角色/可分配岗位/按部门分页/个人资料/改密/头像/调动）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
U1=9901651; U2=9901652; U3=9901653; D1=9901651; D2=9901652; D3=9901653; R1=9901651; R2=9901652; R3=9901653; PO1=9901651; PO2=9901652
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
def login(u,p="admin123"):
    st,c=call("/auth/code?lang=zh-CN")
    if st!=200: return None
    d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase165"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM sys_user_role WHERE user_id IN ({U1},{U2},{U3});
DELETE FROM sys_user_post WHERE user_id IN ({U1},{U2},{U3});
DELETE FROM sys_user WHERE user_id IN ({U1},{U2},{U3});
DELETE FROM sys_post WHERE post_id IN ({PO1},{PO2});
DELETE FROM sys_role WHERE role_id IN ({R1},{R2},{R3});
DELETE FROM sys_dept WHERE dept_id IN ({D1},{D2},{D3});""")
cleanup()
ADMIN_HASH=psql("SELECT password FROM sys_user WHERE tenant_id='000000' AND user_name='admin' LIMIT 1")
psql(f"INSERT INTO sys_dept(dept_id,tenant_id,parent_id,ancestors,dept_name,order_num,status,del_flag) VALUES ({D1},'000000',0,',0,','P165总部',1,'0','0'),({D2},'000000',{D1},',0,{D1},','P165研发部',1,'0','0'),({D3},'000000',0,',0,','P165其他部',2,'0','0');")
psql(f"INSERT INTO sys_role(role_id,tenant_id,role_name,role_key,role_sort,data_scope,status,del_flag) VALUES ({R1},'000000','P165角色甲','p165_a',1,'1','0','0'),({R2},'000000','P165角色乙','p165_b',2,'1','1','0'),({R3},'000000','P165角色丙','p165_c',3,'1','0','0');")
psql(f"INSERT INTO sys_post(post_id,tenant_id,dept_id,post_code,post_name,post_sort,status) VALUES ({PO1},'000000',{D1},'p165_pos1','P165岗位甲',1,'0'),({PO2},'000000',{D1},'p165_pos2','P165岗位乙',2,'1');")
psql(f"INSERT INTO sys_user(user_id,tenant_id,dept_id,user_name,nick_name,user_type,email,phonenumber,sex,avatar,password,status,del_flag) VALUES ({U1},'000000',{D2},'p165_u1','用户一','sys_user','u1@old.com','13800000001','0',0,'{ADMIN_HASH}','0','0'),({U2},'000000',{D1},'p165_u2','用户二','sys_user','u2@old.com','13800000002','0',0,'{ADMIN_HASH}','0','0'),({U3},'000000',{D3},'p165_u3','用户三','sys_user','u3@old.com','13800000003','1',0,'{ADMIN_HASH}','0','0');")
try:
    u1tok=login("p165_u1")
    check("fixture user login with copied hash",isinstance(u1tok,str) and len(u1tok)>10, u1tok)
    # ---- resetPwd ----
    st,r=call("/api/v1/system/user/resetPwd","PUT",{"userId":U2,"password":"123"},admin)
    check("resetPwd short password 400",st==400 and "5" in (r.get("error") or ""), (st,r))
    st,r=call("/api/v1/system/user/resetPwd","PUT",{"userId":999999999,"password":"newpass123"},admin)
    check("resetPwd missing user 404",st==404, (st,r))
    old_hash=psql(f"SELECT password FROM sys_user WHERE user_id={U2}"); ver0=int(psql(f"SELECT COALESCE(auth_version,0) FROM sys_user WHERE user_id={U2}") or 0)
    st,r=call("/api/v1/system/user/resetPwd","PUT",{"userId":U2,"password":"newpass123"},admin)
    h=psql(f"SELECT password||'|'||auth_version FROM sys_user WHERE user_id={U2}")
    check("resetPwd success hash+auth_version",st==200 and r.get("data") is None and h.split("|")[0].startswith("$2") and h.split("|")[0]!=old_hash and int(h.split("|")[1])==ver0+1, (st,r,h))
    check("resetPwd new password login ok",isinstance(login("p165_u2","newpass123"),str))
    check("resetPwd old password login fails",login("p165_u2","admin123") is None)
    # ---- changeStatus ----
    st,r=call("/api/v1/system/user/changeStatus","PUT",{"userId":U2,"status":"9"},admin)
    check("changeStatus invalid status 400",st==400, (st,r))
    st,r=call("/api/v1/system/user/changeStatus","PUT",{"userId":1,"status":"1"},admin)
    check("changeStatus cannot disable self 400",st==400 and "不能停用当前登录用户" in (r.get("error") or ""), (st,r))
    st,r=call("/api/v1/system/user/changeStatus","PUT",{"userId":U2,"status":"1"},admin)
    check("changeStatus disable ok",st==200 and r.get("data") is None and psql(f"SELECT status FROM sys_user WHERE user_id={U2}")=="1", (st,r))
    st,r=call("/api/v1/system/user/changeStatus","PUT",{"userId":U2,"status":"0"},admin)
    check("changeStatus enable ok",st==200 and psql(f"SELECT status FROM sys_user WHERE user_id={U2}")=="0", (st,r))
    # ---- authRole ----
    st,r=call(f"/api/v1/system/user/authRole/{U1}",token=admin)
    d=r.get("data") or {}
    check("authRole GET shape",st==200 and (d.get("user") or {}).get("userId")==U1 and (d.get("user") or {}).get("userName")=="p165_u1" and any(x.get("roleId")==R1 for x in d.get("roles") or []) and not any(x.get("roleId")==R2 for x in d.get("roles") or []) and d.get("roleIds")==[] and any(x.get("postId")==PO1 for x in d.get("posts") or []) and d.get("postIds")==[], r)
    st,r=call("/api/v1/system/user/authRole/999999999",token=admin)
    check("authRole GET missing 404",st==404, (st,r))
    st,r=call("/api/v1/system/user/authRole","PUT",{"userId":U1,"roleIds":[R1,999999999]},admin)
    check("authRole PUT unknown role 400",st==400 and psql(f"SELECT COUNT(*) FROM sys_user_role WHERE user_id={U1}")=="0", (st,r))
    st,r=call("/api/v1/system/user/authRole","PUT",{"userId":U1,"roleIds":[R1,R3],"postIds":[PO1]},admin)
    roles=psql(f"SELECT string_agg(role_id::text,',' ORDER BY role_id) FROM sys_user_role WHERE user_id={U1}")
    posts=psql(f"SELECT string_agg(post_id::text,',' ORDER BY post_id) FROM sys_user_post WHERE user_id={U1}")
    check("authRole PUT replaces roles and posts",st==200 and r.get("data") is None and roles==f"{R1},{R3}" and posts==str(PO1), (st,r,roles,posts))
    st,r=call(f"/api/v1/system/user/authRole/{U1}",token=admin)
    d=r.get("data") or {}
    check("authRole GET reflects assignments",st==200 and sorted(d.get("roleIds") or [])==[R1,R3] and (d.get("postIds") or [])==[PO1], r)
    # ---- trees/options ----
    st,r=call("/api/v1/system/user/deptTree",token=admin)
    d=r.get("data") or {}; depts=d.get("depts") or []
    root=next((x for x in depts if x.get("deptId")==D1),None)
    check("deptTree nested",st==200 and d.get("checkedKeys")==[] and root is not None and any(c.get("deptId")==D2 for c in root.get("children") or []) and any(x.get("deptId")==D3 for x in depts), r)
    st,r=call("/api/v1/system/user/optionselect",token=admin)
    lst=r.get("data") or []
    check("user optionselect",st==200 and any(x.get("userId")==U1 and x.get("nickName")=="用户一" for x in lst) and any(x.get("userId")==U2 for x in lst), r)
    st,r=call("/api/v1/system/user/creationRoles",token=admin)
    lst=r.get("data") or []
    check("creationRoles active only",st==200 and any(x.get("roleId")==R1 for x in lst) and not any(x.get("roleId")==R2 for x in lst) and any(x.get("roleId")==R3 for x in lst), r)
    st,r=call("/api/v1/system/user/assignablePosts",token=admin)
    lst=r.get("data") or []
    check("assignablePosts active only",st==200 and any(x.get("postId")==PO1 for x in lst) and not any(x.get("postId")==PO2 for x in lst), r)
    st,r=call(f"/api/v1/system/user/list/dept/{D1}?pageNum=1&pageSize=10",token=admin)
    d=r.get("data") or {}; ids={x.get("userId") for x in d.get("items") or []}
    check("user list by dept includes descendants",st==200 and d.get("total")==2 and ids=={U1,U2} and next(x for x in d["items"] if x["userId"]==U1).get("deptName")=="P165研发部", r)
    st,r=call(f"/api/v1/system/user/list/dept/{D1}?userName=p165_u2",token=admin)
    d=r.get("data") or {}
    check("user list by dept keyword",st==200 and d.get("total")==1 and d["items"][0].get("userId")==U2, r)
    st,r=call("/api/v1/system/user/list/dept/999999999",token=admin)
    check("user list unknown dept 400",st==400, (st,r))
    # ---- profile ----
    st,r=call("/api/v1/system/user/profile",token=u1tok)
    d=r.get("data") or {}
    check("profile GET",st==200 and (d.get("user") or {}).get("userId")==U1 and "P165角色甲" in (d.get("roleGroup") or "") and "P165角色丙" in (d.get("roleGroup") or "") and "P165岗位甲" in (d.get("postGroup") or ""), r)
    st,r=call("/api/v1/system/user/profile","PUT",{"nickName":"用户一改","email":"bad-email","phonenumber":"13900000001","sex":"1"},u1tok)
    check("profile PUT invalid email 400",st==400, (st,r))
    st,r=call("/api/v1/system/user/profile","PUT",{"nickName":"用户一改","email":"u1new@test.com","phonenumber":"13900000001","sex":"1"},u1tok)
    db=psql(f"SELECT nick_name||'|'||email||'|'||phonenumber||'|'||sex FROM sys_user WHERE user_id={U1}")
    check("profile PUT updates",st==200 and r.get("data") is None and db=="用户一改|u1new@test.com|13900000001|1", (st,r,db))
    st,r=call("/api/v1/system/user/profile/avatar","POST",{"ossId":88165},u1tok)
    check("profile avatar",st==200 and (r.get("data") or {}).get("avatar")==88165 and psql(f"SELECT avatar FROM sys_user WHERE user_id={U1}")=="88165", r)
    st,r=call("/api/v1/system/user/profile/updatePwd","PUT",{"oldPassword":"wrong","newPassword":"newpwd456"},u1tok)
    check("updatePwd wrong old 400",st==400 and "旧密码错误" in (r.get("error") or ""), (st,r))
    st,r=call("/api/v1/system/user/profile/updatePwd","PUT",{"oldPassword":"admin123","newPassword":"admin123"},u1tok)
    check("updatePwd same password 400",st==400, (st,r))
    st,r=call("/api/v1/system/user/profile/updatePwd","PUT",{"oldPassword":"admin123","newPassword":"newpwd456"},u1tok)
    check("updatePwd success",st==200 and r.get("data") is None, (st,r))
    check("updatePwd old login fails",login("p165_u1","admin123") is None)
    check("updatePwd new login ok",isinstance(login("p165_u1","newpwd456"),str))
    # ---- transfer ----
    st,r=call("/api/v1/system/user/transfer","PUT",{"userIds":[],"deptId":D1},admin)
    check("transfer empty userIds 400",st==400, (st,r))
    st,r=call("/api/v1/system/user/transfer","PUT",{"userIds":[U2],"deptId":999999999},admin)
    check("transfer unknown dept 400",st==400, (st,r))
    st,r=call("/api/v1/system/user/transfer","PUT",{"userIds":[U2,U3],"deptId":D2},admin)
    db=psql(f"SELECT string_agg(user_id||':'||dept_id,',' ORDER BY user_id) FROM sys_user WHERE user_id IN ({U2},{U3})")
    check("transfer updates dept",st==200 and (r.get("data") or {}).get("deptId")==D2 and db==f"{U2}:{D2},{U3}:{D2}", (st,r,db))
finally:
    cleanup()
print(f"PHASE165 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)