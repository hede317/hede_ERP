#!/usr/bin/env python3
"""hede_ERP Day 6 接口验证：① 安全收口（唯一冲突本地化 / Webhook SSRF 防护）+ ② 单据联动（退货库存回写 / 发票核定自动凭证 / 报工领料回写工单）+ ③ 报表中心（SQL 数据集报表）。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~016，已导入迁移数据）。
用法：python3 backend/tools/phase11_test.py
"""
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "clean_test_fixtures.py")], stdout=subprocess.DEVNULL, check=False)
P = 0
F = 0


def call(path, method="GET", body=None, token=None, lang=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:240])


def login(u):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": "000000", "username": u, "password": "admin123", "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return r["data"]["access_token"]


def err(r):
    return r.get("error") or r.get("msg") or ""


def near(a, b):
    return abs(float(a or 0) - float(b)) < 1e-6


admin = login("admin")
finance = login("finance")
keeper = login("keeper")
buyer = login("buyer")


def stock_total(material_id, warehouse_id=None):
    q = f"/api/v1/erp/wm/stock?page=1&pageSize=200&warehouseId={warehouse_id}" if warehouse_id else "/api/v1/erp/wm/stock?page=1&pageSize=200"
    _, r = call(q, token=admin)
    return round(sum(float(i.get("stock_quantity") or 0) for i in (r.get("data") or {}).get("items", []) if i.get("material_id") == material_id), 6)


def stock_wh_with(material_id):
    _, r = call("/api/v1/erp/wm/stock?page=1&pageSize=100", token=admin)
    for it in (r.get("data") or {}).get("items", []):
        if it.get("material_id") == material_id and float(it.get("stock_quantity") or 0) > 2:
            return it.get("warehouse_id")
    return None


def tx_rows(code):
    _, r = call(f"/api/v1/erp/wm/stock-tx?page=1&pageSize=100&keyword={code}", token=admin)
    return [x for x in (r.get("data") or {}).get("items", []) if x.get("source_doc_code") == code]


# ============ ① 安全收口 ============
print("== 安全收口：唯一冲突本地化 / Webhook SSRF ==")
_, o = call("/api/v1/erp/common/options", token=admin)
mats = o["data"]["materials"]
m1, m2 = str(mats[0]["material_id"]), str(mats[1]["material_id"])
bom = {"bomName": "T11-DUP-BOM", "parentMaterialId": m1, "bomVersion": "V11DUP", "bomType": "PRODUCTION", "sourceType": "SELF",
       "lines": [{"childMaterialId": m2, "quantityPerParent": "1", "sourceType": "SELF"}]}
st, r = call("/api/v1/erp/prd/boms", "POST", bom, token=admin)
check("bom create first 200", st == 200, r)
st, r = call("/api/v1/erp/prd/boms", "POST", bom, token=admin, lang="zh")
check("duplicate BOM -> 400 localized zh (not 500)", st == 400 and "已存在" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/prd/boms", "POST", bom, token=admin, lang="en")
check("duplicate BOM -> localized en", st == 400 and "already exists" in err(r).lower(), err(r))
st, r = call("/api/v1/integration/webhooks", "POST", {"name": "T11-private", "targetUrl": "http://127.0.0.1:9999/hook"}, token=admin, lang="zh")
check("webhook loopback blocked 400 localized", st == 400 and "内网" in err(r), (st, err(r)))
st, r = call("/api/v1/integration/webhooks", "POST", {"name": "T11-private2", "targetUrl": "http://192.168.1.10/hook"}, token=admin)
check("webhook private ip blocked 400", st == 400, st)
st, r = call("/api/v1/integration/webhooks", "POST", {"name": "T11-private3", "targetUrl": "file:///etc/passwd"}, token=admin)
check("webhook non-http scheme blocked 400", st == 400, st)
st, r = call("/api/v1/integration/webhooks", "POST", {"name": "T11-public", "targetUrl": "https://example.com/hook"}, token=admin)
check("webhook public https allowed 201", st == 201, (st, err(r)))

# ============ ② 单据联动 ============
print("== 单据联动：销售退货回库存 / 采购退货扣库存 ==")
wh = stock_wh_with(1)
check("found warehouse holding material 1 stock", wh is not None, wh)
if wh is not None:
    s0 = stock_total(1, wh)
    st, r = call("/api/v1/erp/so/returns", "POST", {"clientId": "1", "returnDate": "2026-12-18", "warehouseId": str(wh),
                  "lines": [{"materialId": "1", "returnQuantity": "2", "unitPrice": "100", "taxRate": "13"}]}, token=finance)
    d = r.get("data") or {}
    srid, srno = d.get("return_id"), d.get("return_no") or ""
    check("sales return create 200", st == 200 and srno.startswith("SRT"), r)
    st, r = call(f"/api/v1/erp/so/returns/{srid}/actions/confirm", "POST", token=finance)
    check("sales return confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
    check("sales return confirm increases stock at warehouse by 2", abs(stock_total(1, wh) - (s0 + 2)) < 1e-6, (s0, stock_total(1, wh)))
    txs = tx_rows(srno)
    check("SALES_RETURN tx written (flag +1, qty 2)", any(t.get("tx_type") == "SALES_RETURN" and t.get("tx_flag") == 1 and near(t.get("tx_quantity"), 2) for t in txs), txs)

t0 = stock_total(1)
st, r = call("/api/v1/erp/pu/returns", "POST", {"vendorId": "1", "returnDate": "2026-12-18", "returnReason": "T11退货",
              "lines": [{"materialId": "1", "returnQuantity": "1", "unitPrice": "50", "taxRate": "13"}]}, token=buyer)
d = r.get("data") or {}
prid, prno = d.get("return_id"), d.get("return_no") or ""
check("purchase return create 200", st == 200 and prno.startswith("PRT"), r)
st, r = call(f"/api/v1/erp/pu/returns/{prid}/actions/confirm", "POST", token=buyer)
check("purchase return confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
check("purchase return confirm decreases total stock by 1 (cross-warehouse FIFO)", abs(stock_total(1) - (t0 - 1)) < 1e-6, (t0, stock_total(1)))
txs = tx_rows(prno)
check("PURCHASE_RETURN tx written (flag -1, qty 1)", any(t.get("tx_type") == "PURCHASE_RETURN" and t.get("tx_flag") == -1 and near(t.get("tx_quantity"), 1) for t in txs), txs)

print("== 单据联动：发票核定/核销自动生成并过账凭证 ==")
st, r = call("/api/v1/erp/pu/invoices", "POST", {"supplierInvoiceNo": "T11-AP-001", "vendorId": "1", "invoiceDate": "2026-12-18",
              "lines": [{"materialId": "1", "quantity": "2", "unitPrice": "100", "taxRate": "13"}]}, token=buyer)
d = r.get("data") or {}
piv_id, piv_no = d.get("invoice_id"), d.get("invoice_no") or ""
check("purchase invoice created (net 200 / tax 26 / total 226)", st == 200 and near(d.get("total_amount"), 226), r)
st, r = call(f"/api/v1/erp/pu/invoices/{piv_id}/actions/verify", "POST", token=buyer)
check("purchase invoice verify -> VERIFIED with verified_amount=226", st == 200 and (r.get("data") or {}).get("status") == "VERIFIED" and near((r.get("data") or {}).get("verified_amount"), 226), r)
st, r = call(f"/api/v1/erp/fin/vouchers?page=1&pageSize=20&keyword={piv_no}", token=finance)
items = (r.get("data") or {}).get("items") or []
auto = next((x for x in items if piv_no in json.dumps(x, ensure_ascii=False)), None)
check("auto voucher found for purchase invoice", st == 200 and auto is not None, items[:1])
if auto:
    check("auto voucher POSTED & balanced 226", auto.get("status") == "POSTED" and near(auto.get("total_debit"), 226) and near(auto.get("total_credit"), 226), auto)
    st, vd = call(f"/api/v1/erp/fin/vouchers/{auto.get('voucher_id')}", token=finance)
    lines = (vd.get("data") or {}).get("lines") or []
    by_acc = {l.get("account_code"): l for l in lines}
    check("auto voucher lines: Dr 1403 200 / Dr 2221.02 26 / Cr 2202 226", len(lines) == 3 and near(by_acc.get("1403", {}).get("debit"), 200) and near(by_acc.get("2221.02", {}).get("debit"), 26) and near(by_acc.get("2202", {}).get("credit"), 226), lines)

st, r = call("/api/v1/erp/so/invoices", "POST", {"invoiceType": "VAT", "clientId": "1", "invoiceDate": "2026-12-18",
              "lines": [{"materialId": "1", "quantity": "3", "unitPrice": "100", "taxRate": "13"}]}, token=finance)
d = r.get("data") or {}
siv_id, siv_no = d.get("invoice_id"), d.get("invoice_no") or ""
st, r = call(f"/api/v1/erp/so/invoices/{siv_id}/actions/verify", "POST", token=finance)
check("sales invoice verify -> VERIFIED with verified_amount=339", st == 200 and (r.get("data") or {}).get("status") == "VERIFIED" and near((r.get("data") or {}).get("verified_amount"), 339), r)
st, r = call(f"/api/v1/erp/fin/vouchers?page=1&pageSize=20&keyword={siv_no}", token=finance)
items = (r.get("data") or {}).get("items") or []
auto2 = next((x for x in items if siv_no in json.dumps(x, ensure_ascii=False)), None)
check("auto voucher found for sales invoice", auto2 is not None, items[:1])
if auto2:
    st, vd = call(f"/api/v1/erp/fin/vouchers/{auto2.get('voucher_id')}", token=finance)
    lines = (vd.get("data") or {}).get("lines") or []
    by_acc = {l.get("account_code"): l for l in lines}
    check("auto voucher lines: Dr 1122 339 / Cr 6001 300 / Cr 2221.01 39", len(lines) == 3 and near(by_acc.get("1122", {}).get("debit"), 339) and near(by_acc.get("6001", {}).get("credit"), 300) and near(by_acc.get("2221.01", {}).get("credit"), 39), lines)

print("== 单据联动：报工/领料回写工单 ==")
st, r = call("/api/v1/erp/prd/work-orders?page=1&pageSize=5", token=admin)
wo = ((r.get("data") or {}).get("items") or [None])[0]
if wo:
    wo_id, wo_no = wo.get("wo_id"), wo.get("wo_no")
    st, wd = call(f"/api/v1/erp/prd/work-orders/{wo_id}", token=admin)
    dod = wd.get("data") or {}
    comp0 = float(dod.get("completed_qty") or 0)
    issue0 = float(dod.get("issued_qty") or 0)
    st, r = call("/api/v1/erp/prd/work-reports", "POST", {"woNo": wo_no, "processName": "装配", "workerName": "T11", "reportDate": "2026-12-18", "reportedQty": "4", "goodQty": "3", "scrapQty": "1"}, token=keeper)
    wrid = (r.get("data") or {}).get("report_id")
    st, r = call(f"/api/v1/erp/prd/work-reports/{wrid}/actions/audit", "POST", token=keeper)
    check("work report audited 200", st == 200, r)
    st, wd = call(f"/api/v1/erp/prd/work-orders/{wo_id}", token=admin)
    dod = wd.get("data") or {}
    check("work report audit writes back to work order completed_qty +3", near(float(dod.get("completed_qty") or 0), comp0 + 3), (comp0, dod.get("completed_qty")))
    if wh is not None:
        st, r = call("/api/v1/erp/wm/prd-issues", "POST", {"woNo": wo_no, "warehouseId": str(wh), "issueDate": "2026-12-18", "lines": [{"materialId": "1", "quantity": "2", "unitPrice": "1"}]}, token=keeper)
        pi_id = (r.get("data") or {}).get("issue_id")
        st, r = call(f"/api/v1/erp/wm/prd-issues/{pi_id}/actions/confirm", "POST", token=keeper)
        check("production issue confirmed 200", st == 200, r)
        st, wd = call(f"/api/v1/erp/prd/work-orders/{wo_id}", token=admin)
        dod = wd.get("data") or {}
        check("production issue confirm writes back to work order issued_qty +2", near(float(dod.get("issued_qty") or 0), issue0 + 2), (issue0, dod.get("issued_qty")))
else:
    check("work order available for linkage test", False, "no work order")

# ============ ③ 报表中心 ============
print("== 报表中心（SQL 数据集 + 运行 + CSV 导出） ==")
rb = {"code": "T11-RPT-001", "name": "T11销售发票清单", "kind": "SQL", "draftJson": "SELECT invoice_no, client_name, total_amount FROM so_invoice WHERE status <> 'CANCELLED' ORDER BY invoice_id LIMIT 5"}
st, r = call("/api/v1/erp/rpt/definitions", "POST", rb, token=admin)
d = r.get("data") or {}
rid = d.get("report_id")
check("report definition create 200", st == 200 and d.get("code") == "T11-RPT-001", r)
st, r = call(f"/api/v1/erp/rpt/definitions/{rid}/run", token=admin)
d = r.get("data") or {}
check("report run returns rows & columns", st == 200 and d.get("rowCount", 0) > 0 and "invoice_no" in (d.get("columns") or []), (st, d.get("rowCount"), d.get("columns")))
st, r = call(f"/api/v1/erp/rpt/definitions/{rid}/run?format=csv", token=admin)
d = r.get("data") or {}
csv = d.get("csv") or ""
check("report run format=csv returns CSV with header & lines", st == 200 and all(x in csv.split("\n")[0] for x in ["invoice_no", "client_name", "total_amount"]) and csv.count("\n") >= 2, csv[:80])
st, r = call("/api/v1/erp/rpt/definitions", "POST", {"code": "T11-RPT-BAD", "name": "坏SQL", "kind": "SQL", "draftJson": "DELETE FROM sys_user"}, token=admin)
bad_id = (r.get("data") or {}).get("report_id")
st, r = call(f"/api/v1/erp/rpt/definitions/{bad_id}/run", token=admin, lang="zh")
check("non-select SQL rejected (zh localized)", st == 400 and "SELECT" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/rpt/definitions", "POST", {"code": "T11-RPT-BAD2", "name": "多语句", "kind": "SQL", "draftJson": "SELECT 1; DROP TABLE sys_user"}, token=admin)
bad2 = (r.get("data") or {}).get("report_id")
st, r = call(f"/api/v1/erp/rpt/definitions/{bad2}/run", token=admin)
check("multi-statement SQL rejected", st == 400, st)
call(f"/api/v1/erp/rpt/definitions/{bad_id}", "DELETE", token=admin)
call(f"/api/v1/erp/rpt/definitions/{bad2}", "DELETE", token=admin)
st, r = call("/api/v1/erp/rpt/definitions", "POST", rb, token=finance)
check("report create duplicate code -> 400 localized duplicate", st == 400 and "已存在" in err(r), (st, err(r)))
st, r = call(f"/api/v1/erp/rpt/definitions/{rid}", "PUT", {**rb, "name": "T11销售发票清单改"}, token=admin)
check("report update 200", st == 200 and (r.get("data") or {}).get("name") == "T11销售发票清单改", err(r))
st, r = call("/api/v1/erp/rpt/definitions", token=buyer)
check("buyer read reports 403", st == 403, st)
st, r = call("/api/v1/erp/rpt/definitions", "POST", rb, token=keeper)
check("keeper create report 403", st == 403, st)
st, r = call(f"/api/v1/erp/rpt/definitions/{rid}", "DELETE", token=admin)
st2, _ = call(f"/api/v1/erp/rpt/definitions/{rid}", "GET", token=admin)
check("report delete then get 404", st == 200 and st2 == 404, (st, st2))

# ============ 菜单、权限、六语言 ============
print("== 菜单、权限与六语言 ==")
st, rf = call("/getRouters", token=finance, lang="zh")
ftxt = json.dumps(rf.get("data"), ensure_ascii=False)
check("finance routers include 报表中心", "报表中心" in ftxt, ftxt[:80])
st, rk = call("/getRouters", token=keeper, lang="zh")
ktxt = json.dumps(rk.get("data"), ensure_ascii=False)
check("keeper routers exclude 报表中心", "报表中心" not in ktxt, ktxt[:80])
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
atxt = json.dumps(data, ensure_ascii=False)
check("routers localized (Report Center)", "Report Center" in atxt, atxt[:80])
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column>=293", ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293, {k: v.get("keys") for k, v in ns.items()})

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
