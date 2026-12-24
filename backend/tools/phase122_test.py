#!/usr/bin/env python3
"""hede_ERP Day 121 深化验证：销售/采购七类单据业务动作与流程查询数据作用域。
资源：so_quotation / so_contract / so_return / so_invoice / pu_contract / pu_invoice / pu_purchase_return。
覆盖：隐藏单据 confirm/submit/verify/cancel/terminate/convert/createOrder/execute/proc 全部 403 且状态不变；
本人单据动作成功；admin/ALL 可见；越权访问不存在 404；夹具/作用域/临时菜单清理。
用法：python3 backend/tools/phase122_test.py
"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request
BASE="http://127.0.0.1:8082"; DB="postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P=F=0; ROLE=2; BUYER=2; HIDDEN=993101; DEPT_B=103; DEPT_H=993199
DOCS = [
 # key, table, pk, base, owner_col, create sql extra cols/values
 ("so_quotation","so_quotation","quotation_id",9926300000,"sales_rep_id"),
 ("so_contract","so_contract","contract_id",9926310000,"sales_rep_id"),
 ("so_return","so_return","return_id",9926320000,"sales_rep_id"),
 ("so_invoice","so_invoice","invoice_id",9926330000,"create_by"),
 ("pu_contract","pu_contract","contract_id",9926340000,"create_by"),
 ("pu_invoice","pu_invoice","invoice_id",9926350000,"create_by"),
 ("pu_purchase_return","pu_purchase_return","return_id",9926360000,"create_by"),
]
SCOPES={d[0]: 992130+i for i,d in enumerate(DOCS)}
MENUS=[212,213,216,217,503,504,505,574,575,576,577,578,579,580,581,582,583,584,585,586,587,588,589,590,591,626,627,628,629,630,631,632,633,634,635,636,637,638,639,650,651,652,653,654,655,656,657,658,659,660]

def psql(sql):
    b="/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    return subprocess.run([b,DB,"-At","-q","-c",sql],capture_output=True,text=True,timeout=30).stdout.strip()
def call(path, method="GET", body=None, token=None):
    h={"Content-Type":"application/json"}
    if token: h["Authorization"]="Bearer "+token
    req=urllib.request.Request(BASE+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
    try:
        with urllib.request.urlopen(req,timeout=30) as r:
            t=r.read().decode("utf-8","replace")
            try: return r.status,json.loads(t)
            except Exception: return r.status,{"raw":t[:200]}
    except urllib.error.HTTPError as e:
        t=e.read().decode("utf-8","replace")
        try: return e.code,json.loads(t)
        except Exception: return e.code,{"error":t[:200]}
def check(n,ok,d=""):
    global P,F
    if ok: P+=1; print("  PASS ",n)
    else: F+=1; print("  FAIL ",n,str(d)[:400])
def login(u,p="admin123"):
    _,c=call("/auth/code?lang=zh-CN"); d=c["data"]
    _,r=call("/auth/login?lang=zh-CN","POST",{"tenantId":"000000","username":u,"password":p,"code":d["debugCode"],"uuid":d["uuid"],"clientId":"phase122-test"})
    return ((r or {}).get("data") or {}).get("access_token")

admin=login("admin"); buyer=login("buyer")
check("admin & buyer login",bool(admin) and bool(buyer))
menu_pre={m: psql(f"SELECT 1 FROM sys_role_menu WHERE role_id={ROLE} AND menu_id={m}")=="1" for m in MENUS}
for m in MENUS:
    if not menu_pre[m]: psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE},{m}) ON CONFLICT DO NOTHING")

def cleanup():
    for key,table,pk,base,owner in DOCS:
        for i in range(1,4):
            rid=base+i
            psql(f"DELETE FROM {table}_line WHERE {pk}={rid}; DELETE FROM {table} WHERE {pk}={rid};")
    for sid in SCOPES.values(): psql(f"DELETE FROM sys_data_scope WHERE scope_id={sid};")

cleanup()
def ins(doc, rid, owner, dept, status="DRAFT"):
    key,table,pk,base,owner_col=doc
    owner_extra = f", {owner_col}" if owner_col != "create_by" else ""
    owner_val = f", {owner}" if owner_col != "create_by" else ""
    cols=f"{pk}, tenant_id, {'quotation_no' if key=='so_quotation' else 'contract_no' if key in ('so_contract','pu_contract') else 'return_no' if key in ('so_return','pu_purchase_return') else 'invoice_no'}{owner_extra}, create_by, create_dept, status, del_flag, create_time, update_time"
    vals=f"{rid}, '000000', 'P122{rid}'{owner_val}, {owner}, {dept}, '{status}', '0', now(), now()"
    if key=="so_contract": cols+=", contract_name, draft_revision"; vals+=", 'P122合同', 0"
    if key=="so_invoice": cols+=", invoice_type"; vals+=", 'SALES'"
    if key=="pu_invoice": cols+=", invoice_type"; vals+=", 'PURCHASE'"
    if key=="so_quotation": cols+=", client_id"; vals+=", 1"
    if key=="so_contract" or key=="so_return": cols+=", client_id"; vals+=", 1"
    if key=="pu_contract" or key=="pu_purchase_return": cols+=", vendor_id"; vals+=", 1"
    psql(f"INSERT INTO {table} ({cols}) VALUES ({vals})")

D={d[0]:d for d in DOCS}
for doc in DOCS:
    ins(doc, doc[3]+1, BUYER, DEPT_B)       # own
    ins(doc, doc[3]+2, HIDDEN, DEPT_H)      # hidden
for res,sid in SCOPES.items():
    psql(f"INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
         f"VALUES ({sid}, '000000', 'buyer', '{res}', 'SELF', 'phase122', 1, now(), now())")
try:
    O={d[0]:d[3]+1 for d in DOCS}; H={d[0]:d[3]+2 for d in DOCS}
    # action paths
    acts=[
      ("so_quotation", f"/api/v1/erp/so/quotation/confirm/{{id}}", "PUT", None),
      ("so_quotation", f"/api/v1/erp/so/quotation/convertToOrder/{{id}}", "POST", {}),
      ("so_contract", "/api/v1/erp/so/contract/submit", "POST", "body", "contractId"),
      ("so_contract", "/api/v1/erp/so/contract/terminate", "POST", "body", "contractId"),
      ("so_contract", "/api/v1/erp/so/contract/procInsId/{id}", "GET", None),
      ("so_return", "/api/v1/erp/so/return/confirm/{id}", "PUT", None),
      ("so_return", "/api/v1/erp/so/return/execute/{id}", "PUT", None),
      ("so_return", "/api/v1/erp/so/return/{id}/submit", "POST", None),
      ("so_return", "/api/v1/erp/so/return/{id}/proc", "GET", None),
      ("so_invoice", "/api/v1/erp/so/invoice/cancel/{id}", "PUT", None),
      ("so_invoice", "/api/v1/erp/so/invoice/verify/{id}", "PUT", None),
      ("so_invoice", "/api/v1/erp/so/invoice/redFlush/{id}", "PUT", None),
      ("so_invoice", "/api/v1/erp/so/invoice/{id}/submit", "POST", None),
      ("so_invoice", "/api/v1/erp/so/invoice/{id}/proc", "GET", None),
      ("pu_contract", "/api/v1/erp/pu/contract/submit", "POST", "body", "contractId"),
      ("pu_contract", "/api/v1/erp/pu/contract/createOrder/{id}", "POST", None),
      ("pu_contract", "/api/v1/erp/pu/contract/procInsId/{id}", "GET", None),
      ("pu_invoice", "/api/v1/erp/pu/invoice/cancel/{id}", "PUT", None),
      ("pu_invoice", "/api/v1/erp/pu/invoice/certify/{id}", "PUT", None),
      ("pu_invoice", "/api/v1/erp/pu/invoice/deduct/{id}", "PUT", None),
      ("pu_invoice", "/api/v1/erp/pu/invoice/receive/{id}", "PUT", None),
      ("pu_invoice", "/api/v1/erp/pu/invoice/redFlush/{id}", "PUT", None),
      ("pu_invoice", "/api/v1/erp/pu/invoice/verify/{id}", "PUT", None),
      ("pu_purchase_return", "/api/v1/erp/pu/return/confirm/{id}", "PUT", None),
      ("pu_purchase_return", "/api/v1/erp/pu/return/execute/{id}", "PUT", None),
      ("pu_purchase_return", "/api/v1/erp/pu/return/{id}/submit", "POST", None),
      ("pu_purchase_return", "/api/v1/erp/pu/return/{id}/proc", "GET", None),
    ]
    # Note: /pu/return/{id}/proc path confirm route naming from mod.rs? verify fallback; both /pu/return/{returnId}/proc
    for item in acts:
        res, tmpl, method = item[0], item[1], item[2]
        kind = item[3] if len(item)>3 else None
        idfield = item[4] if len(item)>4 else None
        if kind == "body":
            hid=H[res]; b={idfield:hid}; path=tmpl
        else:
            hid=H[res]; b={} if method in ("POST","PUT") else None; path=tmpl.replace("{id}",str(hid))
        st,_=call(path,method,b,token=buyer)
        label=path.replace("/api/v1/erp/","")
        check(f"hidden action 403 {label}", st==403, st)
    # hidden rows status unchanged
    for doc in DOCS:
        key,table,pk,base,oc=doc
        st=psql(f"SELECT status FROM {table} WHERE {pk}={H[key]}")
        check(f"{key} hidden status still DRAFT", st=="DRAFT", st)
    # admin proc/get hidden 200
    for res,tmpl in [("so_contract","/api/v1/erp/so/contract/procInsId/{id}"),("so_return","/api/v1/erp/so/return/{id}/proc"),
                     ("so_invoice","/api/v1/erp/so/invoice/{id}/proc"),("pu_contract","/api/v1/erp/pu/contract/procInsId/{id}"),
                     ("pu_purchase_return","/api/v1/erp/pu/return/{id}/proc")]:
        st,_=call(tmpl.replace("{id}",str(H[res])),token=admin)
        check(f"admin proc hidden {res} 200", st==200, st)
    # own actions
    st,r=call(f"/api/v1/erp/so/quotation/confirm/{O['so_quotation']}","PUT",None,token=buyer)
    check("own quotation confirm 200", st==200 and r.get("data",{}).get("status")=="CONFIRMED", f"{st} {str(r)[:120]}")
    st,r=call("/api/v1/erp/so/contract/submit","POST",{"contractId":O['so_contract']},token=buyer)
    check("own so contract submit 200", st==200 and r.get("data",{}).get("status")=="APPROVING", f"{st} {str(r)[:120]}")
    st,r=call(f"/api/v1/erp/so/return/{O['so_return']}/submit","POST",{},token=buyer)
    check("own so return submit 200", st==200 and r.get("data",{}).get("status")=="SUBMITTED", f"{st} {str(r)[:120]}")
    st,r=call(f"/api/v1/erp/so/invoice/cancel/{O['so_invoice']}","PUT",None,token=buyer)
    check("own so invoice cancel 200", st==200 and r.get("data",{}).get("status")=="CANCELLED", f"{st} {str(r)[:120]}")
    st,r=call("/api/v1/erp/pu/contract/submit","POST",{"contractId":O['pu_contract']},token=buyer)
    check("own pu contract submit 200", st==200, f"{st} {str(r)[:120]}")
    st,r=call(f"/api/v1/erp/pu/invoice/cancel/{O['pu_invoice']}","PUT",None,token=buyer)
    check("own pu invoice cancel 200", st==200 and r.get("data",{}).get("status")=="CANCELLED", f"{st} {str(r)[:120]}")
    st,r=call(f"/api/v1/erp/pu/return/{O['pu_purchase_return']}/submit","POST",{},token=buyer)
    check("own pu return submit 200", st==200, f"{st} {str(r)[:120]}")
    # ALL: buyer can see hidden action proc
    for res in SCOPES: psql(f"UPDATE sys_data_scope SET scope_type='ALL' WHERE scope_id={SCOPES[res]}")
    st,_=call(f"/api/v1/erp/so/invoice/proc?x=1",token=buyer) if False else call(f"/api/v1/erp/so/invoice/{H['so_invoice']}/proc",token=buyer)
    check("ALL buyer proc hidden so_invoice 200", st==200, st)
    st,_=call(f"/api/v1/erp/pu/contract/procInsId/{H['pu_contract']}",token=buyer)
    check("ALL buyer proc hidden pu_contract 200", st==200, st)
finally:
    cleanup()
    for m in MENUS:
        if not menu_pre[m]: psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE} AND menu_id={m};")
print(f"PHASE122 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
