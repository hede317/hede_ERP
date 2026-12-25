#!/usr/bin/env python3
"""hede_ERP Day 174 验证：租户 CRUD/过滤/导出/状态切换/动态切换/套餐同步/字典与参数同步；租户套餐 CRUD/选项/导出/状态/删除保护。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
T1ID="p175t1"; T2ID="p175t2"; PKG_A="P175套餐A"; PKG_B="P175套餐B"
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
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase175"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_user_role WHERE user_id IN (SELECT user_id FROM sys_user WHERE tenant_id LIKE 'p175%');")
    psql("DELETE FROM sys_user WHERE tenant_id LIKE 'p175%';")
    psql("DELETE FROM sys_tenant WHERE tenant_id LIKE 'p175%';")
    psql("DELETE FROM sys_tenant_package WHERE package_name LIKE 'P175%';")
admin=login("admin"); cleanup()
try:
    # ---------- PACKAGE ----------
    st,r=call("/api/v1/system/tenant/package","POST",{"packageName":""},admin); check("pkg create missing name 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant/package","POST",{"packageName":PKG_A,"menuIds":[1,2,3],"menuCheckStrictly":False,"remark":"pk1"},admin); PK1=(r.get("data") or {}).get("packageId")
    row=psql(f"SELECT package_name||'|'||menu_ids||'|'||menu_check_strictly||'|'||status||'|'||COALESCE(remark,'') FROM sys_tenant_package WHERE package_id={PK1}") if PK1 else ""
    check("pkg create row",st==200 and isinstance(PK1,int) and row=="P175套餐A|1,2,3|0|0|pk1",(st,r,row))
    st,r=call("/api/v1/system/tenant/package","POST",{"packageName":PKG_A},admin); check("pkg create duplicate name 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant/package","POST",{"packageName":PKG_B,"menuIds":"5,6","status":"1"},admin); PK2=(r.get("data") or {}).get("packageId")
    st,r=call(f"/api/v1/system/tenant/package/{PK1}",token=admin); d=r.get("data") or {}
    check("pkg detail camel",st==200 and d.get("packageName")==PKG_A and d.get("menuIds")=="1,2,3" and d.get("menuCheckStrictly") is False and d.get("status")=="0",r)
    st,r=call("/api/v1/system/tenant/package/999999999",token=admin); check("pkg detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/tenant/package/list?packageName=P175&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("pkg list keyword paginated",st==200 and d.get("total")==2 and {x.get("packageId") for x in d["items"]}=={PK1,PK2},r)
    st,r=call("/api/v1/system/tenant/package/list?packageName=P175&status=0",token=admin); d=r.get("data") or {}
    check("pkg list status filter",st==200 and d.get("total")==1 and d["items"][0].get("packageId")==PK1,r)
    st,r=call("/api/v1/system/tenant/package/selectList",token=admin); arr=r.get("data") or []
    check("pkg selectList active only",st==200 and any(x.get("packageId")==PK1 for x in arr) and not any(x.get("packageId")==PK2 for x in arr),r)
    st,r=call("/api/v1/system/tenant/package/export?packageName=P175","POST",{},admin); d=r.get("data") or {}
    check("pkg export rows",st==200 and d.get("total")==2 and any(x.get("packageId")==PK1 for x in d.get("rows") or []),r)
    st,r=call("/api/v1/system/tenant/package","PUT",{"packageId":999999999,"packageName":"x"},admin); check("pkg update missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/tenant/package","PUT",{"packageId":PK2,"packageName":PKG_A},admin); check("pkg update duplicate name 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant/package","PUT",{"packageId":PK1,"packageName":PKG_A+"改","menuIds":[2,3],"menuCheckStrictly":True,"remark":"pk1x"},admin)
    row=psql(f"SELECT package_name||'|'||menu_ids||'|'||menu_check_strictly||'|'||remark FROM sys_tenant_package WHERE package_id={PK1}")
    check("pkg update fields",st==200 and r.get("data") is None and row=="P175套餐A改|2,3|1|pk1x",(st,r,row))
    st,r=call("/api/v1/system/tenant/package/changeStatus","PUT",{"packageId":999999999,"status":"1"},admin); check("pkg changeStatus missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/tenant/package/changeStatus","PUT",{"packageId":PK1,"status":"9"},admin); check("pkg changeStatus invalid 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant/package/changeStatus","PUT",{"packageId":PK1,"status":"1"},admin)
    check("pkg changeStatus disable",st==200 and psql(f"SELECT status FROM sys_tenant_package WHERE package_id={PK1}")=="1",(st,r))
    st,r=call("/api/v1/system/tenant/package/selectList",token=admin); arr=r.get("data") or []
    check("pkg selectList excludes disabled",st==200 and not any(x.get("packageId")==PK1 for x in arr),r)
    st,r=call("/api/v1/system/tenant/package/changeStatus","PUT",{"packageId":PK1,"status":"0"},admin); check("pkg changeStatus enable",st==200 and psql(f"SELECT status FROM sys_tenant_package WHERE package_id={PK1}")=="0",(st,r))
    st,r=call(f"/api/v1/system/tenant/package/{PK2}","DELETE",token=admin); check("pkg delete unused soft",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT del_flag||status FROM sys_tenant_package WHERE package_id={PK2}")=="21",(st,r))
    st,r=call(f"/api/v1/system/tenant/package/{PK2}",token=admin); check("deleted pkg detail 404",st==404,(st,r))
    # ---------- TENANT ----------
    st,r=call("/api/v1/system/tenant","POST",{"tenantId":"p175x1"},admin); check("tenant create missing company 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant","POST",{"tenantId":"bad id!","companyName":"P175公司"},admin); check("tenant create invalid tenantId 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant","POST",{"tenantId":T1ID,"companyName":"P175公司","status":"9"},admin); check("tenant create invalid status 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant","POST",{"tenantId":T1ID,"companyName":"P175公司","accountCount":-2},admin); check("tenant create invalid accountCount 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant","POST",{"tenantId":T1ID,"companyName":"P175公司","packageId":999999999},admin); check("tenant create unknown package 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant","POST",{"tenantId":T1ID,"companyName":"P175公司","expireTime":"2030/12/31"},admin); check("tenant create invalid expire 400",st==400,(st,r))
    body={"tenantId":T1ID,"companyName":"P175公司","contactUserName":"张三","contactPhone":"13800001111","packageId":PK1,"expireTime":"2030-12-31 23:59:59","accountCount":10,"status":"0","address":"郴州","remark":"t1"}
    st,r=call("/api/v1/system/tenant","POST",body,admin); TID1=(r.get("data") or {}).get("id")
    row=psql(f"SELECT tenant_id||'|'||company_name||'|'||package_id||'|'||account_count||'|'||status||'|'||del_flag||'|'||COALESCE(address,'') FROM sys_tenant WHERE id={TID1}") if TID1 else ""
    check("tenant create row",st==200 and isinstance(TID1,int) and row==f"{T1ID}|P175公司|{PK1}|10|0|0|郴州",(st,r,row))
    st,r=call("/api/v1/system/tenant","POST",body,admin); check("tenant create duplicate tenantId 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant","POST",{"tenantId":T2ID,"companyName":"P175公司二"},admin); TID2=(r.get("data") or {}).get("id")
    st,r=call(f"/api/v1/system/tenant/{TID1}",token=admin); d=r.get("data") or {}
    check("tenant detail camel with packageName",st==200 and d.get("tenantId")==T1ID and d.get("companyName")=="P175公司" and d.get("packageName")==PKG_A+"改" and d.get("accountCount")==10 and d.get("expireTime") and d.get("status")=="0" and d.get("address")=="郴州",r)
    st,r=call("/api/v1/system/tenant/999999999",token=admin); check("tenant detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/tenant/list?tenantId=p175&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("tenant list tenantId filter",st==200 and d.get("total")==2 and {x.get("id") for x in d["items"]}=={TID1,TID2},r)
    st,r=call("/api/v1/system/tenant/list?companyName=%E5%85%AC%E5%8F%B8%E4%BA%8C",token=admin); d=r.get("data") or {}
    check("tenant list company filter",st==200 and d.get("total")==1 and d["items"][0].get("id")==TID2,r)
    st,r=call(f"/api/v1/system/tenant/list?packageId={PK1}",token=admin); d=r.get("data") or {}
    check("tenant list package filter",st==200 and [x.get("id") for x in d["items"]]==[TID1] and d["items"][0].get("packageName")==PKG_A+"改",r)
    st,r=call("/api/v1/system/tenant/list?status=0&tenantId=p175",token=admin); d=r.get("data") or {}
    check("tenant list status filter",st==200 and d.get("total")==2,r)
    st,r=call("/api/v1/system/tenant/export?tenantId=p175","POST",{},admin); d=r.get("data") or {}
    check("tenant export rows",st==200 and d.get("total")==2 and any(x.get("id")==TID1 for x in d.get("rows") or []),r)
    st,r=call("/api/v1/system/tenant","PUT",{"id":999999999,"companyName":"x"},admin); check("tenant update missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/tenant","PUT",{"id":TID1,"tenantId":"p175other"},admin); check("tenant update tenantId immutable 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant","PUT",{"id":TID1,"companyName":"P175公司改","contactUserName":"李四","accountCount":20,"packageId":PK1,"remark":"t1x"},admin)
    row=psql(f"SELECT company_name||'|'||contact_user_name||'|'||account_count||'|'||package_id||'|'||remark FROM sys_tenant WHERE id={TID1}")
    check("tenant update fields",st==200 and r.get("data") is None and row==f"P175公司改|李四|20|{PK1}|t1x",(st,r,row))
    st,r=call("/api/v1/system/tenant/changeStatus","PUT",{"id":999999999,"status":"1"},admin); check("tenant changeStatus missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/tenant/changeStatus","PUT",{"id":TID1,"status":"9"},admin); check("tenant changeStatus invalid 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant/changeStatus","PUT",{"id":1,"status":"1"},admin); check("default tenant cannot disable 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant/changeStatus","PUT",{"id":TID2,"status":"1"},admin); check("tenant changeStatus disable",st==200 and psql(f"SELECT status FROM sys_tenant WHERE id={TID2}")=="1",(st,r))
    st,r=call("/api/v1/system/tenant/changeStatus","PUT",{"id":TID1,"status":"1"},admin)
    st,r=call(f"/api/v1/system/tenant/dynamic/{T1ID}",token=admin); check("tenant dynamic disabled rejected 400",st==400,(st,r))
    st,r=call("/api/v1/system/tenant/changeStatus","PUT",{"id":TID1,"status":"0"},admin)
    st,r=call(f"/api/v1/system/tenant/dynamic/{T1ID}",token=admin); d=r.get("data") or {}
    check("tenant dynamic switch returns tenant",st==200 and d.get("dynamic") is True and (d.get("tenant") or {}).get("tenantId")==T1ID,r)
    st,r=call("/api/v1/system/tenant/dynamic/clear",token=admin); check("tenant dynamic clear",st==200 and (r.get("data") or {}).get("cleared") is True,(st,r))
    st,r=call(f"/api/v1/system/tenant/dynamic/p175missing",token=admin); check("tenant dynamic unknown 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/tenant/syncTenantPackage?tenantId={TID2}&packageId=999999999",token=admin); check("sync package unknown package 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/tenant/syncTenantPackage?tenantId=999999999&packageId={PK1}",token=admin); check("sync package unknown tenant 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/tenant/syncTenantPackage?tenantId={TID2}&packageId={PK1}",token=admin); d=r.get("data") or {}
    check("sync package updates tenant package",st==200 and d.get("synced") is True and d.get("packageName")==PKG_A+"改" and psql(f"SELECT package_id FROM sys_tenant WHERE id={TID2}")==str(PK1),r)
    st,r=call(f"/api/v1/system/tenant/syncTenantDict?tenantId={T1ID}",token=admin); d=r.get("data") or {}
    check("sync tenant dict counts",st==200 and d.get("synced") is True and d.get("tenantId")==T1ID and isinstance(d.get("dictTypes"),int) and isinstance(d.get("dictData"),int),r)
    st,r=call(f"/api/v1/system/tenant/syncTenantConfig?tenantId={T1ID}",token=admin); d=r.get("data") or {}
    check("sync tenant config counts",st==200 and d.get("synced") is True and d.get("tenantId")==T1ID and isinstance(d.get("configs"),int),r)
    st,r=call("/api/v1/system/tenant/syncTenantDict?tenantId=p175missing",token=admin); check("sync tenant dict unknown 404",st==404,(st,r))
    st,r=call("/api/v1/system/tenant/1","DELETE",token=admin); check("default tenant cannot delete 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/tenant/package/{PK1}","DELETE",token=admin); check("pkg delete assigned to tenants 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/tenant/{TID1}","DELETE",token=admin); check("tenant delete T1 soft",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT del_flag||status FROM sys_tenant WHERE id={TID1}")=="21",(st,r))
    st,r=call(f"/api/v1/system/tenant/{TID2}","DELETE",token=admin); check("tenant delete T2 soft",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call(f"/api/v1/system/tenant/{TID1}",token=admin); check("deleted tenant detail 404",st==404,(st,r))
    st,r=call(f"/api/v1/system/tenant/package/{PK1}","DELETE",token=admin); check("pkg delete after tenants removed",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call(f"/api/v1/system/tenant/package/{PK1}",token=admin); check("deleted pkg detail 404",st==404,(st,r))
finally:
    cleanup()
print(f"PHASE175 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
