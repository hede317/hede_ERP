#!/usr/bin/env python3
"""hede_ERP Wave 1-4 生产完整版 + Wave 0 余项（部门/岗位/公告/OSS/租户）接口验证。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~013，已导入迁移数据）。
用法：python3 backend/tools/phase8_test.py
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


def stock_qty(mid, wid):
    _, r = call(f"/api/v1/erp/wm/stock?page=1&pageSize=100&warehouseId={wid}", token=admin)
    return round(sum(float(i.get("stock_quantity") or 0) for i in (r.get("data") or {}).get("items", []) if i.get("material_id") == mid), 6)


def tx_rows(code):
    _, r = call(f"/api/v1/erp/wm/stock-tx?page=1&pageSize=100&keyword={code}", token=admin)
    return [x for x in (r.get("data") or {}).get("items", []) if x.get("source_doc_code") == code]


admin = login("admin")
keeper = login("keeper")
buyer = login("buyer")
finance = login("finance")

# ---- 生产计划 ----
print("== 生产计划 ==")
st, r = call("/api/v1/erp/prd/plans", "POST", {"planName": "T8月度计划", "planType": "MONTHLY", "planDate": "2026-12-18", "priority": "1", "plannerName": "计划员", "totalQuantity": "100"}, token=keeper)
d = r.get("data") or {}
pid = d.get("plan_id")
check("prodplan create (keeper) PP no DRAFT", st == 200 and str(d.get("plan_no", "")).startswith("PP") and d.get("status") == "DRAFT", r)
st, r = call(f"/api/v1/erp/prd/plans/{pid}/actions/confirm", "POST", token=keeper)
check("prodplan confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
st, r = call(f"/api/v1/erp/prd/plans/{pid}/actions/release", "POST", token=keeper)
check("prodplan release -> RELEASED", st == 200 and (r.get("data") or {}).get("status") == "RELEASED", r)
st, r = call(f"/api/v1/erp/prd/plans/{pid}", "PUT", {"planName": "改"}, token=keeper)
check("prodplan update RELEASED rejected", st == 400, st)
st, r = call(f"/api/v1/erp/prd/plans/{pid}/actions/close", "POST", token=keeper)
check("prodplan close -> CLOSED", st == 200 and (r.get("data") or {}).get("status") == "CLOSED", r)
st, r = call("/api/v1/erp/prd/plans", "POST", {"planName": "T8取消计划"}, token=keeper)
p2 = (r.get("data") or {}).get("plan_id")
st, r = call(f"/api/v1/erp/prd/plans/{p2}/actions/cancel", "POST", token=keeper)
check("prodplan cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)
st, r = call("/api/v1/erp/prd/plans", "POST", {"planName": "T8删除计划"}, token=keeper)
p3 = (r.get("data") or {}).get("plan_id")
st, r = call(f"/api/v1/erp/prd/plans/{p3}", "DELETE", token=keeper)
st2, _ = call(f"/api/v1/erp/prd/plans/{p3}", "GET", token=keeper)
check("prodplan delete draft then get 404", st == 200 and st2 == 404, (st, st2))
st, r = call("/api/v1/erp/prd/plans", "POST", {"planName": ""}, token=keeper, lang="zh")
check("prodplan missing name rejected zh", st == 400 and "必填" in err(r), err(r))
st, r = call("/api/v1/erp/prd/plans", "POST", {"planName": "x"}, token=buyer)
check("buyer create prodplan 403", st == 403, st)
st, r = call("/api/v1/erp/prd/plans", token=buyer)
check("buyer read prodplans 403", st == 403, st)

# ---- 物料需求 ----
print("== 物料需求 ==")
st, r = call("/api/v1/erp/prd/mrps", "POST", {"planNo": "PP-1", "requirementDate": "2026-12-18", "plannerName": "计划员",
              "lines": [{"materialId": "1", "requiredQuantity": "10", "stockQuantity": "4", "shortageQuantity": "6"},
                        {"materialId": "2", "requiredQuantity": "5", "stockQuantity": "2", "shortageQuantity": "3"}]}, token=admin)
d = r.get("data") or {}
mrid = d.get("requirement_id")
check("mrp create MRP no with total 15", st == 200 and str(d.get("requirement_no", "")).startswith("MRP") and near(d.get("total_required_quantity"), 15) and len(d.get("lines") or []) == 2, r)
check("mrp line copies material code/name/unit", bool(d["lines"][0].get("material_name")) and bool(d["lines"][0].get("unit")), d.get("lines"))
st, r = call(f"/api/v1/erp/prd/mrps/{mrid}/actions/confirm", "POST", token=admin)
st, r = call(f"/api/v1/erp/prd/mrps/{mrid}/actions/issue", "POST", token=admin)
check("mrp confirm -> issue -> ISSUED", st == 200 and (r.get("data") or {}).get("status") == "ISSUED", r)
st, r = call(f"/api/v1/erp/prd/mrps/{mrid}/actions/close", "POST", token=admin)
check("mrp close -> CLOSED", st == 200 and (r.get("data") or {}).get("status") == "CLOSED", r)
st, r = call("/api/v1/erp/prd/mrps", "POST", {"planNo": "PP-2", "lines": []}, token=admin)
check("mrp without lines rejected", st == 400 and err(r), err(r))

# ---- 生产报工 ----
print("== 生产报工 ==")
st, r = call("/api/v1/erp/prd/work-reports", "POST", {"woNo": "T8-WO-1", "woName": "装配工单", "processName": "装配", "workerName": "张三", "reportDate": "2026-12-18", "reportedQty": "10", "goodQty": "9", "scrapQty": "1"}, token=keeper)
d = r.get("data") or {}
wrid = d.get("report_id")
check("workreport create WR no DRAFT", st == 200 and str(d.get("report_no", "")).startswith("WR") and d.get("report_status") == "DRAFT", r)
st, r = call(f"/api/v1/erp/prd/work-reports/{wrid}/actions/audit", "POST", token=keeper)
d = r.get("data") or {}
check("workreport audit -> AUDITED with audit_time", st == 200 and d.get("report_status") == "AUDITED" and bool(d.get("audit_time")), r)
st, r = call(f"/api/v1/erp/prd/work-reports/{wrid}/actions/audit", "POST", token=keeper)
check("workreport audit again rejected", st == 400, st)
st, r = call("/api/v1/erp/prd/work-reports", "POST", {"woNo": "x"}, token=keeper)
check("workreport missing reportedQty rejected", st == 400, st)

# ---- 生产领料 ----
print("== 生产领料（扣减库存 + PRD_ISSUE） ==")
s0 = stock_qty(1, 1)
st, r = call("/api/v1/erp/wm/prd-issues", "POST", {"woNo": "T8-WO-1", "warehouseId": "1", "issuerName": "李四", "issueDate": "2026-12-18",
              "lines": [{"materialId": "1", "quantity": "2", "unitPrice": "5"}]}, token=keeper)
d = r.get("data") or {}
pi_id = d.get("issue_id")
pi_code = d.get("issue_code") or ""
check("prdissue create PI no with total_qty 2", st == 200 and str(pi_code).startswith("PI") and d.get("status") == "DRAFT" and near(d.get("total_qty"), 2), r)
st, r = call(f"/api/v1/erp/wm/prd-issues/{pi_id}/actions/confirm", "POST", token=keeper)
check("prdissue confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
check("prdissue deducts stock by 2", abs(stock_qty(1, 1) - (s0 - 2)) < 1e-6, (s0, stock_qty(1, 1)))
txs = tx_rows(pi_code)
check("PRD_ISSUE tx written (flag -1, qty 2)", len(txs) == 1 and txs[0].get("tx_type") == "PRD_ISSUE" and txs[0].get("tx_flag") == -1 and near(txs[0].get("tx_quantity"), 2), txs)
st, r = call("/api/v1/erp/wm/prd-issues", "POST", {"warehouseId": "1", "lines": [{"materialId": "1", "quantity": "999999"}]}, token=keeper)
pi2 = (r.get("data") or {}).get("issue_id")
st, r = call(f"/api/v1/erp/wm/prd-issues/{pi2}/actions/confirm", "POST", token=keeper)
check("prdissue insufficient stock rejected", st == 400 and err(r), err(r))
st, r = call("/api/v1/erp/wm/prd-issues", "POST", {"warehouseId": "1", "lines": [{"materialId": "1", "quantity": "1"}]}, token=buyer)
check("buyer create prdissue 403", st == 403, st)

# ---- 生产退料 ----
print("== 生产退料（增加库存 + PRD_RETURN） ==")
s1 = stock_qty(1, 1)
st, r = call("/api/v1/erp/wm/prd-returns", "POST", {"warehouseId": "1", "sourceDoc": "T8-WO-1", "returnType": "PRODUCTION",
              "lines": [{"materialId": "1", "quantity": "3"}]}, token=keeper)
d = r.get("data") or {}
pr_id = d.get("return_id")
pr_code = d.get("return_no") or ""
check("prdreturn create RT no DRAFT with line", st == 200 and str(pr_code).startswith("RT") and d.get("status") == "DRAFT" and len(d.get("lines") or []) == 1 and bool(d["lines"][0].get("base_uom_name")), r)
check("prdreturn stock unchanged before confirm", abs(stock_qty(1, 1) - s1) < 1e-6)
st, r = call(f"/api/v1/erp/wm/prd-returns/{pr_id}/actions/confirm", "POST", token=keeper)
check("prdreturn confirm -> CONFIRMED, stock +3", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED" and abs(stock_qty(1, 1) - (s1 + 3)) < 1e-6, (st, stock_qty(1, 1)))
txs = tx_rows(pr_code)
check("PRD_RETURN tx written (flag +1, qty 3)", len(txs) == 1 and txs[0].get("tx_type") == "PRD_RETURN" and txs[0].get("tx_flag") == 1 and near(txs[0].get("tx_quantity"), 3), txs)
st, r = call(f"/api/v1/erp/wm/prd-returns/{pr_id}", "DELETE", token=keeper)
check("prdreturn delete confirmed rejected", st == 400, st)
st, r = call("/api/v1/erp/wm/prd-returns", "POST", {"warehouseId": "1", "lines": [{"materialId": "1", "quantity": "1"}]}, token=keeper)
pr2 = (r.get("data") or {}).get("return_id")
st, r = call(f"/api/v1/erp/wm/prd-returns/{pr2}", "DELETE", token=keeper)
check("prdreturn delete draft 200", st == 200, st)
st, r = call("/api/v1/erp/wm/prd-returns", "POST", {"warehouseId": "1", "lines": [{"materialId": "1", "quantity": "1"}]}, token=keeper)
pr3 = (r.get("data") or {}).get("return_id")
st, r = call(f"/api/v1/erp/wm/prd-returns/{pr3}/actions/cancel", "POST", token=keeper)
check("prdreturn cancel draft -> CANCELLED", st == 200 and (r.get("data") or {}).get("status") == "CANCELLED", r)

# ---- 委外 ----
print("== 委外加工 ==")
st, r = call("/api/v1/erp/prd/subcontracts", "POST", {"vendorId": "1", "materialId": "1", "plannedQty": "10", "unitPrice": "20", "woNo": "T8-WO-1"}, token=admin)
d = r.get("data") or {}
sub_id = d.get("subcontract_id")
check("subcontract create SUB no + vendor/material fill", st == 200 and str(d.get("subcontract_no", "")).startswith("SUB") and bool(d.get("vendor_name")) and bool(d.get("material_name")), r)
st, r = call(f"/api/v1/erp/prd/subcontracts/{sub_id}/actions/release", "POST", token=admin)
check("subcontract release -> RELEASED", st == 200 and (r.get("data") or {}).get("status") == "RELEASED", r)
st, r = call(f"/api/v1/erp/prd/subcontracts/{sub_id}/actions/start", "POST", token=admin)
check("subcontract start -> IN_PROGRESS with actual_start_date", st == 200 and (r.get("data") or {}).get("status") == "IN_PROGRESS" and bool((r.get("data") or {}).get("actual_start_date")), r)
st, r = call(f"/api/v1/erp/prd/subcontracts/{sub_id}/actions/complete", "POST", token=admin)
check("subcontract complete -> COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
st, r = call(f"/api/v1/erp/prd/subcontracts/{sub_id}/actions/cancel", "POST", token=admin)
check("subcontract cancel COMPLETED rejected", st == 400, st)

# ---- BOM ----
print("== BOM ==")
st, r = call("/api/v1/erp/prd/boms", "POST", {"bomName": "T8测试BOM", "parentMaterialId": "1", "bomVersion": "V1", "bomType": "PRODUCTION", "sourceType": "SELF",
              "lines": [{"childMaterialId": "2", "quantityPerParent": "3", "lossRate": "2", "sourceType": "SELF"}]}, token=admin)
d = r.get("data") or {}
bom_id = d.get("bom_id")
check("bom create with parent material name & child line", st == 200 and bool(d.get("material_name")) and len(d.get("lines") or []) == 1 and bool(d["lines"][0].get("material_name")) and near(d["lines"][0].get("quantity_per_parent"), 3), r)
st, r = call("/api/v1/erp/prd/boms", "POST", {"bomName": "T8缺源类型", "parentMaterialId": "1", "bomVersion": "V1", "bomType": "PRODUCTION"}, token=admin)
check("bom missing source_type rejected", st == 400, st)
st, r = call(f"/api/v1/erp/prd/boms/{bom_id}", "DELETE", token=admin)
st2, _ = call(f"/api/v1/erp/prd/boms/{bom_id}", "GET", token=admin)
check("bom delete then get 404", st == 200 and st2 == 404, (st, st2))

# ---- 系统：部门 / 岗位 / 公告 / OSS / 租户 ----
print("== Wave 0 余项：部门/岗位/公告/OSS/租户 ==")
st, r = call("/api/v1/system/depts", "POST", {"deptName": "T8测试部", "parentId": "0", "orderNum": "1", "phone": "010-1234", "deptCode": "T8D", "status": "0"}, token=admin)
d = r.get("data") or {}
did = d.get("dept_id")
check("dept create with code & order", st == 200 and d.get("dept_name") == "T8测试部" and d.get("dept_code") == "T8D", r)
st, r = call(f"/api/v1/system/depts/{did}", "PUT", {"deptName": "T8测试部改", "deptCode": "T8D", "status": "0"}, token=admin)
check("dept update 200", st == 200 and (r.get("data") or {}).get("dept_name") == "T8测试部改", err(r))
st, r = call(f"/api/v1/system/depts/{did}", "DELETE", token=admin)
check("dept delete 200", st == 200, st)
st, r = call("/api/v1/system/posts", "POST", {"postCode": "T8P", "postName": "T8质检员", "postSort": "2", "remark": "T8"}, token=admin)
d = r.get("data") or {}
po_id = d.get("post_id")
check("post create 200", st == 200 and d.get("post_name") == "T8质检员", r)
st, r = call(f"/api/v1/system/posts/{po_id}", "PUT", {"postName": "T8高级质检员"}, token=admin)
check("post update 200", st == 200 and (r.get("data") or {}).get("post_name") == "T8高级质检员", err(r))
st, r = call(f"/api/v1/system/posts/{po_id}", "DELETE", token=admin)
check("post delete 200", st == 200, st)
st, r = call("/api/v1/system/notices", "POST", {"noticeTitle": "T8公告", "noticeType": "1", "noticeContent": "中文内容ABC", "remark": "T8"}, token=admin)
d = r.get("data") or {}
nt_id = d.get("notice_id")
check("notice create keeps UTF-8 content", st == 200 and d.get("notice_content") == "中文内容ABC", r)
st, r = call(f"/api/v1/system/notices/{nt_id}", "PUT", {"noticeContent": "更新内容XYZ"}, token=admin)
check("notice update content", st == 200 and (r.get("data") or {}).get("notice_content") == "更新内容XYZ", err(r))
st, r = call(f"/api/v1/system/notices/{nt_id}", "DELETE", token=admin)
check("notice delete 200", st == 200, st)
st, r = call("/api/v1/system/oss-files", "POST", {"fileName": "2026/t8.png", "originalName": "t8.png", "fileSuffix": "png", "url": "/profile/t8.png", "service": "local"}, token=admin)
d = r.get("data") or {}
oss_id = d.get("oss_id")
check("oss record create 200", st == 200 and d.get("original_name") == "t8.png", r)
st, r = call(f"/api/v1/system/oss-files/{oss_id}", "DELETE", token=admin)
check("oss record delete 200", st == 200, st)
st, r = call("/api/v1/system/tenants", "POST", {"tenantId": "T8TEN", "companyName": "T8企业", "contactUserName": "王五", "contactPhone": "13800000000", "status": "0"}, token=admin)
d = r.get("data") or {}
tid = d.get("id")
check("tenant create with own tenant_id", st == 200 and d.get("tenant_id") == "T8TEN" and d.get("company_name") == "T8企业", r)
st, r = call(f"/api/v1/system/tenants/{tid}", "PUT", {"tenantId": "T8TEN", "companyName": "T8企业改"}, token=admin)
check("tenant update 200", st == 200 and (r.get("data") or {}).get("company_name") == "T8企业改", err(r))
st, r = call(f"/api/v1/system/tenants/{tid}", "DELETE", token=admin)
check("tenant delete 200", st == 200, st)
st, r = call("/api/v1/system/depts", token=finance)
check("non-admin finance reads depts 403", st == 403, st)

# ---- 菜单、权限、六语言 ----
print("== 菜单、权限与六语言 ==")
st, rk = call("/getRouters", token=keeper, lang="zh")
ktxt = json.dumps(rk.get("data"), ensure_ascii=False)
check("keeper routers include 生产计划/物料需求/生产报工/生产领料/生产退料/委外/BOM 管理", all(x in ktxt for x in ["生产计划", "物料需求", "生产报工", "生产领料", "生产退料", "委外加工", "BOM 管理"]), ktxt[:120])
st, rf = call("/getRouters", token=finance, lang="zh")
ftxt = json.dumps(rf.get("data"), ensure_ascii=False)
check("finance routers exclude 生产计划 & 部门管理", "生产计划" not in ftxt and "部门管理" not in ftxt, ftxt[:80])
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("admin routers 7 groups / 113 pages", st == 200 and len(data) == 7 and leaf == 113, (len(data), leaf))
atxt = json.dumps(data, ensure_ascii=False)
check("routers localized (Production Plans / Departments)", "Production Plans" in atxt and "Departments" in atxt and "BOM Management" in atxt, atxt[:100])
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column 293", ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") == 114 and ns.get("column", {}).get("keys") == 293, {k: v.get("keys") for k, v in ns.items()})

print(f"\nRESULT: {P} passed, {F} failed")
return_code = 0 if F == 0 else 1
sys.exit(return_code)
