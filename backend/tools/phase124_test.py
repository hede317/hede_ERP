#!/usr/bin/env python3
"""hede_ERP Day 123 验证：生产/排程/MES/质检/设备/成本域 OpenAPI 扩展（167 路径 / 239 操作）。
用法：python3 backend/tools/phase124_test.py
"""
import json, re, sys, urllib.request
BASE="http://127.0.0.1:8082"
P=F=0
ROOT="/Users/hedeyou/WorkBuddy AI/2026-12-16-20-56-17/hede_ERP"
def get(path):
    with urllib.request.urlopen(BASE+path,timeout=30) as r:
        return r.status,json.loads(r.read().decode())
def check(n,ok,d=""):
    global P,F
    if ok: P+=1; print("  PASS ",n)
    else: F+=1; print("  FAIL ",n,str(d)[:300])
src=open(ROOT+"/backend/crates/api/src/openapi_erp_core.rs",encoding="utf-8").read()
routes=re.findall(r'\(\s*"(/api/v1/erp/[^"]+)"\s*,\s*&\[([^\]]+)\]',src)
expected={p:[m.strip().strip('"') for m in ms.split(',')] for p,ms in routes}
check("source has 167 routes / 239 operations",len(expected)==167 and sum(len(v) for v in expected.values())==239,(len(expected),sum(len(v) for v in expected.values())))
zh_st,zh=get("/openapi.json?lang=zh-CN"); en_st,en=get("/openapi.json?lang=en-US")
check("zh/en openapi 200 & paths consistent",zh_st==200 and en_st==200 and len(zh["paths"])==len(en["paths"]) and len(zh["paths"])>=1036,(len(zh["paths"]),len(en["paths"])))
missing=[p for p in expected if p not in zh["paths"] or p not in en["paths"]]
check("all 167 new paths registered in zh/en",not missing,missing[:5])
bad_methods=[]
for p,ms in expected.items():
    for m in ms:
        if m.lower() not in zh["paths"].get(p,{}) or m.lower() not in en["paths"].get(p,{}):
            bad_methods.append((p,m))
check("all 239 methods registered in zh/en",not bad_methods,bad_methods[:5])
check("total methods count matches",sum(len(v) for v in zh["paths"].values())>=757+239)
# 样例：query / path / requestBody / export
op=zh["paths"]["/api/v1/erp/sch/plan/list"]["get"]
params=[x["name"] for x in op.get("parameters",[])]
check("list GET has page/pageSize/keyword",all(k in params for k in ("page","pageSize","keyword")),params)
op=zh["paths"]["/api/v1/erp/prd/work-orders/{wo_id}/release"]["post"]
check("path param wo_id & requestBody present",any(x["name"]=="wo_id" and x["in"]=="path" for x in op.get("parameters",[])) and "requestBody" in op,op)
op=zh["paths"]["/api/v1/erp/sch/plan/export"]["post"]
check("export POST has no requestBody", "requestBody" not in op,op)
for p,m in [("/api/v1/erp/mes/andon/{id}/actions/{action}","POST"),("/api/v1/erp/qc/ipqc/{id}/judge","POST"),("/api/v1/erp/eq/inspections/auto-generate","POST"),("/api/v1/erp/cost/standard-variance","GET")]:
    check(f"sample {m} {p}",p in zh["paths"] and m.lower() in zh["paths"][p])
# 英文无中文残留
cjk=re.compile(r'[\u4e00-\u9fff]')
bad=[]
for p in expected:
    for m,op in en["paths"][p].items():
        for k in ("summary","description"):
            if cjk.search(str(op.get(k,""))): bad.append((p,m,k,op.get(k)))
check("en summaries/descriptions have no Chinese",not bad,bad[:3])
check("zh summaries use Chinese labels",cjk.search(zh["paths"]["/api/v1/erp/prd/work-orders"]["get"]["summary"]) is not None)
# 既有路径保留
for p in ["/api/v1/report/definitions","/api/v1/report/dashboards","/api/v1/erp/so/contract"]:
    check(f"existing path preserved {p}",p in zh["paths"])
print(f"PHASE124 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
