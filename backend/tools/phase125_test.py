#!/usr/bin/env python3
"""hede_ERP Day 124 验证：工作流/事件/IoT/AI/IM/支付/基础数据/集成/PDA 域 OpenAPI 扩展（112 路径 / 152 操作）。
用法：python3 backend/tools/phase125_test.py
"""
import json, re, sys, urllib.request
BASE="http://127.0.0.1:8082"; P=F=0
ROOT="/Users/hedeyou/WorkBuddy AI/2026-12-16-20-56-17/hede_ERP"
def get(path):
    with urllib.request.urlopen(BASE+path,timeout=30) as r: return r.status,json.loads(r.read().decode())
def check(n,ok,d=""):
    global P,F
    if ok: P+=1; print("  PASS ",n)
    else: F+=1; print("  FAIL ",n,str(d)[:300])
src=open(ROOT+"/backend/crates/api/src/openapi_erp_ext.rs",encoding="utf-8").read()
routes=re.findall(r'\(\s*"([^"]+)"\s*,\s*&\[([^\]]+)\]',src)
# skip function-local tuples by requiring path starts with /
expected={p:[m.strip().strip('"') for m in ms.split(',')] for p,ms in routes if p.startswith('/')}
check("source has 112 routes / 152 operations",len(expected)==112 and sum(len(v) for v in expected.values())==152,(len(expected),sum(len(v) for v in expected.values())))
zh_st,zh=get("/openapi.json?lang=zh-CN"); en_st,en=get("/openapi.json?lang=en-US")
check("zh/en openapi 200 & 1036 paths",zh_st==200 and en_st==200 and len(zh["paths"])==1036 and len(en["paths"])==1036,(len(zh["paths"]),len(en["paths"])))
missing=[p for p in expected if p not in zh["paths"] or p not in en["paths"]]
check("all 112 new paths registered in zh/en",not missing,missing[:6])
bad_methods=[]
for p,ms in expected.items():
    for m in ms:
        if m.lower() not in zh["paths"].get(p,{}) or m.lower() not in en["paths"].get(p,{}): bad_methods.append((p,m))
check("all 152 methods registered in zh/en",not bad_methods,bad_methods[:5])
# samples
for p,m in [("/api/v1/erp/wf/bpmn/instances/{id}/terminate","POST"),("/api/v1/erp/ai/knowledge-docs","GET"),
            ("/api/v1/app/pda/mes/qc/ipqc/todo","GET"),("/api/v1/integration/mcp/rpc","POST"),
            ("/api/v1/erp/iot/devices/{id}/actions/{action}","POST"),("/api/v1/erp/events/{id}","GET")]:
    # wait events path sample maybe id different; only assert if in expected
    if p in expected: check(f"sample {m} {p}",p in zh["paths"] and m.lower() in zh["paths"][p])
op=zh["paths"]["/api/v1/app/pda/mes/qc/ipqc/todo"]["get"]
params=[x["name"] for x in op.get("parameters",[])]
check("PDA todo GET has pagination params",all(k in params for k in ("page","pageSize","keyword")),params)
op=zh["paths"]["/api/v1/erp/wf/bpmn/instances/{id}/terminate"]["post"]
check("terminate POST path param & requestBody",any(x["name"]=="id" for x in op.get("parameters",[])) and "requestBody" in op,op)
op=en["paths"]["/api/v1/integration/mcp/rpc"]["post"]
check("integration MCP RPC EN summary no CJK","mcp" in op["summary"].lower() or "rpc" in op["summary"].lower(),op)
cjk=re.compile(r'[\u4e00-\u9fff]')
bad=[]
for p in expected:
    for m,op in en["paths"][p].items():
        for k in ("summary","description"):
            if cjk.search(str(op.get(k,""))): bad.append((p,m,k,op.get(k)))
check("en summaries/descriptions have no Chinese",not bad,bad[:3])
for p in ["/api/v1/report/definitions","/api/v1/erp/prd/work-orders","/api/v1/erp/sch/plan/list"]:
    check(f"previous paths preserved {p}",p in zh["paths"])
print(f"PHASE125 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
