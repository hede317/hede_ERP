#!/usr/bin/env python3
"""hede_ERP Wave 1 采购单据（合同/发票/退货/供应商评价）与仓储单据（其他入库/其他出库/调拨/盘点/预警/批次）接口验证。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~011，已导入迁移数据）。
用法：python3 backend/tools/phase6_test.py
"""
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
ADMIN_TOKEN = None


def call(path, method="GET", body=None, token=None, lang=None):
    h = {"Content-Type": "application/json"}
    if token == "none":
        pass
    elif token:
        h["Authorization"] = "Bearer " + token
    elif ADMIN_TOKEN:
        h["Authorization"] = "Bearer " + ADMIN_TOKEN
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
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
        print("  FAIL ", name, str(detail)[:280])


def login(username="admin", password="admin123", lang="zh"):
    _, c = call(f"/auth/code?lang={lang}", token="none")
    d = c["data"]
    _, r = call(
        "/auth/login",
        "POST",
        {"tenantId": "000000", "username": username, "password": password, "code": d["debugCode"], "uuid": d["uuid"]},
        token="none",
        lang=lang,
    )
    return r["data"]["access_token"]


def err(r):
    return r.get("error") or r.get("msg") or ""


def stock_qty(material_id, warehouse_id):
    _, r = call(f"/api/v1/erp/wm/stock?page=1&pageSize=100&warehouseId={warehouse_id}")
    total = 0.0
    for it in (r.get("data") or {}).get("items", []):
        if it.get("material_id") == material_id:
            total += float(it.get("stock_quantity") or 0)
    return round(total, 6)


def tx_rows(doc_code):
    _, r = call(f"/api/v1/erp/wm/stock-tx?page=1&pageSize=100&keyword={doc_code}")
    return [x for x in (r.get("data") or {}).get("items", []) if x.get("source_doc_code") == doc_code]


def main():

    subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "clean_test_fixtures.py")], stdout=subprocess.DEVNULL, check=False)
    global ADMIN_TOKEN
    ADMIN_TOKEN = login("admin")
    buyer = login("buyer")
    keeper = login("keeper")

    print("== 采购合同 ==")
    body = {
        "contractName": "T6采购框架合同", "vendorId": "1", "contractType": "FRAMEWORK", "signDate": "2026-12-18",
        "effectiveDate": "2026-12-19", "expiryDate": "2027-12-18", "currency": "CNY", "paymentTerms": "月结30天",
        "lines": [
            {"materialId": "1", "quantity": "10", "unitPrice": "12.5"},
            {"materialId": "2", "quantity": "4", "unitPrice": "20"},
        ],
    }
    st, r = call("/api/v1/erp/pu/contracts", "POST", body, token=buyer)
    c = r.get("data") or {}
    cid = c.get("contract_id")
    check("contract create (buyer) 200 draft with PUC no", st == 200 and c.get("status") == "DRAFT" and str(c.get("contract_no", "")).startswith("PUC"), r)
    check("contract lines & total 125+80=205", len(c.get("lines") or []) == 2 and abs(float(c.get("total_amount") or 0) - 205.0) < 1e-6, c.get("total_amount"))
    check("contract lookup fills vendor code/name", bool(c.get("vendor_name")) and bool(c.get("vendor_code")), (c.get("vendor_name"), c.get("vendor_code")))
    st, r = call("/api/v1/erp/pu/contracts?page=1&pageSize=10&keyword=T6%E9%87%87%E8%B4%AD", token=buyer)
    items = (r.get("data") or {}).get("items", [])
    check("contract list keyword finds it with line_count 2", st == 200 and len(items) == 1 and items[0].get("line_count") == 2, items[:1])
    st, r = call(f"/api/v1/erp/pu/contracts/{cid}", "PUT", {"contractName": "T6采购框架合同改", "vendorId": "1", "currency": "CNY",
                 "lines": [{"materialId": "1", "quantity": "20", "unitPrice": "10"}]}, token=buyer)
    c2 = r.get("data") or {}
    check("contract update draft replaces lines & recomputes total 200", st == 200 and c2.get("contract_name") == "T6采购框架合同改" and abs(float(c2.get("total_amount") or 0) - 200.0) < 1e-6, (st, c2.get("total_amount"), err(r)))
    st, r = call(f"/api/v1/erp/pu/contracts/{cid}/actions/activate", "POST", token=buyer)
    check("contract activate -> ACTIVE", st == 200 and (r.get("data") or {}).get("status") == "ACTIVE", r)
    st, r = call(f"/api/v1/erp/pu/contracts/{cid}", "PUT", {"contractName": "x"}, token=buyer, lang="zh")
    check("contract update while ACTIVE rejected (locked, zh)", st == 400 and "不可修改" in err(r), err(r))
    st, r = call(f"/api/v1/erp/pu/contracts/{cid}", "DELETE", token=buyer)
    check("contract delete while ACTIVE rejected", st == 400, (st, err(r)))
    st, r = call(f"/api/v1/erp/pu/contracts/{cid}/actions/complete", "POST", token=buyer)
    check("contract complete ACTIVE -> COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
    st, r = call(f"/api/v1/erp/pu/contracts/{cid}/actions/terminate", "POST", token=buyer)
    check("contract terminate on COMPLETED rejected (invalid status)", st == 400 and err(r), err(r))
    st, r = call("/api/v1/erp/pu/contracts", "POST", {**body, "contractName": "T6待取消合同"}, token=buyer)
    cid2 = (r.get("data") or {}).get("contract_id")
    st, r = call(f"/api/v1/erp/pu/contracts/{cid2}/actions/cancel", "POST", token=buyer)
    check("contract cancel DRAFT -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call("/api/v1/erp/pu/contracts", "POST", {**body, "contractName": "T6待删除合同"}, token=buyer)
    cid3 = (r.get("data") or {}).get("contract_id")
    st, r = call(f"/api/v1/erp/pu/contracts/{cid3}", "DELETE", token=buyer)
    st2, r2 = call(f"/api/v1/erp/pu/contracts/{cid3}", "GET", token=buyer)
    check("contract delete draft then get 404", st == 200 and st2 == 404, (st, st2))
    st, r = call("/api/v1/erp/pu/contracts", "POST", {**body, "contractName": ""}, token=buyer, lang="zh")
    check("contract missing name rejected (zh)", st == 400 and "必填" in err(r), err(r))
    st, r = call("/api/v1/erp/pu/contracts", "POST", {**body, "contractName": ""}, token=buyer, lang="en")
    check("contract missing name rejected (en localized)", st == 400 and "required" in err(r).lower(), err(r))
    st, r = call("/api/v1/erp/pu/contracts", "POST", {**body, "contractName": "T6无明细", "lines": []}, token=buyer)
    check("contract without lines rejected", st == 400 and err(r), err(r))
    st, r = call("/api/v1/erp/pu/contracts", "POST", {**body, "contractName": "T6错物料", "lines": [{"materialId": "999999", "quantity": "1", "unitPrice": "1"}]}, token=buyer)
    check("contract invalid material line rejected", st == 400 and "明细" in err(r), err(r))
    st, r = call("/api/v1/erp/pu/contracts", "POST", body, token=keeper)
    check("keeper (no pu:contract:add) create 403", st == 403, st)
    st, r = call("/api/v1/erp/pu/contracts/", "GET", token="none")
    check("contracts without token 401", st == 401, st)

    print("== 采购发票 ==")
    inv = {
        "supplierInvoiceNo": "T6-INV-001", "invoiceType": "VAT", "vendorId": "1", "invoiceDate": "2026-12-18", "currency": "CNY",
        "lines": [
            {"materialId": "1", "quantity": "2", "unitPrice": "100", "taxRate": "13"},
            {"materialId": "2", "quantity": "3", "unitPrice": "50", "taxRate": "13"},
        ],
    }
    st, r = call("/api/v1/erp/pu/invoices", "POST", inv, token=buyer)
    d = r.get("data") or {}
    iid = d.get("invoice_id")
    check("invoice create with PIV no", st == 200 and str(d.get("invoice_no", "")).startswith("PIV") and d.get("status") == "DRAFT", r)
    check("invoice net 350 / tax 45.5 / total 395.5", abs(float(d.get("amount") or 0) - 350.0) < 1e-6 and abs(float(d.get("tax_amount") or 0) - 45.5) < 1e-6 and abs(float(d.get("total_amount") or 0) - 395.5) < 1e-6, (d.get("amount"), d.get("tax_amount"), d.get("total_amount")))
    line = (d.get("lines") or [{}])[0]
    check("invoice line stores unit/net/tax/total", line.get("unit") and abs(float(line.get("line_amount") or 0) - 200.0) < 1e-6 and abs(float(line.get("tax_amount") or 0) - 26.0) < 1e-6 and abs(float(line.get("total_amount") or 0) - 226.0) < 1e-6, line)
    st, r = call(f"/api/v1/erp/pu/invoices/{iid}", "PUT", {**inv, "lines": [
        {"materialId": "1", "quantity": "4", "unitPrice": "100", "taxRate": "13"},
        {"materialId": "2", "quantity": "3", "unitPrice": "50", "taxRate": "13"},
    ]}, token=buyer)
    d = r.get("data") or {}
    check("invoice update draft recomputes 550 / 71.5 / 621.5", st == 200 and abs(float(d.get("amount") or 0) - 550.0) < 1e-6 and abs(float(d.get("tax_amount") or 0) - 71.5) < 1e-6 and abs(float(d.get("total_amount") or 0) - 621.5) < 1e-6, (d.get("amount"), d.get("tax_amount"), d.get("total_amount")))
    st, r = call(f"/api/v1/erp/pu/invoices/{iid}/actions/verify", "POST", token=buyer)
    check("invoice verify -> VERIFIED", st == 200 and (r.get("data") or {}).get("status") == "VERIFIED", r)
    st, r = call(f"/api/v1/erp/pu/invoices/{iid}/actions/verify", "POST", token=buyer)
    check("invoice verify again rejected", st == 400, st)
    st, r = call("/api/v1/erp/pu/invoices", "POST", inv, token=buyer)
    iid2 = (r.get("data") or {}).get("invoice_id")
    st, r = call(f"/api/v1/erp/pu/invoices/{iid2}/actions/cancel", "POST", token=buyer)
    check("invoice cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call(f"/api/v1/erp/pu/invoices/{iid2}", "DELETE", token=buyer)
    check("invoice delete cancelled rejected (locked)", st == 400, st)
    st, r = call("/api/v1/erp/pu/invoices?page=1&pageSize=10&status=DRAFT&keyword=T6-INV", token=buyer)
    check("invoice list status filter DRAFT returns 0 (all verified/cancelled)", st == 200 and (r.get("data") or {}).get("total") == 0, (r.get("data") or {}).get("total"))

    print("== 采购退货 ==")
    ret = {
        "vendorId": "1", "returnDate": "2026-12-18", "returnReason": "质量不合格",
        "lines": [
            {"materialId": "1", "returnQuantity": "5", "unitPrice": "10", "taxRate": "13", "returnReason": "划伤"},
            {"materialId": "2", "returnQuantity": "1", "unitPrice": "100", "taxRate": "13"},
        ],
    }
    st, r = call("/api/v1/erp/pu/returns", "POST", ret, token=buyer)
    d = r.get("data") or {}
    rid = d.get("return_id")
    check("return create with PRT no", st == 200 and str(d.get("return_no", "")).startswith("PRT") and d.get("status") == "DRAFT", r)
    check("return totals gross 169.5 / tax 19.5 / net 150", abs(float(d.get("total_amount") or 0) - 169.5) < 1e-6 and abs(float(d.get("tax_amount") or 0) - 19.5) < 1e-6 and abs(float(d.get("amount_excluding_tax") or 0) - 150.0) < 1e-6, (d.get("total_amount"), d.get("tax_amount"), d.get("amount_excluding_tax")))
    st, r = call(f"/api/v1/erp/pu/returns/{rid}/actions/confirm", "POST", token=buyer)
    check("return confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
    st, r = call(f"/api/v1/erp/pu/returns/{rid}/actions/complete", "POST", token=buyer)
    check("return complete -> COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
    st, r = call(f"/api/v1/erp/pu/returns/{rid}/actions/cancel", "POST", token=buyer)
    check("return cancel on COMPLETED rejected", st == 400, st)
    st, r = call("/api/v1/erp/pu/returns", "POST", ret, token=buyer)
    rid2 = (r.get("data") or {}).get("return_id")
    st, r = call(f"/api/v1/erp/pu/returns/{rid2}/actions/confirm", "POST", token=buyer)
    st, r = call(f"/api/v1/erp/pu/returns/{rid2}/actions/cancel", "POST", token=buyer)
    check("return cancel on CONFIRMED -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call("/api/v1/erp/pu/returns", "POST", ret, token=buyer)
    rid3 = (r.get("data") or {}).get("return_id")
    st, r = call(f"/api/v1/erp/pu/returns/{rid3}", "DELETE", token=buyer)
    check("return delete draft 200", st == 200, st)

    print("== 供应商评价 ==")
    ev = {"vendorId": "1", "evalPeriod": "T6-2026-11", "deliveryRate": "95", "qualityRate": "98", "priceScore": "85", "totalScore": "88.5", "evalLevel": "A",
          "totalOrders": "20", "onTimeOrders": "19", "totalReceivedQty": "1000", "qualifiedQty": "980", "returnQty": "20", "remark": "T6评价"}
    st, r = call("/api/v1/erp/pu/evaluations", "POST", ev, token=buyer)
    d = r.get("data") or {}
    eid = d.get("evaluation_id")
    check("evaluation create fills vendor + values", st == 200 and bool(d.get("vendor_name")) and abs(float(d.get("total_score") or 0) - 88.5) < 1e-6 and d.get("total_orders") == 20, r.get("data") or r)
    st, r = call(f"/api/v1/erp/pu/evaluations/{eid}", "PUT", {**ev, "totalScore": "91", "evalLevel": "A+"}, token=buyer)
    check("evaluation update -> 91 A+", st == 200 and abs(float((r.get("data") or {}).get("total_score") or 0) - 91.0) < 1e-6 and (r.get("data") or {}).get("eval_level") == "A+", err(r))
    st, r = call("/api/v1/erp/pu/evaluations?page=1&pageSize=10&keyword=T6-2026-11", token=buyer)
    check("evaluation list keyword finds it", st == 200 and (r.get("data") or {}).get("total") == 1, (r.get("data") or {}).get("total"))
    st, r = call(f"/api/v1/erp/pu/evaluations/{eid}", "DELETE", token=buyer)
    st2, r2 = call(f"/api/v1/erp/pu/evaluations/{eid}", "GET", token=buyer)
    check("evaluation delete then get 404", st == 200 and st2 == 404, (st, st2))
    st, r = call("/api/v1/erp/pu/evaluations", "POST", ev, token=keeper)
    check("keeper create evaluation 403", st == 403, st)

    print("== 其他入库（增加库存 + OTHER_IN 流水） ==")
    s0 = stock_qty(1, 1)
    st, r = call("/api/v1/erp/wm/misc-recpts", "POST", {"recptType": "GIFT", "warehouseId": "1", "recptDate": "2026-12-18", "remark": "T6其他入库",
                 "lines": [{"materialId": "1", "quantity": "7", "unitPrice": "3"}]}, token=keeper)
    d = r.get("data") or {}
    mr_id = d.get("recpt_id")
    mr_code = d.get("recpt_code") or ""
    check("misc recpt create DRAFT with MR no", st == 200 and str(mr_code).startswith("MR") and d.get("status") == "DRAFT", r)
    check("misc recpt lines copy base_uom & amount=21", len(d.get("lines") or []) == 1 and (d["lines"][0].get("base_uom_name") or "") != "" and abs(float(d["lines"][0].get("amount") or 0) - 21.0) < 1e-6, d.get("lines"))
    check("stock unchanged before confirm", abs(stock_qty(1, 1) - s0) < 1e-6, (s0, stock_qty(1, 1)))
    st, r = call(f"/api/v1/erp/wm/misc-recpts/{mr_id}/actions/confirm", "POST", token=keeper)
    check("misc recpt confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
    check("stock +7 after confirm", abs(stock_qty(1, 1) - (s0 + 7)) < 1e-6, (s0, stock_qty(1, 1)))
    txs = tx_rows(mr_code)
    check("OTHER_IN tx written (flag +1, qty 7)", len(txs) == 1 and txs[0].get("tx_type") == "OTHER_IN" and txs[0].get("tx_flag") == 1 and abs(float(txs[0].get("tx_quantity") or 0) - 7.0) < 1e-6, txs[:1])
    st, r = call(f"/api/v1/erp/wm/misc-recpts/{mr_id}", "PUT", {"recptType": "X"}, token=keeper)
    check("misc recpt update confirmed rejected", st == 400, st)
    st, r = call(f"/api/v1/erp/wm/misc-recpts/{mr_id}", "DELETE", token=keeper)
    check("misc recpt delete confirmed rejected", st == 400, st)
    st, r = call("/api/v1/erp/wm/misc-recpts", "POST", {"recptType": "GIFT", "warehouseId": "1", "recptDate": "2026-12-18",
                 "lines": [{"materialId": "1", "quantity": "5", "unitPrice": "1"}]}, token=keeper)
    mr2 = (r.get("data") or {}).get("recpt_id")
    st, r = call(f"/api/v1/erp/wm/misc-recpts/{mr2}/actions/cancel", "POST", token=keeper)
    check("misc recpt cancel draft -> CANCELLED, stock unchanged", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED" and abs(stock_qty(1, 1) - (s0 + 7)) < 1e-6, (st, stock_qty(1, 1)))
    st, r = call("/api/v1/erp/wm/misc-recpts", "POST", {"recptType": "GIFT", "warehouseId": "1", "lines": [{"materialId": "1", "quantity": "1"}]}, token=buyer)
    check("buyer create misc recpt 403", st == 403, st)

    print("== 其他出库（扣减库存 + OTHER_OUT 流水） ==")
    s1 = stock_qty(1, 1)
    st, r = call("/api/v1/erp/wm/misc-issues", "POST", {"issueType": "SAMPLE", "warehouseId": "1", "issueDate": "2026-12-18", "remark": "T6其他出库",
                 "lines": [{"materialId": "1", "quantity": "3", "unitPrice": "2"}]}, token=keeper)
    d = r.get("data") or {}
    mi_id = d.get("issue_id")
    mi_code = d.get("issue_code") or ""
    check("misc issue create DRAFT with MI no", st == 200 and str(mi_code).startswith("MI") and d.get("status") == "DRAFT", r)
    st, r = call(f"/api/v1/erp/wm/misc-issues/{mi_id}/actions/confirm", "POST", token=keeper)
    check("misc issue confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
    check("stock -3 after confirm", abs(stock_qty(1, 1) - (s1 - 3)) < 1e-6, (s1, stock_qty(1, 1)))
    txs = tx_rows(mi_code)
    check("OTHER_OUT tx written (flag -1, qty 3)", len(txs) == 1 and txs[0].get("tx_type") == "OTHER_OUT" and txs[0].get("tx_flag") == -1 and abs(float(txs[0].get("tx_quantity") or 0) - 3.0) < 1e-6, txs[:1])
    st, r = call("/api/v1/erp/wm/misc-issues", "POST", {"issueType": "SAMPLE", "warehouseId": "1", "lines": [{"materialId": "1", "quantity": "999999", "unitPrice": "1"}]}, token=keeper)
    mi2 = (r.get("data") or {}).get("issue_id")
    st, r = call(f"/api/v1/erp/wm/misc-issues/{mi2}/actions/confirm", "POST", token=keeper, lang="zh")
    check("misc issue confirm insufficient stock rejected, stays DRAFT", st == 400 and err(r), err(r))
    st2, r2 = call(f"/api/v1/erp/wm/misc-issues/{mi2}", "GET", token=keeper)
    check("insufficient issue remains DRAFT & stock unchanged", (r2.get("data") or {}).get("status") == "DRAFT" and abs(stock_qty(1, 1) - (s1 - 3)) < 1e-6, (r2.get("data") or {}).get("status"))
    st, r = call("/api/v1/erp/wm/misc-issues", "POST", {"issueType": "SAMPLE", "warehouseId": "1", "lines": [{"materialId": "1", "quantity": "1"}]}, token=keeper)
    mi3 = (r.get("data") or {}).get("issue_id")
    st, r = call(f"/api/v1/erp/wm/misc-issues/{mi3}", "DELETE", token=keeper)
    check("misc issue delete draft 200", st == 200, st)

    print("== 调拨（源仓扣减 + 目标仓增加 + TRANSFER_OUT/IN 流水） ==")
    a0 = stock_qty(1, 1)
    b0 = stock_qty(1, 2)
    st, r = call("/api/v1/erp/wm/transfers", "POST", {"fromWarehouseId": "1", "toWarehouseId": "2", "transferType": "NORMAL", "operatorName": "仓管员",
                 "transferDate": "2026-12-18", "remark": "T6调拨", "lines": [{"materialId": "1", "quantity": "4"}]}, token=keeper)
    d = r.get("data") or {}
    tr_id = d.get("transfer_id")
    tr_code = d.get("transfer_no") or ""
    check("transfer create DRAFT with TR no & fills from/to names", st == 200 and str(tr_code).startswith("TR") and d.get("status") == "DRAFT" and bool(d.get("from_warehouse_name")) and bool(d.get("to_warehouse_name")) and abs(float(d.get("total_quantity") or 0) - 4.0) < 1e-6, r)
    st, r = call(f"/api/v1/erp/wm/transfers/{tr_id}/actions/execute", "POST", token=keeper)
    d = r.get("data") or {}
    check("transfer execute -> EXECUTED with execute_date", st == 200 and d.get("status") == "EXECUTED" and bool(d.get("execute_date")), (st, err(r)))
    check("transfer moves stock: from -4, to +4", abs(stock_qty(1, 1) - (a0 - 4)) < 1e-6 and abs(stock_qty(1, 2) - (b0 + 4)) < 1e-6, (stock_qty(1, 1), stock_qty(1, 2), a0, b0))
    txs = tx_rows(tr_code)
    types = set(t.get("tx_type") for t in txs)
    out_qty = sum(float(t.get("tx_quantity") or 0) for t in txs if t.get("tx_type") == "TRANSFER_OUT")
    in_qty = sum(float(t.get("tx_quantity") or 0) for t in txs if t.get("tx_type") == "TRANSFER_IN")
    check("TRANSFER_OUT (sum 4) & TRANSFER_IN (sum 4) tx written", types == {"TRANSFER_OUT", "TRANSFER_IN"} and abs(out_qty - 4.0) < 1e-6 and abs(in_qty - 4.0) < 1e-6, txs)
    st, r = call(f"/api/v1/erp/wm/transfers/{tr_id}/actions/execute", "POST", token=keeper)
    check("transfer execute again rejected", st == 400, st)
    st, r = call("/api/v1/erp/wm/transfers", "POST", {"fromWarehouseId": "2", "toWarehouseId": "1", "transferDate": "2026-12-18",
                 "lines": [{"materialId": "1", "quantity": "999999"}]}, token=keeper)
    tr2 = (r.get("data") or {}).get("transfer_id")
    st, r = call(f"/api/v1/erp/wm/transfers/{tr2}/actions/execute", "POST", token=keeper)
    check("transfer execute insufficient stock rejected", st == 400 and err(r), err(r))
    st, r = call(f"/api/v1/erp/wm/transfers/{tr2}/actions/cancel", "POST", token=keeper)
    check("transfer cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)

    print("== 盘点（载入库存 → 实盘 → 过账调整） ==")
    st, r = call("/api/v1/erp/wm/counts", "POST", {"planName": "T6盘点一", "warehouseId": "1", "plannedDate": "2026-12-18", "remark": "测试盘点"}, token=keeper)
    d = r.get("data") or {}
    ct_id = d.get("plan_id")
    ct_code = d.get("plan_code") or ""
    check("count plan create DRAFT with ST no", st == 200 and str(ct_code).startswith("ST") and d.get("status") == "DRAFT", r)
    st, r = call(f"/api/v1/erp/wm/counts/{ct_id}/actions/load", "POST", token=keeper)
    lines = (r.get("data") or {}).get("lines") or []
    check("count load generates lines from stock with book=actual", st == 200 and len(lines) > 0 and all(abs(float(l.get("book_quantity") or 0) - float(l.get("actual_quantity") or 0)) < 1e-6 for l in lines), (st, len(lines)))
    target = lines[0]
    tmid = target.get("material_id")
    st, r = call(f"/api/v1/erp/wm/counts/{ct_id}/lines", "PUT", {"lines": [{"lineId": target["line_id"], "actualQuantity": str(float(target["book_quantity"]) + 5)}]}, token=keeper)
    updated = next((l for l in ((r.get("data") or {}).get("lines") or []) if l.get("material_id") == tmid), {})
    check("count save lines computes difference +5", st == 200 and abs(float(updated.get("difference_quantity") or 0) - 5.0) < 1e-6, updated)
    s2 = stock_qty(tmid, 1)
    st, r = call(f"/api/v1/erp/wm/counts/{ct_id}/actions/post", "POST", token=keeper)
    d = r.get("data") or {}
    check("count post -> COMPLETED, line ADJUSTED", st == 200 and d.get("status") == "COMPLETED" and any(l.get("status") == "ADJUSTED" for l in (d.get("lines") or [])), (st, err(r)))
    check("count post increases stock by 5", abs(stock_qty(tmid, 1) - (s2 + 5)) < 1e-6, (s2, stock_qty(tmid, 1)))
    txs = [t for t in tx_rows(ct_code) if t.get("tx_type") == "STOCK_ADJUST"]
    check("STOCK_ADJUST +5 tx written", len(txs) == 1 and txs[0].get("tx_flag") == 1 and abs(float(txs[0].get("tx_quantity") or 0) - 5.0) < 1e-6, txs)
    st, r = call(f"/api/v1/erp/wm/counts/{ct_id}/actions/post", "POST", token=keeper)
    check("count post again rejected", st == 400, st)
    st, r = call(f"/api/v1/erp/wm/counts/{ct_id}/lines", "PUT", {"lines": [{"lineId": target["line_id"], "actualQuantity": "1"}]}, token=keeper)
    check("count save lines after completion rejected", st == 400, st)
    st, r = call("/api/v1/erp/wm/counts", "POST", {"planName": "T6盘点二", "warehouseId": "1", "plannedDate": "2026-12-18"}, token=keeper)
    ct2 = (r.get("data") or {}).get("plan_id")
    st, r = call(f"/api/v1/erp/wm/counts/{ct2}/actions/load", "POST", token=keeper)
    lines = (r.get("data") or {}).get("lines") or []
    t2 = next((l for l in lines if l.get("material_id") == tmid and float(l.get("book_quantity") or 0) > 1), None) or next((l for l in lines if float(l.get("book_quantity") or 0) > 1), None)
    t2mid = t2.get("material_id")
    s3 = stock_qty(t2mid, 1)
    st, r = call(f"/api/v1/erp/wm/counts/{ct2}/lines", "PUT", {"lines": [{"lineId": t2["line_id"], "actualQuantity": str(float(t2["book_quantity"]) - 1)}]}, token=keeper)
    st, r = call(f"/api/v1/erp/wm/counts/{ct2}/actions/post", "POST", token=keeper)
    check("count post with shortfall -1 reduces stock", st == 200 and abs(stock_qty(t2mid, 1) - (s3 - 1)) < 1e-6, (st, s3, stock_qty(t2mid, 1)))
    st, r = call("/api/v1/erp/wm/counts", "POST", {"planName": "T6盘点三", "warehouseId": "1", "plannedDate": "2026-12-18"}, token=keeper)
    ct3 = (r.get("data") or {}).get("plan_id")
    st, r = call(f"/api/v1/erp/wm/counts/{ct3}/actions/cancel", "POST", token=keeper)
    check("count cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call("/api/v1/erp/wm/counts", "POST", {"planName": "T6盘点四", "warehouseId": "1", "plannedDate": "2026-12-18"}, token=keeper)
    ct4 = (r.get("data") or {}).get("plan_id")
    st, r = call(f"/api/v1/erp/wm/counts/{ct4}", "DELETE", token=keeper)
    check("count delete draft 200", st == 200, st)
    st, r = call("/api/v1/erp/wm/counts", "POST", {"planName": "T6盘点五", "warehouseId": "1"}, token=buyer)
    check("buyer create count plan 403", st == 403, st)

    print("== 库存预警 ==")
    cur = stock_qty(1, 1)
    st, r = call("/api/v1/erp/wm/alerts", "POST", {"materialId": "1", "warehouseId": "1", "safetyStock": "120", "minStock": "20", "maxStock": "600", "alertType": "LOW", "alertLevel": "WARN", "remark": "T6预警"}, token=keeper)
    d = r.get("data") or {}
    al_id = d.get("alert_id")
    check("alert create fills current qty & material/warehouse names", st == 200 and abs(float(d.get("current_qty") or 0) - cur) < 1e-6 and bool(d.get("material_name")) and bool(d.get("warehouse_name")) and d.get("handled_flag") == 0, (st, d.get("current_qty"), cur, err(r)))
    st, r = call(f"/api/v1/erp/wm/alerts/{al_id}", "PUT", {"safetyStock": "130", "alertLevel": "CRITICAL"}, token=keeper)
    check("alert update safety/level", st == 200 and abs(float((r.get("data") or {}).get("safety_stock") or 0) - 130.0) < 1e-6 and (r.get("data") or {}).get("alert_level") == "CRITICAL", err(r))
    st, r = call(f"/api/v1/erp/wm/alerts/{al_id}/actions/handle", "POST", {"handledRemark": "已补货"}, token=keeper)
    check("alert handle sets handled_flag 1 & time", st == 200 and (r.get("data") or {}).get("handled_flag") == 1 and bool((r.get("data") or {}).get("handled_time")), r)
    st, r = call("/api/v1/erp/wm/alerts?page=1&pageSize=10&status=1&keyword=T6", token=keeper)
    check("alert list handled filter includes it", st == 200 and any(x.get("alert_id") == al_id for x in (r.get("data") or {}).get("items", [])), (r.get("data") or {}).get("total"))
    st, r = call(f"/api/v1/erp/wm/alerts/{al_id}", "DELETE", token=keeper)
    st2, r2 = call(f"/api/v1/erp/wm/alerts/{al_id}", "GET", token=keeper)
    check("alert delete then get 404", st == 200 and st2 == 404, (st, st2))
    st, r = call("/api/v1/erp/wm/alerts", "POST", {"materialId": "1", "warehouseId": "1"}, token=buyer)
    check("buyer create alert 403", st == 403, st)

    print("== 批次管理 ==")
    st, r = call("/api/v1/erp/wm/batches", "POST", {"batchCode": "T6-BATCH-001", "materialId": "1", "warehouseId": "1", "productionDate": "2026-12-01", "expiryDate": "2027-12-01", "quantity": "50", "qcStatus": "PASSED"}, token=keeper)
    d = r.get("data") or {}
    bid = d.get("batch_id")
    check("batch create fills material & warehouse names", st == 200 and d.get("material_name") and d.get("warehouse_name") and d.get("status") == "ACTIVE" and abs(float(d.get("quantity") or 0) - 50.0) < 1e-6, r)
    st, r = call(f"/api/v1/erp/wm/batches/{bid}", "PUT", {"batchCode": "T6-BATCH-001", "materialId": "1", "warehouseId": "1", "quantity": "45"}, token=keeper)
    check("batch update quantity 45", st == 200 and abs(float((r.get("data") or {}).get("quantity") or 0) - 45.0) < 1e-6, err(r))
    st, r = call(f"/api/v1/erp/wm/batches/{bid}", "DELETE", token=keeper)
    check("batch delete 200", st == 200, st)
    st, r = call("/api/v1/erp/wm/batches", "POST", {"batchCode": "T6-BATCH-002", "materialId": "1"}, token=buyer)
    check("buyer create batch 403", st == 403, st)

    print("== 菜单、权限与六语言 ==")
    st, r = call("/api/v1/erp/pu/contracts", token=buyer)
    check("buyer can read contracts 200", st == 200, st)
    st, r = call("/api/v1/erp/wm/misc-recpts", token=buyer)
    check("buyer read misc-recpts 403", st == 403, st)
    st, r = call("/api/v1/erp/pu/contracts", token=keeper)
    check("keeper read contracts allowed via module prefix 200", st == 200, st)
    st, r = call("/api/v1/erp/wm/counts", "POST", {"planName": "x", "warehouseId": "1"}, token=keeper)
    st2, r2 = call("/api/v1/erp/wm/batches", token=buyer)
    check("buyer read batches 403", st2 == 403, st2)
    st, ra = call("/getRouters", token=ADMIN_TOKEN, lang="en")
    data = ra.get("data") or []
    leaf = 0
    for top in data:
        if top.get("children"):
            leaf += len(top["children"])
        else:
            leaf += 1
    check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
    texts = json.dumps(data, ensure_ascii=False)
    check("routers localized (Purchase Contracts / Stock Taking)", "Purchase Contracts" in texts and "Stock Taking" in texts, texts[:120])
    st, rb = call("/getRouters", token=buyer, lang="zh")
    btxt = json.dumps(rb.get("data"), ensure_ascii=False)
    check("buyer routers include 采购合同 but not 其他入库", "采购合同" in btxt and "其他入库" not in btxt, btxt[:80])
    st, rk = call("/getRouters", token=keeper, lang="zh")
    ktxt = json.dumps(rk.get("data"), ensure_ascii=False)
    check("keeper routers include 其他入库/库存盘点 but not 采购合同", "其他入库" in ktxt and "库存盘点" in ktxt and "采购合同" not in ktxt, ktxt[:80])
    st, cov = call("/api/v1/system/i18n/coverage", token=ADMIN_TOKEN)
    d = cov.get("data") or {}
    ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
    check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
    check("i18n coverage: menu>=417 / status 171 / table>=114 / column>=293", ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293, {k: v.get("keys") for k, v in ns.items()})

    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
