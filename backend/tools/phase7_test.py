#!/usr/bin/env python3
"""hede_ERP Wave 1-3 销售完整版接口验证：报价单 / 销售合同 / 价格表 / 信用额度 / 销售退货 / 销售发票核销 + 权限/菜单/六语言。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~012，已导入迁移数据）。
用法：python3 backend/tools/phase7_test.py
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
    _, r = call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": password, "code": d["debugCode"], "uuid": d["uuid"]}, token="none", lang=lang)
    return r["data"]["access_token"]


def err(r):
    return r.get("error") or r.get("msg") or ""


def near(a, b):
    return abs(float(a or 0) - float(b)) < 1e-6


def main():

    subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "clean_test_fixtures.py")], stdout=subprocess.DEVNULL, check=False)
    global ADMIN_TOKEN
    ADMIN_TOKEN = login("admin")
    finance = login("finance")
    keeper = login("keeper")
    buyer = login("buyer")

    print("== 销售报价单 ==")
    qbody = {
        "clientId": "1", "salesRepName": "T7销售员", "quotationDate": "2026-12-18", "validUntil": "2027-01-18",
        "currency": "CNY", "exchangeRate": "1", "paymentTerms": "款到发货", "deliveryTerms": "送货上门",
        "lines": [
            {"materialId": "1", "quantity": "4", "unitPrice": "50", "taxRate": "13"},
            {"materialId": "2", "quantity": "2", "unitPrice": "100", "taxRate": "13"},
        ],
    }
    st, r = call("/api/v1/erp/so/quotations", "POST", qbody, token=finance)
    d = r.get("data") or {}
    qid = d.get("quotation_id")
    check("quotation create (finance) draft SQ no + client name", st == 200 and str(d.get("quotation_no", "")).startswith("SQ") and d.get("status") == "DRAFT" and bool(d.get("client_name")), r)
    check("quotation lines base_uom + net 400 / tax 52", len(d.get("lines") or []) == 2 and bool(d["lines"][0].get("base_uom_name")) and near(d.get("total_amount"), 400) and near(d.get("tax_amount"), 52), (d.get("total_amount"), d.get("tax_amount"), d.get("lines")) )
    st, r = call("/api/v1/erp/so/quotations?page=1&pageSize=10&keyword=T7%E9%94%80%E5%94%AE%E5%91%98", token=finance)
    check("quotation list keyword finds it (line_count 2)", st == 200 and (r.get("data") or {}).get("total") == 1 and (r["data"]["items"][0].get("line_count") == 2), (r.get("data") or {}).get("total"))
    st, r = call(f"/api/v1/erp/so/quotations/{qid}", "PUT", {**qbody, "lines": [{"materialId": "1", "quantity": "3", "unitPrice": "50", "taxRate": "13"}]}, token=finance)
    d = r.get("data") or {}
    check("quotation update draft recomputes 150 / 19.5", st == 200 and near(d.get("total_amount"), 150) and near(d.get("tax_amount"), 19.5), (st, d.get("total_amount"), err(r)))
    st, r = call(f"/api/v1/erp/so/quotations/{qid}/actions/send", "POST", token=finance)
    check("quotation send -> SENT", st == 200 and (r.get("data") or {}).get("status") == "SENT", r)
    st, r = call(f"/api/v1/erp/so/quotations/{qid}/actions/accept", "POST", token=finance)
    check("quotation accept -> ACCEPTED", st == 200 and (r.get("data") or {}).get("status") == "ACCEPTED", r)
    st, r = call(f"/api/v1/erp/so/quotations/{qid}", "PUT", {"clientId": "1"}, token=finance, lang="zh")
    check("quotation update while ACCEPTED rejected (locked zh)", st == 400 and "不可修改" in err(r), err(r))
    st, r = call(f"/api/v1/erp/so/quotations/{qid}/actions/reject", "POST", token=finance)
    check("quotation reject on ACCEPTED rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/quotations", "POST", qbody, token=finance)
    q2 = (r.get("data") or {}).get("quotation_id")
    call(f"/api/v1/erp/so/quotations/{q2}/actions/send", "POST", token=finance)
    st, r = call(f"/api/v1/erp/so/quotations/{q2}/actions/reject", "POST", token=finance)
    check("quotation reject on SENT -> REJECTED", st == 200 and (r.get("data") or {}).get("status") == "REJECTED", r)
    st, r = call(f"/api/v1/erp/so/quotations/{q2}/actions/cancel", "POST", token=finance)
    check("quotation cancel REJECTED -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call("/api/v1/erp/so/quotations", "POST", qbody, token=finance)
    q3 = (r.get("data") or {}).get("quotation_id")
    st, r = call(f"/api/v1/erp/so/quotations/{q3}", "DELETE", token=finance)
    st2, _ = call(f"/api/v1/erp/so/quotations/{q3}", "GET", token=finance)
    check("quotation delete draft then get 404", st == 200 and st2 == 404, (st, st2))
    st, r = call("/api/v1/erp/so/quotations", "POST", {**qbody, "clientId": ""}, token=finance, lang="zh")
    check("quotation missing client rejected (zh)", st == 400 and "必填" in err(r), err(r))
    st, r = call("/api/v1/erp/so/quotations", "POST", {**qbody, "clientId": ""}, token=finance, lang="en")
    check("quotation missing client rejected (en localized)", st == 400 and "required" in err(r).lower(), err(r))
    st, r = call("/api/v1/erp/so/quotations", "POST", {**qbody, "lines": []}, token=finance)
    check("quotation without lines rejected", st == 400 and err(r), err(r))
    st, r = call("/api/v1/erp/so/quotations", "POST", {**qbody, "clientId": "999999"}, token=finance)
    check("quotation invalid client rejected", st == 400 and err(r), err(r))
    st, r = call("/api/v1/erp/so/quotations", "POST", qbody, token=buyer)
    check("buyer create quotation 403", st == 403, st)
    st, r = call("/api/v1/erp/so/quotations/", "GET", token="none")
    check("quotations without token 401", st == 401, st)

    print("== 销售合同 ==")
    cbody = {"contractName": "T7销售合同", "clientId": "1", "contractType": "FRAMEWORK", "signDate": "2026-12-18", "effectiveDate": "2026-12-19",
             "expiryDate": "2027-12-18", "currency": "CNY", "paymentTerms": "月结", "salesRepName": "T7",
             "lines": [{"materialId": "1", "quantity": "2", "unitPrice": "100", "taxRate": "13"}, {"materialId": "2", "quantity": "1", "unitPrice": "50", "taxRate": "13"}]}
    st, r = call("/api/v1/erp/so/contracts", "POST", cbody, token=finance)
    d = r.get("data") or {}
    scid = d.get("contract_id")
    check("scontract create SC no, client name, total 250", st == 200 and str(d.get("contract_no", "")).startswith("SC") and d.get("status") == "DRAFT" and bool(d.get("client_name")) and near(d.get("total_amount"), 250), (st, d.get("contract_no"), d.get("total_amount"), err(r)))
    check("scontract line unit/net/tax", near(d["lines"][0].get("line_amount"), 200) and near(d["lines"][0].get("tax_amount"), 26) and bool(d["lines"][0].get("unit")), d.get("lines"))
    st, r = call(f"/api/v1/erp/so/contracts/{scid}", "PUT", cbody, token=finance)
    check("scontract update draft 200", st == 200, err(r))
    st, r = call(f"/api/v1/erp/so/contracts/{scid}/actions/activate", "POST", token=finance)
    check("scontract activate -> ACTIVE", st == 200 and (r.get("data") or {}).get("status") == "ACTIVE", r)
    st, r = call(f"/api/v1/erp/so/contracts/{scid}", "DELETE", token=finance)
    check("scontract delete ACTIVE rejected", st == 400, st)
    st, r = call(f"/api/v1/erp/so/contracts/{scid}/actions/complete", "POST", token=finance)
    check("scontract complete -> COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
    st, r = call(f"/api/v1/erp/so/contracts/{scid}/actions/terminate", "POST", token=finance)
    check("scontract terminate COMPLETED rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/contracts", "POST", cbody, token=finance)
    sc2 = (r.get("data") or {}).get("contract_id")
    st, r = call(f"/api/v1/erp/so/contracts/{sc2}/actions/cancel", "POST", token=finance)
    check("scontract cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call("/api/v1/erp/so/contracts", "POST", cbody, token=keeper)
    check("keeper create scontract 403", st == 403, st)

    print("== 价格表 ==")
    pbody = {"listCode": "PL-T7-001", "listName": "T7价格表", "listType": "CUSTOMER", "clientId": "1", "currency": "CNY", "priority": "1",
             "validFrom": "2026-12-18", "validTo": "2027-12-31",
             "lines": [{"materialId": "1", "unitPrice": "99", "minQty": "1", "maxQty": "10", "discountRate": "5"}]}
    st, r = call("/api/v1/erp/so/price-lists", "POST", pbody, token=finance)
    d = r.get("data") or {}
    plid = d.get("price_list_id")
    check("pricelist create draft with manual list_code", st == 200 and d.get("list_code") == "PL-T7-001" and d.get("status") == "DRAFT" and bool(d.get("client_name")), r)
    line = (d.get("lines") or [{}])[0]
    check("pricelist line shows material name/code & tier price 99", bool(line.get("material_name")) and bool(line.get("material_code")) and near(line.get("unit_price"), 99) and near(line.get("max_qty"), 10), line)
    st, r = call(f"/api/v1/erp/so/price-lists/{plid}", "PUT", {**pbody, "listName": "T7价格表改"}, token=finance)
    check("pricelist update draft 200", st == 200 and (r.get("data") or {}).get("list_name") == "T7价格表改", err(r))
    st, r = call(f"/api/v1/erp/so/price-lists/{plid}/actions/activate", "POST", token=finance)
    check("pricelist activate -> ACTIVE", st == 200 and (r.get("data") or {}).get("status") == "ACTIVE", r)
    st, r = call(f"/api/v1/erp/so/price-lists/{plid}", "PUT", pbody, token=finance)
    check("pricelist update ACTIVE rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/price-lists", "POST", {**pbody, "listCode": "PL-T7-002"}, token=finance)
    pl2 = (r.get("data") or {}).get("price_list_id")
    st, r = call(f"/api/v1/erp/so/price-lists/{pl2}/actions/cancel", "POST", token=finance)
    check("pricelist cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call("/api/v1/erp/so/price-lists", "POST", {**pbody, "listCode": ""}, token=finance)
    check("pricelist missing code rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/price-lists", "POST", pbody, token=buyer)
    check("buyer create pricelist 403", st == 403, st)

    print("== 信用额度 ==")
    st, r = call("/api/v1/erp/so/credits", "POST", {"clientId": "1", "amount": "5000", "soId": "123"}, token=finance)
    d = r.get("data") or {}
    cr_id = d.get("usage_id")
    check("credit create FROZEN with client name & frozen=5000", st == 200 and d.get("status") == "FROZEN" and bool(d.get("client_name")) and near(d.get("frozen_amount"), 5000) and near(d.get("used_amount"), 0), r)
    st, r = call(f"/api/v1/erp/so/credits/{cr_id}", "PUT", {"amount": "6000", "soId": "123"}, token=finance)
    check("credit update FROZEN amount 6000", st == 200 and near((r.get("data") or {}).get("amount"), 6000) and near((r.get("data") or {}).get("frozen_amount"), 6000), err(r))
    st, r = call(f"/api/v1/erp/so/credits/{cr_id}/actions/use", "POST", token=finance)
    d = r.get("data") or {}
    check("credit use -> USED used=6000 frozen=0 used_time set", st == 200 and d.get("status") == "USED" and near(d.get("used_amount"), 6000) and near(d.get("frozen_amount"), 0) and bool(d.get("used_time")), r)
    st, r = call(f"/api/v1/erp/so/credits/{cr_id}", "PUT", {"amount": "7000"}, token=finance)
    check("credit update USED rejected (locked)", st == 400, st)
    st, r = call(f"/api/v1/erp/so/credits/{cr_id}/actions/release", "POST", token=finance)
    check("credit release on USED rejected", st == 400, st)
    st, r = call(f"/api/v1/erp/so/credits/{cr_id}", "DELETE", token=finance)
    check("credit delete USED rejected (locked)", st == 400, st)
    st, r = call("/api/v1/erp/so/credits", "POST", {"clientId": "1", "amount": "800"}, token=finance)
    cr2 = (r.get("data") or {}).get("usage_id")
    st, r = call(f"/api/v1/erp/so/credits/{cr2}/actions/release", "POST", token=finance)
    check("credit release FROZEN -> RELEASED", st == 200 and (r.get("data") or {}).get("status") == "RELEASED" and near((r.get("data") or {}).get("frozen_amount"), 0) and bool((r.get("data") or {}).get("release_time")), r)
    st, r = call("/api/v1/erp/so/credits", "POST", {"clientId": "1", "amount": "300"}, token=finance)
    cr3 = (r.get("data") or {}).get("usage_id")
    st, r = call(f"/api/v1/erp/so/credits/{cr3}", "DELETE", token=finance)
    check("credit delete FROZEN 200", st == 200, st)
    st, r = call("/api/v1/erp/so/credits?page=1&pageSize=10&status=USED&keyword=%E5%8C%97%E4%BA%AC", token=finance)
    check("credit list status=USED & client keyword finds it", st == 200 and any(x.get("usage_id") == cr_id for x in (r.get("data") or {}).get("items", [])), (r.get("data") or {}).get("total"))
    st, r = call("/api/v1/erp/so/credits", "POST", {"clientId": "1", "amount": "0"}, token=finance)
    check("credit zero amount rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/credits", "POST", {"clientId": "999999", "amount": "100"}, token=finance)
    check("credit invalid client rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/credits", "POST", {"clientId": "1", "amount": "100"}, token=buyer)
    check("buyer create credit 403", st == 403, st)

    print("== 销售退货 ==")
    srbody = {"clientId": "1", "salesRepName": "T7", "returnDate": "2026-12-18", "returnType": "QUALITY", "returnReason": "外观不良", "warehouseId": "1",
              "lines": [{"materialId": "1", "returnQuantity": "2", "unitPrice": "80", "taxRate": "13", "returnReason": "划伤"},
                        {"materialId": "2", "returnQuantity": "1", "unitPrice": "100", "taxRate": "13"}]}
    st, r = call("/api/v1/erp/so/returns", "POST", srbody, token=keeper)
    d = r.get("data") or {}
    srid = d.get("return_id")
    check("sreturn create (keeper) SRT no + client/warehouse names", st == 200 and str(d.get("return_no", "")).startswith("SRT") and d.get("status") == "DRAFT" and bool(d.get("client_name")) and bool(d.get("warehouse_name")), r)
    check("sreturn totals gross 260 / tax 33.8", near(d.get("total_amount"), 260) and near(d.get("tax_amount"), 33.8) and near(d["lines"][0].get("amount"), 160), (d.get("total_amount"), d.get("tax_amount")))
    st, r = call(f"/api/v1/erp/so/returns/{srid}/actions/confirm", "POST", token=keeper)
    check("sreturn confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
    st, r = call(f"/api/v1/erp/so/returns/{srid}/actions/complete", "POST", token=keeper)
    check("sreturn complete -> COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
    st, r = call(f"/api/v1/erp/so/returns/{srid}/actions/cancel", "POST", token=keeper)
    check("sreturn cancel on COMPLETED rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/returns", "POST", srbody, token=finance)
    sr2 = (r.get("data") or {}).get("return_id")
    call(f"/api/v1/erp/so/returns/{sr2}/actions/confirm", "POST", token=finance)
    st, r = call(f"/api/v1/erp/so/returns/{sr2}/actions/cancel", "POST", token=finance)
    check("sreturn cancel on CONFIRMED -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call("/api/v1/erp/so/returns", "POST", srbody, token=finance)
    sr3 = (r.get("data") or {}).get("return_id")
    st, r = call(f"/api/v1/erp/so/returns/{sr3}", "DELETE", token=finance)
    check("sreturn delete draft 200", st == 200, st)
    st, r = call("/api/v1/erp/so/returns", "POST", srbody, token=buyer)
    check("buyer create sreturn 403", st == 403, st)

    print("== 销售发票核销 ==")
    sibody = {"invoiceType": "VAT", "clientId": "1", "invoiceDate": "2026-12-18", "currency": "CNY", "remark": "T7发票",
              "lines": [{"materialId": "1", "quantity": "3", "unitPrice": "100", "taxRate": "13"}]}
    st, r = call("/api/v1/erp/so/invoices", "POST", sibody, token=finance)
    d = r.get("data") or {}
    siid = d.get("invoice_id")
    check("sinvoice create SIV no, client name", st == 200 and str(d.get("invoice_no", "")).startswith("SIV") and d.get("status") == "DRAFT" and bool(d.get("client_name")), r)
    check("sinvoice net 300 / tax 39 / total 339", near(d.get("amount"), 300) and near(d.get("tax_amount"), 39) and near(d.get("total_amount"), 339) and near(d["lines"][0].get("total_amount"), 339), (d.get("amount"), d.get("tax_amount"), d.get("total_amount")))
    st, r = call(f"/api/v1/erp/so/invoices/{siid}", "PUT", {**sibody, "lines": [{"materialId": "1", "quantity": "2", "unitPrice": "100", "taxRate": "13"}]}, token=finance)
    check("sinvoice update draft recomputes 200 / 26 / 226", st == 200 and near((r.get("data") or {}).get("total_amount"), 226) and near((r.get("data") or {}).get("tax_amount"), 26), err(r))
    st, r = call(f"/api/v1/erp/so/invoices/{siid}/actions/verify", "POST", token=finance)
    check("sinvoice verify -> VERIFIED", st == 200 and (r.get("data") or {}).get("status") == "VERIFIED", r)
    st, r = call(f"/api/v1/erp/so/invoices/{siid}/actions/verify", "POST", token=finance)
    check("sinvoice verify again rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/invoices", "POST", sibody, token=finance)
    si2 = (r.get("data") or {}).get("invoice_id")
    st, r = call(f"/api/v1/erp/so/invoices/{si2}/actions/cancel", "POST", token=finance)
    check("sinvoice cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
    st, r = call(f"/api/v1/erp/so/invoices/{si2}", "PUT", sibody, token=finance)
    check("sinvoice update CANCELLED rejected", st == 400, st)
    st, r = call("/api/v1/erp/so/invoices", "POST", sibody, token=finance)
    si3 = (r.get("data") or {}).get("invoice_id")
    st, r = call(f"/api/v1/erp/so/invoices/{si3}", "DELETE", token=finance)
    check("sinvoice delete draft 200", st == 200, st)

    print("== 菜单、权限与六语言 ==")
    st, r = call("/api/v1/erp/so/quotations", token=finance)
    check("finance can read quotations 200", st == 200, st)
    st, r = call("/api/v1/erp/so/quotations", token=buyer)
    check("buyer read quotations 403", st == 403, st)
    st, rf = call("/getRouters", token=finance, lang="zh")
    ftxt = json.dumps(rf.get("data"), ensure_ascii=False)
    check("finance routers include 销售报价单/价格表/信用额度/销售退货/销售发票核销", all(x in ftxt for x in ["销售报价单", "销售合同", "价格表", "信用额度", "销售退货", "销售发票核销"]), ftxt[:120])
    st, rk = call("/getRouters", token=keeper, lang="zh")
    ktxt = json.dumps(rk.get("data"), ensure_ascii=False)
    check("keeper routers include 销售退货 but not 销售报价单", "销售退货" in ktxt and "销售报价单" not in ktxt, ktxt[:80])
    st, ra = call("/getRouters", token=ADMIN_TOKEN, lang="en")
    data = ra.get("data") or []
    leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
    check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
    atxt = json.dumps(data, ensure_ascii=False)
    check("routers localized (Sales Quotations / Credit Limits)", "Sales Quotations" in atxt and "Credit Limits" in atxt, atxt[:120])
    st, cov = call("/api/v1/system/i18n/coverage", token=ADMIN_TOKEN)
    d = cov.get("data") or {}
    ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
    check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
    check("i18n coverage: menu 417 / status 171 / table 114 / column>=293", ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293, {k: v.get("keys") for k, v in ns.items()})
    st, entries = call("/api/v1/i18n/entries?namespace=status&locale=ur-PK")
    val = (entries.get("data") or {}).get("entries", {}).get("quotation.SENT")
    check("status dict quotation.SENT localized in ur", bool(val) and val != "quotation.SENT", val)

    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
