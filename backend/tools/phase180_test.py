#!/usr/bin/env python3
"""hede_ERP Day 179 验证：运行时只读观测（challenge 校验、认证与权限、运行时/数据源实时元数据、报告字段与脱敏、只读无落库）。"""
import hashlib, json, os, shutil, subprocess, sys, urllib.error, urllib.request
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
    else: F+=1; print("  FAIL ",n,str(d)[:2000])
def login(u,tenant="000000",p="admin123",client="phase180"):
    st,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    st,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":tenant,"username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":client})
    return (r.get("data") or {}).get("access_token") if st==200 else None
def sha(v): return hashlib.sha256(v.encode()).hexdigest()
def cleanup():
    psql("DELETE FROM sys_oper_log WHERE oper_url LIKE '%runtime/attestation%' OR title LIKE '%runtime/attestation%';")
admin=login("admin"); finance=login("finance"); t2=login("t2admin","100001")
cleanup()
A="a"*64; Bch="b"*64
raw_sysid=psql("SELECT system_identifier::text FROM pg_control_system()")
op_before=int(psql("SELECT COUNT(*) FROM sys_oper_log")); li_before=int(psql("SELECT COUNT(*) FROM sys_logininfor"))
try:
    st,r=call(f"/api/v1/system/runtime/attestation?challenge={A}",token=admin); d=r.get("data") or {}
    rt=d.get("runtime") or {}; ds=(d.get("datasources") or {}).get("master") or {}
    check("attestation 200 observed report schema",st==200 and r.get("ok") is True and d.get("schemaVersion")==3 and d.get("status")=="OBSERVED" and d.get("diagnosticCategory")=="LOCAL_RUNTIME_OBSERVED" and d.get("businessWriteAuthorized") is False,d)
    check("attestation challenge hash and server nonce",d.get("challengeSha256")==sha(A) and isinstance(d.get("serverNonceSha256"),str) and len(d.get("serverNonceSha256"))==64 and d.get("serverNonceSha256")!=d.get("challengeSha256"),d)
    check("attestation principal and tenant hashes",d.get("principalSha256")==sha("1") and d.get("tenantSha256")==sha("000000"),d)
    check("attestation runtime observation",isinstance(rt.get("pid"),int) and rt.get("pid")>0 and rt.get("startedAt") and isinstance(rt.get("instanceSha256"),str) and len(rt.get("instanceSha256"))==64 and rt.get("activeProfiles")==["dev"],rt)
    check("attestation datasource observed metadata",d.get("datasourceObservationStatus")=="OBSERVED" and ds.get("port")==5432 and ds.get("schema")=="hede_ERP" and ds.get("serverUuidSha256")==sha(raw_sysid) and ds.get("identitySource")=="LIVE_SQL_METADATA_SELECT" and ds.get("observedAt"),ds)
    blob=json.dumps(r,ensure_ascii=False)
    check("attestation report redacts raw challenge/system id/token",A not in blob and raw_sysid not in blob and admin not in blob and "access_token" not in blob)
    st,r2=call(f"/api/v1/system/runtime/attestation?challenge={A}",token=admin); d2=r2.get("data") or {}; rt2=d2.get("runtime") or {}
    check("attestation instance stable across calls, nonce refreshed",st==200 and rt2.get("pid")==rt.get("pid") and rt2.get("startedAt")==rt.get("startedAt") and rt2.get("instanceSha256")==rt.get("instanceSha256") and d2.get("serverNonceSha256")!=d.get("serverNonceSha256") and d2.get("challengeSha256")==sha(A),(d2.get("serverNonceSha256"),d.get("serverNonceSha256")))
    st,r3=call(f"/api/v1/system/runtime/attestation?challenge={Bch}",token=admin); d3=r3.get("data") or {}; rt3=d3.get("runtime") or {}
    check("attestation different challenge hash",st==200 and d3.get("challengeSha256")==sha(Bch) and d3.get("challengeSha256")!=d.get("challengeSha256") and rt3.get("instanceSha256")==rt.get("instanceSha256"),d3)
    for name,q in [("missing", ""), ("short", "?challenge=abc"), ("uppercase", "?challenge="+"A"*64), ("too_long", "?challenge="+"a"*65), ("non_hex", "?challenge="+"g"*64), ("extra_param", f"?challenge={A}&foo=1"), ("duplicate", f"?challenge={A}&challenge={Bch}"), ("wrong_key", f"?x={A}")]:
        st,r=call("/api/v1/system/runtime/attestation"+q,token=admin)
        check(f"attestation invalid challenge rejected ({name}) 400",st==400 and r.get("ok") is False and "ATTESTATION_CHALLENGE_INVALID" in str(r.get("error")),(st,r))
    st,r=call(f"/api/v1/system/runtime/attestation?challenge={A}",token=finance)
    check("attestation non-permitted user rejected 403",st==403 and r.get("ok") is False,(st,r))
    st,r=call(f"/api/v1/system/runtime/attestation?challenge={A}")
    check("attestation unauthenticated rejected",st in (401,403),(st,r))
    st,r=call(f"/api/v1/system/runtime/attestation?challenge={A}",token=t2); d=r.get("data") or {}; rt=d.get("runtime") or {}
    check("attestation t2admin observed with own tenant hash",st==200 and d.get("status")=="OBSERVED" and d.get("tenantSha256")==sha("100001") and d.get("principalSha256")==sha("6") and (d.get("datasources") or {}).get("master",{}).get("schema")=="hede_ERP",d)
    op_after=int(psql("SELECT COUNT(*) FROM sys_oper_log")); li_after=int(psql("SELECT COUNT(*) FROM sys_logininfor"))
    att_rows=int(psql("SELECT COUNT(*) FROM sys_oper_log WHERE oper_url LIKE '%runtime/attestation%' OR title LIKE '%runtime/attestation%'"))
    check("attestation GET is read-only (no oper/login log writes)",op_after==op_before and li_after==li_before and att_rows==0,(op_before,op_after,li_before,li_after,att_rows))
    st,r=call("/api/v1/system/runtime/attestation","POST",{"challenge":A},admin)
    check("attestation POST rejected 405",st==405,(st,r))
finally:
    cleanup()
print(f"PHASE180 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
