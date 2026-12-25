#!/usr/bin/env python3
"""hede_ERP Day 147 验证：DHR 批记录构建/重建/签名/生命周期/快照校验。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]; IDS=[]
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
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase148"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    for i in IDS:
        psql(f"DELETE FROM dhr_section WHERE dhr_id={i}; DELETE FROM dhr_record WHERE dhr_id={i};")
cleanup()
def build(sn, sections):
    st,r=call("/api/v1/mes/dhr/build","POST",{"workOrderNo":f"WO-{TAG}","workOrderId":8801,"materialCode":"MAT-01","materialName":"电机组件","lotNo":f"LOT-{TAG}","sn":sn,"plannedQty":10,"completedQty":8,"scrapQty":1,"sections":sections},admin)
    d=r.get("data") or {}; rec=d.get("record") or {}; did=rec.get("dhr_id",0)
    if did: IDS.append(did)
    return st,r,did
try:
    st,r=call("/api/v1/mes/dhr/build","POST",{"materialCode":"NO-SN"},admin)
    check("build missing sn 400",st==400,st)
    st,r,did=build(f"SN-{TAG}-1",[{"sectionCode":"MAT","sectionName":"物料","contentJson":"{\"a\":1}","itemCount":3,"expectedItemCount":3},{"sectionCode":"QC","sectionName":"质检","contentJson":"{\"b\":2}","itemCount":1,"expectedItemCount":2}])
    rec=r["data"]["record"]; secs=r["data"]["sections"]
    check("build creates DHR with hash and sections",st==200 and did>0 and str(rec.get("dhr_no","")).startswith("DHR-") and rec.get("status")=="DRAFT" and len(rec.get("snapshot_hash",""))==32 and len(secs)==2 and secs[0]["coverage_status"]=="COMPLETE" and secs[1]["coverage_status"]=="PARTIAL",r)
    check("section content hashes computed",all(len(s.get("content_hash") or "")==32 for s in secs),secs)
    st,r=call(f"/api/v1/mes/dhr/{did}",token=admin)
    check("dhr detail includes sections",st==200 and r["data"]["sectionCount"]==2 and len(r["data"]["sections"])==2,r)
    st,r=call(f"/api/v1/mes/dhr/{did}/sections",token=admin)
    check("dhr sections ordered",st==200 and r["data"]["total"]==2 and [x["section_code"] for x in r["data"]["sections"]]==["MAT","QC"],r)
    st,r=call(f"/api/v1/mes/dhr/{did}/signatures",token=admin)
    check("signatures empty on DRAFT",st==200 and r["data"]["total"]==0,r)
    st,r=call(f"/api/v1/mes/dhr/{did}/verify",token=admin)
    check("verify valid snapshot",st==200 and r["data"]["verified"] is True and r["data"]["hashMatched"] is True and r["data"]["sectionsValid"] is True,r)
    st,r=call(f"/api/v1/mes/dhr/{did}/submit","PUT",{},admin)
    check("submit DRAFT -> SUBMITTED",st==200 and r["data"]["status"]=="SUBMITTED" and r["data"]["submitted_at"] is not None and r["data"]["submitted_by"]==1,r)
    st,r=call(f"/api/v1/mes/dhr/{did}/submit","PUT",{},admin)
    check("submit idempotent",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/dhr/{did}/signatures",token=admin)
    check("signatures contains SUBMIT",st==200 and any(x["type"]=="SUBMIT" for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/dhr/{did}/release","PUT",{"signatureId":501},admin)
    check("release SUBMITTED -> RELEASED",st==200 and r["data"]["status"]=="RELEASED" and r["data"]["release_signature_id"]==501 and r["data"]["released_at"] is not None,r)
    st,r=call(f"/api/v1/mes/dhr/{did}/reject","PUT",{"reason":"late"},admin)
    check("reject RELEASED 400",st==400,st)
    st,r=call(f"/api/v1/mes/dhr/{did}/archive","PUT",{},admin)
    check("archive RELEASED -> ARCHIVED",st==200 and r["data"]["status"]=="ARCHIVED" and r["data"]["archived_at"] is not None,r)
    st,r=call(f"/api/v1/mes/dhr/{did}/rebuild","PUT",{},admin)
    check("archived cannot rebuild 400",st==400,st)
    st,r=call(f"/api/v1/mes/dhr/{did}/signatures",token=admin)
    check("signatures SUBMIT+RELEASE",st==200 and r["data"]["total"]==2 and {x["type"] for x in r["data"]["items"]}=={"SUBMIT","RELEASE"},r)
    # 拒绝后重提
    st,r,did2=build(f"SN-{TAG}-2",[{"sectionCode":"MAT","contentJson":"{}","itemCount":1,"expectedItemCount":1}])
    call(f"/api/v1/mes/dhr/{did2}/submit","PUT",{},admin)
    st,r=call(f"/api/v1/mes/dhr/{did2}/reject","PUT",{"reason":"数据不完整"},admin)
    check("reject SUBMITTED -> REJECTED",st==200 and r["data"]["status"]=="REJECTED" and r["data"]["reject_reason"]=="数据不完整" and r["data"]["rejected_at"] is not None,r)
    st,r=call(f"/api/v1/mes/dhr/{did2}/signatures",token=admin)
    check("signatures includes REJECT",st==200 and any(x["type"]=="REJECT" for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/dhr/{did2}/submit","PUT",{},admin)
    check("resubmit REJECTED -> SUBMITTED",st==200 and r["data"]["status"]=="SUBMITTED",r)
    # 重建与篡改校验
    st,r,did3=build(f"SN-{TAG}-3",[{"sectionCode":"A","contentJson":"{\"v\":1}","itemCount":1,"expectedItemCount":1}])
    old_hash=r["data"]["record"]["snapshot_hash"]
    st,r=call(f"/api/v1/mes/dhr/{did3}/rebuild","PUT",{"remark":"重建","sections":[{"sectionCode":"B","contentJson":"{\"v\":2}","itemCount":2,"expectedItemCount":2}]},admin)
    check("rebuild replaces sections and version",st==200 and r["data"]["sectionCount"]==1 and r["data"]["sections"][0]["section_code"]=="B" and r["data"]["record"]["version"]==2 and r["data"]["record"]["snapshot_hash"]!=old_hash,r)
    psql(f"UPDATE dhr_section SET content_json='{{\"v\":999}}' WHERE dhr_id={did3}")
    st,r=call(f"/api/v1/mes/dhr/{did3}/verify",token=admin)
    check("verify detects tampered section",st==200 and r["data"]["verified"] is False and r["data"]["sectionsValid"] is False and len(r["data"]["mismatches"])==1,r)
    st,r=call(f"/api/v1/mes/dhr/{did3}/rebuild","PUT",{},admin)
    st,r=call(f"/api/v1/mes/dhr/{did3}/verify",token=admin)
    check("rebuild repairs hash and verify passes",st==200 and r["data"]["verified"] is True,r)
    st,r=call(f"/api/v1/mes/dhr/list?keyword=SN-{TAG}",token=admin)
    check("dhr list keyword",st==200 and r["data"]["total"]==3,r)
    st,r=call("/api/v1/mes/dhr/export","POST",{},admin)
    check("dhr export",st==200 and r["data"]["fileName"]=="dhr.csv" and r["data"]["total"]>=3,r)
    st,r=call(f"/api/v1/mes/dhr/{did3}","DELETE",token=admin)
    check("delete dhr soft",st==200 and psql(f"SELECT del_flag FROM dhr_record WHERE dhr_id={did3}")=="1",r)
    st,r=call(f"/api/v1/mes/dhr/{did3}",token=admin)
    check("deleted dhr detail 404",st==404,st)
    st,r=call("/api/v1/mes/dhr/99999999/verify",token=admin)
    check("verify missing 404",st==404,st)
finally:
    cleanup()
print(f"PHASE148 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)