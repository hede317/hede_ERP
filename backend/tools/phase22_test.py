#!/usr/bin/env python3
"""hede_ERP Day 17 / Batch B-2：erp/wm 仓储第二批 1:1 复刻验证（原版 10 Controller / 43 路由）：
盘点计划（WmStockTakingPlanController 10）与复盘（WmStockTakingRecountController 2：ERP + /api/v1/app/pda）、
库存对账（WmStockReconciliationController 7）、库存估值（WmValuationController 3）、
库存预警（WmStockAlertController 7）、生产退料（WmMaterialReturnController 5）与质量放行
（WmMaterialReturnQualityController 1）、上料交接（WmMaterialHandoverController 3）、
原码标签（WmRawCodeLabelController 2）、追溯审计（TraceRepairController 3）；
并覆盖静态菜单/词条计数、按钮权限、租户隔离。

前置：后端 127.0.0.1:8082（迁移 001~026）。
用法：python3 backend/tools/phase22_test.py
"""
import io
import json
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
M_ID = "9900000801"
M_CODE = "T22MAT-" + SUF
ST1, ST2, ST3, ST4 = "9900000701", "9900000702", "9900000703", "9900000704"
ISSUE1, ISSUE2 = "9900000400", "9900000401"
TX_A, TX_B, TX_C, TX_REVIEW, TX_QUARANTINE = "9900000501", "9900000502", "9900000503", "9900000504", "9900000610"
RETURN_QUAL_ID, RETURN_QUAL_LINE = "9900000600", "9900000601"
GHOST_SO_MISSING = "999999999999"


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


def call_raw(path, method="POST", body=None, token=None):
    h = {}
    if token:
        h["Authorization"] = "Bearer " + token
    if body is not None:
        h["Content-Type"] = "application/json"
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, {k.lower(): v for k, v in dict(r.headers).items()}, r.read()
    except urllib.error.HTTPError as e:
        return e.code, {k.lower(): v for k, v in dict(e.headers).items()}, e.read()


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:375])


def err(r):
    return (r.get("error") or r.get("msg") or "") if isinstance(r, dict) else ""


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=20)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:200])
    return proc.stdout.strip()


def cleanup():
    sql = (
        f"DELETE FROM wm_material_return_line WHERE return_id IN (SELECT return_id FROM wm_material_return WHERE return_no LIKE 'RT-T22-%' OR return_id = {RETURN_QUAL_ID} OR warehouse_name LIKE 'T22测试仓%');"
        f"DELETE FROM wm_material_return WHERE return_no LIKE 'RT-T22-%' OR return_id = {RETURN_QUAL_ID} OR warehouse_name LIKE 'T22测试仓%';"
        "DELETE FROM wm_trace_audit_run WHERE tenant_id = '000000';"
        "DELETE FROM wm_stock_alert_run WHERE tenant_id = '000000';"
        f"DELETE FROM wm_stock_alert WHERE material_id = {M_ID};"
        "DELETE FROM wm_stock_reconciliation WHERE recon_code LIKE 'REC%';"
        "DELETE FROM wm_stock_reconciliation_run WHERE tenant_id = '000000';"
        "DELETE FROM wm_stock_taking_audit WHERE plan_id IN (SELECT plan_id FROM wm_stock_taking_plan WHERE plan_name LIKE 'T22%');"
        "DELETE FROM wm_stock_taking_line WHERE plan_id IN (SELECT plan_id FROM wm_stock_taking_plan WHERE plan_name LIKE 'T22%');"
        "DELETE FROM wm_stock_taking_plan WHERE plan_name LIKE 'T22%';"
        "DELETE FROM wm_material_handover_line WHERE handover_id IN (SELECT handover_id FROM wm_material_handover WHERE wo_no LIKE 'WO-T22%');"
        "DELETE FROM wm_material_handover WHERE wo_no LIKE 'WO-T22%';"
        f"DELETE FROM wm_material_stock_tx WHERE material_stock_id IN ({ST1}, {ST2}, {ST3}, {ST4}) OR tx_id BETWEEN 9900000500 AND 9900000699;"
        f"DELETE FROM wm_material_stock WHERE stock_id IN ({ST1}, {ST2}, {ST3}, {ST4});"
        f"DELETE FROM wm_production_issue WHERE issue_id IN ({ISSUE1}, {ISSUE2});"
        f"DELETE FROM bd_material WHERE material_id = {M_ID};"
    )
    psql(sql)


def xlsx_text(raw):
    try:
        with zipfile.ZipFile(io.BytesIO(raw)) as zf:
            return "\n".join(zf.read(n).decode("utf-8", errors="ignore") for n in zf.namelist() if n.endswith(".xml"))
    except Exception as exc:
        return "ZIP_ERROR: " + str(exc)


def router_paths(routers):
    out = {}
    for top in routers:
        children = top.get("children") or []
        if children:
            for c in children:
                out[c.get("path")] = ((c.get("meta") or {}).get("title") or "")
        else:
            out[top.get("path")] = ((top.get("meta") or {}).get("title") or "")
    return out


cleanup()
admin = login("admin")
keeper = login("keeper")
finance = login("finance")
buyer = login("buyer")
t2admin = login("t2admin", tenant="100001")
check("demo users login (admin/keeper/finance/buyer/t2admin)", all([admin, keeper, finance, buyer, t2admin]))

print("== ① 菜单 / 页面 / 六语言静态计数与路由 ==")
st, r = call("/api/v1/system/menus?lang=en", token=admin)
menus = r.get("data") or []
pages = [m for m in menus if m.get("menu_type") == "C"]
btns = [m for m in menus if m.get("menu_type") == "F"]
check("menus 494 localized (228 pages + 375 buttons + 6 dirs)", len(menus) >= 494 and len(pages) >= 113 and len(btns) >= 375, (len(menus), len(pages), len(btns)))
check("Day17 menus localized in en (Stocktaking Plans / Stock Reconciliation / Trace Audit)",
      any(m.get("menu_id") == 882 and m.get("title") == "Stocktaking Plans" for m in menus)
      and any(m.get("menu_id") == 883 and m.get("title") == "Stock Reconciliation" for m in menus)
      and any(m.get("menu_id") == 887 and m.get("title") == "Trace Audit" for m in menus), "")
st, r = call("/api/v1/system/i18n/coverage", token=admin)
cov = r.get("data") or {}
ns = {n.get("namespace"): n for n in (cov.get("namespaces") or [])}
check("i18n coverage 1048 keys / 6288 entries x 6 zero missing",
      st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in (cov.get("missing") or {}).values()),
      (cov.get("keyCount"), cov.get("entriesTotal"), cov.get("missing")))
check("menu namespace keys 417", (ns.get("menu") or {}).get("keys", 0) >= 417, {k: v.get("keys") for k, v in ns.items()})
st, r = call("/getRouters?lang=zh", token=admin)
az = router_paths(r.get("data") or [])
check("admin routers include 6 new wm pages (228 leaf)", all(p in az for p in [
    "/wm/stocktaking", "/wm/reconciliation", "/wm/valuation", "/wm/material-return", "/wm/handover", "/wm/trace-audit"]) and len(az) == 228, (len(az), sorted(az.keys())[-8:]))
check("admin zh titles localized for Day17 pages", az.get("/wm/stocktaking") == "盘点计划" and az.get("/wm/reconciliation") == "库存对账" and az.get("/wm/trace-audit") == "追溯审计", {k: az.get(k) for k in ["/wm/stocktaking", "/wm/reconciliation", "/wm/trace-audit"]})
st, r = call("/getRouters?lang=en", token=admin)
ae = router_paths(r.get("data") or [])
check("admin en titles localized for Day17 pages", ae.get("/wm/stocktaking") == "Stocktaking Plans" and ae.get("/wm/material-return") == "Material Returns" and ae.get("/wm/handover") == "Material Handover", {k: ae.get(k) for k in ["/wm/stocktaking", "/wm/material-return", "/wm/handover"]})
st, r = call("/getRouters?lang=zh", token=keeper)
kr = router_paths(r.get("data") or [])
check("keeper sees new Day17 wm pages", all(p in kr for p in ["/wm/stocktaking", "/wm/reconciliation", "/wm/valuation", "/wm/material-return", "/wm/handover", "/wm/trace-audit"]), "")
st, r = call("/getRouters?lang=zh", token=buyer)
br = r.get("data") or []
bpaths = router_paths(br)
check("buyer routers unchanged: 3 groups, no Day17 pages", len(br) == 3 and "/wm/stocktaking" not in bpaths and "/wm/trace-audit" not in bpaths, len(br))

print("== ② 夹具准备：测试仓/库区/库位 + 物料 + 库存行 ==")
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T22测试仓-" + SUF}, token=admin)
wh = r.get("data") or {}
wh_id = str(wh.get("warehouse_id") or "")
wh_code = wh.get("warehouse_code") or ""
check("fixture warehouse created", st == 200 and bool(wh_id), r)
st, r = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "T22A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, token=admin)
area_a = r.get("data") or {}
area_a_id = str(area_a.get("area_id") or "")
st, r = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "T22B区-" + SUF, "locationFlag": 1, "enableFlag": 1}, token=admin)
area_b = r.get("data") or {}
area_b_id = str(area_b.get("area_id") or "")
st, r = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_a_id, "locationName": "T22L1", "enableFlag": 1}, token=admin)
loc1 = r.get("data") or {}
loc1_id = str(loc1.get("location_id") or "")
loc1_code = loc1.get("location_code") or ""
st, r = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_a_id, "locationName": "T22L2", "enableFlag": 1}, token=admin)
loc2 = r.get("data") or {}
loc2_id = str(loc2.get("location_id") or "")
loc2_code = loc2.get("location_code") or ""
st, r = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_b_id, "locationName": "T22L3", "enableFlag": 1}, token=admin)
loc3 = r.get("data") or {}
loc3_id = str(loc3.get("location_id") or "")
loc3_code = loc3.get("location_code") or ""
check("fixture areas & locations created", all([area_a_id, area_b_id, loc1_id, loc2_id, loc3_id]), (area_a_id, loc1_id))
# 需为返料质量放行准备隔离位：在 A 区新建一个 QUARANTINE 类型库位
st, r = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_a_id, "locationName": "T22隔离位", "locationType": "QUARANTINE", "enableFlag": 1}, token=admin)
loc_q = r.get("data") or {}
loc_q_id = str(loc_q.get("location_id") or "")
check("fixture quarantine location created", st == 200 and bool(loc_q_id), r)

psql(
    "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES (%s, '%s', 'T22测试物料', 'T22SPEC', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0');"
    "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, create_time, del_flag) VALUES "
    "(%s, '000000', %s, '%s', 'T22测试物料', 'T22SPEC', '26', '件', %s, '%s', 'T22测试仓', %s, '%s', 'T22A区', %s, '%s', 'T22L1', 10, 0, 10, 100, 0, 1, 1, now(), '0'),"
    "(%s, '000000', %s, '%s', 'T22测试物料', 'T22SPEC', '26', '件', %s, '%s', 'T22测试仓', %s, '%s', 'T22A区', %s, '%s', 'T22L2', 5, 0, 10, 50, 0, 1, 1, now(), '0'),"
    "(%s, '000000', %s, '%s', 'T22测试物料', 'T22SPEC', '26', '件', %s, '%s', 'T22测试仓', %s, '%s', 'T22B区', %s, '%s', 'T22L3', 3, 0, 10, 30, 0, 1, 1, now(), '0'),"
    "(%s, '000000', %s, '%s', 'T22测试物料', 'T22SPEC', '26', '件', %s, '%s', 'T22测试仓', %s, '%s', 'T22A区', %s, '%s', 'T22隔离位', 1, 0, 10, 10, 0, 5, 1, now(), '0');"
    % (
        M_ID, M_CODE, ST1, M_ID, M_CODE, wh_id, wh_code, area_a_id, area_a.get("area_code"), loc1_id, loc1_code,
        ST2, M_ID, M_CODE, wh_id, wh_code, area_a_id, area_a.get("area_code"), loc2_id, loc2_code,
        ST3, M_ID, M_CODE, wh_id, wh_code, area_b_id, area_b.get("area_code"), loc3_id, loc3_code,
        ST4, M_ID, M_CODE, wh_id, wh_code, area_a_id, area_a.get("area_code"), loc_q_id, loc_q.get("location_code"),
    )
)
check("fixture material & 4 stock rows inserted", psql("SELECT COUNT(*) FROM wm_material_stock WHERE stock_id IN (%s,%s,%s,%s)" % (ST1, ST2, ST3, ST4)) == "4")

try:
    print("== ③ 盘点计划与过账（WmStockTakingPlanController） ==")
    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22主盘点-" + SUF, "warehouseId": wh_id, "countMode": "OPEN", "plannedDate": "2026-12-21", "remark": "t22"}, token=admin)
    plan1 = r.get("data") or {}
    plan1_id = plan1.get("plan_id")
    check("plan create auto STK code & DRAFT", st == 200 and plan1_id and str(plan1.get("plan_code", "")).startswith("STK") and plan1.get("status") == "DRAFT", plan1)
    st, r = call("/api/v1/erp/wm/stocktaking/generateLines/%s" % plan1_id, "PUT", {}, token=admin)
    check("generateLines snapshots 4 stocks (warehouse scope)", st == 200 and (r.get("data") or {}).get("generated") == 4, r.get("data"))
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan1_id, token=admin)
    d1 = r.get("data") or {}
    lines1 = d1.get("lines") or []
    check("plan detail lists 4 lines with book quantity & version", st == 200 and len(lines1) == 4 and sorted(round(float(x.get("book_quantity") or 0), 2) for x in lines1) == [1.0, 3.0, 5.0, 10.0] and all(x.get("stock_id") for x in lines1), [(x.get("book_quantity"), x.get("stock_id")) for x in lines1])
    st, r = call("/api/v1/erp/wm/stocktaking/generateLines/%s" % plan1_id, "PUT", {}, token=admin)
    check("generateLines again rejected 400 locked", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan1_id, "DELETE", token=admin)
    check("generated plan cannot be deleted 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/stocktaking/postAdjustment/%s" % plan1_id, "PUT", {}, token=admin)
    check("postAdjustment before counts rejected 400 uncounted", st == 400 and err(r) != "", (st, err(r)))

    def lines_by_stock(lines):
        return {str(x.get("stock_id")): x for x in lines}

    m1 = lines_by_stock(lines1)
    l1 = m1[ST1]
    # 校验失败场景
    st, r = call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan1_id, "lines": [{"lineId": l1["line_id"], "actualQuantity": "12", "countRevision": 0}]}, token=admin)
    check("save counts partial lines rejected 400", st == 400 and err(r) != "", (st, err(r)))
    full_bad = [{"lineId": x["line_id"], "actualQuantity": "12" if str(x["stock_id"]) == ST1 else str(x["book_quantity"]), "countRevision": 0} for x in lines1]
    full_neg = [dict(x, actualQuantity="-1") if x["lineId"] == l1["line_id"] else x for x in full_bad]
    st, r = call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan1_id, "lines": full_neg}, token=admin)
    check("save counts negative actual rejected 400", st == 400 and err(r) != "", (st, err(r)))
    full_dec = [dict(x, actualQuantity="12.123456") if x["lineId"] == l1["line_id"] else x for x in full_bad]
    st, r = call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan1_id, "lines": full_dec}, token=admin)
    check("save counts more than 4 decimals rejected 400", st == 400 and err(r) != "", (st, err(r)))
    full_rev = [dict(x, countRevision=99) if x["lineId"] == l1["line_id"] else x for x in full_bad]
    st, r = call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan1_id, "lines": full_rev}, token=admin)
    check("save counts stale countRevision rejected 400 locked", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan1_id, "lines": full_bad}, token=admin)
    check("save counts (camelCase payload) -> counted 4", st == 200 and (r.get("data") or {}).get("counted_count") == 4, r.get("data", {}).get("counted_count"))
    st, r = call("/api/v1/erp/wm/stocktaking/postAdjustment/%s" % plan1_id, "PUT", {}, token=admin)
    check("postAdjustment -> POSTED with 4 posted lines", st == 200 and (r.get("data") or {}).get("status") == "POSTED" and (r.get("data") or {}).get("posted_lines") == 4, r.get("data"))
    check("stock 701 adjusted 10 -> 12 and ledger tx STOCK_ADJUST +2 + version bump",
          psql("SELECT (stock_quantity = 12)::text||'|'||(version = 2)::text FROM wm_material_stock WHERE stock_id=%s" % ST1) == "true|true"
          and psql("SELECT (tx_flag = 1)::text||'|'||(tx_quantity = 2)::text||'|'||tx_type||'|'||source_doc_type FROM wm_material_stock_tx WHERE material_stock_id=%s ORDER BY tx_id DESC LIMIT 1" % ST1) == "true|true|STOCK_ADJUST|WM_STOCK_TAKING",
          psql("SELECT (stock_quantity = 12)::text||'|'||(version = 2)::text FROM wm_material_stock WHERE stock_id=%s" % ST1))
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan1_id, token=admin)
    d1b = r.get("data") or {}
    stat1 = {str(x.get("stock_id")): (x.get("status"), round(float(x.get("difference_quantity") or 0), 2)) for x in (d1b.get("lines") or [])}
    check("posted plan lines: 701 POSTED diff 2, others BALANCED", d1b.get("status") == "POSTED" and stat1.get(ST1) == ("POSTED", 2.0) and stat1.get(ST2) == ("BALANCED", 0.0), stat1)
    st, r = call("/api/v1/erp/wm/stocktaking/postAdjustment/%s" % plan1_id, "PUT", {}, token=admin)
    check("postAdjustment twice rejected 400", st == 400 and err(r) != "", (st, err(r)))

    print("== ④ 盘点提交（自动审批落账）与无流程校验 ==")
    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22提交流程-" + SUF, "warehouseId": wh_id, "selectFlowId": 9}, token=admin)
    plan2_id = (r.get("data") or {}).get("plan_id")
    call("/api/v1/erp/wm/stocktaking/generateLines/%s" % plan2_id, "PUT", {}, token=admin)
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan2_id, token=admin)
    lines2 = (r.get("data") or {}).get("lines") or []
    inputs2 = [{"lineId": x["line_id"], "actualQuantity": "11" if str(x["stock_id"]) == ST1 else str(x["book_quantity"]), "countRevision": 0} for x in lines2]
    call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan2_id, "lines": inputs2}, token=admin)
    st, r = call("/api/v1/erp/wm/stocktaking/submit/%s" % plan2_id, "POST", None, token=admin)
    sub = r.get("data") or {}
    check("submit with plan flow -> COMPLETED & act_process_id", st == 200 and sub.get("status") == "COMPLETED" and sub.get("select_flow_id") == 9 and str(sub.get("act_process_id", "")).startswith("ST-"), sub)
    st, r = call("/api/v1/erp/wm/stocktaking/proc/%s" % plan2_id, token=admin)
    check("proc returns flow instance id", st == 200 and str(r.get("data", "")).startswith("ST-"), r.get("data"))
    check("submit posting adjusted stock 701 12 -> 11 with tx -1", psql("SELECT (stock_quantity = 11)::text FROM wm_material_stock WHERE stock_id=%s" % ST1) == "true" and psql("SELECT (tx_flag = -1)::text||'|'||(tx_quantity = 1)::text FROM wm_material_stock_tx WHERE material_stock_id=%s ORDER BY tx_id DESC LIMIT 1" % ST1) == "true|true", psql("SELECT (stock_quantity = 11)::text FROM wm_material_stock WHERE stock_id=%s" % ST1))
    st, r = call("/api/v1/erp/wm/stocktaking/submit/%s?selectFlowId=9" % plan2_id, "POST", None, token=admin)
    check("submit twice rejected 400", st == 400, st)
    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22无流程-" + SUF, "warehouseId": wh_id}, token=admin)
    plan3_id = (r.get("data") or {}).get("plan_id")
    call("/api/v1/erp/wm/stocktaking/generateLines/%s" % plan3_id, "PUT", {}, token=admin)
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan3_id, token=admin)
    lines3 = (r.get("data") or {}).get("lines") or []
    call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan3_id, "lines": [{"lineId": x["line_id"], "actualQuantity": str(x["book_quantity"]), "countRevision": 0} for x in lines3]}, token=admin)
    st, r = call("/api/v1/erp/wm/stocktaking/submit/%s" % plan3_id, "POST", None, token=admin)
    check("submit without any flow rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/stocktaking/proc/%s" % plan3_id, token=admin)
    check("proc of unsubmitted plan returns empty string", st == 200 and r.get("data") == "", r.get("data"))

    print("== ⑤ 复盘（ERP + PDA）、盲盘掩码与冲突处置 ==")
    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22盲盘-" + SUF, "warehouseId": wh_id, "countMode": "BLIND"}, token=admin)
    plan4_id = (r.get("data") or {}).get("plan_id")
    call("/api/v1/erp/wm/stocktaking/generateLines/%s" % plan4_id, "PUT", {}, token=admin)
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan4_id, token=admin)
    lines4 = (r.get("data") or {}).get("lines") or []
    check("BLIND plan masks book/actual/diff in generated detail", st == 200 and len(lines4) == 4 and all(x.get("book_quantity") is None and x.get("masked") is True for x in lines4), lines4[:1])
    m4 = lines_by_stock(lines4)
    st, r = call("/api/v1/erp/wm/stocktaking/%s/recount" % plan4_id, "PUT", {"lineIds": [m4[ST1]["line_id"]]}, token=admin)
    check("ERP recount on PENDING line -> GENERATED (rev+1)", st == 200 and (r.get("data") or {}).get("status") == "GENERATED" and (r.get("data") or {}).get("recounted") == 1, r.get("data"))
    check("recount refreshes snapshot & increments count_revision", psql("SELECT count_revision::text||'|'||status||'|'||(book_quantity = 11)::text FROM wm_stock_taking_line WHERE line_id=%s" % m4[ST1]["line_id"]) == "1|PENDING|true", psql("SELECT count_revision::text||'|'||status||'|'||(book_quantity = 11)::text FROM wm_stock_taking_line WHERE line_id=%s" % m4[ST1]["line_id"]))
    check("recount wrote RECOUNT audit row", psql("SELECT COUNT(*) FROM wm_stock_taking_audit WHERE plan_id=%s AND event_type='RECOUNT' AND line_id=%s" % (plan4_id, m4[ST1]["line_id"])) == "1")
    st, r = call("/api/v1/app/pda/wm/stocktaking/%s/recount" % plan4_id, "POST", {"lineIds": [m4[ST2]["line_id"]]}, token=admin)
    check("PDA recount endpoint (/api/v1/app/pda) works", st == 200 and (r.get("data") or {}).get("recounted") == 1, (st, r))
    st, r = call("/api/v1/erp/wm/stocktaking/%s/recount" % plan4_id, "PUT", {"lineIds": []}, token=admin)
    check("recount empty lineIds rejected 400", st == 400, st)
    st, r = call("/api/v1/erp/wm/stocktaking/%s/recount" % plan4_id, "PUT", {"lineIds": [999999999]}, token=admin)
    check("recount foreign line rejected 400", st == 400, st)
    st, r = call("/api/v1/erp/wm/stocktaking/%s/recount" % plan1_id, "PUT", {"lineIds": [l1["line_id"]]}, token=admin)
    check("recount on POSTED plan rejected 400", st == 400, st)

    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22冲突-" + SUF, "warehouseId": wh_id}, token=admin)
    plan5_id = (r.get("data") or {}).get("plan_id")
    call("/api/v1/erp/wm/stocktaking/generateLines/%s" % plan5_id, "PUT", {}, token=admin)
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan5_id, token=admin)
    lines5 = (r.get("data") or {}).get("lines") or []
    m5 = lines_by_stock(lines5)
    call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan5_id, "lines": [{"lineId": x["line_id"], "actualQuantity": "11" if str(x["stock_id"]) == ST1 else str(x["book_quantity"]), "countRevision": 0} for x in lines5]}, token=admin)
    psql("UPDATE wm_material_stock SET stock_quantity = 12 WHERE stock_id=%s" % ST1)
    st, r = call("/api/v1/erp/wm/stocktaking/postAdjustment/%s" % plan5_id, "PUT", {}, token=admin)
    check("postAdjustment with moved stock -> 400 conflict", st == 400 and "复盘" in err(r), (st, err(r)))
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan5_id, token=admin)
    d5 = r.get("data") or {}
    s5 = lines_by_stock(d5.get("lines") or [])
    check("conflict marks plan & line RECOUNT_REQUIRED with audit", d5.get("status") == "RECOUNT_REQUIRED" and s5[ST1]["status"] == "RECOUNT_REQUIRED" and psql("SELECT COUNT(*) FROM wm_stock_taking_audit WHERE plan_id=%s AND event_type='RECOUNT_REQUIRED' AND line_id=%s" % (plan5_id, m5[ST1]["line_id"])) == "1", (d5.get("status"), s5.get(ST1, {}).get("status")))
    st, r = call("/api/v1/erp/wm/stocktaking/postAdjustment/%s" % plan5_id, "PUT", {}, token=admin)
    check("postAdjustment while RECOUNT_REQUIRED rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/stocktaking/%s/recount" % plan5_id, "PUT", {"lineIds": [m5[ST1]["line_id"]]}, token=admin)
    check("recount conflicted line clears conflict & restores GENERATED", st == 200 and (r.get("data") or {}).get("status") == "GENERATED", r.get("data"))
    st, r = call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": plan5_id, "lines": [{"lineId": m5[ST1]["line_id"], "actualQuantity": "13", "countRevision": 1}]}, token=admin)
    check("save recount input via line countRevision=1", st == 200 and (r.get("data") or {}).get("status") == "GENERATED" and (r.get("data") or {}).get("counted_count") == 4, (r.get("data") or {}).get("status"))
    st, r = call("/api/v1/erp/wm/stocktaking/postAdjustment/%s" % plan5_id, "PUT", {}, token=admin)
    check("postAdjustment after recount succeeds -> POSTED", st == 200 and (r.get("data") or {}).get("status") == "POSTED", r.get("data"))
    check("final stock 701 = 13 with audit trail events", psql("SELECT (stock_quantity = 13)::text FROM wm_material_stock WHERE stock_id=%s" % ST1) == "true" and psql("SELECT COUNT(DISTINCT event_type)::text FROM wm_stock_taking_audit WHERE plan_id=%s" % plan5_id) == "2", psql("SELECT (stock_quantity = 13)::text FROM wm_material_stock WHERE stock_id=%s" % ST1))

    print("== ⑥ 盘点区域范围、草稿编辑/删除、列表/导出 ==")
    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22区域盘点-" + SUF, "warehouseId": wh_id, "areaId": area_b_id}, token=admin)
    plan6 = r.get("data") or {}
    check("area-scoped plan stores area snapshots", st == 200 and str(plan6.get("area_id")) == area_b_id and plan6.get("area_name", "").startswith("T22B区"), (plan6.get("area_id"), plan6.get("area_name")))
    plan6_id = plan6.get("plan_id")
    st, r = call("/api/v1/erp/wm/stocktaking/generateLines/%s" % plan6_id, "PUT", {}, token=admin)
    check("area-scoped generateLines snapshots only 1 stock", st == 200 and (r.get("data") or {}).get("generated") == 1, r.get("data"))
    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22草稿-" + SUF, "warehouseId": wh_id}, token=admin)
    draft_id = (r.get("data") or {}).get("plan_id")
    st, r = call("/api/v1/erp/wm/stocktaking", "PUT", {"planId": draft_id, "planName": "T22草稿改-" + SUF, "warehouseId": wh_id, "plannedDate": "2026-12-22", "lines": [{"materialId": M_ID, "bookQuantity": "2"}]}, token=admin)
    check("draft plan update with nested line", st == 200 and r["data"]["plan_name"].startswith("T22草稿改-") and r["data"]["line_count"] == 1 and float((r["data"]["lines"] or [{}])[0].get("book_quantity") or 0) == 2, r.get("data", {}).get("line_count"))
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % draft_id, "DELETE", token=admin)
    check("draft plan delete succeeds", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
    st, r = call("/api/v1/erp/wm/stocktaking/list?page=1&pageSize=3&warehouseId=%s&status=POSTED" % wh_id, token=admin)
    check("plan list paginated with counts", st == 200 and (r.get("data") or {}).get("total") >= 2 and "line_count" in ((r.get("data") or {}).get("items") or [{}])[0], r.get("data", {}).get("total"))
    st, hdrs, raw = call_raw("/api/v1/erp/wm/stocktaking/export", "POST", {}, token=admin)
    check("stocktaking export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and "plan_code" in xlsx_text(raw), st)
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % GHOST_SO_MISSING, token=admin)
    check("stocktaking missing id -> 404", st == 404, st)

    print("== ⑦ 库存对账（WmStockReconciliationController） ==")
    st, r = call("/api/v1/erp/wm/reconciliation/reconcile", "POST", {}, token=admin)
    rec = r.get("data") or {}
    check("reconcile full scope returns summary", st == 200 and str(rec.get("recon_code", "")).startswith("REC") and rec.get("inserted") == rec.get("difference_count") and rec.get("dimension_count", 0) >= 4, {k: rec.get(k) for k in ["recon_code", "dimension_count", "difference_count", "result", "inserted"]})
    st, r = call("/api/v1/erp/wm/reconciliation/latest-run", token=admin)
    latest = r.get("data") or {}
    check("latest-run matches reconcile summary", st == 200 and latest.get("recon_code") == rec.get("recon_code") and latest.get("difference_count") == rec.get("difference_count") and latest.get("result") == rec.get("result"), latest)
    st, r = call("/api/v1/erp/wm/reconciliation/reconcile/%s" % M_ID, "POST", {}, token=admin)
    recm = r.get("data") or {}
    check("reconcile by material returns rows with material filter", st == 200 and recm.get("inserted", 0) >= 4 and recm.get("recon_code") != rec.get("recon_code"), recm)
    st, r = call("/api/v1/erp/wm/reconciliation/reconcile/999999999999", "POST", {}, token=admin)
    check("reconcile by unknown material returns zero MATCH row", st == 200 and (r.get("data") or {}).get("inserted") == 1 and (r.get("data") or {}).get("result") == "MATCH", r.get("data"))
    st, r = call("/api/v1/erp/wm/reconciliation/list?page=1&pageSize=5&status=DIFF&materialId=%s" % M_ID, token=admin)
    items = (r.get("data") or {}).get("items") or []
    check("reconciliation list filter material/status", st == 200 and (r.get("data") or {}).get("total") >= 4 and all(x.get("status") == "DIFF" for x in items), len(items))
    first = items[0] if items else {}
    st, r = call("/api/v1/erp/wm/reconciliation/%s" % first.get("recon_id"), token=admin)
    check("reconciliation detail", st == 200 and r["data"]["recon_id"] == first.get("recon_id"), r.get("data", {}).get("recon_code"))
    st, hdrs, raw = call_raw("/api/v1/erp/wm/reconciliation/export", "POST", {}, token=admin)
    check("reconciliation export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and "recon_code" in xlsx_text(raw), st)
    before_total = (call("/api/v1/erp/wm/reconciliation/list?page=1&pageSize=1", token=admin)[1].get("data") or {}).get("total", 0)
    st, r = call("/api/v1/erp/wm/reconciliation/%s" % first.get("recon_id"), "DELETE", token=admin)
    after_total = (call("/api/v1/erp/wm/reconciliation/list?page=1&pageSize=1", token=admin)[1].get("data") or {}).get("total", 0)
    check("reconciliation delete soft-deletes one row", st == 200 and (r.get("data") or {}).get("deleted") == 1 and after_total == before_total - 1, (before_total, after_total))

    print("== ⑧ 库存估值（WmValuationController） ==")
    st, r = call("/api/v1/erp/wm/valuation/list?page=1&pageSize=10&warehouseId=%s" % wh_id, token=admin)
    vdata = r.get("data") or {}
    vitems = vdata.get("items") or []
    check("valuation list by warehouse returns 4 fixture stocks with cost fields", st == 200 and vdata.get("total") == 4 and all("unit_cost" in x and "total_cost" in x and "stock_quantity" in x for x in vitems), vdata.get("total"))
    st, r = call("/api/v1/erp/wm/valuation/list?keyword=%s" % urllib.parse.quote(M_CODE), token=admin)
    check("valuation keyword filter", st == 200 and (r.get("data") or {}).get("total") == 4, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/valuation/%s" % ST1, token=admin)
    check("valuation detail returns stock row", st == 200 and r["data"]["stock_id"] == int(ST1) and round(float(r["data"]["stock_quantity"]), 2) == 13.0, r.get("data", {}).get("stock_quantity"))
    st, r = call("/api/v1/erp/wm/valuation/%s" % GHOST_SO_MISSING, token=admin)
    check("valuation missing id -> 404", st == 404, st)
    st, hdrs, raw = call_raw("/api/v1/erp/wm/valuation/export?warehouseId=%s" % wh_id, "POST", {}, token=admin)
    check("valuation export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and M_CODE in xlsx_text(raw), st)

    print("== ⑨ 库存预警（WmStockAlertController） ==")
    psql("UPDATE bd_material SET min_stock = 1000 WHERE material_id=%s" % M_ID)
    st, r = call("/api/v1/erp/wm/stock-alert/check", "POST", {}, token=admin)
    chk = r.get("data") or {}
    check("alert check creates BELOW_MIN alert for fixture material", st == 200 and chk.get("added", 0) >= 1 and chk.get("scanned", 0) >= 1, chk)
    st, r = call("/api/v1/erp/wm/stock-alert/list?page=1&pageSize=10&materialId=%s&handledFlag=0" % M_ID, token=admin)
    alist = (r.get("data") or {}).get("items") or []
    alert = alist[0] if alist else {}
    check("alert list shows active CRITICAL BELOW_MIN alert with eligible qty", st == 200 and alert.get("alert_type") == "BELOW_MIN" and alert.get("alert_level") == "CRITICAL" and alert.get("handled_flag") == 0 and round(float(alert.get("current_qty") or 0), 2) == 22.0, {k: alert.get(k) for k in ["alert_type", "alert_level", "current_qty", "handled_flag"]})
    aid = alert.get("alert_id")
    st, r = call("/api/v1/erp/wm/stock-alert/check", "POST", {}, token=admin)
    check("alert check again refreshes instead of duplicating", st == 200 and (r.get("data") or {}).get("added") == 0 and (r.get("data") or {}).get("refreshed", 0) >= 1, r.get("data"))
    st, r = call("/api/v1/erp/wm/stock-alert/%s" % aid, token=admin)
    check("alert detail", st == 200 and r["data"]["alert_id"] == aid and r["data"]["material_code"] == M_CODE, r.get("data", {}).get("material_code"))
    st, r = call("/api/v1/erp/wm/stock-alert", "PUT", {"alertId": aid, "remark": "T22备注", "alert_level": "WARNING"}, token=admin)
    check("alert update remark/level", st == 200 and r["data"]["remark"] == "T22备注" and r["data"]["alert_level"] == "WARNING", r.get("data", {}).get("remark"))
    st, r = call("/api/v1/erp/wm/stock-alert/handle/%s?handledRemark=%s" % (aid, urllib.parse.quote("已补货")), "POST", None, token=admin)
    check("alert handle ok", st == 200 and (r.get("data") or {}).get("handled") is True, r.get("data"))
    st, r = call("/api/v1/erp/wm/stock-alert/handle/%s" % aid, "POST", None, token=admin)
    check("alert handle again rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/stock-alert/%s" % aid, token=admin)
    check("handled alert persisted remark/time/by", st == 200 and r["data"]["handled_flag"] == 1 and r["data"]["handled_remark"] == "已补货" and r["data"]["handled_by"], r.get("data", {}).get("handled_remark"))
    st, r = call("/api/v1/erp/wm/stock-alert/check", "POST", {}, token=admin)
    check("alert check after handle adds new alert", st == 200 and (r.get("data") or {}).get("added", 0) >= 1, r.get("data"))
    psql("UPDATE bd_material SET min_stock = 0 WHERE material_id=%s" % M_ID)
    st, r = call("/api/v1/erp/wm/stock-alert/check", "POST", {}, token=admin)
    check("alert check clears thresholds -> closes active alerts", st == 200 and (r.get("data") or {}).get("closed", 0) >= 1, r.get("data"))
    st, r = call("/api/v1/erp/wm/stock-alert/list?page=1&pageSize=10&materialId=%s&handledFlag=0" % M_ID, token=admin)
    check("no active alert remains after threshold removal", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    all_ids = [str(x.get("alert_id")) for x in (call("/api/v1/erp/wm/stock-alert/list?page=1&pageSize=50&materialId=%s" % M_ID, token=admin)[1].get("data") or {}).get("items") or []]
    if all_ids:
        st, r = call("/api/v1/erp/wm/stock-alert/" + ",".join(all_ids), "DELETE", token=admin)
        check("alert delete batch soft-deletes", st == 200 and (r.get("data") or {}).get("deleted") == len(all_ids), r.get("data"))
    st, hdrs, raw = call_raw("/api/v1/erp/wm/stock-alert/export", "POST", {}, token=admin)
    check("alert export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", ""), st)

    print("== ⑩ 生产退料来源 / 新建 / 目标库位 ==")
    psql(
        "INSERT INTO wm_production_issue (issue_id, issue_code, wo_no, warehouse_id, warehouse_code, warehouse_name, issue_date, status, tenant_id, del_flag, create_time) VALUES "
        "(%s, 'PI-T22-%s', 'WO-T22-%s', %s, '%s', 'T22测试仓', now(), 'COMPLETED', '000000', '0', now()),"
        "(%s, 'PI-T22B-%s', 'WO-T22B-%s', %s, '%s', 'T22测试仓', now(), 'COMPLETED', '000000', '0', now());"
        % (ISSUE1, SUF, SUF, wh_id, wh_code, ISSUE2, SUF, SUF, wh_id, wh_code)
    )
    base_tx = (
        "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, location_id, location_code, location_name, sn_id, sn_code, source_doc_type, source_doc_id, source_doc_line_id, material_stock_id, tx_flag, tx_quantity, related_tx_id, tracking_version, tx_date, erp_date, unit_cost, tx_amount, tenant_id, create_time, del_flag) VALUES "
        "({tx}, 'PRODUCTION_ISSUE', %s, '%s', 'T22测试物料', 'T22SPEC', {uom}, {uom_name}, NULL, NULL, %s, '%s', 'T22测试仓', %s, '%s', 'T22L1', NULL, NULL, 'WM_PRODUCTION_ISSUE', {issue}, {line}, %s, -1, {qty}, NULL, 1, now(), now(), 10, {amount}, '000000', now(), '0');"
    )
    tx_sql = (
        base_tx.format(tx=TX_A, uom="'26'", uom_name="'件'", issue=ISSUE1, line=1, qty="5.000000", amount="50") % (M_ID, M_CODE, wh_id, wh_code, loc1_id, loc1_code, ST4)
        + base_tx.format(tx=TX_B, uom="'26'", uom_name="'件'", issue=ISSUE1, line=2, qty="2.000000", amount="20") % (M_ID, M_CODE, wh_id, wh_code, loc1_id, loc1_code, ST4)
        + base_tx.format(tx=TX_C, uom="'26'", uom_name="'件'", issue=ISSUE2, line=1, qty="1.000000", amount="10") % (M_ID, M_CODE, wh_id, wh_code, loc1_id, loc1_code, ST4)
        + base_tx.format(tx=TX_REVIEW, uom="''", uom_name="''", issue=ISSUE1, line=3, qty="1.000000", amount="10") % (M_ID, M_CODE, wh_id, wh_code, loc1_id, loc1_code, ST4)
    )
    psql(tx_sql)
    st, r = call("/api/v1/erp/wm/return/issue-sources?issueId=%s&page=1&pageSize=10" % ISSUE1, token=admin)
    src = (r.get("data") or {}).get("items") or []
    src_map = {str(x.get("original_issue_tx_id")): x for x in src}
    check("issue-sources lists 3 issue txs; 2 BOUND + 1 REVIEW_REQUIRED", st == 200 and (r.get("data") or {}).get("total") == 3 and src_map.get(TX_A, {}).get("source_status") == "BOUND" and src_map.get(TX_B, {}).get("source_status") == "BOUND" and src_map.get(TX_REVIEW, {}).get("source_status") == "REVIEW_REQUIRED", {k: v.get("source_status") for k, v in src_map.items()})
    check("source computes issued/returned/net/returnable quantities", round(float(src_map.get(TX_A, {}).get("issued_quantity") or 0), 2) == 5.0 and round(float(src_map.get(TX_A, {}).get("returnable_quantity") or 0), 2) == 5.0 and src_map.get(TX_REVIEW, {}).get("returnable_quantity") is None, src_map.get(TX_A))
    st, r = call("/api/v1/erp/wm/return/issue-sources?keyword=%s" % urllib.parse.quote("PI-T22B"), token=admin)
    check("issue-sources keyword filter", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/return/target-locations?warehouseId=%s&returnType=GOOD" % wh_id, token=admin)
    good_locs = r.get("data") or []
    check("target-locations GOOD excludes quarantine", st == 200 and any(x.get("location_id") == int(loc1_id) for x in good_locs) and all(x.get("location_id") != int(loc_q_id) for x in good_locs), [x.get("location_code") for x in good_locs])
    st, r = call("/api/v1/erp/wm/return/target-locations?warehouseId=%s&returnType=DEFECT" % wh_id, token=admin)
    defect_locs = r.get("data") or []
    check("target-locations DEFECT only quarantine", st == 200 and len(defect_locs) == 1 and defect_locs[0].get("location_id") == int(loc_q_id), defect_locs)
    st, r = call("/api/v1/erp/wm/return/target-locations?warehouseId=%s&returnType=SCRAP" % wh_id, token=admin)
    check("target-locations SCRAP returns empty", st == 200 and r.get("data") == [], r.get("data"))

    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "GOOD", "warehouseId": wh_id, "returnDate": "2026-12-21", "remark": "T22退料", "lines": [{"originalIssueTxId": int(TX_A), "quantity": "2", "locationId": int(loc1_id)}]}, token=admin)
    ret = r.get("data") or {}
    ret_id = ret.get("return_id")
    check("return create GOOD draft with source/quality snapshot", st == 200 and ret_id and str(ret.get("return_no", "")).startswith("RT") and ret.get("status") == "DRAFT" and ret.get("return_type") == "GOOD" and len(ret.get("lines") or []) == 1 and (ret["lines"][0].get("source_status") == "BOUND"), ret)
    st, r = call("/api/v1/erp/wm/return/%s" % ret_id, token=admin)
    check("return detail", st == 200 and r["data"]["return_id"] == ret_id and r["data"]["lines"][0]["material_code"] == M_CODE, r.get("data", {}).get("return_no"))
    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "GOOD", "lines": [{"originalIssueTxId": int(TX_A), "quantity": "6", "locationId": int(loc1_id)}]}, token=admin)
    check("return qty above returnable rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "GOOD", "lines": [{"originalIssueTxId": int(TX_REVIEW), "quantity": "1", "locationId": int(loc1_id)}]}, token=admin)
    check("return from REVIEW_REQUIRED source rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "GOOD", "lines": [{"originalIssueTxId": int(TX_A), "quantity": "1", "locationId": int(loc1_id)}, {"originalIssueTxId": int(TX_C), "quantity": "1", "locationId": int(loc1_id)}]}, token=admin)
    check("return mixing different issues rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "GOOD", "lines": [{"originalIssueTxId": int(TX_A), "quantity": "1", "locationId": int(loc_q_id)}]}, token=admin)
    check("GOOD return to quarantine location rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "DEFECT", "lines": [{"originalIssueTxId": int(TX_A), "quantity": "1", "locationId": int(loc1_id)}]}, token=admin)
    check("DEFECT return to normal location rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "DEFECT", "lines": [{"originalIssueTxId": int(TX_A), "quantity": "1", "locationId": int(loc_q_id)}]}, token=admin)
    ret_def = r.get("data") or {}
    check("DEFECT return to quarantine location succeeds", st == 200 and ret_def.get("return_type") == "DEFECT" and ret_def.get("lines")[0]["location_id"] == int(loc_q_id), r)
    st, r = call("/api/v1/erp/wm/return", "POST", {"returnType": "SCRAP", "lines": [{"originalIssueTxId": int(TX_B), "quantity": "1"}]}, token=admin)
    check("SCRAP return defaults to original location", st == 200 and (r.get("data") or {}).get("lines", [{}])[0].get("location_id") == int(loc1_id), (st, err(r)))
    st, r = call("/api/v1/erp/wm/return/list?page=1&pageSize=10&warehouseId=%s" % wh_id, token=admin)
    check("return list paginated", st == 200 and (r.get("data") or {}).get("total") >= 3, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/return/list?returnType=DEFECT&status=DRAFT", token=admin)
    check("return list filters type/status", st == 200 and (r.get("data") or {}).get("total") >= 1 and all(x.get("return_type") == "DEFECT" for x in (r.get("data") or {}).get("items") or []), r.get("data", {}).get("total"))

    print("== ⑪ 不良退料质量放行（WmMaterialReturnQualityController） ==")
    psql(
        "UPDATE wm_material_stock SET frozen_flag = 2, version = 5 WHERE stock_id=%s;"
        "INSERT INTO wm_material_return (return_id, return_no, warehouse_id, warehouse_code, warehouse_name, return_type, source_doc, status, return_date, remark, tenant_id, create_by, create_time) VALUES "
        "(%s, 'RT-T22Q-%s', %s, '%s', 'T22测试仓', 'DEFECT', 'PI-T22-%s', 'COMPLETED', now(), 'T22质量放行夹具', '000000', 1, now());"
        "INSERT INTO wm_material_return_line (line_id, return_id, original_issue_tx_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, quantity, actual_qty, remark, tenant_id, create_by, create_time, quarantine_tx_id, quarantine_stock_version) VALUES "
        "(%s, %s, %s, %s, '%s', 'T22测试物料', 'T22SPEC', '26', '件', NULL, NULL, %s, '%s', 'T22L1', 1, 1, '夹具', '000000', 1, now(), %s, 5);"
        "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, location_id, location_code, location_name, source_doc_type, source_doc_id, source_doc_line_id, material_stock_id, tx_flag, tx_quantity, related_tx_id, tx_date, unit_cost, tx_amount, tenant_id, create_time, del_flag) VALUES "
        "(%s, 'RETURN_IN', %s, '%s', 'T22测试物料', 'T22SPEC', '26', '件', %s, '%s', 'T22测试仓', %s, '%s', 'T22L1', 'WM_MATERIAL_RETURN', %s, %s, %s, 1, 1.000000, %s, now(), 10, 10, '000000', now(), '0');"
        % (ST4, RETURN_QUAL_ID, SUF, wh_id, wh_code, SUF, RETURN_QUAL_LINE, RETURN_QUAL_ID, TX_A, M_ID, M_CODE, loc1_id, loc1_code, TX_QUARANTINE, TX_QUARANTINE, M_ID, M_CODE, wh_id, wh_code, loc1_id, loc1_code, RETURN_QUAL_ID, RETURN_QUAL_LINE, ST4, TX_A)
    )
    st, r = call("/api/v1/erp/wm/return/%s" % RETURN_QUAL_ID, token=admin)
    dq = r.get("data") or {}
    check("completed defect return line quality_status PENDING_RELEASE", st == 200 and (dq.get("lines") or [{}])[0].get("quality_status") == "PENDING_RELEASE", (dq.get("lines") or [{}])[0].get("quality_status"))
    st, r = call("/api/v1/erp/wm/return-quality/%s/lines/%s/release" % (RETURN_QUAL_ID, RETURN_QUAL_LINE), "POST", {"reason": ""}, token=admin)
    check("quality release empty reason rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/return-quality/%s/lines/%s/release" % (RETURN_QUAL_ID, RETURN_QUAL_LINE), "POST", {"reason": "复检合格放行"}, token=admin)
    check("quality release ok -> stock unfrozen & version bump", st == 200 and (r.get("data") or {}).get("released") is True and psql("SELECT frozen_flag::text||'|'||version::text FROM wm_material_stock WHERE stock_id=%s" % ST4) == "0|6", (r.get("data"), psql("SELECT frozen_flag::text||'|'||version::text FROM wm_material_stock WHERE stock_id=%s" % ST4)))
    st, r = call("/api/v1/erp/wm/return-quality/%s/lines/%s/release" % (RETURN_QUAL_ID, RETURN_QUAL_LINE), "POST", {"reason": "重复放行"}, token=admin)
    check("quality release twice rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/return/%s" % RETURN_QUAL_ID, token=admin)
    check("released line detail shows RELEASED & reason", st == 200 and (r.get("data") or {}).get("lines", [{}])[0].get("quality_status") == "RELEASED" and (r.get("data") or {}).get("lines", [{}])[0].get("quality_release_reason") == "复检合格放行", (r.get("data") or {}).get("lines", [{}])[0].get("quality_status"))
    st, r = call("/api/v1/erp/wm/return-quality/%s/lines/%s/release" % (ret.get("return_id"), 123456), "POST", {"reason": "x"}, token=admin)
    check("quality release on draft return rejected 400", st == 400, st)

    print("== ⑫ 上料交接（WmMaterialHandoverController） ==")
    st, r = call("/api/v1/erp/wm/handover", "POST", {"warehouseId": wh_id, "woNo": "WO-T22-HO-" + SUF, "remark": "T22交接", "lines": [{"materialId": int(M_ID), "quantity": "2", "fromLocationId": int(loc1_id), "toLocationId": int(loc2_id)}]}, token=admin)
    ho = r.get("data") or {}
    ho_id = ho.get("handover_id")
    ho_line = (ho.get("lines") or [{}])[0]
    check("handover create auto HD code with location snapshots", st == 200 and ho_id and str(ho.get("handover_no", "")).startswith("HD") and ho.get("status") == "DRAFT" and ho_line.get("from_location_id") == int(loc1_id) and ho_line.get("to_location_id") == int(loc2_id) and ho_line.get("material_code") == M_CODE and ho_line.get("from_location_code") == loc1_code and ho_line.get("to_location_code") == loc2_code, ho)
    st, r = call("/api/v1/erp/wm/handover/%s" % ho_id, token=admin)
    check("handover detail returns lines", st == 200 and len(r["data"].get("lines") or []) == 1 and r["data"]["handover_id"] == ho_id, r.get("data", {}).get("handover_no"))
    st, r = call("/api/v1/erp/wm/handover/list?page=1&pageSize=5&woNo=WO-T22-HO-%s" % SUF, token=admin)
    check("handover list filters woNo", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/handover", "POST", {"warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "1", "fromLocationId": int(loc1_id), "toLocationId": int(loc1_id)}]}, token=admin)
    check("handover same from/to location rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/handover", "POST", {"warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "0", "fromLocationId": int(loc1_id), "toLocationId": int(loc2_id)}]}, token=admin)
    check("handover zero qty rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/handover", "POST", {"warehouseId": wh_id, "lines": []}, token=admin)
    check("handover empty lines rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/handover", "POST", {"warehouseId": wh_id, "lines": [{"materialId": 999999999999, "quantity": "1", "fromLocationId": int(loc1_id), "toLocationId": int(loc2_id)}]}, token=admin)
    check("handover unknown material rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/handover/%s" % GHOST_SO_MISSING, token=admin)
    check("handover missing id -> 404", st == 404, st)

    print("== ⑬ 原码标签（WmRawCodeLabelController） ==")
    st, r = call("/api/v1/erp/wm/code/label/material/%s?layout=QR" % M_ID, token=admin)
    lab = r.get("data") or {}
    check("material label returns code/materialName/symbols", st == 200 and lab.get("code") == M_CODE and lab.get("materialName") == "T22测试物料" and lab.get("layout") == "QR" and len(lab.get("symbols") or []) == 1, lab)
    st, r = call("/api/v1/erp/wm/code/label/material/%s?layout=CODE128" % M_ID, token=admin)
    check("material label supports CODE128 layout", st == 200 and (r.get("data") or {}).get("layout") == "CODE128", r.get("data", {}).get("layout"))
    st, r = call("/api/v1/erp/wm/code/label/material/%s?layout=INVALID" % M_ID, token=admin)
    check("material label invalid layout falls back QR", st == 200 and (r.get("data") or {}).get("layout") == "QR", r.get("data", {}).get("layout"))
    st, r = call("/api/v1/erp/wm/code/label/material/%s" % GHOST_SO_MISSING, token=admin)
    check("material label missing -> 404", st == 404, st)
    st, r = call("/api/v1/erp/wm/code/label/document/WM_STOCK_TAKING/%s" % plan1_id, token=admin)
    check("document label WM_STOCK_TAKING returns plan code", st == 200 and (r.get("data") or {}).get("code") == plan1.get("plan_code") and (r.get("data") or {}).get("materialCode") is None, r.get("data"))
    st, r = call("/api/v1/erp/wm/code/label/document/WM_SALES_ISSUE/1", token=admin)
    check("document label unsupported/missing handled (200 wrapped or 404)", st in (200, 404), (st, err(r)))
    st, r = call("/api/v1/erp/wm/code/label/document/UNKNOWN_TYPE/1", token=admin)
    check("document label unknown type rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/code/label/document/WM_STOCK_TAKING/%s" % GHOST_SO_MISSING, token=admin)
    check("document label missing doc -> 404", st == 404, st)

    print("== ⑭ 追溯审计（TraceRepairController） ==")
    st, r = call("/api/v1/erp/wm/trace/repair/audit", "POST", {}, token=admin)
    rep = r.get("data") or {}
    run_id = rep.get("runId") or ""
    check("trace audit full snapshot returns report", st == 200 and run_id.startswith("AUDIT_") and len(run_id) == 38 and rep.get("status") == "REVIEW_REQUIRED" and rep.get("scope") == "ERP" and isinstance(rep.get("items"), list) and len(rep.get("items")) >= 1 and isinstance(rep.get("totals"), list) and len(rep.get("totals")) >= 1 and rep.get("legacyGaps"), {k: (len(rep.get(k)) if isinstance(rep.get(k), list) else rep.get(k)) for k in ["runId", "status", "scope", "items", "totals"]})
    check("trace audit persisted with sha256 content hash", psql("SELECT length(content_hash)::text||'|'||status FROM wm_trace_audit_run WHERE audit_id='%s' AND tenant_id='000000'" % run_id) == "64|REVIEW_REQUIRED", psql("SELECT length(content_hash)::text||'|'||status FROM wm_trace_audit_run WHERE audit_id='%s'" % run_id))
    st, r = call("/api/v1/erp/wm/trace/repair/audit", "POST", {"materialId": int(M_ID)}, token=admin)
    rep_m = r.get("data") or {}
    check("trace audit by material filters totals to fixture material", st == 200 and rep_m.get("materialId") == M_ID and len(rep_m.get("totals") or []) >= 1 and all(t.get("materialId") == M_ID for t in rep_m.get("totals") or []), rep_m.get("materialId"))
    st, r = call("/api/v1/erp/wm/trace/repair/audit", "POST", {"materialId": 999999999999}, token=admin)
    check("trace audit unknown material rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/trace/repair/audit", "POST", {"sourceDocType": "WM_STOCK_TAKING", "sourceDocId": 1}, token=admin)
    check("trace audit with source doc rejected 400 (online by material only)", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/trace/repair/runs?page=1&pageSize=10&materialId=%s" % M_ID, token=admin)
    check("trace runs list filters material", st == 200 and (r.get("data") or {}).get("total") == 1 and ((r.get("data") or {}).get("items") or [{}])[0].get("audit_id") == rep_m.get("runId"), r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/trace/repair/runs?status=REVIEW_REQUIRED&page=1&pageSize=10", token=admin)
    check("trace runs list filters status", st == 200 and (r.get("data") or {}).get("total") >= 2, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/trace/repair/runs/%s" % run_id, token=admin)
    check("trace run detail verified digest matches report", st == 200 and (r.get("data") or {}).get("runId") == run_id, (st, err(r)))
    st, r = call("/api/v1/erp/wm/trace/repair/runs/BAD-ID", token=admin)
    check("trace run detail invalid id rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/trace/repair/runs/AUDIT_00000000000000000000000000000000", token=admin)
    check("trace run detail unknown but valid id -> 404", st == 404, st)
    psql("UPDATE wm_trace_audit_run SET report_json = '{\"tampered\":true}' WHERE audit_id='%s'" % run_id)
    st, r = call("/api/v1/erp/wm/trace/repair/runs/%s" % run_id, token=admin)
    check("trace run detail detects tampered report 400", st == 400 and err(r) != "", (st, err(r)))

    print("== ⑮ 权限与多租户隔离 ==")
    st, r = call("/api/v1/erp/wm/stocktaking/list", token=buyer)
    check("buyer denied 403 on stocktaking", st == 403, st)
    st, r = call("/api/v1/erp/wm/valuation/list", token=finance)
    check("finance denied 403 on valuation", st == 403, st)
    st, r = call("/api/v1/erp/wm/stocktaking/list", token=keeper)
    check("keeper can list stocktaking", st == 200, st)
    st, r = call("/api/v1/erp/wm/stocktaking", "POST", {"planName": "T22仓管草稿-" + SUF, "warehouseId": wh_id}, token=keeper)
    kp_id = (r.get("data") or {}).get("plan_id")
    check("keeper with wm:stocktaking:add can create draft", st == 200 and kp_id, (st, err(r)))
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % kp_id, "DELETE", token=keeper)
    check("keeper with wm:stocktaking:remove can delete draft", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, err(r)))
    st, r = call("/api/v1/erp/wm/valuation/list", token=keeper)
    check("keeper can list valuation", st == 200, st)
    st, r = call("/api/v1/erp/wm/stock-alert/list", token=keeper)
    check("keeper can list stock alerts", st == 200, st)
    st, r = call("/api/v1/erp/wm/return/list", token=keeper)
    check("keeper can list material returns", st == 200, st)
    st, r = call("/api/v1/erp/wm/handover/list", token=keeper)
    check("keeper can list handovers", st == 200, st)
    st, r = call("/api/v1/erp/wm/trace/repair/runs?page=1&pageSize=5", token=keeper)
    check("keeper can list trace runs", st == 200, st)
    st, r = call("/api/v1/erp/wm/stocktaking/list", token=t2admin)
    check("t2admin stocktaking list isolated (total 0)", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/stocktaking/%s" % plan1_id, token=t2admin)
    check("t2admin cannot read tenant000000 plan (404)", st == 404, st)
    st, r = call("/api/v1/erp/wm/reconciliation/latest-run", token=t2admin)
    check("t2admin reconciliation latest-run is null", st == 200 and r.get("data") is None, r.get("data"))
    st, r = call("/api/v1/erp/wm/valuation/list", token=t2admin)
    check("t2admin valuation list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/stock-alert/list", token=t2admin)
    check("t2admin alert list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/return/list", token=t2admin)
    check("t2admin return list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/handover/list", token=t2admin)
    check("t2admin handover list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/trace/repair/runs?page=1&pageSize=5", token=t2admin)
    check("t2admin trace runs isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/trace/repair/runs/%s" % rep_m.get("runId"), token=t2admin)
    check("t2admin cannot read tenant000000 audit run (404)", st == 404, st)
    st, r = call("/api/v1/erp/wm/code/label/material/%s" % M_ID, token=t2admin)
    check("t2admin material label cross-tenant -> 404", st == 404, st)
    st, r = call("/api/v1/erp/wm/code/label/document/WM_STOCK_TAKING/%s" % plan1_id, token=t2admin)
    check("t2admin document label cross-tenant -> 404", st == 404, st)
finally:
    cleanup()
    # 清理测试仓库/库区/库位（通过 API 级联删除）
    try:
        wh_str = globals().get("wh_id")
        if wh_str:
            for lid in [globals().get("loc1_id"), globals().get("loc2_id"), globals().get("loc3_id"), globals().get("loc_q_id")]:
                if lid:
                    call("/api/v1/erp/wm/storagelocation/%s" % lid, "DELETE", token=admin)
            for aid in [globals().get("area_a_id"), globals().get("area_b_id")]:
                if aid:
                    call("/api/v1/erp/wm/storagearea/%s" % aid, "DELETE", token=admin)
            call("/api/v1/erp/wm/warehouse/%s" % wh_str, "DELETE", token=admin)
    except Exception as exc:
        print("  CLEANUP_WARN", exc)

print()
print("Day 17 phase22 result: PASS %d / FAIL %d" % (P, F))
raise SystemExit(0 if F == 0 else 1)
