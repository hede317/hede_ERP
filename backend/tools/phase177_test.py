#!/usr/bin/env python3
"""hede_ERP Day 176 验证：OSS 配置 CRUD/唯一与枚举校验/主配置保护/启停/删除；OSS 文件上传（Base64/本地落盘）、列表、按ID查询、下载还原、删除清理。"""
import base64, json, os, shutil, subprocess, sys, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"; P=F=0
K1="p177_local"; K2="p177_s3"; K3="p177_mastertemp"; F1="p177_demo.txt"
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
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase177"})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def cleanup():
    psql("DELETE FROM sys_oss WHERE tenant_id='000000' AND (file_name LIKE 'p177_%' OR original_name LIKE 'P177%');")
    psql("DELETE FROM sys_oss_config WHERE tenant_id='000000' AND config_key LIKE 'p177_%';")
admin=login("admin"); cleanup()
try:
    # ---------- OSS CONFIG ----------
    st,r=call("/api/v1/resource/oss/config","POST",{"configKey":""},admin); check("oss config create missing key 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config","POST",{"configKey":"bad key!"},admin); check("oss config create invalid key 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config","POST",{"configKey":K1,"isHttps":"X"},admin); check("oss config create invalid isHttps 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config","POST",{"configKey":K1,"accessPolicy":"9"},admin); check("oss config create invalid accessPolicy 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config","POST",{"configKey":K1,"status":"9"},admin); check("oss config create invalid status 400",st==400,(st,r))
    cbody={"configKey":K1,"accessKey":"ak1","secretKey":"sk1","bucketName":"p177-bucket","prefix":"pfx","endpoint":"http://127.0.0.1:9000","domain":"https://cdn.p177.test","isHttps":"Y","region":"cn-south","accessPolicy":"0","status":"0","remark":"r1"}
    st,r=call("/api/v1/resource/oss/config","POST",cbody,admin); OC1=(r.get("data") or {}).get("ossConfigId")
    row=psql(f"SELECT config_key||'|'||access_key||'|'||secret_key||'|'||bucket_name||'|'||COALESCE(prefix,'')||'|'||COALESCE(endpoint,'')||'|'||COALESCE(domain,'')||'|'||is_https||'|'||COALESCE(region,'')||'|'||access_policy||'|'||status||'|'||COALESCE(remark,'') FROM sys_oss_config WHERE oss_config_id={OC1}") if OC1 else ""
    check("oss config create row",st==200 and isinstance(OC1,int) and row=="p177_local|ak1|sk1|p177-bucket|pfx|http://127.0.0.1:9000|https://cdn.p177.test|Y|cn-south|0|0|r1",(st,r,row))
    st,r=call("/api/v1/resource/oss/config","POST",cbody,admin); check("oss config create duplicate key 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config","POST",{"configKey":K2,"bucketName":"p177-b2","status":"1"},admin); OC2=(r.get("data") or {}).get("ossConfigId")
    st,r=call(f"/api/v1/resource/oss/config/{OC1}",token=admin); d=r.get("data") or {}
    check("oss config detail camel",st==200 and d.get("configKey")==K1 and d.get("bucketName")=="p177-bucket" and d.get("isHttps")=="Y" and d.get("accessPolicy")=="0" and d.get("status")=="0" and d.get("remark")=="r1",r)
    st,r=call("/api/v1/resource/oss/config/999999999",token=admin); check("oss config detail missing 404",st==404,(st,r))
    st,r=call("/api/v1/resource/oss/config/list?configKey=p177&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("oss config list keyword paginated",st==200 and d.get("total")==2 and {x.get("ossConfigId") for x in d["items"]}=={OC1,OC2},r)
    st,r=call("/api/v1/resource/oss/config/list?configKey=p177&status=0",token=admin); d=r.get("data") or {}
    check("oss config list status filter",st==200 and d.get("total")==1 and d["items"][0].get("ossConfigId")==OC1,r)
    st,r=call("/api/v1/resource/oss/config/list?configKey=p177&accessPolicy=0",token=admin); d=r.get("data") or {}
    check("oss config list accessPolicy filter",st==200 and d.get("total")==1 and d["items"][0].get("ossConfigId")==OC1,r)
    st,r=call("/api/v1/resource/oss/config","PUT",{"ossConfigId":999999999,"bucketName":"x"},admin); check("oss config update missing 404",st==404,(st,r))
    st,r=call("/api/v1/resource/oss/config","PUT",{"ossConfigId":OC2,"configKey":K1},admin); check("oss config update duplicate key 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config","PUT",{"ossConfigId":OC1,"accessKey":"ak2","secretKey":"sk2","bucketName":"p177-b2","prefix":"pfx2","endpoint":"https://s3.p177.test","domain":"https://files.p177.test","isHttps":"N","region":"us-east-1","accessPolicy":"2","status":"1","remark":"r2"},admin)
    row=psql(f"SELECT access_key||'|'||secret_key||'|'||bucket_name||'|'||prefix||'|'||endpoint||'|'||domain||'|'||is_https||'|'||region||'|'||access_policy||'|'||status||'|'||remark FROM sys_oss_config WHERE oss_config_id={OC1}")
    check("oss config update fields",st==200 and r.get("data") is None and row=="ak2|sk2|p177-b2|pfx2|https://s3.p177.test|https://files.p177.test|N|us-east-1|2|1|r2",(st,r,row))
    st,r=call("/api/v1/resource/oss/config/changeStatus","PUT",{"ossConfigId":999999999,"status":"0"},admin); check("oss config changeStatus missing 404",st==404,(st,r))
    st,r=call("/api/v1/resource/oss/config/changeStatus","PUT",{"ossConfigId":OC1,"status":"9"},admin); check("oss config changeStatus invalid 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config/changeStatus","PUT",{"ossConfigId":OC1,"status":"0"},admin); check("oss config changeStatus enable",st==200 and psql(f"SELECT status FROM sys_oss_config WHERE oss_config_id={OC1}")=="0",(st,r))
    st,r=call(f"/api/v1/resource/oss/config/{OC2}","DELETE",token=admin); check("oss config delete single",st==200 and (r.get("data") or {}).get("deleted")==1 and psql(f"SELECT COUNT(*) FROM sys_oss_config WHERE oss_config_id={OC2}")=="0",(st,r))
    st,r=call(f"/api/v1/resource/oss/config/{OC2}",token=admin); check("deleted oss config detail 404",st==404,(st,r))
    st,r=call("/api/v1/resource/oss/config","POST",{"configKey":K3},admin); OC3=(r.get("data") or {}).get("ossConfigId")
    st,r=call("/api/v1/resource/oss/config","PUT",{"ossConfigId":OC3,"configKey":"master"},admin); check("rename temp config to master",st==200,(st,r))
    st,r=call(f"/api/v1/resource/oss/config/{OC3}","DELETE",token=admin); check("master oss config delete rejected 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config/changeStatus","PUT",{"ossConfigId":OC3,"status":"1"},admin); check("master oss config disable rejected 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/config","PUT",{"ossConfigId":OC3,"configKey":K3},admin); check("rename master back to temp",st==200,(st,r))
    st,r=call(f"/api/v1/resource/oss/config/{OC3}","DELETE",token=admin); check("delete temp config after rename",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    # ---------- OSS FILES ----------
    content="hello P177 中文".encode("utf-8"); b64=base64.b64encode(content).decode()
    st,r=call("/api/v1/resource/oss/upload","POST",{"fileName":F1},admin); check("oss upload missing content 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/upload","POST",{"fileName":F1,"contentBase64":"not base64 @@%"},admin); check("oss upload invalid base64 400",st==400,(st,r))
    st,r=call("/api/v1/resource/oss/upload","POST",{"fileName":F1,"originalName":"P177演示.txt","contentType":"text/plain","service":"local","contentBase64":b64},admin); d=r.get("data") or {}; O1=d.get("ossId")
    row=psql(f"SELECT file_name||'|'||original_name||'|'||file_suffix||'|'||url||'|'||service||'|'||ext1 FROM sys_oss WHERE oss_id={O1}") if O1 else ""
    meta=json.loads(row.split("|",5)[5]) if row.count("|")>=5 else {}
    check("oss upload persists row and local file",st==200 and isinstance(O1,int) and row.startswith(f"{F1}|P177演示.txt|txt|/upload/oss/000000/{F1}|local|") and meta.get("storage")=="local" and meta.get("size")==len(content) and meta.get("contentType")=="text/plain" and os.path.exists(meta.get("path","")), (st,r,row))
    check("oss upload response meta",d.get("fileName")==F1 and d.get("originalName")=="P177演示.txt" and d.get("fileSuffix")=="txt" and d.get("size")==len(content) and d.get("contentType")=="text/plain" and d.get("service")=="local" and d.get("url")==f"/upload/oss/000000/{F1}", d)
    st,r=call("/api/v1/resource/oss/upload","POST",{"fileName":"../evil.txt","originalName":"P177报告.pdf","contentBase64":"data:application/pdf;base64,"+base64.b64encode(b"%PDF-1.4 P177").decode()},admin); d2=r.get("data") or {}; O2=d2.get("ossId")
    check("oss upload sanitizes traversal name and data-url",st==200 and isinstance(O2,int) and d2.get("fileName")==f"oss_{O2}.bin" and d2.get("originalName")=="P177报告.pdf" and d2.get("fileSuffix")=="pdf" and d2.get("size")==13,(st,r,d2))
    st,r=call(f"/api/v1/resource/oss/list?fileName={F1}&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("oss list filter and camel meta",st==200 and d.get("total")==1 and d["items"][0].get("ossId")==O1 and d["items"][0].get("size")==len(content) and d["items"][0].get("storage")=="local",r)
    st,r=call("/api/v1/resource/oss/list?originalName=P177&pageNum=1&pageSize=10",token=admin); d=r.get("data") or {}
    check("oss list originalName filter",st==200 and d.get("total")==2 and {x.get("ossId") for x in d["items"]}=={O1,O2},r)
    st,r=call(f"/api/v1/resource/oss/listByIds/{O1},{O2}",token=admin); arr=r.get("data") or []
    check("oss listByIds returns two rows",st==200 and isinstance(arr,list) and {x.get("ossId") for x in arr}=={O1,O2},r)
    st,r=call(f"/api/v1/resource/oss/download/{O1}",token=admin); d=r.get("data") or {}
    check("oss download restores original bytes",st==200 and base64.b64decode(d.get("base64") or "")==content and d.get("size")==len(content) and d.get("contentType")=="text/plain" and d.get("originalName")=="P177演示.txt",r)
    st,r=call("/api/v1/resource/oss/download/999999999",token=admin); check("oss download missing 404",st==404,(st,r))
    path1=meta.get("path","")
    st,r=call(f"/api/v1/resource/oss/{O1},{O2}","DELETE",token=admin); d=r.get("data") or {}
    check("oss delete rows and local file",st==200 and d.get("deleted")==2 and psql(f"SELECT COUNT(*) FROM sys_oss WHERE oss_id IN ({O1},{O2})")=="0" and not os.path.exists(path1),(st,r,d))
    st,r=call(f"/api/v1/resource/oss/download/{O1}",token=admin); check("deleted oss download 404",st==404,(st,r))
    st,r=call(f"/api/v1/resource/oss/list?fileName={F1}",token=admin); d=r.get("data") or {}
    check("deleted oss excluded from list",st==200 and d.get("total")==0,r)
    st,r=call(f"/api/v1/resource/oss/config/{OC1}","DELETE",token=admin); check("oss config delete last",st==200 and (r.get("data") or {}).get("deleted")==1,(st,r))
    st,r=call("/api/v1/resource/oss/config/list?configKey=p177",token=admin); d=r.get("data") or {}
    check("oss config list empty after cleanup",st==200 and d.get("total")==0,r)
finally:
    cleanup()
print(f"PHASE177 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
