#!/usr/bin/env python3
"""hede_ERP Day 8 接口验证：固定资产自动折旧（计划 + 过账凭证）/ 现金流量表按期间 / MRP BOM 多级展开 /
仓储预留（预留/释放/出库/删除释放）/ 序列号规则与批量生成 / 账龄未核销余额 + 往来核销明细 + 权限与六语言。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~018，已导入迁移数据）。
用法：python3 backend/tools/phase13_test.py
"""
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "clean_test_fixtures.py")], stdout=subprocess.DEVNULL, check=False)
P = 0
F = 0
TODAY = time.strftime("%Y%m%d", time.gmtime())
SUF = str(int(time.time()) % 100000)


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
        print("  FAIL ", name, str(detail)[:260])


def login(u):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": "000000", "username": u, "password": "admin123", "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return r["data"]["access_token"]


def err(r):
    return r.get("error") or r.get("msg") or ""


def near(a, b, eps=0.02):
    return abs(float(a or 0) - float(b)) < eps


def fnum(v):
    try:
        return float(str(v).replace(",", ""))
    except Exception:
        return 0.0


admin = login("admin")
finance = login("finance")
keeper = login("keeper")
buyer = login("buyer")

# ============ ① 自动折旧 ============
print("== 固定资产自动折旧 ==")
st, rp = call("/api/v1/erp/fin/period-closes", token=finance)
periods = (rp.get("data") or {}).get("items", [])
dec = next((p for p in periods if p.get("fiscal_year") == 2026 and p.get("period_no") == 12), None)
check("period 2026-12 available & OPEN", st == 200 and dec is not None and dec.get("status") == "OPEN", dec)
pid12 = dec["period_id"] if dec else 12
asset_a_body = {
    "assetNo": "FA-D8-A-" + SUF, "assetName": "T13折旧设备A", "categoryId": "1", "originalValue": "12000", "salvageValue": "0",
    "usefulLife": "12", "depreciationMethod": "STRAIGHT_LINE", "acquisitionDate": "2026-01-01",
    "cumulativeDepreciation": "0", "netBookValue": "12000",
}
asset_b_body = {
    "assetNo": "FA-D8-B-" + SUF, "assetName": "T13折旧设备B", "categoryId": "1", "originalValue": "6000", "salvageValue": "600",
    "usefulLife": "12", "depreciationMethod": "STRAIGHT_LINE", "acquisitionDate": "2026-12-01",
    "cumulativeDepreciation": "0", "netBookValue": "6000",
}
st, r = call("/api/v1/erp/fin/assets", "POST", asset_a_body, token=finance)
aid_a = (r.get("data") or {}).get("asset_id")
check("create asset A (12000 / 12 months -> 1000/mo)", st == 200 and aid_a is not None, r)
st, r = call("/api/v1/erp/fin/assets", "POST", asset_b_body, token=finance)
aid_b = (r.get("data") or {}).get("asset_id")
check("create asset B (6000 salvage 600 / 12 months -> 450/mo)", st == 200 and aid_b is not None, r)

st, r = call("/api/v1/erp/fin/depreciations/run", "POST", {"periodId": pid12}, token=finance)
d = r.get("data") or {}
check("depreciation run 200 (finance): generated 2, total 1450.00", st == 200 and d.get("generated") == 2 and near(d.get("totalAmount"), 1450) and len(d.get("items") or []) == 2, r)
check("depreciation run rows are PLANNED with cumulative 1000 / 450",
      all(x.get("status") == "PLANNED" for x in (d.get("items") or [])) and
      {round(fnum(x.get("depreciation_amount"))) for x in (d.get("items") or [])} == {1000, 450} and
      {round(fnum(x.get("cumulative_depreciation"))) for x in (d.get("items") or [])} == {1000, 450}, d.get("items"))
st, r = call("/api/v1/erp/fin/depreciations/run", "POST", {"periodId": pid12}, token=finance)
d = r.get("data") or {}
check("depreciation run again idempotent (generated 0, skipped 2)", st == 200 and d.get("generated") == 0 and d.get("skipped") == 2, r)
st, r = call(f"/api/v1/erp/fin/depreciations?periodId={pid12}&page=1&pageSize=50", token=finance)
d = r.get("data") or {}
summary = d.get("summary") or {}
check("depreciation list: 2 rows, summary planned 1450 / posted 0",
      st == 200 and d.get("total") == 2 and near(summary.get("planned_amount"), 1450) and near(summary.get("posted_amount"), 0) and summary.get("planned_count") == 2, (d.get("total"), summary))
st, r = call("/api/v1/erp/fin/depreciations?periodId=1&page=1&pageSize=50", token=finance)
check("depreciation list period filter (period 1 -> 0 rows)", st == 200 and (r.get("data") or {}).get("total") == 0, r)

st, r = call("/api/v1/erp/fin/depreciations/post", "POST", {"periodId": pid12}, token=finance)
d = r.get("data") or {}
voucher_id = d.get("voucherId")
voucher_no = d.get("voucherNo") or ""
check("depreciation post 200: posted 2, total 1450.00, voucher no 记-20261231-*",
      st == 200 and d.get("posted") == 2 and near(d.get("totalAmount"), 1450) and voucher_no.startswith("记-20261231-"), r)
check("depreciation post rows -> POSTED with voucher no", all(x.get("status") == "POSTED" and x.get("posted_voucher_no") == voucher_no for x in (d.get("items") or [])), d.get("items"))
st, r = call(f"/api/v1/erp/fin/depreciations?periodId={pid12}&status=POSTED&page=1&pageSize=50", token=finance)
summary = ((r.get("data") or {}).get("summary")) or {}
check("depreciation list status=POSTED summary posted 1450", st == 200 and near(summary.get("posted_amount"), 1450) and summary.get("posted_count") == 2, summary)
st, r = call("/api/v1/erp/fin/depreciations/post", "POST", {"periodId": pid12}, token=finance, lang="zh")
check("depreciation post again -> 400 no planned (zh localized)", st == 400 and ("折旧" in err(r) or "计划" in err(r)), (st, err(r)))
st, r = call("/api/v1/erp/fin/depreciations/post", "POST", {"periodId": 999999}, token=finance)
check("depreciation post invalid period -> 404", st == 404, st)
st, r = call("/api/v1/erp/fin/depreciations/run", "POST", {}, token=finance)
check("depreciation run missing periodId -> 400", st == 400, st)

st, r = call(f"/api/v1/erp/fin/vouchers/{voucher_id}", token=finance)
v = r.get("data") or {}
vlines = v.get("lines") or []
by_code = {}
for line in vlines:
    by_code[line.get("account_code")] = line
check("depreciation voucher POSTED & balanced 1450",
      st == 200 and v.get("status") == "POSTED" and near(v.get("total_debit"), 1450) and near(v.get("total_credit"), 1450), v)
check("depreciation voucher lines: Dr 6602 / Cr 1602",
      near((by_code.get("6602") or {}).get("debit"), 1450) and near((by_code.get("1602") or {}).get("credit"), 1450), vlines)

st, r = call(f"/api/v1/erp/fin/assets/{aid_a}", token=finance)
a = r.get("data") or {}
check("asset A updated: cumulative 1000, net book value 11000", st == 200 and near(a.get("cumulative_depreciation"), 1000) and near(a.get("net_book_value"), 11000), a)
st, r = call(f"/api/v1/erp/fin/assets/{aid_b}", token=finance)
b = r.get("data") or {}
check("asset B updated: cumulative 450, net book value 5550", st == 200 and near(b.get("cumulative_depreciation"), 450) and near(b.get("net_book_value"), 5550), b)
st, r = call("/api/v1/erp/fin/depreciations/run", "POST", {"periodId": pid12}, token=keeper)
check("keeper run depreciation -> 403", st == 403, st)
st, r = call(f"/api/v1/erp/fin/depreciations?periodId={pid12}", token=keeper)
check("keeper read depreciations -> 403", st == 403, st)
st, r = call(f"/api/v1/erp/fin/depreciations?periodId={pid12}", token=buyer)
check("buyer read depreciations -> 403", st == 403, st)

# ============ ② 现金流量表按期间 ============
print("== 现金流量表按期间 ==")
st, r = call("/api/v1/erp/fin/cash-flow", token=finance)
all_data = r.get("data") or {}
all_cats = all_data.get("categories") or []
all_vouchers = sum(int(c.get("voucher_count") or 0) for c in all_cats)
all_in = sum(fnum(c.get("inflow")) for c in all_cats)
all_out = sum(fnum(c.get("outflow")) for c in all_cats)
check("cash-flow all periods: categories & totals consistent",
      st == 200 and len(all_cats) > 0 and near(all_data.get("totals", {}).get("inflow"), all_in) and near(all_data.get("totals", {}).get("outflow"), all_out) and all_data.get("period") is None, all_data.get("totals"))


def cash_summary(pid):
    s, rr = call(f"/api/v1/erp/fin/cash-flow?periodId={pid}", token=finance)
    dd = rr.get("data") or {}
    cats = dd.get("categories") or []
    return s, dd, sum(int(c.get("voucher_count") or 0) for c in cats), sum(fnum(c.get("inflow")) for c in cats), sum(fnum(c.get("outflow")) for c in cats)


p_list = {(p.get("fiscal_year"), p.get("period_no")): p.get("period_id") for p in periods}
pid11, p12 = p_list.get((2026, 11)), p_list.get((2026, 12))
s11, d11, v11, in11, out11 = cash_summary(pid11)
s12, d12, v12, in12, out12 = cash_summary(p12)
check("cash-flow period 11 returns period meta (2026-11) and is filterable",
      s11 == 200 and (d11.get("period") or {}).get("period_no") == 11 and (d11.get("period") or {}).get("fiscal_year") == 2026, d11.get("period"))
period_rows = [cash_summary(p.get("period_id")) for p in periods]
sum_v = sum(x[2] for x in period_rows)
sum_in = sum(x[3] for x in period_rows)
sum_out = sum(x[4] for x in period_rows)
check("cash-flow sum over all 12 periods == all-periods totals (vouchers & amounts)",
      sum_v == all_vouchers and near(sum_in, all_in) and near(sum_out, all_out), (sum_v, all_vouchers, sum_in, all_in))
check("cash-flow period 12 has posted vouchers", v12 > 0 and s12 == 200, v12)
st, r = call("/api/v1/erp/fin/cash-flow?periodId=999999", token=finance, lang="zh")
check("cash-flow invalid periodId -> 404 localized", st == 404 and "期间" in err(r), (st, err(r)))
st, r = call(f"/api/v1/erp/fin/cash-flow?periodId={pid12}", token=keeper)
check("keeper read cash-flow -> 403", st == 403, st)

# ============ ③ MRP 多级展开 ============
print("== MRP BOM 多级展开 ==")
P_ID, C1_ID, C2_ID, L1_ID = "234", "235", "236", "237"
st, r = call("/api/v1/erp/prd/boms", "POST", {
    "bomName": "T13子件BOM-" + SUF, "parentMaterialId": C1_ID, "bomVersion": "T13-" + SUF, "bomType": "MBOM", "sourceType": "SELF",
    "lines": [{"childMaterialId": L1_ID, "quantityPerParent": "4", "lossRate": "0", "sourceType": "SELF", "remark": "T13"}],
}, token=admin)
check("create child BOM (235 -> 237 x4)", st == 200, r)
st, r = call("/api/v1/erp/prd/boms", "POST", {
    "bomName": "T13父件BOM-" + SUF, "parentMaterialId": P_ID, "bomVersion": "T13-" + SUF, "bomType": "MBOM", "sourceType": "SELF",
    "lines": [
        {"childMaterialId": C1_ID, "quantityPerParent": "2", "lossRate": "0", "sourceType": "SELF", "remark": "T13"},
        {"childMaterialId": C2_ID, "quantityPerParent": "3", "lossRate": "0.1", "sourceType": "SELF", "remark": "T13"},
    ],
}, token=admin)
check("create parent BOM (234 -> 235 x2 + 236 x3 loss 10%)", st == 200, r)
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": P_ID, "quantity": "10", "requirementDate": "2026-12-19", "plannerName": "T13计划员", "remark": "T13展开"}, token=keeper)
d = r.get("data") or {}
mrp_id = d.get("requirement_id")
lines = d.get("lines") or []
by_mid = {str(x.get("material_id")): x for x in lines}
check("MRP explode 200 (keeper): MRP no, DRAFT, source BOM_EXPLODE",
      st == 200 and str(d.get("requirement_no", "")).startswith("MRP") and d.get("status") == "DRAFT" and d.get("source_type") == "BOM_EXPLODE", r)
check("MRP explode single-level + multi-level + loss: 236=33, 237=80, 2 lines, total 113",
      len(lines) == 2 and near(by_mid.get(C2_ID, {}).get("required_quantity"), 33) and near(by_mid.get(L1_ID, {}).get("required_quantity"), 80)
      and d.get("total_material_types") == 2 and near(d.get("total_required_quantity"), 113), (d.get("total_material_types"), d.get("total_required_quantity"), lines))
check("MRP explode computes stock & shortage per line",
      all(x.get("stock_quantity") is not None and x.get("shortage_quantity") is not None for x in lines)
      and near(by_mid[C2_ID]["shortage_quantity"], max(0, 33 - fnum(by_mid[C2_ID]["stock_quantity"]))), lines)
st, r = call(f"/api/v1/erp/prd/mrps/{mrp_id}", token=keeper)
d2 = r.get("data") or {}
check("MRP explode result readable via MRP detail API with 2 lines", st == 200 and len(d2.get("lines") or []) == 2 and d2.get("planner_name") == "T13计划员", d2)
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": "240", "quantity": "1"}, token=keeper, lang="zh")
check("MRP explode no BOM -> 400 localized", st == 400 and ("BOM" in err(r) or "未找到" in err(r)), (st, err(r)))
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"quantity": "1"}, token=keeper)
check("MRP explode missing material -> 400", st == 400, st)
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": "999999999", "quantity": "1"}, token=keeper)
check("MRP explode invalid material -> 400", st == 400, st)
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": P_ID, "quantity": "0"}, token=keeper)
check("MRP explode quantity 0 -> 400", st == 400, st)
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": P_ID, "quantity": "1"}, token=finance)
check("finance explode MRP -> 403", st == 403, st)
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": P_ID, "quantity": "1"}, token=buyer)
check("buyer explode MRP -> 403", st == 403, st)
st, r = call(f"/api/v1/erp/prd/mrps/{mrp_id}", "DELETE", token=keeper)
check("delete test MRP draft 200", st == 200, r)

# ============ ④ 仓储预留 ============
print("== 仓储预留 ==")
st, rs = call("/api/v1/erp/wm/stock?page=1&pageSize=200", token=keeper)
stock_items = ((rs.get("data") or {}).get("items")) or []
pick = next((x for x in stock_items if fnum(x.get("available_quantity")) >= 1 and fnum(x.get("stock_quantity")) >= 1), None)
check("stock list has an available row for reservation", st == 200 and pick is not None, len(stock_items))
mat_id = str(pick.get("material_id"))
mat_code = pick.get("material_code")
wh_id = str(pick.get("warehouse_id"))


def stock_totals(material_id, warehouse_id):
    s, rr = call(f"/api/v1/erp/wm/stock?page=1&pageSize=200&warehouseId={warehouse_id}&keyword={urllib.parse.quote(str(mat_code))}", token=keeper)
    items = ((rr.get("data") or {}).get("items")) or []
    sel = [x for x in items if str(x.get("material_id")) == str(material_id) and str(x.get("warehouse_id")) == str(warehouse_id)]
    return (s, sum(fnum(x.get("stock_quantity")) for x in sel), sum(fnum(x.get("reserved_quantity")) for x in sel), sum(fnum(x.get("available_quantity")) for x in sel))


_, base_qty, base_reserved, base_avail = stock_totals(mat_id, wh_id)
st, r = call("/api/v1/erp/wm/reservations", "POST", {"materialId": mat_id, "warehouseId": wh_id, "quantity": "1", "sourceDocNo": "T13-RSV-" + SUF, "remark": "T13预留"}, token=keeper)
d = r.get("data") or {}
rsv1 = d.get("reservation_id")
check("reservation create 200 (keeper): RSV no, ACTIVE, qty 1",
      st == 200 and str(d.get("reservation_no", "")).startswith("RSV") and d.get("status") == "ACTIVE" and near(d.get("quantity"), 1), r)
_, q1, res1, av1 = stock_totals(mat_id, wh_id)
check("reservation locks stock: reserved +1, available -1", near(q1, base_qty) and near(res1, base_reserved + 1) and near(av1, base_avail - 1), (base_qty, base_reserved, base_avail, q1, res1, av1))
st, r = call("/api/v1/erp/wm/reservations", "POST", {"materialId": mat_id, "warehouseId": wh_id, "quantity": "999999"}, token=keeper, lang="zh")
check("reservation insufficient stock -> 400 localized", st == 400 and "库存" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/wm/reservations", "POST", {"materialId": "999999999", "warehouseId": wh_id, "quantity": "1"}, token=keeper)
check("reservation invalid material -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/wm/reservations/{rsv1}/actions/release", "POST", token=keeper)
check("reservation release -> RELEASED", st == 200 and (r.get("data") or {}).get("status") == "RELEASED", r)
_, q2, res2, av2 = stock_totals(mat_id, wh_id)
check("release restores reserved & available", near(q2, base_qty) and near(res2, base_reserved) and near(av2, base_avail), (q2, res2, av2))
st, r = call(f"/api/v1/erp/wm/reservations/{rsv1}/actions/release", "POST", token=keeper)
check("release twice -> 400", st == 400, st)
st, r = call("/api/v1/erp/wm/reservations", "POST", {"materialId": mat_id, "warehouseId": wh_id, "quantity": "1", "sourceDocNo": "T13-CONSUME-" + SUF}, token=keeper)
rsv2 = (r.get("data") or {}).get("reservation_id")
rsv2_no = (r.get("data") or {}).get("reservation_no")
st, r = call(f"/api/v1/erp/wm/reservations/{rsv2}/actions/consume", "POST", token=keeper)
check("reservation consume -> CONSUMED", st == 200 and (r.get("data") or {}).get("status") == "CONSUMED", r)
_, q3, res3, av3 = stock_totals(mat_id, wh_id)
check("consume deducts stock (-1) and reserved back to base", near(q3, base_qty - 1) and near(res3, base_reserved) and near(av3, base_avail - 1), (q3, res3, av3))
st, r = call(f"/api/v1/erp/wm/stock-tx?page=1&pageSize=200&keyword={urllib.parse.quote(str(rsv2_no))}", token=keeper)
txs = sorted((((r.get("data") or {}).get("items")) or []), key=lambda x: str(x.get("tx_date") or ""))[-1:]
check("consume wrote RESERVE_OUT stock transaction", st == 200 and len(txs) == 1 and txs[0].get("tx_type") == "RESERVE_OUT" and near(txs[0].get("tx_quantity"), 1), txs)
st, r = call("/api/v1/erp/wm/reservations", "POST", {"materialId": mat_id, "warehouseId": wh_id, "quantity": "1", "sourceDocNo": "T13-DEL-" + SUF}, token=keeper)
rsv3 = (r.get("data") or {}).get("reservation_id")
st, r = call(f"/api/v1/erp/wm/reservations/{rsv3}", "DELETE", token=keeper)
_, q4, res4, av4 = stock_totals(mat_id, wh_id)
st2, r2 = call(f"/api/v1/erp/wm/reservations/{rsv3}", token=keeper)
check("delete ACTIVE reservation auto-releases & returns 404 on get", st == 200 and st2 == 404 and near(res4, base_reserved) and near(av4, base_avail - 1), (st, st2, res4, av4))
st, r = call("/api/v1/erp/wm/reservations?page=1&pageSize=50&keyword=T13", token=keeper)
check("reservation list keyword contains released & consumed rows", st == 200 and any(x.get("reservation_id") == rsv1 for x in (r.get("data") or {}).get("items", [])) and any(x.get("reservation_id") == rsv2 for x in (r.get("data") or {}).get("items", [])), r)
st, r = call("/api/v1/erp/wm/reservations?page=1&pageSize=50&status=CONSUMED", token=keeper)
check("reservation list status filter CONSUMED contains rsv2 only", st == 200 and all(x.get("status") == "CONSUMED" for x in (r.get("data") or {}).get("items", [])) and any(x.get("reservation_id") == rsv2 for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/wm/reservations/{rsv2}/actions/bogus", "POST", token=admin)
check("reservation unknown action -> 400 (admin)", st == 400, st)
st, r = call("/api/v1/erp/wm/reservations", "POST", {"materialId": mat_id, "warehouseId": wh_id, "quantity": "1"}, token=finance)
check("finance create reservation -> 403", st == 403, st)
st, r = call("/api/v1/erp/wm/reservations", token=buyer)
check("buyer read reservations -> 403", st == 403, st)

# ============ ⑤ 序列号规则与生成 ============
print("== 序列号规则与生成 ==")
st, r = call("/api/v1/erp/wm/sn-rules?page=1&pageSize=20&keyword=", token=keeper)
rules = ((r.get("data") or {}).get("items")) or []
seed_rule = next((x for x in rules if x.get("rule_code") == "SN_DEFAULT"), None)
check("serial rule seeds present (SN_DEFAULT & MATERIAL_SN)", st == 200 and seed_rule is not None and any(x.get("rule_code") == "MATERIAL_SN" for x in rules), rules)
rule_code = "T13SN" + SUF
st, r = call("/api/v1/erp/wm/sn-rules", "POST", {"ruleCode": rule_code, "ruleName": "T13序列号规则", "ruleType": "PRODUCT_SN", "prefix": "T13" + SUF, "dateFormat": "yyyyMMdd", "seqLength": "4", "seqCycle": "NONE", "checkDigitRule": "NONE", "remark": "T13"}, token=keeper)
rule = r.get("data") or {}
rid = rule.get("rule_id")
check("serial rule create 200 (keeper): ACTIVE, seq_length 4", st == 200 and rid is not None and rule.get("status") == "ACTIVE" and int(rule.get("seq_length") or 0) == 4, r)
st, r = call("/api/v1/erp/wm/sns/generate", "POST", {"ruleId": rid, "materialId": "1", "quantity": "3", "sourceDocNo": "T13GEN", "remark": "T13"}, token=keeper)
d = r.get("data") or {}
items = d.get("items") or []
base = "T13" + SUF + TODAY
check("sn generate 3 -> 200, created 3, codes ...0001..0003 REGISTERED",
      st == 200 and d.get("created") == 3 and len(items) == 3 and [x.get("sn_code") for x in items] == [base + "0001", base + "0002", base + "0003"]
      and all(x.get("status") == "REGISTERED" for x in items) and all(x.get("material_code") for x in items), r)
st, r = call("/api/v1/erp/wm/sns/generate", "POST", {"ruleId": rid, "materialId": "1", "quantity": "2"}, token=keeper)
items2 = (r.get("data") or {}).get("items") or []
check("sn generate again continues seq -> ...0004, ...0005", st == 200 and [x.get("sn_code") for x in items2] == [base + "0004", base + "0005"], items2)
sn1 = items[0].get("sn_id")
sn2 = items[1].get("sn_id")
st, r = call(f"/api/v1/erp/wm/sns/{sn1}/actions/issue", "POST", token=keeper)
check("sn issue -> ISSUED", st == 200 and (r.get("data") or {}).get("status") == "ISSUED", r)
st, r = call(f"/api/v1/erp/wm/sns/{sn2}/actions/scrap", "POST", token=keeper)
check("sn scrap -> SCRAPPED", st == 200 and (r.get("data") or {}).get("status") == "SCRAPPED", r)
st, r = call(f"/api/v1/erp/wm/sns/{sn2}/actions/issue", "POST", token=keeper)
check("issue scrapped sn -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/wm/sns?page=1&pageSize=50&keyword={urllib.parse.quote(base)}", token=keeper)
check("sn list keyword finds generated 5", st == 200 and (r.get("data") or {}).get("total") == 5, r)
st, r = call("/api/v1/erp/wm/sns", "POST", {"snCode": "T13-MAN-" + SUF, "materialId": "1", "remark": "T13 manual"}, token=keeper)
check("sn manual register 200 (REGISTERED, material_code filled)", st == 200 and (r.get("data") or {}).get("status") == "REGISTERED" and bool((r.get("data") or {}).get("material_code")), r)
st, r = call("/api/v1/erp/wm/sns/generate", "POST", {"ruleId": 99999999, "materialId": "1", "quantity": "1"}, token=keeper, lang="zh")
check("sn generate missing rule -> 400 localized", st == 400 and "序列号规则" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/wm/sns/generate", "POST", {"ruleId": rid, "materialId": "1", "quantity": "0"}, token=keeper)
check("sn generate quantity 0 -> 400", st == 400, st)
st, r = call("/api/v1/erp/wm/sns/generate", "POST", {"ruleId": rid, "materialId": "1", "quantity": "1"}, token=finance)
check("finance generate sn -> 403", st == 403, st)
st, r = call("/api/v1/erp/wm/sns?page=1&pageSize=10", token=finance)
check("finance read sns -> 403", st == 403, st)
st, r = call("/api/v1/erp/wm/sns?page=1&pageSize=10", token=buyer)
check("buyer read sns -> 403", st == 403, st)
st, r = call("/api/v1/erp/wm/sn-rules", "POST", {"ruleCode": "T13DEL" + SUF, "ruleName": "T13待删除规则", "ruleType": "PRODUCT_SN", "prefix": "TD", "dateFormat": "yyyyMMdd", "seqLength": "3"}, token=keeper)
tmp_rid = (r.get("data") or {}).get("rule_id")
st, r = call(f"/api/v1/erp/wm/sn-rules/{tmp_rid}", "DELETE", token=keeper)
st2, _ = call(f"/api/v1/erp/wm/sn-rules/{tmp_rid}", token=keeper)
check("serial rule delete 200 then get 404", st == 200 and st2 == 404, (st, st2))

# ============ ⑥ 账龄未核销余额 + 往来核销明细 ============
print("== 账龄未核销余额 + 往来核销明细 ==")
def find_receipt(no, direction="AR", min_available=None):
    """跨页查找收款单，避免历史数据超过 100 条后旧夹具落在第二页导致误报。"""
    last_st, last_r, hit = 500, {}, None
    for pg in range(1, 30):
        last_st, last_r = call(f"/api/v1/erp/fin/receipts?pageNum={pg}&pageSize=100&direction={direction}", token=finance)
        dd = last_r.get("data") or {}
        items = dd.get("items") or []
        for x in items:
            if no is not None and x.get("receipt_no") != no:
                continue
            if no is None:
                if str(x.get("direction", "")).strip() != direction:
                    continue
                if min_available is not None and fnum(x.get("amount")) - fnum(x.get("settled_amount")) < min_available:
                    continue
            hit = x
            break
        if hit:
            break
        total = int(dd.get("total") or 0)
        if pg * 100 >= total:
            break
    return last_st, last_r, hit

INV_NO = "FP20261201000004"
RCP_NO = "RC202612010002"
st, r = call("/api/v1/erp/fin/aging?type=ar&asOf=2026-12-31", token=finance)
d = r.get("data") or {}
rows = d.get("rows") or []
inv_row = next((x for x in rows if x.get("doc_no") == INV_NO), None)
orig_amount = fnum(inv_row.get("original_amount")) if inv_row else 0
settled0 = fnum(inv_row.get("settled_amount")) if inv_row else 0
out0 = fnum(inv_row.get("amount")) if inv_row else 0
check("aging ar exposes invoice_id / original / settled / outstanding (outstanding = original - settled sums)",
      st == 200 and inv_row is not None and inv_row.get("invoice_id") is not None and near(orig_amount, 34.25)
      and near(orig_amount - settled0, out0) and out0 > 0, inv_row)
total_before = fnum((d.get("buckets") or {}).get("total"))
st, r, rcp = find_receipt(RCP_NO)
check("AR receipt RC202612010002 available (amount 46.79, settled 0)", st == 200 and rcp is not None and near(rcp.get("amount"), 46.79) and near(rcp.get("settled_amount"), 0), rcp)
invoice_id = inv_row.get("invoice_id") if inv_row else 0
receipt_id = rcp.get("receipt_id") if rcp else 0

st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AR", "invoiceId": invoice_id, "receiptId": receipt_id, "settleAmount": "10", "settleDate": "2026-12-19", "remark": "T13核销"}, token=finance)
stl = r.get("data") or {}
stl_id = stl.get("settlement_id")
check("settlement create 200 (finance): ST no, AR, amount 10, invoice/receipt no echoed",
      st == 200 and str(stl.get("settlement_no", "")).startswith("ST") and stl.get("direction") == "AR" and near(stl.get("settle_amount"), 10)
      and stl.get("invoice_no") == INV_NO and stl.get("receipt_no") == RCP_NO, r)
st, r = call("/api/v1/erp/fin/aging?type=ar&asOf=2026-12-31", token=finance)
d = r.get("data") or {}
inv_after = next((x for x in (d.get("rows") or []) if x.get("doc_no") == INV_NO), None)
total_after = fnum((d.get("buckets") or {}).get("total"))
check("aging uses outstanding after settlement: outstanding -10, settled +10, bucket total -10",
      inv_after is not None and near(inv_after.get("settled_amount"), settled0 + 10) and near(inv_after.get("amount"), out0 - 10) and near(total_before - total_after, 10), inv_after)
st, r, rcp2 = find_receipt(RCP_NO)
check("receipt settled_amount updated to 10, status stays CONFIRMED", rcp2 is not None and near(rcp2.get("settled_amount"), 10) and rcp2.get("status") == "CONFIRMED", rcp2)
st, r = call("/api/v1/erp/fin/settlements?page=1&pageSize=20&type=ar&keyword=T13", token=finance)
check("settlement list contains created record", st == 200 and any(x.get("settlement_id") == stl_id for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/fin/settlements?page=1&pageSize=20&invoiceId={invoice_id}", token=finance)
check("settlement list filter invoiceId finds it (incl. imported rows)", st == 200 and any(x.get("settlement_id") == stl_id for x in (r.get("data") or {}).get("items", [])), r)
st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AR", "invoiceId": invoice_id, "receiptId": receipt_id, "settleAmount": "100000"}, token=finance, lang="zh")
check("settlement exceeding invoice outstanding -> 400 localized", st == 400 and ("超过" in err(r) or "余额" in err(r)), (st, err(r)))
st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AR", "invoiceId": invoice_id, "receiptId": receipt_id, "settleAmount": "0"}, token=finance)
check("settlement zero amount -> 400", st == 400, st)
st, r, small_rcp = find_receipt("RC202612010001")
big_inv = next((x for x in rows if fnum(x.get("amount")) >= 50), None)
st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AR", "invoiceId": big_inv.get("invoice_id") if big_inv else 0, "receiptId": small_rcp.get("receipt_id") if small_rcp else 0, "settleAmount": "30"}, token=finance, lang="zh")
check("settlement exceeding receipt balance (20 < 30) -> 400 localized", st == 400 and "余额不足" in err(r), (st, err(r)))
st, r, ap_rcp = find_receipt(None, direction="AP", min_available=1)
st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AR", "invoiceId": invoice_id, "receiptId": ap_rcp.get("receipt_id") if ap_rcp else 0, "settleAmount": "1"}, token=finance, lang="zh")
check("settlement receipt direction mismatch -> 400 localized", st == 400 and "方向" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AR", "invoiceId": 999999999, "receiptId": receipt_id, "settleAmount": "1"}, token=finance)
check("settlement invalid invoice -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/fin/settlements/{stl_id}", "DELETE", token=finance)
check("settlement delete 200", st == 200, r)
st, r = call("/api/v1/erp/fin/aging?type=ar&asOf=2026-12-31", token=finance)
inv_back = next((x for x in ((r.get("data") or {}).get("rows") or []) if x.get("doc_no") == INV_NO), None)
check("delete settlement restores invoice outstanding & settled", inv_back is not None and near(inv_back.get("amount"), out0) and near(inv_back.get("settled_amount"), settled0), inv_back)
st, r, rcp3 = find_receipt(RCP_NO)
check("delete settlement restores receipt settled_amount 0", rcp3 is not None and near(rcp3.get("settled_amount"), 0), rcp3)

# AP 方向核销（采购发票 + 付付款单）
st, r = call("/api/v1/erp/pu/invoices", "POST", {"supplierInvoiceNo": "T13-AP-" + SUF, "vendorId": "1", "invoiceDate": "2026-12-01", "lines": [{"materialId": "1", "quantity": "1", "unitPrice": "100"}]}, token=buyer)
check("buyer creates purchase invoice for AP settlement", st == 200, r)
st, r = call("/api/v1/erp/fin/aging?type=ap&asOf=2026-12-31", token=finance)
ap_rows = (r.get("data") or {}).get("rows") or []
ap_inv = next((x for x in ap_rows if fnum(x.get("amount")) >= 1), None)
if ap_inv and ap_rcp:
    st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AP", "invoiceId": ap_inv.get("invoice_id"), "receiptId": ap_rcp.get("receipt_id"), "settleAmount": "1", "settleDate": "2026-12-19", "remark": "T13AP核销"}, token=finance)
    ap_settle = r.get("data") or {}
    check("AP settlement create 200 (direction AP)", st == 200 and ap_settle.get("direction") == "AP" and ap_settle.get("invoice_no") == ap_inv.get("doc_no"), r)
    st, r = call("/api/v1/erp/fin/aging?type=ap&asOf=2026-12-31", token=finance)
    ap_after = next((x for x in ((r.get("data") or {}).get("rows") or []) if x.get("invoice_id") == ap_inv.get("invoice_id")), None)
    check("AP aging outstanding reduced by 1", ap_after is not None and near(fnum(ap_inv.get("amount")) - fnum(ap_after.get("amount")), 1), (ap_inv, ap_after))
    call(f"/api/v1/erp/fin/settlements/{ap_settle.get('settlement_id')}", "DELETE", token=finance)
else:
    check("AP settlement prerequisites available", False, (len(ap_rows), ap_rcp))

st, r = call("/api/v1/erp/fin/settlements", "POST", {"direction": "AR", "invoiceId": invoice_id, "receiptId": receipt_id, "settleAmount": "1"}, token=keeper)
check("keeper create settlement -> 403", st == 403, st)
st, r = call("/api/v1/erp/fin/settlements", token=buyer)
check("buyer read settlements -> 403", st == 403, st)

# ============ ⑦ 菜单、权限与六语言 ============
print("== 菜单、权限与六语言 ==")
st, r = call("/getRouters", token=finance, lang="zh")
ftxt = json.dumps(r.get("data"), ensure_ascii=False)
check("finance routers include 资产折旧 / 往来核销", all(x in ftxt for x in ["资产折旧", "往来核销"]), ftxt[:120])
check("finance routers exclude 仓储预留 / 序列号管理 / 序列号规则", all(x not in ftxt for x in ["仓储预留", "序列号管理", "序列号规则"]), "")
st, r = call("/getRouters", token=keeper, lang="zh")
ktxt = json.dumps(r.get("data"), ensure_ascii=False)
check("keeper routers include 仓储预留 / 序列号管理 / 序列号规则", all(x in ktxt for x in ["仓储预留", "序列号管理", "序列号规则"]), ktxt[:120])
check("keeper routers exclude 资产折旧 / 往来核销", all(x not in ktxt for x in ["资产折旧", "往来核销"]), "")
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
atxt = json.dumps(data, ensure_ascii=False)
check("admin routers en localized (Asset Depreciation / Settlement / Stock Reservations / Serial Numbers / Serial Rules)",
      all(x in atxt for x in ["Asset Depreciation", "Settlement", "Stock Reservations", "Serial Numbers", "Serial Rules"]), atxt[:160])
st, rzh = call("/getRouters", token=admin, lang="zh")
ztxt = json.dumps(rzh.get("data"), ensure_ascii=False)
check("admin routers zh include 资产折旧 / 往来核销 / 仓储预留 / 序列号管理 / 序列号规则", all(x in ztxt for x in ["资产折旧", "往来核销", "仓储预留", "序列号管理", "序列号规则"]), "")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and d.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("entriesTotal"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column>=293",
      ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293,
      {k: v.get("keys") for k, v in ns.items()})
st, se = call("/api/v1/i18n/entries?namespace=status&locale=zh-CN")
ent = ((se.get("data") or {}).get("entries") or {})
check("status entries zh include reservation/sn/depreciation labels",
      ent.get("reservation.ACTIVE") == "已预留" and ent.get("sn.REGISTERED") == "已登记" and ent.get("sn.SCRAPPED") == "已作废" and ent.get("depreciation.POSTED") == "已过账", {k: ent.get(k) for k in ["reservation.ACTIVE", "sn.REGISTERED", "sn.SCRAPPED", "depreciation.POSTED"]})
st, me = call("/api/v1/i18n/entries?namespace=menu&locale=en-US")
ment = ((me.get("data") or {}).get("entries") or {})
check("menu entries en include Day 8 pages & buttons (746/747/218/219/220/809/815)",
      ment.get("746") == "Asset Depreciation" and ment.get("747") == "Settlement" and ment.get("218") == "Stock Reservations"
      and ment.get("219") == "Serial Numbers" and ment.get("220") == "Serial Rules" and ment.get("809") == "BOM Explode" and ment.get("815") == "Generate Serials",
      {k: ment.get(k) for k in ["746", "747", "218", "219", "220", "809", "815"]})

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
