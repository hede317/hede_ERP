#!/usr/bin/env python3
"""hede_ERP Day 171 验证：岗位管理与行政区域（CRUD/唯一校验/用户占用保护/导出；区域层级、子树、排除、移动层级传播、删除保护）。"""
import json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
A1=9901721; A2=9901722; A3=9901723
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
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase172"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_user_post WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p172_%');")
    psql("DELETE FROM sys_user_role WHERE user_id IN (SELECT user_id FROM sys_user WHERE user_name LIKE 'p172_%');")
    psql("DELETE FROM sys_user WHERE user_name LIKE 'p172_%';")
    psql("DELETE FROM sys_post WHERE post_code LIKE 'p172_%' OR post_name LIKE 'P172%';")
    psql("DELETE FROM sys_dept WHERE dept_name LIKE 'P172%';")
    psql("DELETE FROM sys_dic_area WHERE area_name LIKE 'P172%';")
admin=login("admin"); cleanup()
try:
    st,r=call("/api/v1/system/dept","POST",{"deptName":"P172部门","parentId":0,"status":"0"},admin); DEPT=(r.get("data") or {}).get("deptId")
    st,r=call("/api/v1/system/post","POST",{"postCode":"p172_p1","postName":""},admin); check("post create missing postName 400",st==400,(st,r))
    st,r=call("/api/v1/system/post","POST",{"postCode":"","postName":"P172岗位一"},admin); check("post create missing postCode 400",st==400,(st,r))
    st,r=call("/api/v1/system/post","POST",{"postCode":"bad code","postName":"P172岗位一"},admin); check("post create invalid postCode 400",st==400,(st,r))
    st,r=call("/api/v1/system/post","POST",{"postCode":"p172_p1","postName":"P172岗位一","status":"9"},admin); check("post create invalid status 400",st==400,(st,r))
    st,r=call("/api/v1/system/post","POST",{"postCode":"p172_p1","postName":"P172岗位一","deptId":999999999},admin); check("post create unknown dept 400",st==400,(st,r))
    base={"postCode":"p172_p1","postName":"P172岗位一","deptId":DEPT,"postSort":3,"postCategory":"tech","status":"0","remark":"p"}
    st,r=call("/api/v1/system/post","POST",base,admin); PO1=(r.get("data") or {}).get("postId")
    row=psql(f"SELECT post_code||'|'||post_name||'|'||post_sort||'|'||status||'|'||COALESCE(post_category,'')||'|'||COALESCE(remark,'') FROM sys_post WHERE post_id={PO1}") if PO1 else ""
    check("post create row",st==200 and isinstance(PO1,int) and row=="p172_p1|P172岗位一|3|0|tech|p",(st,r,row))
    st,r=call("/api/v1/system/post","POST",base,admin); check("post create duplicate code 400",st==400,(st,r))
    st,r=call("/api/v1/system/post","POST",{**base,"postCode":"p172_p2"},admin); check("post create duplicate name 400",st==400,(st,r))
    st,r=call(f"/api/v1/system/post/{PO1}",token=admin); d=r.get("data") or {}
    check("post detail",st==200 and d.get("postCode")=="p172_p1" and d.get("postName")=="P172岗位一" and d.get("deptName")=="P172部门" and d.get("postSort")==3,r)
    st,r=call("/api/v1/system/post/999999999",token=admin); check("post detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/post/list?postCode=p172&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("post list filter paginated",st==200 and d.get("total")==1 and d["items"][0].get("postId")==PO1 and d["items"][0].get("deptName")=="P172部门",r)
    st,r=call("/api/v1/system/post/optionselect",token=admin); arr=r.get("data") or []
    check("post optionselect active",st==200 and any(x.get("postId")==PO1 for x in arr),r)
    st,r=call("/api/v1/system/post/deptTree",token=admin); d=r.get("data") or {}
    check("post deptTree wrapper",st==200 and any(x.get("deptId")==DEPT for x in d.get("depts") or []),r)
    st,r=call("/api/v1/system/post/export?postCode=p172","POST",{},admin); d=r.get("data") or {}
    check("post export rows",st==200 and d.get("total")==1 and d["rows"][0].get("postId")==PO1,r)
    st,r=call("/api/v1/system/post","PUT",{"postId":999999999,"postName":"x"},admin); check("post update missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/post","POST",{"postCode":"p172_p2","postName":"P172岗位二","deptId":DEPT},admin); PO2=(r.get("data") or {}).get("postId")
    st,r=call("/api/v1/system/post","PUT",{"postId":PO1,"postCode":"p172_p2"},admin); check("post update duplicate code 400",st==400,(st,r))
    st,r=call("/api/v1/system/post","PUT",{"postId":PO1,"postCode":"p172_p1x","postName":"P172岗位一改","postSort":5,"status":"1","postCategory":"ops","remark":"q"},admin)
    row=psql(f"SELECT post_code||'|'||post_name||'|'||post_sort||'|'||status||'|'||post_category||'|'||remark FROM sys_post WHERE post_id={PO1}")
    check("post update fields",st==200 and r.get("data") is None and row=="p172_p1x|P172岗位一改|5|1|ops|q",(st,r,row))
    st,r=call("/api/v1/system/post/optionselect",token=admin); arr=r.get("data") or []
    check("post optionselect excludes disabled",st==200 and not any(x.get("postId")==PO1 for x in arr) and any(x.get("postId")==PO2 for x in arr),r)
    st,r=call("/api/v1/system/user","POST",{"userName":"p172_u1","nickName":"岗位用户","password":"pass172","deptId":DEPT,"postIds":[PO1]},admin); U=(r.get("data") or {}).get("userId")
    st,r=call(f"/api/v1/system/post/{PO1}","DELETE",token=admin); check("post delete assigned 400",st==400 and "用户" in (r.get("error") or ""),(st,r))
    call(f"/api/v1/system/user/{U}","DELETE",token=admin)
    st,r=call(f"/api/v1/system/post/{PO1},{PO2}","DELETE",token=admin); d=r.get("data") or {}
    check("post delete batch hard delete",st==200 and d.get("deleted")==2 and psql(f"SELECT COUNT(*) FROM sys_post WHERE post_id IN ({PO1},{PO2})")=="0",(st,r,d))
    st,r=call(f"/api/v1/system/post/{PO1}",token=admin); check("post deleted detail 404",st==404,(st,r))
    # ---------------- AREA ----------------
    st,r=call("/api/v1/system/area","POST",{"areaName":"P172省"},admin); check("area create missing areaId 400",st==400,(st,r))
    st,r=call("/api/v1/system/area","POST",{"areaId":0,"areaName":"P172省"},admin); check("area create non-positive areaId 400",st==400,(st,r))
    st,r=call("/api/v1/system/area","POST",{"areaId":A1,"areaName":""},admin); check("area create missing name 400",st==400,(st,r))
    st,r=call("/api/v1/system/area","POST",{"areaId":A1,"areaName":"P172省","parentAreaId":999999999},admin); check("area create unknown parent 400",st==400,(st,r))
    st,r=call("/api/v1/system/area","POST",{"areaId":A1,"areaName":"P172省","parentAreaId":0,"sort":1,"lat":"28.1","lng":"112.9","address":"湖南"},admin); d=r.get("data") or {}; PK1=d.get("pkid")
    check("area create root layered 1",st==200 and isinstance(PK1,int) and d.get("layered")==1 and psql(f"SELECT layered||'|'||area_name FROM sys_dic_area WHERE pkid={PK1}")=="1|P172省",(st,r))
    st,r=call("/api/v1/system/area","POST",{"areaId":A1,"areaName":"P172重复"},admin); check("area create duplicate areaId 400",st==400,(st,r))
    st,r=call("/api/v1/system/area","POST",{"areaId":A2,"areaName":"P172市","parentAreaId":A1,"sort":1},admin); d=r.get("data") or {}; PK2=d.get("pkid")
    st,r=call("/api/v1/system/area","POST",{"areaId":A3,"areaName":"P172区","parentAreaId":A2,"sort":1},admin); d=r.get("data") or {}; PK3=d.get("pkid")
    check("area child/grandchild layers",isinstance(PK2,int) and isinstance(PK3,int) and psql(f"SELECT layered FROM sys_dic_area WHERE pkid={PK2}")=="2" and psql(f"SELECT layered FROM sys_dic_area WHERE pkid={PK3}")=="3",(PK2,PK3))
    st,r=call(f"/api/v1/system/area/{PK2}",token=admin); d=r.get("data") or {}
    check("area detail camel",st==200 and d.get("areaId")==A2 and d.get("areaName")=="P172市" and d.get("parentAreaId")==A1 and d.get("layered")==2,r)
    st,r=call("/api/v1/system/area/999999999",token=admin); check("area detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/system/area/list?areaName=P172&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("area list keyword paginated",st==200 and d.get("total")==3 and {x.get("pkid") for x in d["items"]}=={PK1,PK2,PK3},r)
    st,r=call(f"/api/v1/system/area/list?parentAreaId={A1}",token=admin); d=r.get("data") or {}
    check("area list parent filter",st==200 and d.get("total")==1 and d["items"][0].get("areaId")==A2,r)
    st,r=call("/api/v1/system/area/provinces",token=admin); arr=r.get("data") or []
    check("area provinces includes root",st==200 and any(x.get("areaId")==A1 for x in arr) and not any(x.get("areaId")==A2 for x in arr),r)
    st,r=call(f"/api/v1/system/area/listChildren?parentAreaId={A1}",token=admin); arr=r.get("data") or []
    check("area listChildren returns direct child",st==200 and [x.get("areaId") for x in arr]==[A2],r)
    st,r=call(f"/api/v1/system/area/nextLevel/{A2}",token=admin); arr=r.get("data") or []
    check("area nextLevel returns direct child",st==200 and [x.get("areaId") for x in arr]==[A3],r)
    st,r=call(f"/api/v1/system/area/subtreeIds/{A1}",token=admin); arr=r.get("data") or []
    check("area subtreeIds recursive area_ids",st==200 and sorted(arr)==[A1,A2,A3],r)
    st,r=call(f"/api/v1/system/area/list/exclude/{A2}",token=admin); arr=r.get("data") or []
    ids={x.get("areaId") for x in arr}
    check("area exclude removes subtree",st==200 and A1 in ids and A2 not in ids and A3 not in ids,r)
    st,r=call("/api/v1/system/area/export?areaName=P172","POST",{},admin); d=r.get("data") or {}
    check("area export rows",st==200 and d.get("total")==3 and any(x.get("areaId")==A1 for x in d.get("rows") or []),r)
    st,r=call(f"/api/v1/system/area/{PK1}","DELETE",token=admin); check("area delete with child 400",st==400 and "下级" in (r.get("error") or ""),(st,r))
    st,r=call("/api/v1/system/area","PUT",{"pkid":PK2,"parentAreaId":A2},admin); check("area update parent self 400",st==400,(st,r))
    st,r=call("/api/v1/system/area","PUT",{"pkid":PK1,"parentAreaId":A3},admin); check("area update parent to descendant 400",st==400,(st,r))
    st,r=call("/api/v1/system/area","PUT",{"pkid":PK2,"areaName":"P172市改","sort":7,"lat":"28.2","address":"郴州"},admin)
    row=psql(f"SELECT area_name||'|'||sort||'|'||lat||'|'||address FROM sys_dic_area WHERE pkid={PK2}")
    check("area update fields",st==200 and r.get("data") is None and row=="P172市改|7|28.2|郴州",(st,r,row))
    st,r=call("/api/v1/system/area","PUT",{"pkid":PK2,"parentAreaId":0,"areaId":A2+10},admin)
    a2=psql(f"SELECT area_id||'|'||layered||'|'||parent_area_id FROM sys_dic_area WHERE pkid={PK2}"); a3=psql(f"SELECT layered||'|'||parent_area_id FROM sys_dic_area WHERE pkid={PK3}")
    check("area move root updates child layered and areaId link",st==200 and a2==f"{A2+10}|1|0" and a3==f"2|{A2+10}",(st,r,a2,a3))
    st,r=call(f"/api/v1/system/area/{PK2}","DELETE",token=admin); check("area delete with child 400 (moved parent)",st==400,(st,r))
    st,r=call(f"/api/v1/system/area/{PK3}","DELETE",token=admin); check("area delete leaf soft",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT del_flag FROM sys_dic_area WHERE pkid={PK3}")=="2",(st,r))
    st,r=call(f"/api/v1/system/area/{PK2}","DELETE",token=admin); check("area delete middle after child removed",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call(f"/api/v1/system/area/{PK1}","DELETE",token=admin); check("area delete root after children moved/removed",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call(f"/api/v1/system/area/{PK1}",token=admin); check("deleted area detail 404",st==404,(st,r))
finally:
    cleanup()
print(f"PHASE172 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
