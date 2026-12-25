#!/usr/bin/env python3
"""hede_ERP Day 149 验证：flash 固件库与内容文件库生命周期、默认版本与流程绑定。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]; FW1=9901491; FW2=9901492; CF1=9901491; MAT=9001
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
    else: F+=1; print("  FAIL ",n,str(d)[:300])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase150"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"DELETE FROM mes_firmware WHERE firmware_id IN ({FW1},{FW2}); DELETE FROM mes_content_file WHERE content_file_id={CF1};")
cleanup()
try:
    st,r=call("/api/v1/mes/flash/firmware","POST",{"materialId":MAT},admin)
    check("firmware missing name 400",st==400,st)
    st,r=call("/api/v1/mes/flash/firmware","POST",{"firmwareId":FW1,"firmwareName":f"主控固件{TAG}","materialId":MAT,"materialCode":"MAT-A","materialName":"主控板","version":"1.0.0","buildNo":"B1","fileMd5":"abc","fileSize":1024,"selectFlowId":555},admin)
    fw=r.get("data") or {}
    check("create firmware DRAFT",st==200 and fw.get("firmware_id")==FW1 and str(fw.get("firmware_code","")).startswith("FW-") and fw.get("status")=="DRAFT" and fw.get("is_default") in (False,"f","false",0) and fw.get("version")=="1.0.0",r)
    st,r=call(f"/api/v1/mes/flash/firmware/{FW1}",token=admin)
    check("firmware detail",st==200 and r["data"]["firmware_name"]==f"主控固件{TAG}",r)
    st,r=call("/api/v1/mes/flash/firmware","PUT",{"firmwareId":FW1,"releaseNote":"修复缺陷"},admin)
    check("firmware update",st==200 and r["data"]["release_note"]=="修复缺陷",r)
    st,r=call(f"/api/v1/mes/flash/firmware/list?keyword=FW-",token=admin)
    check("firmware list keyword",st==200 and any(x["firmware_id"]==FW1 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/flash/firmware/flows",token=admin)
    check("firmware flows groups select_flow_id",st==200 and any(x["flow_id"]==555 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/flash/firmware/{FW1}/proc",token=admin)
    check("firmware proc",st==200 and r["data"]["flowId"]==555 and r["data"]["firmware"]["firmware_id"]==FW1,r)
    st,r=call(f"/api/v1/mes/flash/firmware/default/{FW1}","PUT",{},admin)
    check("default requires APPROVED 400",st==400,st)
    st,r=call(f"/api/v1/mes/flash/firmware/approve/{FW1}","PUT",{},admin)
    check("approve requires SUBMITTED 400",st==400,st)
    st,r=call(f"/api/v1/mes/flash/firmware/submit/{FW1}","POST",{},admin)
    check("firmware submit",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/flash/firmware/submit/{FW1}","POST",{},admin)
    check("firmware submit idempotent",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/flash/firmware/reject/{FW1}","PUT",{"reason":"校验失败"},admin)
    check("firmware reject",st==200 and r["data"]["status"]=="REJECTED" and r["data"]["remark"]=="校验失败",r)
    st,r=call(f"/api/v1/mes/flash/firmware/submit/{FW1}","POST",{},admin)
    st,r=call(f"/api/v1/mes/flash/firmware/approve/{FW1}","PUT",{},admin)
    check("firmware resubmit + approve",st==200 and r["data"]["status"]=="APPROVED" and r["data"]["published_by"]==1 and r["data"]["publish_time"] is not None,r)
    st,r=call(f"/api/v1/mes/flash/firmware/default/{FW1}","PUT",{},admin)
    check("set firmware default",st==200 and r["data"]["is_default"] in (True,"t","true",1),r)
    st,r=call("/api/v1/mes/flash/firmware/upload","POST",{"firmwareId":FW2,"firmwareName":f"主控固件2{TAG}","materialId":MAT,"version":"2.0.0","selectFlowId":555,"fileSize":2048},admin)
    check("firmware upload creates second",st==200 and r["data"]["firmware_id"]==FW2 and r["data"]["status"]=="DRAFT",r)
    call(f"/api/v1/mes/flash/firmware/submit/{FW2}","POST",{},admin)
    call(f"/api/v1/mes/flash/firmware/approve/{FW2}","PUT",{},admin)
    st,r=call(f"/api/v1/mes/flash/firmware/default/{FW2}","PUT",{},admin)
    check("new default clears old default",st==200 and r["data"]["is_default"] in (True,"t","true",1) and psql(f"SELECT is_default FROM mes_firmware WHERE firmware_id={FW1}")=="f",r)
    st,r=call(f"/api/v1/mes/flash/firmware/archive/{FW1}","PUT",{},admin)
    check("archive approved firmware",st==200 and r["data"]["status"]=="ARCHIVED" and r["data"]["is_default"] in (False,"f","false",0),r)
    st,r=call(f"/api/v1/mes/flash/firmware/default/{FW1}","PUT",{},admin)
    check("cannot default archived 400",st==400,st)
    st,r=call(f"/api/v1/mes/flash/firmware/{FW2}","DELETE",token=admin)
    check("delete firmware soft",st==200 and psql(f"SELECT del_flag FROM mes_firmware WHERE firmware_id={FW2}")=="1",r)
    st,r=call(f"/api/v1/mes/flash/firmware/{FW2}",token=admin)
    check("deleted firmware 404",st==404,st)
    st,r=call("/api/v1/mes/flash/firmware/99999999/archive","PUT",{},admin)
    check("action missing firmware 404",st==404,st)
    # 内容文件库
    st,r=call("/api/v1/mes/flash/content","POST",{"contentName":"缺类型","materialId":MAT,"version":"1"},admin)
    check("content missing contentType 400",st==400,st)
    st,r=call("/api/v1/mes/flash/content","POST",{"contentFileId":CF1,"contentName":f"烧录配方{TAG}","contentType":"RECIPE","materialId":MAT,"materialCode":"MAT-A","version":"1.0","fileMd5":"def","fileSize":512},admin)
    cf=r.get("data") or {}
    check("create content DRAFT",st==200 and cf.get("content_file_id")==CF1 and str(cf.get("content_code","")).startswith("CF-") and cf.get("status")=="DRAFT",r)
    st,r=call("/api/v1/mes/flash/content","PUT",{"contentFileId":CF1,"releaseNote":"首版"},admin)
    check("content update",st==200 and r["data"]["release_note"]=="首版",r)
    st,r=call(f"/api/v1/mes/flash/content/list?keyword=RECIPE",token=admin)
    check("content list keyword",st==200 and any(x["content_file_id"]==CF1 for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/flash/content/release/{CF1}","PUT",{},admin)
    check("content release",st==200 and r["data"]["status"]=="RELEASED" and r["data"]["published_by"]==1 and r["data"]["publish_time"] is not None,r)
    st,r=call(f"/api/v1/mes/flash/content/release/{CF1}","PUT",{},admin)
    check("content release idempotent",st==200 and r["data"]["status"]=="RELEASED",r)
    st,r=call(f"/api/v1/mes/flash/content/{CF1}","DELETE",token=admin)
    check("delete content soft",st==200 and psql(f"SELECT del_flag FROM mes_content_file WHERE content_file_id={CF1}")=="1",r)
    st,r=call(f"/api/v1/mes/flash/content/{CF1}",token=admin)
    check("deleted content 404",st==404,st)
finally:
    cleanup()
print(f"PHASE150 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)