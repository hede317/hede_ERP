#!/usr/bin/env python3
"""hede_ERP Wave 1-5 财务深化接口验证：汇率管理 / 固定资产 / 期间关账 / 账龄分析 / 现金流量表 + 权限与六语言。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~014，已导入迁移数据）。
用法：python3 backend/tools/phase9_test.py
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

# ---- 汇率管理 ----
print("== 汇率管理 ==")
st, r = call("/api/v1/erp/fin/currency-rates", "POST", {"currency": "USD", "baseCurrency": "CNY", "rateDate": "2026-12-18", "rate": "7.12", "rateType": "SPOT"}, token=finance)
d = r.get("data") or {}
rid = d.get("rate_id")
check("rate create (finance) 200", st == 200 and d.get("currency") == "USD" and near(d.get("rate"), 7.12) and d.get("base_currency") == "CNY", r)
st, r = call("/api/v1/erp/fin/currency-rates?page=1&pageSize=10&keyword=USD", token=finance)
check("rate list keyword USD finds it", st == 200 and (r.get("data") or {}).get("total", 0) >= 1, (r.get("data") or {}).get("total"))
st, r = call(f"/api/v1/erp/fin/currency-rates/{rid}", "PUT", {"currency": "USD", "baseCurrency": "CNY", "rateDate": "2026-12-18", "rate": "7.2", "rateType": "SPOT"}, token=finance)
check("rate update -> 7.2", st == 200 and near((r.get("data") or {}).get("rate"), 7.2), err(r))
st, r = call("/api/v1/erp/fin/currency-rates", "POST", {"currency": ""}, token=finance, lang="zh")
check("rate missing currency rejected (zh)", st == 400 and "必填" in err(r), err(r))
st, r = call("/api/v1/erp/fin/currency-rates", "POST", {"currency": "EUR", "rateDate": "2026-12-18", "rate": "7.8"}, token=keeper)
check("keeper create rate 403", st == 403, st)
st, r = call(f"/api/v1/erp/fin/currency-rates/{rid}", "DELETE", token=finance)
st2, _ = call(f"/api/v1/erp/fin/currency-rates/{rid}", "GET", token=finance)
check("rate delete then get 404", st == 200 and st2 == 404, (st, st2))

# ---- 固定资产 ----
print("== 固定资产 ==")
abody = {"assetNo": "FA-T9-001", "assetName": "T9测试机床", "categoryId": "1", "originalValue": "100000", "salvageValue": "5000",
         "usefulLife": "10", "depreciationMethod": "STRAIGHT_LINE", "acquisitionDate": "2026-12-18",
         "cumulativeDepreciation": "0", "netBookValue": "100000"}
st, r = call("/api/v1/erp/fin/assets", "POST", abody, token=finance)
d = r.get("data") or {}
aid = d.get("asset_id")
check("asset create 200 IN_USE", st == 200 and d.get("asset_no") == "FA-T9-001" and d.get("status") == "IN_USE" and near(d.get("original_value"), 100000), r)
st, r = call(f"/api/v1/erp/fin/assets/{aid}", "PUT", {**abody, "location": "一号车间", "cumulativeDepreciation": "5000", "netBookValue": "95000"}, token=finance)
d = r.get("data") or {}
check("asset update location & net value 95000", st == 200 and d.get("location") == "一号车间" and near(d.get("net_book_value"), 95000), err(r))
st, r = call(f"/api/v1/erp/fin/assets/{aid}/actions/dispose", "POST", token=finance)
check("asset dispose -> DISPOSED", st == 200 and (r.get("data") or {}).get("status") == "DISPOSED", r)
st, r = call(f"/api/v1/erp/fin/assets/{aid}/actions/dispose", "POST", token=finance)
check("asset dispose again rejected", st == 400, st)
st, r = call("/api/v1/erp/fin/assets", "POST", {**abody, "assetNo": "FA-T9-002", "assetName": ""}, token=finance)
check("asset missing name rejected", st == 400, st)
st, r = call("/api/v1/erp/fin/assets", "POST", {**abody, "assetNo": "FA-T9-003"}, token=keeper)
check("keeper create asset 403", st == 403, st)

# ---- 期间关账 ----
print("== 期间关账 ==")
st, r = call("/api/v1/erp/fin/period-closes", token=finance)
items = (r.get("data") or {}).get("items", [])
check("period list has 12 periods, all OPEN on fresh DB", st == 200 and len(items) == 12 and all(x.get("status") == "OPEN" for x in items), (st, len(items)))
dec = next((x for x in items if x.get("fiscal_year") == 2026 and x.get("period_no") == 1), None)
nov = next((x for x in items if x.get("fiscal_year") == 2026 and x.get("period_no") == 11), None)
st, r = call(f"/api/v1/erp/fin/periods/{nov['period_id']}/actions/close", "POST", token=finance)
d = r.get("data") or {}
check("close 2026-11 -> CLOSED with closed_time & voucher_count", st == 200 and d.get("status") == "CLOSED" and bool(d.get("closed_time")) and (d.get("voucher_count") or 0) > 0, (st, err(r)))
st, r = call(f"/api/v1/erp/fin/periods/{nov['period_id']}/actions/close", "POST", token=finance)
check("close already closed period rejected", st == 400, st)
st, r = call(f"/api/v1/erp/fin/periods/{nov['period_id']}/actions/open", "POST", token=finance)
check("reopen 2026-11 -> OPEN", st == 200 and (r.get("data") or {}).get("status") == "OPEN", r)
st, r = call(f"/api/v1/erp/fin/periods/{nov['period_id']}/actions/open", "POST", token=finance)
check("reopen when OPEN rejected", st == 400, st)
st, r = call(f"/api/v1/erp/fin/periods/{nov['period_id']}/actions/bogus", "POST", token=finance)
check("unknown period action rejected (403/400)", st in (400, 403), st)
st, r = call(f"/api/v1/erp/fin/periods/{nov['period_id']}/actions/close", "POST", token=keeper)
check("keeper close period 403", st == 403, st)
# 草稿凭证阻止关账
_, accs = call("/api/v1/erp/fin/accounts", token=finance)
acc_id = ((accs.get("data") or {}).get("items") or accs.get("data") or [{}])[0].get("account_id") if isinstance(accs.get("data"), dict) else accs["data"][0]["account_id"]
st, r = call("/api/v1/erp/fin/vouchers", "POST", {"voucherDate": "2026-01-15", "lines": [{"accountId": acc_id, "debit": "100"}, {"accountId": acc_id, "credit": "100"}]}, token=finance)
draft_id = (r.get("data") or {}).get("voucher_id")
if draft_id:
    st, r = call(f"/api/v1/erp/fin/periods/{dec['period_id']}/actions/close", "POST", token=finance, lang="zh")
    check("close period with draft voucher rejected (zh)", st == 400 and "未过账" in err(r), (st, err(r)))
    st, r = call(f"/api/v1/erp/fin/periods/{dec['period_id']}/actions/close", "POST", token=finance, lang="en")
    check("close with draft localized (en)", st == 400 and "unposted" in err(r).lower(), err(r))
    call(f"/api/v1/erp/fin/vouchers/{draft_id}/post", "POST", token=finance)
    st, r = call(f"/api/v1/erp/fin/periods/{dec['period_id']}/actions/close", "POST", token=finance)
    check("after draft posted, close 2026-01 -> CLOSED", st == 200 and (r.get("data") or {}).get("status") == "CLOSED", (st, err(r)))
    call(f"/api/v1/erp/fin/periods/{dec['period_id']}/actions/open", "POST", token=finance)
else:
    check("draft voucher created for close-block test", False, (st, r))

# ---- 账龄分析 ----
print("== 账龄分析 ==")
st, r = call("/api/v1/erp/fin/aging?type=ar&asOf=2026-12-31", token=finance)
d = r.get("data") or {}
b = d.get("buckets") or {}
rows = d.get("rows") or []
sum_b = sum(float(b.get(k) or 0) for k in ("0-30", "31-60", "61-90", "90+"))
check("aging ar rows>0 & bucket sum == total", st == 200 and len(rows) > 0 and near(sum_b, b.get("total") or 0) and near(b.get("total"), sum(float(x.get("amount") or 0) for x in rows)), (len(rows), b))
check("aging ar row has partner/doc_no/days/bucket", all(x.get(k) is not None for x in rows[:1] for k in ("doc_no", "partner", "doc_date", "amount", "days", "bucket")), rows[:1])
# 应付：先由采购专员创建一张采购发票
st, r = call("/api/v1/erp/pu/invoices", "POST", {"supplierInvoiceNo": "T9-AP-001", "vendorId": "1", "invoiceDate": "2026-10-01", "lines": [{"materialId": "1", "quantity": "1", "unitPrice": "100"}]}, token=buyer)
check("buyer creates purchase invoice for AP aging", st == 200, r)
st, r = call("/api/v1/erp/fin/aging?type=ap&asOf=2026-12-31", token=finance)
d = r.get("data") or {}
ap_rows = d.get("rows") or []
check("aging ap includes new purchase invoice with days>60 in bucket", st == 200 and any(int(x.get("days") or 0) > 60 and x.get("bucket") in ("61-90", "90+") and "华东" in (x.get("partner") or "") for x in ap_rows), ap_rows[:2])
st, r = call("/api/v1/erp/fin/aging?type=zzz&asOf=2026-12-31", token=finance)
check("aging invalid type falls back to ar", st == 200 and (r.get("data") or {}).get("type") == "ar", (r.get("data") or {}).get("type"))
st, r = call("/api/v1/erp/fin/aging?type=ar&asOf=bad-date", token=finance)
check("aging bad asOf rejected", st == 400, st)

# ---- 现金流量表 ----
print("== 现金流量表 ==")
st, r = call("/api/v1/erp/fin/cash-flow", token=finance)
d = r.get("data") or {}
cats = d.get("categories") or []
tot = d.get("totals") or {}
check("cashflow categories non-empty incl OPERATING", st == 200 and any(c.get("category") == "OPERATING" for c in cats), cats)
check("cashflow totals net = inflow - outflow & matches categories", near(tot.get("net"), float(tot.get("inflow") or 0) - float(tot.get("outflow") or 0)) and near(sum(float(c.get("inflow") or 0) for c in cats), tot.get("inflow")) and near(sum(float(c.get("outflow") or 0) for c in cats), tot.get("outflow")), (tot, cats))
st, r = call("/api/v1/erp/fin/cash-flow", token=keeper)
check("keeper (no fin: perms) read cashflow 403", st == 403, st)
st, r = call("/api/v1/erp/fin/cash-flow", token=buyer)
check("buyer read cashflow 403", st == 403, st)

# ---- 菜单、权限、六语言 ----
print("== 菜单、权限与六语言 ==")
st, rf = call("/getRouters", token=finance, lang="zh")
ftxt = json.dumps(rf.get("data"), ensure_ascii=False)
check("finance routers include 汇率管理/固定资产/期间关账/账龄分析/现金流量表", all(x in ftxt for x in ["汇率管理", "固定资产", "期间关账", "账龄分析", "现金流量表"]), ftxt[:100])
st, rk = call("/getRouters", token=keeper, lang="zh")
ktxt = json.dumps(rk.get("data"), ensure_ascii=False)
check("keeper routers exclude 汇率管理 & 期间关账", "汇率管理" not in ktxt and "期间关账" not in ktxt, ktxt[:80])
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
atxt = json.dumps(data, ensure_ascii=False)
check("routers localized (Exchange Rates / Period Closing / Aging Analysis / Cash Flow Statement)", all(x in atxt for x in ["Exchange Rates", "Period Closing", "Aging Analysis", "Cash Flow Statement"]), atxt[:100])
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column>=293", ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293, {k: v.get("keys") for k, v in ns.items()})
st, entries = call("/api/v1/i18n/entries?namespace=status&locale=ur-PK")
val = (entries.get("data") or {}).get("entries", {}).get("period.CLOSED")
check("status dict period.CLOSED localized in ur", bool(val) and val != "period.CLOSED", val)

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
