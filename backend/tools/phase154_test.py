#!/usr/bin/env python3
"""hede_ERP Day 153 验证：发布包配置/固件/BOM、提交审批驳回归档默认版本与匹配；SOP 文档/版本/绑定/按工序步骤物料查询/推送与查看签收。"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
TAG=str(int(time.time()))[-7:]
P1=9901541; P2=9901542; P3=9901543
S1=9901541; S2=9901542; V1=9901541; V2=9901543; B1=9901541; B2=9901542; B3=9901543
STEP=9901541; RT=9901541; RS=9901541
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
    else: F+=1; print("  FAIL ",n,str(d)[:500])
def login(u):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":"admin123","code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase154"})
    return r["data"]["access_token"]
admin=login("admin")
def cleanup():
    psql(f"""DELETE FROM sop_view_log WHERE sop_id IN ({S1},{S2});
DELETE FROM sop_process_binding WHERE sop_id IN ({S1},{S2}) OR process_id=6101;
DELETE FROM sop_version WHERE sop_id IN ({S1},{S2});
DELETE FROM sop_document WHERE sop_id IN ({S1},{S2});
DELETE FROM pro_flow_card_step WHERE step_record_id={STEP};
DELETE FROM bd_routing_step WHERE step_id={RS} OR routing_id={RT};
DELETE FROM bd_routing WHERE routing_id={RT};
DELETE FROM mes_release_pkg_bom_item WHERE package_id IN ({P1},{P2},{P3});
DELETE FROM mes_release_pkg_firmware WHERE package_id IN ({P1},{P2},{P3});
DELETE FROM mes_release_pkg_config WHERE package_id IN ({P1},{P2},{P3});
DELETE FROM mes_release_pkg_bom_item WHERE package_id IN (SELECT package_id FROM mes_release_package WHERE tenant_id='000000' AND client_id=7101 AND material_id=8202);
DELETE FROM mes_release_pkg_firmware WHERE package_id IN (SELECT package_id FROM mes_release_package WHERE tenant_id='000000' AND client_id=7101 AND material_id=8202);
DELETE FROM mes_release_pkg_config WHERE package_id IN (SELECT package_id FROM mes_release_package WHERE tenant_id='000000' AND client_id=7101 AND material_id=8202);
DELETE FROM mes_release_package WHERE tenant_id='000000' AND client_id=7101 AND material_id=8202;
DELETE FROM mes_release_package WHERE package_id IN ({P1},{P2},{P3});""")
cleanup()
try:
    # ================= release =================
    st,r=call("/api/v1/mes/release/package","POST",{"clientId":7101,"materialId":8101},admin)
    check("release missing version 400",st==400,st)
    st,r=call("/api/v1/mes/release/package","POST",{"packageId":P1,"clientId":7101,"clientName":"客户A","materialId":8101,"materialCode":"M8101","materialName":"整机","customerProductCode":"CP-1","version":"1.0","releaseNotes":"首发","selectFlowId":5101,
        "configs":[{"configGroup":"BASIC","configKey":"VOLTAGE","configValue":"220V","sortOrder":1},{"configGroup":"BASIC","configKey":"LANG","configValue":"ZH","sortOrder":2}],
        "firmware":[{"firmwareId":7777,"processId":6101,"processName":"烧录","sortOrder":1}],
        "bomItems":[{"actionType":"ADD","childMaterialId":8201,"childMaterialCode":"C8201","quantityPerParent":2,"sortOrder":1}]},admin)
    d=r.get("data") or {}
    check("release create defaults",st==200 and d.get("package_id")==P1 and d.get("package_code")=="PKG-9901541" and d.get("status")=="DRAFT" and d.get("is_default")=="f" and d.get("create_time"),r)
    st,r=call(f"/api/v1/mes/release/package/{P1}/proc",token=admin)
    d=r.get("data") or {}
    check("release proc children",st==200 and d.get("flowId")==5101 and d.get("flowPackageCount")==1 and len(d["configs"])==2 and len(d["firmware"])==1 and d["firmware"][0]["firmware_id"]==7777 and len(d["bomItems"])==1 and float(d["bomItems"][0]["quantity_per_parent"])==2.0,r)
    st,r=call(f"/api/v1/mes/release/package/{P1}",token=admin)
    check("release detail",st==200 and r["data"]["version"]=="1.0",r)
    st,r=call(f"/api/v1/mes/release/package/submit/{P1}","POST",{},admin)
    check("release submit",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/release/package/submit/{P1}","POST",{},admin)
    check("release submit idempotent",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/release/package/approve/{P1}","PUT",{"remark":"同意发布"},admin)
    check("release approve",st==200 and r["data"]["status"]=="APPROVED" and r["data"]["published_by"]==1 and r["data"]["publish_time"] and r["data"]["remark"]=="同意发布",r)
    st,r=call(f"/api/v1/mes/release/package/default/{P1}","PUT",{},admin)
    check("release set default",st==200 and r["data"]["is_default"]=="t",r)
    st,r=call("/api/v1/mes/release/package/match?clientId=7101&materialId=8101",token=admin)
    d=r.get("data") or {}
    check("release match default",st==200 and d["package"]["package_id"]==P1 and len(d["configs"])==2 and len(d["firmware"])==1 and len(d["bomItems"])==1,r)
    st,r=call("/api/v1/mes/release/package/match?clientId=7101",token=admin)
    check("release match missing material 400",st==400,st)
    # P2 flow reject/resubmit/default switch
    st,r=call("/api/v1/mes/release/package","POST",{"packageId":P2,"clientId":7101,"clientName":"客户A","materialId":8101,"materialCode":"M8101","version":"2.0","selectFlowId":5101,"configs":[{"configGroup":"NET","configKey":"IP","configValue":"10.0.0.2"}]},admin)
    check("release create P2",st==200 and r["data"]["package_code"]=="PKG-9901542",r)
    st,r=call(f"/api/v1/mes/release/package/approve/{P2}","PUT",{},admin)
    check("approve draft 400",st==400,st)
    st,r=call(f"/api/v1/mes/release/package/submit/{P2}","POST",{},admin)
    st,r=call(f"/api/v1/mes/release/package/reject/{P2}","PUT",{"reason":"版本说明不全"},admin)
    check("release reject",st==200 and r["data"]["status"]=="REJECTED" and r["data"]["remark"]=="版本说明不全",r)
    st,r=call(f"/api/v1/mes/release/package/submit/{P2}","POST",{},admin)
    check("release resubmit after reject",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/release/package/approve/{P2}","PUT",{},admin)
    check("release approve P2",st==200 and r["data"]["status"]=="APPROVED",r)
    st,r=call(f"/api/v1/mes/release/package/default/{P2}","PUT",{},admin)
    check("release default switches",st==200 and r["data"]["is_default"]=="t" and psql(f"SELECT is_default FROM mes_release_package WHERE package_id={P1}")=="f",r)
    st,r=call("/api/v1/mes/release/package/match?clientId=7101&materialId=8101",token=admin)
    check("release match follows default",st==200 and r["data"]["package"]["package_id"]==P2,r)
    st,r=call("/api/v1/mes/release/package/flows",token=admin)
    check("release flows groups",st==200 and any(x["flow_id"]==5101 and int(x["package_count"])>=2 for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/release/package/list-by-client-material?clientId=7101&materialId=8101",token=admin)
    check("release list by client material",st==200 and r["data"]["total"]==2,r)
    st,r=call("/api/v1/mes/release/package/list?keyword=PKG-990154",token=admin)
    check("release list keyword",st==200 and r["data"]["total"]==2,r)
    st,r=call("/api/v1/mes/release/package","PUT",{"packageId":P2,"releaseNotes":"补充说明","configs":[{"configGroup":"NET","configKey":"IP","configValue":"10.0.0.9"},{"configGroup":"NET","configKey":"MASK","configValue":"255.255.255.0"}]},admin)
    check("release update with children replace",st==200 and r["data"]["release_notes"]=="补充说明",r)
    st,r=call(f"/api/v1/mes/release/package/{P2}/proc",token=admin)
    check("release children replaced",st==200 and len(r["data"]["configs"])==2 and r["data"]["configs"][0]["config_value"]=="10.0.0.9",r)
    st,r=call(f"/api/v1/mes/release/package/archive/{P2}","PUT",{},admin)
    check("release archive clears default",st==200 and r["data"]["status"]=="ARCHIVED" and r["data"]["is_default"]=="f",r)
    st,r=call("/api/v1/mes/release/package/match?clientId=7101&materialId=8101",token=admin)
    check("release match falls back to approved",st==200 and r["data"]["package"]["package_id"]==P1,r)
    st,r=call("/api/v1/mes/release/package","POST",{"packageId":P3,"clientId":7102,"materialId":8101,"version":"1.0"},admin)
    st,r=call(f"/api/v1/mes/release/package/default/{P3}","PUT",{},admin)
    check("default draft 400",st==400,st)
    st,r=call("/api/v1/mes/release/package","POST",{"clientId":7101,"materialId":8202,"version":"1.0","configs":[{"configKey":"BAD"}]},admin)
    check("child config missing group 400",st==400,st)
    st,r=call(f"/api/v1/mes/release/package/{P2}","DELETE",token=admin)
    check("delete package soft",st==200 and psql(f"SELECT del_flag FROM mes_release_package WHERE package_id={P2}")=="1",r)
    st,r=call(f"/api/v1/mes/release/package/{P2}",token=admin)
    check("deleted package 404",st==404,st)
    # ================= SOP =================
    st,r=call("/api/v1/mes/sop/document","POST",{"sopCode":"X"},admin)
    check("sop missing fields 400",st==400,st)
    st,r=call("/api/v1/mes/sop/document","POST",{"sopId":S1,"sopCode":f"SOP-{TAG}","sopName":"焊接作业指导书","sopType":"PROCESS","description":"焊接标准"},admin)
    d=r.get("data") or {}
    check("sop create defaults",st==200 and d.get("sop_id")==S1 and d.get("status")=="DRAFT" and d.get("current_version")=="1.0",r)
    st,r=call("/api/v1/mes/sop/document/version","POST",{"versionId":V1,"sopId":S1,"versionNo":"1.0","fileOssId":3001,"fileType":"PDF","fileHash":"abc"},admin)
    d=r.get("data") or {}
    check("sop add version PENDING",st==200 and d.get("version_id")==V1 and d.get("status")=="PENDING" and d.get("version_no")=="1.0",r)
    st,r=call("/api/v1/mes/sop/document/version","POST",{"sopId":S1,"versionNo":"1.0","fileOssId":3002},admin)
    check("sop duplicate version 400",st==400,st)
    st,r=call("/api/v1/mes/sop/document/version","POST",{"sopId":S1,"versionNo":"1.1","fileOssId":3002},admin)
    check("sop add v1.1 updates current",st==200 and r["data"]["version_no"]=="1.1" and psql(f"SELECT current_version FROM sop_document WHERE sop_id={S1}")=="1.1",r)
    st,r=call(f"/api/v1/mes/sop/version/by-sop/{S1}",token=admin)
    check("sop versions by sop",st==200 and r["data"]["total"]==2,r)
    st,r=call(f"/api/v1/mes/sop/version/list?keyword=1.1",token=admin)
    check("sop version list",st==200 and r["data"]["total"]>=1,r)
    st,r=call(f"/api/v1/mes/sop/document/submit/{S1}","POST",{},admin)
    check("sop submit",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/sop/document/submit/{S1}","POST",{},admin)
    check("sop submit idempotent",st==200 and r["data"]["status"]=="SUBMITTED",r)
    st,r=call(f"/api/v1/mes/sop/document/approve/{S1}","PUT",{"remark":"批准执行"},admin)
    check("sop approve publishes current version",st==200 and r["data"]["status"]=="APPROVED" and r["data"]["approval_by"]==1 and r["data"]["approval_time"] and r["data"]["approval_remark"]=="批准执行" and psql(f"SELECT status FROM sop_version WHERE sop_id={S1} AND version_no='1.1'")=="PUBLISHED",r)
    st,r=call(f"/api/v1/mes/sop/document/reject/{S1}","PUT",{},admin)
    check("sop reject approved 400",st==400,st)
    # SOP2 full reject/resubmit/archive
    st,r=call("/api/v1/mes/sop/document","POST",{"sopId":S2,"sopCode":f"SOP2-{TAG}","sopName":"装配指导书","sopType":"PROCESS"},admin)
    check("sop2 create",st==200 and r["data"]["sop_id"]==S2,r)
    st,r=call("/api/v1/mes/sop/document/version","POST",{"versionId":V2,"sopId":S2,"versionNo":"2.0","fileOssId":3003},admin)
    check("sop2 version create",st==200 and r["data"]["version_id"]==V2,r)
    st,r=call(f"/api/v1/mes/sop/document/submit/{S2}","POST",{},admin)
    st,r=call(f"/api/v1/mes/sop/document/reject/{S2}","PUT",{"reason":"内容不完整"},admin)
    check("sop reject",st==200 and r["data"]["status"]=="REJECTED" and r["data"]["approval_remark"]=="内容不完整",r)
    st,r=call(f"/api/v1/mes/sop/document/submit/{S2}","POST",{},admin)
    st,r=call(f"/api/v1/mes/sop/document/approve/{S2}","PUT",{},admin)
    check("sop2 approve",st==200 and r["data"]["status"]=="APPROVED",r)
    st,r=call(f"/api/v1/mes/sop/document/archive/{S2}","PUT",{"reason":"工艺升级"},admin)
    check("sop2 archive",st==200 and r["data"]["status"]=="ARCHIVED" and r["data"]["archive_reason"]=="工艺升级",r)
    st,r=call(f"/api/v1/mes/sop/document/submit/{S2}","POST",{},admin)
    check("archived sop submit 400",st==400,st)
    # bindings
    st,r=call("/api/v1/mes/sop/binding","POST",{},admin)
    check("binding missing ids 400",st==400,st)
    st,r=call("/api/v1/mes/sop/binding","POST",{"bindingId":B1,"processId":6101,"processName":"焊接","sopId":S1,"isDefault":True},admin)
    d=r.get("data") or {}
    check("binding create default",st==200 and d.get("binding_id")==B1 and d.get("version_no")=="1.1" and d.get("is_default")=="t" and d.get("process_id")==6101,r)
    st,r=call("/api/v1/mes/sop/binding","POST",{"bindingId":B2,"processId":6101,"processName":"焊接","sopId":S2,"isDefault":True},admin)
    check("binding default mutual exclusion",st==200 and r["data"]["is_default"]=="t" and psql(f"SELECT is_default FROM sop_process_binding WHERE binding_id={B1}")=="f",r)
    st,r=call("/api/v1/mes/sop/document/by-process/6101",token=admin)
    check("document by-process picks default SOP2",st==200 and r["data"]["document"]["sop_id"]==S2 and r["data"]["binding"]["binding_id"]==B2 and (r["data"].get("version") or {}).get("version_no")=="2.0",r)
    st,r=call("/api/v1/mes/sop/binding","POST",{"bindingId":B3,"processId":6101,"processName":"焊接","sopId":S1,"isDefault":True},admin)
    st,r=call("/api/v1/mes/sop/document/by-process/6101",token=admin)
    check("document by-process switches to SOP1",st==200 and r["data"]["document"]["sop_id"]==S1 and r["data"]["binding"]["binding_id"]==B3,r)
    st,r=call("/api/v1/mes/sop/binding/by-process/6101",token=admin)
    check("binding by-process ordered default first",st==200 and r["data"]["total"]==3 and r["data"]["items"][0]["binding_id"]==B3 and r["data"]["items"][0]["is_default"]=="t",r)
    st,r=call("/api/v1/mes/sop/binding/list?processId=6101",token=admin)
    check("binding list",st==200 and r["data"]["total"]==3,r)
    st,r=call(f"/api/v1/mes/sop/binding/{B1}",token=admin)
    check("binding detail",st==200 and r["data"]["binding_id"]==B1,r)
    # step + push + view log + by-material
    psql(f"INSERT INTO pro_flow_card_step(step_record_id,tenant_id,card_id,mes_wo_id,process_id,process_name,workcenter_id,sequence_num) VALUES ({STEP},'000000',1,1,6101,'焊接',1,10);")
    psql(f"INSERT INTO bd_routing(routing_id,tenant_id,routing_code,routing_name,material_id) VALUES ({RT},'000000','RT-{TAG}','焊接路线',8401); INSERT INTO bd_routing_step(step_id,tenant_id,routing_id,sequence_num,process_id) VALUES ({RS},'000000',{RT},10,6101);")
    st,r=call(f"/api/v1/mes/sop/document/by-step/{STEP}",token=admin)
    check("document by-step resolves process SOP",st==200 and r["data"]["step"]["step_record_id"]==STEP and r["data"]["document"]["sop_id"]==S1 and r["data"]["binding"]["binding_id"]==B3,r)
    st,r=call("/api/v1/mes/sop/document/by-step/99999999",token=admin)
    check("document by-step missing 404",st==404,st)
    st,r=call("/api/v1/mes/sop/document/by-material/8401",token=admin)
    check("document by-material via routing",st==200 and any(x["sop_id"]==S1 for x in r["data"]["items"]) and r["data"]["total"]>=1,r)
    st,r=call(f"/api/v1/mes/sop/document/push/{STEP}","POST",{"signatureId":8801,"ipAddress":"10.0.0.5"},admin)
    d=r.get("data") or {}
    vl=d.get("viewLog") or {}
    check("document push writes view log",st==200 and d["document"]["sop_id"]==S1 and vl.get("sop_id")==S1 and vl.get("version_no")=="1.1" and vl.get("wo_id")==1 and vl.get("process_id")==6101 and vl.get("workstation_id")==1 and vl.get("signature_id")==8801 and vl.get("viewer_id")==1,r)
    vl1=vl.get("log_id")
    st,r=call("/api/v1/mes/sop/view-log","POST",{"sopId":S1,"woId":1,"woNo":f"WO-{TAG}","processId":6101,"processName":"焊接"},admin)
    d=r.get("data") or {}
    check("view-log create",st==200 and d.get("log_id") and d.get("sop_id")==S1 and d.get("version_no")=="1.1" and d.get("viewer_id")==1 and d.get("viewer_name")=="admin" and d.get("signature_id") is None and d.get("view_time"),r)
    vl2=d.get("log_id")
    st,r=call("/api/v1/mes/sop/view-log/acknowledged",token=admin)
    check("view-log acknowledged lists signed",st==200 and any(x["log_id"]==vl1 for x in r["data"]["items"]) and all(x.get("signature_id") is not None for x in r["data"]["items"]),r)
    st,r=call(f"/api/v1/mes/sop/view-log/list?sopId={S1}",token=admin)
    check("view-log list by sop",st==200 and r["data"]["total"]>=2,r)
    st,r=call(f"/api/v1/mes/sop/view-log/{vl1},{vl2}","DELETE",token=admin)
    check("view-log batch delete soft",st==200 and r["data"]["deleted"]==2 and psql(f"SELECT count(*) FROM sop_view_log WHERE log_id IN ({vl1},{vl2}) AND del_flag='1'")=="2",r)
    st,r=call(f"/api/v1/mes/sop/view-log/list?sopId={S1}",token=admin)
    check("deleted view logs hidden",st==200 and not any(x["log_id"] in (vl1,vl2) for x in r["data"]["items"]),r)
    st,r=call("/api/v1/mes/sop/document","PUT",{"sopId":S1,"description":"焊接标准（修订）"},admin)
    check("sop document update",st==200 and r["data"]["description"]=="焊接标准（修订）",r)
    st,r=call(f"/api/v1/mes/sop/binding/{B2}","DELETE",token=admin)
    check("binding delete soft",st==200 and psql(f"SELECT del_flag FROM sop_process_binding WHERE binding_id={B2}")=="1",r)
    st,r=call(f"/api/v1/mes/sop/binding/{B2}",token=admin)
    check("deleted binding 404",st==404,st)
    st,r=call(f"/api/v1/mes/sop/version/{V1}","DELETE",token=admin)
    check("version delete soft",st==200 and psql(f"SELECT del_flag FROM sop_version WHERE version_id={V1}")=="1",r)
    st,r=call(f"/api/v1/mes/sop/version/{V1}",token=admin)
    check("deleted version 404",st==404,st)
    st,r=call(f"/api/v1/mes/sop/document/{S1}","DELETE",token=admin)
    check("sop document delete soft",st==200 and psql(f"SELECT del_flag FROM sop_document WHERE sop_id={S1}")=="1",r)
    st,r=call(f"/api/v1/mes/sop/document/{S1}",token=admin)
    check("deleted sop 404",st==404,st)
finally:
    cleanup()
print(f"PHASE154 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)