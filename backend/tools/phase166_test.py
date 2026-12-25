#!/usr/bin/env python3
"""hede_ERP Day 165 验证：系统用户管理 CRUD 与导入导出（列表筛选/详情/新增校验/修改/改密/删除保护/导出/批量导入/导入模板）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
D1=9901661; D2=9901662; R1=9901661; R2=9901662; PO1=9901661; PO2=9901662
EXISTING="9707372"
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
    else: F+=1; print("  FAIL ",n,str(d)[:1200])
def login(u,p="admin123"):
    st,c=call("/auth/code?lang=zh-CN")
    if st!=200: return None
    d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase166"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql(f"DELETE FROM sys_user_role WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p166_%' OR user_id IN ({EXISTING}));")
    psql(f"DELETE FROM sys_user_post WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p166_%' OR user_id IN ({EXISTING}));")
    psql(f"DELETE FROM sys_user WHERE user_name LIKE 'p166_%' OR user_id IN ({EXISTING});")
    psql(f"DELETE FROM sys_post WHERE post_id IN ({PO1},{PO2}); DELETE FROM sys_role WHERE role_id IN ({R1},{R2}); DELETE FROM sys_dept WHERE dept_id IN ({D1},{D2});")
admin=login("admin")
cleanup()
psql(f"INSERT INTO sys_dept(dept_id,tenant_id,parent_id,ancestors,dept_name,order_num,status,del_flag) VALUES ({D1},'000000',0,',0,','P166总部',1,'0','0'),({D2},'000000',{D1},',0,{D1},','P166子部',1,'0','0');")
psql(f"INSERT INTO sys_role(role_id,tenant_id,role_name,role_key,role_sort,data_scope,status,del_flag) VALUES ({R1},'000000','P166角色甲','p166_a',1,'1','0','0'),({R2},'000000','P166角色乙','p166_b',2,'1','0','0');")
psql(f"INSERT INTO sys_post(post_id,tenant_id,dept_id,post_code,post_name,post_sort,status) VALUES ({PO1},'000000',{D1},'p166_p1','P166岗位一',1,'0'),({PO2},'000000',{D1},'p166_p2','P166岗位二',2,'0');")
created=[]
try:
    base={"userName":"p166_a","nickName":"甲","password":"pass166","deptId":D2,"email":"a166@test.com","phonenumber":"13816600001","sex":"0","status":"0","roleIds":[R1],"postIds":[PO1],"remark":"r1"}
    st,r=call("/api/v1/system/user","POST",{**base,"userName":""},admin); check("create missing userName 400",st==400,(st,r))
    st,r=call("/api/v1/system/user","POST",{**base,"password":"123"},admin); check("create short password 400",st==400,(st,r))
    st,r=call("/api/v1/system/user","POST",{**base,"deptId":999999999},admin); check("create unknown dept 400",st==400,(st,r))
    st,r=call("/api/v1/system/user","POST",{**base,"roleIds":[999999999]},admin); check("create unknown role 400",st==400,(st,r))
    st,r=call("/api/v1/system/user","POST",{**base,"userName":"admin","nickName":"假管理员"},admin); check("create duplicate admin 400",st==400,(st,r))
    st,r=call("/api/v1/system/user","POST",base,admin); U1=(r.get("data") or {}).get("userId")
    if U1: created.append(U1)
    h=psql(f"SELECT password||'|'||status||'|'||user_type||'|'||dept_id FROM sys_user WHERE user_id={U1}") if U1 else ""
    r1=psql(f"SELECT string_agg(role_id::text,',') FROM sys_user_role WHERE user_id={U1}") if U1 else ""
    p1=psql(f"SELECT string_agg(post_id::text,',') FROM sys_user_post WHERE user_id={U1}") if U1 else ""
    check("create valid user bcrypt+defaults+relations",st==200 and isinstance(U1,int) and h.startswith("$2") and "|0|sys_user|" in h and h.endswith(f"|{D2}") and r1==str(R1) and p1==str(PO1),(st,r,h,r1,p1))
    st,r=call("/api/v1/system/user","POST",base,admin); check("create duplicate userName 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/user/{U1}",token=admin); d=r.get("data") or {}
    check("detail returns deptName roles posts",st==200 and d.get("userName")=="p166_a" and d.get("deptName")=="P166子部" and d.get("roleIds")==[R1] and d.get("postIds")==[PO1] and isinstance(d.get("roles"),list) and isinstance(d.get("posts"),list),r)
    st,r=call("/api/v1/system/user/999999999",token=admin); check("detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/user/list?userName=p166_a&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("list keyword filter camel fields",st==200 and d.get("total")==1 and d["items"][0].get("userId")==U1 and d["items"][0].get("deptName")=="P166子部" and "user_name" not in d["items"][0],r)
    st,r=call(f"/api/v1/system/user","POST",{**base,"userName":"p166_b","nickName":"乙","email":"b166@test.com","phonenumber":"13816600002","roleIds":[],"postIds":[]},admin); U2=(r.get("data") or {}).get("userId")
    if U2: created.append(U2)
    st,r=call(f"/api/v1/system/user/list?deptId={D1}&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}; ids={x.get("userId") for x in d.get("items") or []}
    check("list dept includes descendant",st==200 and d.get("total")==2 and ids=={U1,U2},r)
    st,r=call("/api/v1/system/user/list?userName=p166_a&status=1",token=admin); check("list status filter excludes active",st==200 and (r.get("data") or {}).get("total")==0,r)
    st,r=call("/api/v1/system/user","PUT",{"userId":999999999,"nickName":"x"},admin); check("update missing user 404",st==404,(st,r))
    st,r=call("/api/v1/system/user","PUT",{"userId":U1,"userName":"p166_b"},admin); check("update duplicate userName 400",st==400,(st,r))
    st,r=call("/api/v1/system/user","PUT",{"userId":U1,"nickName":"甲改","deptId":D1,"email":"a2@test.com","phonenumber":"13916600001","sex":"1","status":"0","remark":"r2","roleIds":[R2],"postIds":[],"password":"newpass166"},admin)
    row=psql(f"SELECT nick_name||'|'||dept_id||'|'||email||'|'||sex||'|'||remark FROM sys_user WHERE user_id={U1}")
    rids=psql(f"SELECT COALESCE(string_agg(role_id::text,','),'') FROM sys_user_role WHERE user_id={U1}"); pc=psql(f"SELECT COUNT(*) FROM sys_user_post WHERE user_id={U1}")
    check("update fields password roles posts",st==200 and r.get("data") is None and row==f"甲改|{D1}|a2@test.com|1|r2" and rids==str(R2) and pc=="0",(st,r,row,rids,pc))
    st,r=call(f"/api/v1/system/user/{U1}",token=admin); d=r.get("data") or {}
    check("detail after update",st==200 and d.get("nickName")=="甲改" and d.get("roleIds")==[R2] and d.get("postIds")==[],r)
    tok=login("p166_a","newpass166"); check("new password login works",isinstance(tok,str) and len(tok)>10,tok)
    if tok:
        st,r=call("/api/v1/system/user/profile",token=tok); check("created user can read own profile",st==200 and ((r.get("data") or {}).get("user") or {}).get("nickName")=="甲改",r)
    st,r=call("/api/v1/system/user/export?userName=p166_a","POST",{},admin); d=r.get("data") or {}
    check("export returns rows",st==200 and d.get("total")==1 and d["rows"][0].get("userId")==U1 and "userName" in d.get("columns",[]),r)
    imp=[{"userName":"p166_i1","nickName":"导一","password":"imp1661","deptId":D1,"email":"i1@test.com","phonenumber":"13816600011"},
         {"userName":"p166_i2","nickName":"导二","password":"imp1662","deptId":D1,"email":"i2@test.com","phonenumber":"13816600012"},
         {"userName":"p166_a","nickName":"重复","password":"imp1663","deptId":D1},
         {"userName":"p166_i3","nickName":"缺密","deptId":D1}]
    st,r=call("/api/v1/system/user/importData","POST",{"users":imp},admin); d=r.get("data") or {}
    for x in d.get("userIds") or []: created.append(x)
    check("importData partial success",st==200 and d.get("success")==2 and d.get("failedCount")==2 and len(d.get("failed") or [])==2 and psql("SELECT COUNT(*) FROM sys_user WHERE user_name IN ('p166_i1','p166_i2') AND COALESCE(del_flag,'0')='0'")=="2",r)
    st,r=call("/api/v1/system/user/importData","POST",{"users":[]},admin); check("importData empty 400",st==400,(st,r))
    st,r=call("/api/v1/system/user/importTemplate","POST",{},admin); d=r.get("data") or {}
    check("importTemplate headers",st==200 and "userName" in (d.get("headers") or []) and "password" in (d.get("headers") or []) and (d.get("sample") or {}).get("userName")=="zhangsan",r)
    st,r=call("/api/v1/system/user/1","DELETE",token=admin); check("delete admin forbidden 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/user/{U2}","DELETE",token=admin)
    check("delete soft-deletes and clears relations",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT del_flag FROM sys_user WHERE user_id={U2}")=="2" and psql(f"SELECT COUNT(*) FROM sys_user_role WHERE user_id={U2}")=="0",(st,r))
    st,r=call(f"/api/v1/system/user/{U2}",token=admin); check("deleted user detail 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/user/list?userName=p166_b",token=admin); check("deleted user excluded from list",st==200 and (r.get("data") or {}).get("total")==0,r)
    st,r=call("/api/v1/system/user/"+",".join(str(x) for x in created if x!=U2),"DELETE",token=admin); d=r.get("data") or {}
    check("bulk delete remaining created",st==200 and d.get("deleted")==3,(st,r,d))
finally:
    cleanup()
print(f"PHASE166 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)