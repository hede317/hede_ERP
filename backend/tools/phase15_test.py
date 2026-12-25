#!/usr/bin/env python3
"""hede_ERP Day 10 接口验证：
多语言收尾（词条统计/新状态与菜单/物料接口错误文案六语言）、BOM 多版本生效切换与替代料、
报表 Excel（Excel 兼容 SpreadsheetML）导出、支付退款与对账汇总、
物料专用接口字段级权限 + 租户隔离 + 库存列表租户隔离。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~020，已导入迁移数据）。
用法：python3 backend/tools/phase15_test.py
"""
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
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


def err(r):
    return r.get("error") or r.get("msg") or ""


def near(a, b, eps=0.02):
    try:
        return abs(float(a or 0) - float(b)) < eps
    except Exception:
        return False


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return r["data"]["access_token"]


admin = login("admin")
finance = login("finance")
keeper = login("keeper")
buyer = login("buyer")
t2admin = login("t2admin", tenant="100001")

# ============ ① 词条与多语言收尾 ============
print("== 六语言词条与菜单 ==")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys / 6288 entries x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and d.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("entriesTotal"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column>=293",
      ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293,
      {k: v.get("keys") for k, v in ns.items()})
st, me = call("/api/v1/i18n/entries?namespace=menu&locale=en-US")
ment = ((me.get("data") or {}).get("entries") or {})
check("menu entries en include Day 10 buttons (826/827/828)", ment.get("826") == "Set Current Version" and ment.get("827") == "Manage Substitutes" and ment.get("828") == "Refund", {k: ment.get(k) for k in ["826", "827", "828"]})
st, se = call("/api/v1/i18n/entries?namespace=status&locale=zh-CN")
sent = ((se.get("data") or {}).get("entries") or {})
st, se_en = call("/api/v1/i18n/entries?namespace=status&locale=en-US")
sent_en = ((se_en.get("data") or {}).get("entries") or {})
check("status pay.REFUNDED localized zh/en", sent.get("pay.REFUNDED") == "已退款" and sent_en.get("pay.REFUNDED") == "Refunded", (sent.get("pay.REFUNDED"), sent_en.get("pay.REFUNDED")))
st, te = call("/api/v1/i18n/entries?namespace=table&locale=zh-CN")
tent = ((te.get("data") or {}).get("entries") or {})
check("table bd_bom_alternative localized zh", tent.get("bd_bom_alternative") == "BOM 替代料", tent.get("bd_bom_alternative"))
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("routers still 47 groups / 748 pages; BOM page en localized actions are perms not menu", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))

# ============ ② 物料接口错误文案六语言 + 字段权限 + 租户隔离 ============
print("== 物料接口多语言 / 字段权限 / 租户隔离 ==")
st, r = call("/api/v1/erp/bd/material", "POST", {"materialName": "", "categoryId": 1}, token=admin, lang="en")
check("material name required localized en", st == 400 and "Material name is required" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/bd/material", "POST", {"materialName": "", "categoryId": 1}, token=admin, lang="zh")
check("material name required localized zh", st == 400 and "物料名称不能为空" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/bd/material", "POST", {"materialName": "T15TEST", "categoryId": 1, "materialType": 9}, token=admin, lang="en")
check("material type invalid localized en", st == 400 and "between 1 and 4" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/bd/material", "POST", {"materialName": "T15TEST", "categoryId": 0}, token=admin, lang="en")
check("material category required localized en", st == 400 and "category is required" in err(r), (st, err(r)))

st, r = call("/api/v1/erp/bd/material/1", token=admin)
mat = r.get("data") or {}
orig_cost = mat.get("standardCost")
orig_name = mat.get("materialName")
orig_code = mat.get("materialCode")
orig_remark = mat.get("remark")
check("admin material detail exposes camelCase standardCost/materialName", st == 200 and "standardCost" in mat and orig_name is not None, list(mat.keys())[:12])
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "standard_cost", "permType": "HIDDEN", "remark": "T15"}, token=admin)
fp1 = r.get("data") or {}
st2, r2 = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "material_name", "permType": "READONLY", "remark": "T15"}, token=admin)
fp2 = r2.get("data") or {}
check("create field perms HIDDEN standard_cost + READONLY material_name", st == 200 and st2 == 200 and fp1.get("perm_id") and fp2.get("perm_id"), (st, st2, r2))
st, r = call("/api/v1/erp/bd/material/list?page=1&pageSize=10&keyword=" + urllib.parse.quote(str(orig_code or "")), token=buyer)
bitems = (r.get("data") or {}).get("items") or []
brow0 = bitems[0] if bitems else {}
check("buyer material LIST hides standardCost (camelCase) & keeps materialName", st == 200 and len(bitems) >= 1 and "standardCost" not in brow0 and "standard_cost" not in brow0 and "materialName" in brow0, list(brow0.keys())[:14])
st, r = call("/api/v1/erp/bd/material/1", token=buyer)
brow = r.get("data") or {}
check("buyer material GET hides standardCost; readonly materialName visible", st == 200 and "standardCost" not in brow and brow.get("materialName") == orig_name, list(brow.keys())[:14])
st, r = call("/api/v1/erp/bd/material", "PUT", {"materialId": 1, "standardCost": "999999", "materialName": "HACK-NAME", "remark": "T15MAT-" + SUF}, token=buyer)
bupd = r.get("data") or {}
check("buyer material UPDATE strips hidden+readonly fields & updates remark", st == 200 and "standardCost" not in bupd and bupd.get("materialName") == orig_name and bupd.get("remark") == "T15MAT-" + SUF, bupd.get("materialName"))
st, r = call("/api/v1/erp/bd/material/1", token=admin)
acheck = r.get("data") or {}
check("admin confirms standardCost & materialName unchanged after buyer write", st == 200 and str(acheck.get("standardCost")) == str(orig_cost) and acheck.get("materialName") == orig_name and acheck.get("remark") == "T15MAT-" + SUF, (acheck.get("standardCost"), orig_cost))
call(f"/api/v1/system/field-perms/{fp1.get('perm_id')}", "DELETE", token=admin)
call(f"/api/v1/system/field-perms/{fp2.get('perm_id')}", "DELETE", token=admin)
st, r = call("/api/v1/erp/bd/material/1", token=buyer)
check("after removing perms buyer sees standardCost again", st == 200 and "standardCost" in (r.get("data") or {}), list((r.get("data") or {}).keys())[:12])
call("/api/v1/generic/bd_material/1", "PUT", {"remark": orig_remark}, token=admin)

# 物料租户隔离
st, r = call("/api/v1/erp/bd/material/list?page=1&pageSize=10", token=t2admin)
check("t2admin material list total 0 (tenant isolated)", st == 200 and (r.get("data") or {}).get("total") == 0, r)
st, r = call("/api/v1/erp/bd/material/1", token=t2admin)
check("t2admin GET tenant 000000 material -> 404", st == 404, st)
t2_code = "T15-T2-" + SUF
st, r = call("/api/v1/erp/bd/material", "POST", {"materialName": "T15租户二物料", "categoryId": 1, "materialCode": t2_code, "standardCost": "5"}, token=t2admin)
t2mat = r.get("data") or {}
t2_id = t2mat.get("materialId")
check("t2admin create material -> tenantId 100001", st == 201 and t2mat.get("tenantId") == "100001", r)
st, r = call("/api/v1/erp/bd/material/list?page=1&pageSize=10&keyword=" + t2_code, token=admin)
check("admin cannot see tenant 100001 material", st == 200 and (r.get("data") or {}).get("total") == 0, r)
st, r = call(f"/api/v1/erp/bd/material/{t2_id}", token=admin)
check("admin GET tenant 100001 material -> 404", st == 404, st)
st, r = call(f"/api/v1/erp/bd/material/{t2_id}", "DELETE", token=t2admin)
check("t2admin delete own material 200 deleted=1", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
# 库存列表租户隔离
st, r = call("/api/v1/erp/wm/stock?page=1&pageSize=5", token=admin)
admin_stock_total = (r.get("data") or {}).get("total") or 0
st, r = call("/api/v1/erp/wm/stock?page=1&pageSize=5", token=t2admin)
check("stock list tenant isolated: admin total>0, t2admin total 0", admin_stock_total > 0 and st == 200 and (r.get("data") or {}).get("total") == 0, (admin_stock_total, r.get("data") and r["data"].get("total")))

# ============ ③ BOM 多版本生效切换 + 替代料 ============
print("== BOM 多版本生效切换 + 替代料 ==")
P_ID, C1, C2 = "238", "239", "240"
st, r = call("/api/v1/erp/prd/boms", "POST", {"bomName": "T15-BOM-V1-" + SUF, "parentMaterialId": P_ID, "bomVersion": "T15V1-" + SUF, "bomType": "MBOM", "sourceType": "SELF",
                                             "lines": [{"childMaterialId": C1, "quantityPerParent": "1", "lossRate": "0", "sourceType": "SELF"}]}, token=admin)
b1 = (r.get("data") or {}).get("bom_id")
st2, r2 = call("/api/v1/erp/prd/boms", "POST", {"bomName": "T15-BOM-V2-" + SUF, "parentMaterialId": P_ID, "bomVersion": "T15V2-" + SUF, "bomType": "MBOM", "sourceType": "SELF",
                                                "lines": [{"childMaterialId": C2, "quantityPerParent": "5", "lossRate": "0", "sourceType": "SELF"}]}, token=admin)
b2 = (r2.get("data") or {}).get("bom_id")
check("create two BOM versions for parent 238 (admin)", st == 200 and st2 == 200 and b1 and b2, (r, r2))
st, r = call(f"/api/v1/erp/prd/boms/{b2}/activate", "POST", {}, token=keeper)
check("keeper activate BOM v2 200 isCurrent=1", st == 200 and (r.get("data") or {}).get("isCurrent") == 1, r)
st, r = call("/api/v1/erp/prd/boms?page=1&pageSize=20&keyword=T15-BOM", token=keeper)
items = {x.get("bom_id"): x for x in ((r.get("data") or {}).get("items") or [])}
check("BOM list shows v2 is_current=1 and v1 is_current=0", st == 200 and int(items.get(b2, {}).get("is_current") or 0) == 1 and int(items.get(b1, {}).get("is_current") or 0) == 0, [(k, v.get("is_current")) for k, v in items.items()])
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": P_ID, "quantity": "2", "requirementDate": "2026-12-20", "plannerName": "T15计划员"}, token=keeper)
mr = r.get("data") or {}
mlines = {str(x.get("material_id")): x for x in (mr.get("lines") or [])}
check("MRP explode uses active BOM v2 only (child 240 x 5 -> 2*5=10, no child 239)", st == 200 and len(mlines) == 1 and near(mlines.get(C2, {}).get("required_quantity"), 10) and C1 not in mlines, mlines)
if mr.get("requirement_id"):
    call(f"/api/v1/erp/prd/mrps/{mr.get('requirement_id')}", "DELETE", token=keeper)
st, r = call(f"/api/v1/erp/prd/boms/{b2}/activate", "POST", {}, token=finance)
check("finance activate BOM -> 403", st == 403, st)
st, r = call(f"/api/v1/erp/prd/boms/{b2}", token=keeper)
detail = r.get("data") or {}
detail_id = ((detail.get("lines") or [{}])[0]).get("detail_id")
check("BOM detail exposes is_current=1 and lines detail_id", st == 200 and int(detail.get("is_current") or 0) == 1 and detail_id is not None, detail.get("is_current"))
st, r = call(f"/api/v1/erp/prd/boms/{b2}/alternatives", "POST", {"detailId": detail_id, "altMaterialId": C1, "altQuantity": "2", "priority": "1", "substitutionType": "FULL", "remark": "T15替代"}, token=keeper)
alt = r.get("data") or {}
alt_id = alt.get("alternative_id")
check("keeper create BOM alternative 200 (alt material code/name filled, qty 2)", st == 200 and alt_id is not None and alt.get("alt_material_code") and alt.get("alt_material_name") and near(alt.get("alt_quantity"), 2) and alt.get("detail_material_code"), r)
st, r = call(f"/api/v1/erp/prd/boms/{b2}/alternatives?keyword=T15", token=keeper)
check("BOM alternatives list contains created row", st == 200 and any(x.get("alternative_id") == alt_id for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/prd/boms/{b2}/alternatives", "POST", {"detailId": 999999999, "altMaterialId": C1, "altQuantity": "1"}, token=keeper)
check("BOM alternative invalid detail -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/prd/boms/{b2}/alternatives", "POST", {"detailId": detail_id, "altMaterialId": 999999999, "altQuantity": "1"}, token=keeper)
check("BOM alternative invalid material -> 400", st == 400, st)
st, r = call("/api/v1/erp/prd/boms/999999999/alternatives", token=keeper)
check("BOM alternatives unknown bom -> 404", st == 404, st)
st, r = call(f"/api/v1/erp/prd/boms/{b2}/alternatives", token=finance)
check("finance read BOM alternatives -> 403", st == 403, st)
st, r = call(f"/api/v1/erp/prd/boms/{b2}/alternatives", "POST", {"detailId": detail_id, "altMaterialId": C1, "altQuantity": "1"}, token=finance)
check("finance create BOM alternative -> 403", st == 403, st)
st, r = call(f"/api/v1/erp/prd/bom-alternatives/{alt_id}", "DELETE", token=keeper)
st2, r2 = call(f"/api/v1/erp/prd/boms/{b2}/alternatives", token=keeper)
check("delete BOM alternative 200 then list empty", st == 200 and st2 == 200 and (r2.get("data") or {}).get("total") == 0, (st, r2.get("data", {}).get("total")))
st, r = call(f"/api/v1/erp/prd/bom-alternatives/{alt_id}", "DELETE", token=keeper)
check("delete BOM alternative again -> 404", st == 404, st)
call(f"/api/v1/erp/prd/boms/{b1}", "DELETE", token=admin)
call(f"/api/v1/erp/prd/boms/{b2}", "DELETE", token=admin)

# ============ ④ 报表 Excel 导出 ============
print("== 报表 Excel 导出 ==")
rb = {"code": "T15-RPT-" + SUF, "name": "T15销售发票清单", "kind": "SQL", "draftJson": "SELECT invoice_no, client_name, total_amount FROM so_invoice WHERE status <> 'CANCELLED' ORDER BY invoice_id LIMIT 3"}
st, r = call("/api/v1/erp/rpt/definitions", "POST", rb, token=admin)
rid = (r.get("data") or {}).get("report_id")
st, r = call(f"/api/v1/erp/rpt/definitions/{rid}/run", token=admin)
run_data = r.get("data") or {}
first_inv = ((run_data.get("rows") or [{}])[0]).get("invoice_no")
st, r = call(f"/api/v1/erp/rpt/definitions/{rid}/run?format=excel", token=admin)
d = r.get("data") or {}
xml = d.get("excel") or ""
check("report run format=excel returns SpreadsheetML workbook with header & row values",
      st == 200 and d.get("format") == "excel" and "<Workbook" in xml and 'ss:Name="Report"' in xml and ">invoice_no<" in xml and str(first_inv) in xml and d.get("rowCount") == run_data.get("rowCount"), (st, xml[:120]))
st, r = call(f"/api/v1/erp/rpt/definitions/{rid}/run?format=csv", token=admin)
check("report run format=csv still works", st == 200 and "invoice_no" in ((r.get("data") or {}).get("csv") or ""), r)
call(f"/api/v1/erp/rpt/definitions/{rid}", "DELETE", token=admin)

# ============ ⑤ 支付退款 + 对账汇总 ============
print("== 支付退款 + 对账汇总 ==")
st, r = call("/api/v1/erp/pay/orders", "POST", {"bizType": "ORDER", "totalAmount": "120", "actualAmount": "120", "orderContent": "T15支付-" + SUF, "payType": "MOCK"}, token=finance)
pay = r.get("data") or {}
pay_id = pay.get("order_id")
check("finance create pay order -> UNPAID", st == 200 and pay.get("order_status") == "UNPAID" and pay_id, r)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/actions/pay", "POST", {}, token=finance)
check("pay action -> PAID", st == 200 and (r.get("data") or {}).get("order_status") == "PAID", r)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/actions/refund", "POST", {}, token=finance)
check("refund action PAID -> REFUNDED", st == 200 and (r.get("data") or {}).get("order_status") == "REFUNDED", r)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/actions/refund", "POST", {}, token=finance)
check("refund again (REFUNDED) -> 400 invalid_status", st == 400, st)
st, r = call("/api/v1/erp/pay/orders", "POST", {"bizType": "ORDER", "totalAmount": "50", "actualAmount": "50", "orderContent": "T15支付未付-" + SUF, "payType": "MOCK"}, token=finance)
unpaid_id = (r.get("data") or {}).get("order_id")
st, r = call(f"/api/v1/erp/pay/orders/{unpaid_id}/actions/refund", "POST", {}, token=finance)
check("refund UNPAID -> 400 invalid_status", st == 400, st)
call(f"/api/v1/erp/pay/orders/{unpaid_id}", "DELETE", token=finance)
st, r = call("/api/v1/erp/pay/orders/summary", token=finance)
sdata = r.get("data") or {}
sitems = {x.get("status"): x for x in (sdata.get("items") or [])}
total = sdata.get("total") or {}
sum_cnt = sum(int(x.get("cnt") or 0) for x in (sdata.get("items") or []))
sum_amt = sum(float(x.get("actual_amount") or 0) for x in (sdata.get("items") or []))
check("pay summary 200: REFUNDED count>=1, items sum == totals", st == 200 and int((sitems.get("REFUNDED") or {}).get("cnt") or 0) >= 1 and sum_cnt == int(total.get("cnt") or 0) and near(sum_amt, total.get("actual_amount")), (sitems, total))
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/actions/refund", "POST", {}, token=keeper)
check("keeper refund -> 403", st == 403, st)
st, r = call("/api/v1/erp/pay/orders/summary", token=buyer)
check("buyer pay summary -> 403", st == 403, st)

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
