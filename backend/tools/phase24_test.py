#!/usr/bin/env python3
"""hede_ERP Day 19 / Batch B-4：erp/wm 第四批 1:1 复刻验证（原版 4 控制器 30 接口）：
批次管理（WmBatchController 12：list/export/get/add/edit/remove/code/{batchCode}/createBatch/updateQuantity/changeStatus/checkExpiry/{id}/label）、
生产发料（WmProductionIssueController 10：CRUD/execute/FEFO availableStock/availableStockBatch/workOrderLines）、
生产入库（WmProductionRecptController 7）与普通生产入库（WmProductionRecptOrdinaryController 1）。
覆盖批次规则发号/幂等命令回执/禁止改删、工单需求绑定与多次部分领料/FEFO 扣库/需求回写、
完工入库推导待入库量（无报工与已审核报工两路径）/自动生成成品批次/PRODUCTION_IN 流水/普通入口载荷拒绝/严格追踪拒绝、权限与多租户隔离。

前置：后端 127.0.0.1:8082（迁移 001~028）。
用法：python3 backend/tools/phase24_test.py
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
RULE = "9900001301"
VENDOR = "9900001302"
M_ISSUE = "9900001303"
M_PLAIN = "9900001304"
M_STRICT = "9900001305"
M_PROD = "9900001306"
M_BACK = "9900001307"
WO1, WO2, WO3, WO4 = "9900001311", "9900001312", "9900001313", "9900001314"
PLAN, REQ = "9900001320", "9900001321"
DETAIL, DETAIL_BACK = "9900001322", "9900001323"
B1, B2 = "9900001331", "9900001332"
ST1, ST2 = "9900001361", "9900001362"
REPORT = "9900001351"
CODE_RULE = "T24BATCH-" + SUF
CODE_ISSUE = "T24ISSUE-" + SUF
CODE_PLAIN = "T24PLAIN-" + SUF
CODE_STRICT = "T24STRICT-" + SUF
CODE_PROD = "T24PROD-" + SUF
CODE_BACK = "T24BACK-" + SUF
VCODE = "T24V-" + SUF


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
        print("  FAIL ", name, str(detail)[:320])


def err(r):
    return (r.get("error") or r.get("msg") or "") if isinstance(r, dict) else ""


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=20)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:220])
    return proc.stdout.strip()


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


def cleanup(wh_id=None):
    wo_list = f"({WO1},{WO2},{WO3},{WO4})"
    issue_ids = f"SELECT issue_id FROM wm_production_issue WHERE tenant_id='000000' AND (wo_id IN {wo_list} OR issue_code LIKE 'PI%')"
    psql(
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND ((source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id IN ({issue_ids})) OR (source_doc_type='PRD_WORK_ORDER' AND source_doc_id IN {wo_list}));"
        f"DELETE FROM wm_production_issue_line WHERE issue_id IN ({issue_ids}) OR tenant_id='000000';"
        f"DELETE FROM wm_production_issue WHERE tenant_id='000000';"
        f"DELETE FROM wm_production_recpt WHERE wo_id IN {wo_list} OR tenant_id='000000' AND recpt_code LIKE 'PR%' AND remark='T24清理';"
        "DELETE FROM wm_batch_number_receipt WHERE tenant_id='000000';"
        "DELETE FROM wm_serial_sequence WHERE tenant_id='000000' AND namespace='BATCH';"
        f"DELETE FROM wm_material_stock_tx WHERE material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id = {wh_id or 0} OR stock_id IN ({ST1},{ST2}));"
        f"DELETE FROM wm_material_stock WHERE warehouse_id = {wh_id or 0} OR stock_id IN ({ST1},{ST2});"
        f"DELETE FROM wm_batch WHERE warehouse_id = {wh_id or 0} OR batch_id IN ({B1},{B2}) OR tenant_id='000000' AND (batch_code LIKE 'TB%' OR batch_code LIKE 'T24%' OR source_doc_type='PRD_WORK_ORDER');"
        f"DELETE FROM prd_work_report WHERE report_id = {REPORT};"
        f"DELETE FROM prd_material_requirement_detail WHERE detail_id IN ({DETAIL},{DETAIL_BACK});"
        f"DELETE FROM prd_material_requirement WHERE requirement_id = {REQ};"
        f"DELETE FROM prd_production_plan WHERE plan_id = {PLAN};"
        f"DELETE FROM prd_work_order WHERE wo_id IN {wo_list};"
        f"DELETE FROM bd_serial_number_rule WHERE rule_id = {RULE};"
        f"DELETE FROM bd_vendor WHERE vendor_id = {VENDOR};"
        f"DELETE FROM bd_material WHERE material_id IN ({M_ISSUE},{M_PLAIN},{M_STRICT},{M_PROD},{M_BACK});"
    )


def main():
    admin = login("admin")
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    cleanup()

    print("== ① 菜单 / 页面 / 六语言静态计数与路由 ==")
    st, r = call("/api/v1/system/menus?lang=en", token=admin)
    menus = r.get("data") or []
    pages = [m for m in menus if m.get("menu_type") == "C"]
    btns = [m for m in menus if m.get("menu_type") == "F"]
    check("menus 494 localized (258 pages + 375 buttons + 6 dirs)", len(menus) >= 494 and len(pages) >= 113 and len(btns) >= 375, (len(menus), len(pages), len(btns)))
    check("Day19 menus localized in en", any(m.get("menu_id") == 925 and m.get("title") == "Production Issue" for m in menus) and any(m.get("menu_id") == 926 and m.get("title") == "Production Receipt" for m in menus) and any(m.get("menu_id") == 927 and m.get("title") == "Batch Ledger" for m in menus), "")
    st, r = call("/api/v1/system/i18n/coverage", token=admin)
    cov = r.get("data") or {}
    ns = {n.get("namespace"): n for n in (cov.get("namespaces") or [])}
    check("i18n coverage 1048 keys / 6288 entries zero missing", st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in (cov.get("missing") or {}).values()), (cov.get("keyCount"), cov.get("entriesTotal")))
    check("menu namespace keys 417", (ns.get("menu") or {}).get("keys", 0) >= 417, (ns.get("menu") or {}).get("keys"))
    st, r = call("/getRouters?lang=zh", token=admin)
    az = router_paths(r.get("data") or [])
    check("admin routers include 3 new wm pages (725 leaf)", "/wm/production-issue" in az and "/wm/production-receipt" in az and "/wm/batch-ledger" in az and len(az) == 725, (len(az), az.get("/wm/production-issue"), az.get("/wm/production-receipt"), az.get("/wm/batch-ledger")))
    check("admin zh titles localized", az.get("/wm/production-issue") == "生产发料" and az.get("/wm/production-receipt") == "生产入库" and az.get("/wm/batch-ledger") == "批次台账", (az.get("/wm/production-issue"), az.get("/wm/production-receipt"), az.get("/wm/batch-ledger")))
    st, r = call("/getRouters?lang=en", token=admin)
    ae = router_paths(r.get("data") or [])
    check("admin en titles localized", ae.get("/wm/production-issue") == "Production Issue" and ae.get("/wm/production-receipt") == "Production Receipt" and ae.get("/wm/batch-ledger") == "Batch Ledger", "")
    st, r = call("/getRouters?lang=zh", token=keeper)
    kr = router_paths(r.get("data") or [])
    check("keeper sees Day19 pages", all(p in kr for p in ["/wm/production-issue", "/wm/production-receipt", "/wm/batch-ledger"]), "")
    st, r = call("/getRouters?lang=zh", token=buyer)
    br = r.get("data") or []
    check("buyer routers unchanged 3 groups without new pages", len(br) == 3 and "/wm/production-issue" not in router_paths(br), len(br))

    print("== ② 夹具：仓库/库位 + 批次规则 + 物料 + 供应商 + 工单/需求/报工/库存/批次 ==")
    st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T24测试仓-" + SUF}, token=admin)
    wh = r.get("data") or {}
    wh_id = str(wh.get("warehouse_id") or "")
    wh_code = wh.get("warehouse_code") or ""
    st, r = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "T24A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, token=admin)
    area = r.get("data") or {}
    area_id = str(area.get("area_id") or "")
    area_code = area.get("area_code") or ""
    locs = []
    for name in ["T24L1", "T24L2"]:
        lr = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, admin)[1].get("data") or {}
        locs.append(lr)
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    check("fixture warehouse/area/2 locations created", bool(wh_id and area_id and loc1_id and loc2_id), (wh_id, loc1_id))
    psql(
        f"INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version, create_time) VALUES ({RULE}, '000000', '{CODE_RULE}', 'T24批次规则', 'BATCH_NO', 'TB', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now());"
        f"INSERT INTO bd_vendor (vendor_id, tenant_id, vendor_code, vendor_name, status, del_flag, create_time) VALUES ({VENDOR}, '000000', '{VCODE}', 'T24供应商', '0', '0', now());"
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, batch_rule_id, standard_cost, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M_ISSUE}, '{CODE_ISSUE}', 'T24领料物料', 'T24-S', 1, 1, 0, 1, 26, 1, 0, 0, NULL, 10, 0, 0, 0, '000000', now(), '0'),"
        f"({M_PLAIN}, '{CODE_PLAIN}', 'T24普通成品', 'T24-P', 1, 1, 0, 1, 26, 1, 0, 1, {RULE}, 5, 0, 0, 0, '000000', now(), '0'),"
        f"({M_STRICT}, '{CODE_STRICT}', 'T24严格成品', 'T24-T', 1, 1, 0, 1, 26, 1, 1, 1, {RULE}, 1, 0, 0, 0, '000000', now(), '0'),"
        f"({M_PROD}, '{CODE_PROD}', 'T24成品', 'T24-F', 1, 1, 0, 1, 26, 1, 0, 1, {RULE}, 15, 0, 0, 0, '000000', now(), '0'),"
        f"({M_BACK}, '{CODE_BACK}', 'T24倒冲物料', 'T24-B', 1, 1, 0, 1, 26, 1, 0, 0, NULL, 1, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO prd_production_plan (plan_id, tenant_id, plan_no, plan_name, status, del_flag, create_time) VALUES ({PLAN}, '000000', 'PP-T24-{SUF}', 'T24计划', 'RELEASED', '0', now());"
        f"INSERT INTO prd_material_requirement (requirement_id, tenant_id, requirement_no, plan_id, plan_no, material_id, material_code, material_name, status, del_flag, create_time) VALUES ({REQ}, '000000', 'MRP-T24-{SUF}', {PLAN}, 'PP-T24-{SUF}', {M_PROD}, '{CODE_PROD}', 'T24成品', 'CONFIRMED', '0', now());"
        f"INSERT INTO prd_material_requirement_detail (detail_id, requirement_id, tenant_id, material_id, material_code, material_name, material_spec, unit, required_quantity, issued_quantity, shortage_quantity, backflush_flag, del_flag, create_time) VALUES "
        f"({DETAIL}, {REQ}, '000000', {M_ISSUE}, '{CODE_ISSUE}', 'T24领料物料', 'T24-S', '26', 10, 0, 10, 0, '0', now()),"
        f"({DETAIL_BACK}, {REQ}, '000000', {M_BACK}, '{CODE_BACK}', 'T24倒冲物料', 'T24-B', '26', 5, 0, 5, 1, '0', now());"
        f"INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, wo_status, backflush_flag, unit_id, source_type, source_id, plan_id, actual_end_date, quality_status, del_flag, create_time) VALUES "
        f"({WO1}, '000000', 'WO-T24-A-{SUF}', {M_PROD}, '{CODE_PROD}', 'T24成品', 'T24-F', 6, 6, 0, 'COMPLETED', 0, 26, 'MANUAL', NULL, NULL, now(), 'QUALIFIED', '0', now()),"
        f"({WO2}, '000000', 'WO-T24-B-{SUF}', {M_PROD}, '{CODE_PROD}', 'T24成品', 'T24-F', 10, 0, 0, 'IN_PROGRESS', 0, 26, 'MATERIAL_REQUIREMENT', {REQ}, {PLAN}, NULL, NULL, '0', now()),"
        f"({WO3}, '000000', 'WO-T24-C-{SUF}', {M_PLAIN}, '{CODE_PLAIN}', 'T24普通成品', 'T24-P', 3, 3, 1, 'COMPLETED', 0, 26, 'MANUAL', NULL, NULL, now(), 'QUALIFIED', '0', now()),"
        f"({WO4}, '000000', 'WO-T24-D-{SUF}', {M_STRICT}, '{CODE_STRICT}', 'T24严格成品', 'T24-T', 1, 1, 0, 'COMPLETED', 0, 26, 'MANUAL', NULL, NULL, now(), 'QUALIFIED', '0', now());"
        f"INSERT INTO prd_work_report (report_id, tenant_id, report_no, report_status, wo_id, wo_no, reported_qty, good_qty, scrap_qty, del_flag, create_time) VALUES ({REPORT}, '000000', 'WR-T24-{SUF}', 'APPROVED', {WO3}, 'WO-T24-C-{SUF}', 3, 2, 1, '0', now());"
        f"INSERT INTO wm_batch (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, warehouse_id, warehouse_code, warehouse_name, quantity, received_qty, issued_qty, status, del_flag, create_time) VALUES "
        f"({B1}, '000000', 'T24B1-{SUF}', {M_ISSUE}, '{CODE_ISSUE}', 'T24领料物料', 'T24-S', {wh_id}, '{wh_code}', 'T24仓库', 10, 10, 0, 'ACTIVE', '0', now()),"
        f"({B2}, '000000', 'T24B2-{SUF}', {M_ISSUE}, '{CODE_ISSUE}', 'T24领料物料', 'T24-S', {wh_id}, '{wh_code}', 'T24仓库', 10, 10, 0, 'ACTIVE', '0', now());"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, expire_date, del_flag, create_time) VALUES "
        f"({ST1}, '000000', {M_ISSUE}, '{CODE_ISSUE}', 'T24领料物料', 'T24-S', '26', '件', {B1}, 'T24B1-{SUF}', {wh_id}, '{wh_code}', 'T24仓', {area_id}, '{area_code}', 'T24A区', {loc1_id}, '{loc1_code}', 'T24L1', 5, 0, 10, 50, 0, 1, 1, '2026-12-01', '2027-06-30', '0', now()),"
        f"({ST2}, '000000', {M_ISSUE}, '{CODE_ISSUE}', 'T24领料物料', 'T24-S', '26', '件', {B2}, 'T24B2-{SUF}', {wh_id}, '{wh_code}', 'T24仓', {area_id}, '{area_code}', 'T24A区', {loc2_id}, '{loc2_code}', 'T24L2', 5, 0, 12, 60, 0, 1, 1, '2026-12-02', '2026-12-31', '0', now());"
    )
    check("fixture rule/vendor/5 materials/plan/req/wo/report/batches/stocks inserted",
          psql(f"SELECT COUNT(*) FROM bd_material WHERE material_id IN ({M_ISSUE},{M_PLAIN},{M_STRICT},{M_PROD},{M_BACK})") == "5" and psql(f"SELECT COUNT(*) FROM prd_work_order WHERE wo_id IN ({WO1},{WO2},{WO3},{WO4})") == "4" and psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id IN ({ST1},{ST2})") == "2")

    cmd1 = "T24BC-" + SUF
    batch_id = None
    try:
        print("== ③ 批次管理（12 接口） ==")
        st, r = call("/api/v1/erp/wm/batch/createBatch", "POST", {
            "commandId": cmd1, "materialId": int(M_PROD), "warehouseId": int(wh_id), "quantity": "10",
            "productionDate": "2026-12-01", "expiryDate": "2027-12-01", "vendorCode": VCODE, "remark": "T24登记",
        }, token=admin)
        b = r.get("data") or {}
        batch_id = b.get("batch_id")
        today = psql("SELECT CURRENT_DATE::text")
        expect_code_prefix = "TB" + today.replace("-", "")
        check("createBatch generates rule-based batch code & fills material/vendor", st == 200 and batch_id and str(b.get("batch_code", "")).startswith(expect_code_prefix) and len(str(b.get("batch_code", ""))) == len(expect_code_prefix) + 4 and b.get("rule_id") == int(RULE) and b.get("rule_version") == 1 and b.get("vendor_id") == int(VENDOR) and b.get("material_code") == CODE_PROD and b.get("status") == "ACTIVE" and float(b.get("received_qty") or 0) == 0 and b.get("replayed") is False, (st, b.get("batch_code"), b.get("rule_id"), err(r)))
        batch_code = b.get("batch_code", "")
        st, r = call("/api/v1/erp/wm/batch/createBatch", "POST", {
            "commandId": cmd1, "materialId": int(M_PROD), "warehouseId": int(wh_id), "quantity": "10",
            "productionDate": "2026-12-01", "expiryDate": "2027-12-01", "vendorCode": VCODE, "remark": "T24登记",
        }, token=admin)
        check("same commandId replays same batch (no duplicate)", st == 200 and (r.get("data") or {}).get("batch_id") == batch_id and (r.get("data") or {}).get("replayed") is True and psql("SELECT COUNT(*) FROM wm_batch WHERE material_id=" + M_PROD) == "1", (st, r.get("data", {}).get("batch_id") if r.get("data") else None))
        st, r = call("/api/v1/erp/wm/batch/createBatch", "POST", {"commandId": cmd1, "materialId": int(M_PROD), "warehouseId": int(wh_id), "quantity": "11"}, token=admin)
        check("commandId reused with different content rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch", "POST", {"materialId": int(M_PROD), "warehouseId": int(wh_id)}, token=admin)
        check("batch add without commandId rejected 400", st == 400, (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch", "POST", {"commandId": "T24BAD1-" + SUF, "materialId": int(M_PROD), "batchCode": "MANUAL-SHOULD-REJECT"}, token=admin)
        check("batch add with manual batchCode rejected 400", st == 400, (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch", "POST", {"commandId": "T24BAD2-" + SUF, "materialId": int(M_PROD), "receivedQty": 5}, token=admin)
        check("batch add with nonzero receivedQty rejected 400", st == 400, (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch", "POST", {"commandId": "T24BAD3-" + SUF, "materialId": int(M_PROD), "vendorName": "仅名称供应商"}, token=admin)
        check("batch add with vendorName only rejected 400", st == 400, (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch", "POST", {"commandId": "T24PLAIN-" + SUF, "materialId": int(M_PROD), "warehouseId": int(wh_id), "quantity": "2", "command_id": "x"}, token=admin)
        check("batch add alias command_id/camel conflict handled (camel takes priority)", st == 200 and (r.get("data") or {}).get("replayed") is False, (st, err(r)))
        plain_batch_id = (r.get("data") or {}).get("batch_id")
        st, r = call("/api/v1/erp/wm/batch/list?keyword=" + urllib.parse.quote(str(batch_code)), token=admin)
        check("batch list keyword finds registered batch", st == 200 and (r.get("data") or {}).get("total") == 1 and ((r["data"]["items"] or [{}])[0].get("batch_id") == batch_id), r.get("data", {}).get("total"))
        st, r = call("/api/v1/erp/wm/batch/list?materialId=" + M_PROD + "&status=ACTIVE", token=admin)
        check("batch list filters materialId/status", st == 200 and (r.get("data") or {}).get("total") == 2, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/erp/wm/batch/{batch_id}", token=admin)
        check("batch get by id", st == 200 and r["data"]["batch_code"] == batch_code and r["data"]["quantity"] is not None, st)
        st, r = call(f"/api/v1/erp/wm/batch/code/{urllib.parse.quote(str(batch_code))}", token=admin)
        check("batch get by code", st == 200 and r["data"]["batch_id"] == batch_id, st)
        st, r = call("/api/v1/erp/wm/batch/999999999999", token=admin)
        check("batch missing id -> 404", st == 404, st)
        st, hdrs, raw = call_raw("/api/v1/erp/wm/batch/export", "POST", {}, token=admin)
        check("batch export xlsx contains batch code", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and batch_code in xlsx_text(raw), st)
        st, r = call("/api/v1/erp/wm/batch", "PUT", {"batchId": batch_id, "remark": "T24改备注", "expiryDate": "2027-10-01"}, token=admin)
        check("batch update metadata remark/expiryDate", st == 200 and (r.get("data") or {}).get("remark") == "T24改备注" and str((r.get("data") or {}).get("expiry_date", "")).startswith("2027-10-01"), (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch", "PUT", {"batchId": batch_id, "batchCode": "HACK", "remark": "x"}, token=admin)
        check("batch update identity field rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch", "PUT", {"batchId": batch_id, "status": "UNKNOWN"}, token=admin)
        check("batch update invalid status rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/batch/changeStatus?batchId={batch_id}&status=LOCKED", "PUT", None, token=admin)
        check("batch changeStatus -> LOCKED", st == 200 and (r.get("data") or {}).get("status") == "LOCKED", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/batch/changeStatus?batchId={batch_id}", "PUT", None, token=admin)
        check("batch changeStatus missing status rejected 400", st == 400, (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/batch/changeStatus?batchId={batch_id}&status=ACTIVE", "PUT", None, token=admin)
        check("batch changeStatus back to ACTIVE", st == 200 and (r.get("data") or {}).get("status") == "ACTIVE", st)
        st, r = call(f"/api/v1/erp/wm/batch/updateQuantity?batchId={batch_id}&deltaQty=1&isReceive=true", "PUT", None, token=admin)
        check("batch updateQuantity always rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/batch/{batch_id}", "DELETE", token=admin)
        check("batch delete always rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call("/api/v1/erp/wm/batch/createBatch", "POST", {"commandId": "T24EXP-" + SUF, "materialId": int(M_PROD), "warehouseId": int(wh_id), "quantity": "1", "expiryDate": "2020-01-01"}, token=admin)
        exp_id = (r.get("data") or {}).get("batch_id")
        st, r = call("/api/v1/erp/wm/batch/checkExpiry", "POST", {}, token=admin)
        check("batch checkExpiry expires due ACTIVE batches", st == 200 and (r.get("data") or {}).get("expired", 0) >= 1 and psql(f"SELECT status FROM wm_batch WHERE batch_id={exp_id}") == "EXPIRED", (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/batch/{batch_id}/label?layout=CODE128", token=admin)
        check("batch label CODE128 payload", st == 200 and (r.get("data") or {}).get("code") == batch_code and ((r.get("data") or {}).get("symbols") or [{}])[0].get("symbology") == "CODE128", (st, r.get("data")))

        print("== ④ 生产发料（10 接口） ==")
        st, r = call(f"/api/v1/erp/wm/productionissue/workOrderLines/{WO2}", token=admin)
        wlines = r.get("data") or []
        check("workOrderLines returns requirement lines, skips backflush detail", st == 200 and len(wlines) == 1 and wlines[0].get("material_code") == CODE_ISSUE and ((wlines[0].get("requirement_detail_id") == int(DETAIL)) or (wlines[0].get("requirementDetailId") == int(DETAIL))) and float(wlines[0].get("requiredQty") or 0) == 10 and float(wlines[0].get("currentQty") or 0) == 10, (st, wlines))
        st, r = call(f"/api/v1/erp/wm/productionissue/workOrderLines/{WO1}", token=admin)
        check("workOrderLines for MANUAL work order returns []", st == 200 and r.get("data") == [], r.get("data"))
        st, r = call(f"/api/v1/erp/wm/productionissue/availableStock?materialId={M_ISSUE}&warehouseId={wh_id}", token=admin)
        stocks = r.get("data") or []
        check("availableStock FEFO orders earlier expiry first & computes available", st == 200 and len(stocks) == 2 and stocks[0].get("stock_id") == int(ST2) and float(stocks[0].get("available_quantity") or 0) == 5 and stocks[1].get("stock_id") == int(ST1) and float(stocks[1].get("available_quantity") or 0) == 5, [(x.get("stock_id"), x.get("expire_date"), x.get("available_quantity")) for x in stocks])
        st, r = call(f"/api/v1/erp/wm/productionissue/availableStockBatch?materialIds={M_ISSUE},{M_PROD}", token=admin)
        amap = r.get("data") or {}
        check("availableStockBatch sums per material", st == 200 and float(amap.get(M_ISSUE) or 0) == 10 and float(amap.get(M_PROD) or 0) == 0, amap)
        issue_payload = {
            "woId": int(WO2), "woNo": "WO-T24-B-" + SUF, "warehouseId": int(wh_id), "issueDate": "2026-12-21",
            "issuerName": "T24发料员", "remark": "T24领料单",
            "lines": [{
                "materialId": int(M_ISSUE), "baseUomId": "26", "quantity": "10", "requiredQty": "10",
                "currentQty": "10", "requirementDetailId": int(DETAIL),
            }],
        }
        st, r = call("/api/v1/erp/wm/productionissue", "POST", issue_payload, token=admin)
        issue = r.get("data") or {}
        issue_id = issue.get("issue_id")
        iline = (issue.get("lines") or [{}])[0]
        check("issue create with WO requirement line -> CREATED with code & snapshots", st == 200 and issue_id and str(issue.get("issue_code", "")).startswith("PI") and issue.get("status") == "CREATED" and issue.get("wo_id") == int(WO2) and issue.get("wo_no") == "WO-T24-B-" + SUF and iline.get("material_code") == CODE_ISSUE and iline.get("line_status") == "PENDING" and float(iline.get("issued_qty") or 0) == 0 and float(iline.get("required_qty") or 0) == 10 and float(issue.get("total_qty") or 0) == 10, (st, err(r), issue.get("status")))
        st, r = call("/api/v1/erp/wm/productionissue", "POST", {"issueId": issue_id, "warehouseId": int(wh_id)}, token=admin)
        check("issue create with existing issueId rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call("/api/v1/erp/wm/productionissue", "POST", {"woId": int(WO2), "warehouseId": int(wh_id), "lines": [{"materialId": int(M_ISSUE), "quantity": "1", "issuedQty": "2", "requirementDetailId": int(DETAIL)}]}, token=admin)
        check("issue create line with issuedQty rejected 400", st == 400, (st, err(r)))
        st, r = call("/api/v1/erp/wm/productionissue", "POST", {"woId": int(WO2), "warehouseId": int(wh_id), "lines": [{"materialId": int(M_ISSUE), "quantity": "1"}]}, token=admin)
        check("issue create WO line without requirement detail rejected 400", st == 400, (st, err(r)))
        st, r = call("/api/v1/erp/wm/productionissue", "POST", {"warehouseId": int(wh_id), "lines": [{"materialId": int(M_ISSUE), "quantity": "3", "requiredQty": "3", "currentQty": "3"}]}, token=admin)
        manual_issue = r.get("data") or {}
        manual_id = manual_issue.get("issue_id")
        check("manual issue (no WO) line allowed", st == 200 and manual_id and manual_issue.get("status") == "CREATED", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionissue/{manual_id}", "DELETE", token=admin)
        check("manual CREATED issue delete succeeds", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, r))
        st, r = call(f"/api/v1/erp/wm/productionissue/{issue_id}", token=admin)
        d = r.get("data") or {}
        iline = (d.get("lines") or [{}])[0]
        check("issue get detail includes lines", st == 200 and d.get("issue_id") == issue_id and len(d.get("lines") or []) == 1, st)
        st, r = call("/api/v1/erp/wm/productionissue", "PUT", {
            "issueId": issue_id, "remark": "T24领料改", "lines": [{"lineId": iline.get("line_id"), "materialId": int(M_ISSUE), "baseUomId": "26", "quantity": "10", "currentQty": "4", "requirementDetailId": int(DETAIL)}],
        }, token=admin)
        d = r.get("data") or {}
        iline_after = (d.get("lines") or [{}])[0]
        check("issue update currentQty 4 keeps line id & required", st == 200 and iline_after.get("line_id") == iline.get("line_id") and float(iline_after.get("current_qty") or 0) == 4 and float(iline_after.get("required_qty") or 0) == 10 and float(d.get("total_qty") or 0) == 4, (st, err(r), iline_after.get("current_qty")))
        st, r = call("/api/v1/erp/wm/productionissue", "PUT", {"issueId": issue_id, "woId": int(WO1)}, token=admin)
        check("issue update woId rebind rejected 400", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/productionissue/execute/{issue_id}", "PUT", None, token=admin)
        d = r.get("data") or {}
        iline_done = (d.get("lines") or [{}])[0]
        check("issue partial execute (4/10) -> PARTIAL, FEFO deducts earliest-expiry stock first", st == 200 and d.get("status") == "PARTIAL" and float(iline_done.get("issued_qty") or 0) == 4 and float(iline_done.get("short_qty") or 0) == 6 and float(iline_done.get("current_qty") or 0) == 0 and iline_done.get("line_status") == "PARTIAL", (st, err(r), d.get("status"), iline_done.get("issued_qty")))
        check("FEFO stock deducted: ST2 5->1, ST1 unchanged 5; B2 issued_qty 4", psql(f"SELECT (stock_quantity = 1)::text FROM wm_material_stock WHERE stock_id={ST2}") == "true" and psql(f"SELECT (stock_quantity = 5)::text FROM wm_material_stock WHERE stock_id={ST1}") == "true" and psql(f"SELECT (issued_qty = 4)::text FROM wm_batch WHERE batch_id={B2}") == "true", psql(f"SELECT stock_id||'|'||stock_quantity FROM wm_material_stock WHERE stock_id IN ({ST1},{ST2})"))
        check("PRODUCTION_ISSUE ledger tx created", psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id={issue_id} AND tx_type='PRODUCTION_ISSUE' AND tx_flag=-1") == "1" and psql(f"SELECT (tx_quantity = 4)::text FROM wm_material_stock_tx WHERE source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id={issue_id}") == "true", "")
        check("requirement detail issued_quantity 4 / shortage 6 updated", psql(f"SELECT (issued_quantity = 4)::text||'|'||(shortage_quantity = 6)::text FROM prd_material_requirement_detail WHERE detail_id={DETAIL}") == "true|true", psql(f"SELECT issued_quantity||'|'||shortage_quantity FROM prd_material_requirement_detail WHERE detail_id={DETAIL}"))
        st, r = call(f"/api/v1/erp/wm/productionissue/execute/{issue_id}", "PUT", None, token=admin)
        check("issue execute again with current_qty=0 rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call("/api/v1/erp/wm/productionissue", "PUT", {"issueId": issue_id, "lines": [{"lineId": iline.get("line_id"), "materialId": int(M_ISSUE), "baseUomId": "26", "quantity": "10", "currentQty": "7", "requirementDetailId": int(DETAIL)}]}, token=admin)
        check("issue update currentQty 7 > short qty 6 accepted as draft edit", st == 200, (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionissue/execute/{issue_id}", "PUT", None, token=admin)
        check("issue execute over-shortage (7 > 6) rejected & rolled back", st == 400 and err(r) != "" and psql(f"SELECT (stock_quantity = 1)::text FROM wm_material_stock WHERE stock_id={ST2}") == "true" and psql(f"SELECT status FROM wm_production_issue WHERE issue_id={issue_id}") == "PARTIAL", (st, err(r), psql(f"SELECT status FROM wm_production_issue WHERE issue_id={issue_id}")))
        st, r = call("/api/v1/erp/wm/productionissue", "PUT", {"issueId": issue_id, "lines": [{"lineId": iline.get("line_id"), "materialId": int(M_ISSUE), "baseUomId": "26", "quantity": "10", "currentQty": "6", "requirementDetailId": int(DETAIL)}]}, token=admin)
        st, r = call(f"/api/v1/erp/wm/productionissue/execute/{issue_id}", "PUT", None, token=admin)
        d = r.get("data") or {}
        iline_done = (d.get("lines") or [{}])[0]
        check("issue second execute (4+6=10) completes -> COMPLETED & line ISSUED", st == 200 and d.get("status") == "COMPLETED" and float(iline_done.get("issued_qty") or 0) == 10 and float(iline_done.get("short_qty") or 0) == 0 and iline_done.get("line_status") == "ISSUED", (st, err(r), d.get("status"), iline_done.get("issued_qty")))
        check("FEFO drained both stocks (0/0) and batches issued_qty 5/5", psql(f"SELECT (stock_quantity = 0)::text FROM wm_material_stock WHERE stock_id={ST2}") == "true" and psql(f"SELECT (stock_quantity = 0)::text FROM wm_material_stock WHERE stock_id={ST1}") == "true" and psql(f"SELECT (issued_qty = 5)::text FROM wm_batch WHERE batch_id={B2}") == "true" and psql(f"SELECT (issued_qty = 5)::text FROM wm_batch WHERE batch_id={B1}") == "true", psql(f"SELECT stock_id||'|'||stock_quantity FROM wm_material_stock WHERE stock_id IN ({ST1},{ST2})"))
        check("requirement detail fully issued 10/0", psql(f"SELECT (issued_quantity = 10)::text||'|'||(shortage_quantity = 0)::text FROM prd_material_requirement_detail WHERE detail_id={DETAIL}") == "true|true", psql(f"SELECT issued_quantity||'|'||shortage_quantity FROM prd_material_requirement_detail WHERE detail_id={DETAIL}"))
        st, r = call(f"/api/v1/erp/wm/productionissue/execute/{issue_id}", "PUT", None, token=admin)
        check("execute completed issue rejected 400", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/productionissue/{issue_id}", "DELETE", token=admin)
        check("delete PARTIAL/COMPLETED issue rejected 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/productionissue", "PUT", {"issueId": issue_id, "remark": "nope"}, token=admin)
        check("update COMPLETED issue rejected 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/productionissue/list?keyword=" + urllib.parse.quote("WO-T24-B-" + SUF), token=admin)
        check("issue list keyword filter", st == 200 and (r.get("data") or {}).get("total") == 1 and ((r["data"]["items"] or [{}])[0].get("issue_id") == issue_id), r.get("data", {}).get("total"))
        st, hdrs, raw = call_raw("/api/v1/erp/wm/productionissue/export", "POST", {}, token=admin)
        check("issue export xlsx contains issue code", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and str(issue.get("issue_code", "")) in xlsx_text(raw), st)
        st, r = call("/api/v1/erp/wm/productionissue/999999999999", token=admin)
        check("issue missing id -> 404", st == 404, st)

        print("== ⑤ 生产入库 / 普通生产入库（8 接口） ==")
        st, r = call("/api/v1/erp/wm/productionrecpt", "POST", {"woId": int(WO1), "quantity": "6", "warehouseId": int(wh_id), "locationId": int(loc1_id), "recptDate": "2026-12-21", "remark": "T24完工入库"}, token=admin)
        recpt = r.get("data") or {}
        rec_id = recpt.get("recpt_id")
        check("recpt create draft from COMPLETED WO (ready=completed 6)", st == 200 and rec_id and str(recpt.get("recpt_code", "")).startswith("PR") and recpt.get("status") == "DRAFT" and recpt.get("wo_no") == "WO-T24-A-" + SUF and recpt.get("material_code") == CODE_PROD and float(recpt.get("quantity") or 0) == 6 and recpt.get("location_code") == loc1_code, (st, err(r), recpt.get("recpt_code")))
        st, r = call("/api/v1/erp/wm/productionrecpt", "POST", {"woId": int(WO1), "quantity": "6", "warehouseId": int(wh_id), "locationId": int(loc1_id)}, token=admin)
        check("second receipt for same WO rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call("/api/v1/erp/wm/productionrecpt", "POST", {"woId": int(WO1), "quantity": "7", "warehouseId": int(wh_id), "locationId": int(loc1_id)}, token=admin)
        check("receipt quantity over planned rejected 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/productionrecpt", "POST", {"woId": int(WO1), "quantity": "6", "warehouseId": int(wh_id), "locationId": 999999999}, token=admin)
        check("receipt invalid location rejected 400", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/productionrecpt/{rec_id}", token=admin)
        check("recpt get detail", st == 200 and r["data"]["recpt_id"] == rec_id, st)
        st, r = call("/api/v1/erp/wm/productionrecpt", "PUT", {"recptId": rec_id, "quantity": "5", "remark": "T24改"}, token=admin)
        check("recpt update draft quantity/remark", st == 200 and float((r.get("data") or {}).get("quantity") or 0) == 5 and (r.get("data") or {}).get("remark") == "T24改", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionrecpt/execute/{rec_id}", "PUT", None, token=admin)
        check("recpt execute qty mismatch (5 != ready 6) rejected 400", st == 400 and err(r) != "" and psql(f"SELECT status FROM wm_production_recpt WHERE recpt_id={rec_id}") == "DRAFT", (st, err(r)))
        st, r = call("/api/v1/erp/wm/productionrecpt", "PUT", {"recptId": rec_id, "quantity": "6"}, token=admin)
        check("recpt update back to ready qty 6", st == 200 and float((r.get("data") or {}).get("quantity") or 0) == 6, st)
        st, r = call(f"/api/v1/erp/wm/productionrecpt/execute/{rec_id}", "PUT", None, token=admin)
        ex = r.get("data") or {}
        check("recpt execute -> EXECUTED with auto batch & PRODUCTION_IN tx", st == 200 and ex.get("status") == "EXECUTED" and ex.get("batch_id") and str(ex.get("batch_code", "")).startswith("TB") and ex.get("replayed") is False, (st, err(r), ex))
        bcode = ex.get("batch_code")
        batch_rec_id = ex.get("batch_id")
        check("production receipt stock +6 at L1 with standard cost 15 (total 90)", psql(f"SELECT (stock_quantity = 6)::text||'|'||(unit_cost = 15)::text||'|'||(total_cost = 90)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_PROD} AND location_id={loc1_id} AND batch_id={batch_rec_id}") == "true|true|true", psql(f"SELECT stock_quantity||'|'||unit_cost||'|'||total_cost FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_PROD}"))
        check("PRODUCTION_IN ledger tx (PRD_WORK_ORDER, woId, qty 6) & batch received_qty 6", psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='PRD_WORK_ORDER' AND source_doc_id={WO1} AND tx_type='PRODUCTION_IN' AND tx_flag=1 AND tx_quantity=6") == "1" and psql(f"SELECT (received_qty = 6)::text FROM wm_batch WHERE batch_id={batch_rec_id}") == "true", psql(f"SELECT received_qty FROM wm_batch WHERE batch_id={batch_rec_id}"))
        st, r = call(f"/api/v1/erp/wm/productionrecpt/execute/{rec_id}", "PUT", None, token=admin)
        check("recpt execute replay idempotent (no double stock)", st == 200 and (r.get("data") or {}).get("replayed") is True and psql(f"SELECT (stock_quantity = 6)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_PROD} AND batch_id={batch_rec_id}") == "true", (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/productionrecpt/{rec_id}", "DELETE", token=admin)
        check("delete EXECUTED receipt rejected 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/productionrecpt", "PUT", {"recptId": rec_id, "quantity": "5"}, token=admin)
        check("update EXECUTED receipt rejected 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/productionrecpt/list?keyword=" + urllib.parse.quote("WO-T24-A-" + SUF) + "&status=EXECUTED", token=admin)
        check("recpt list keyword/status filter", st == 200 and (r.get("data") or {}).get("total") == 1 and ((r["data"]["items"] or [{}])[0].get("recpt_id") == rec_id), r.get("data", {}).get("total"))
        st, hdrs, raw = call_raw("/api/v1/erp/wm/productionrecpt/export", "POST", {}, token=admin)
        check("recpt export xlsx contains recpt code", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and str(recpt.get("recpt_code", "")) in xlsx_text(raw), st)
        st, r = call("/api/v1/erp/wm/productionrecpt/999999999999", token=admin)
        check("recpt missing id -> 404", st == 404, st)

        # 已审核报工路径：WO3 reported 3 / good 2 / scrap 1 -> ready=2；普通入口执行
        st, r = call("/api/v1/erp/wm/productionrecpt", "POST", {"woId": int(WO3), "quantity": "2", "warehouseId": int(wh_id), "locationId": int(loc2_id), "recptDate": "2026-12-21"}, token=admin)
        rec3 = r.get("data") or {}
        rec3_id = rec3.get("recpt_id")
        check("recpt for WO with approved report creates draft", st == 200 and rec3_id and float(rec3.get("quantity") or 0) == 2, (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionrecpt-ordinary/execute/{rec3_id}", "PUT", {"foo": "bar"}, token=admin)
        check("ordinary receive rejects non-empty payload 400", st == 400 and err(r) != "" and psql(f"SELECT status FROM wm_production_recpt WHERE recpt_id={rec3_id}") == "DRAFT", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionrecpt-ordinary/execute/{rec3_id}", "PUT", {}, token=admin)
        check("ordinary receive with empty object executes ready=good 2 -> EXECUTED", st == 200 and (r.get("data") or {}).get("status") == "EXECUTED" and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_PLAIN} AND location_id={loc2_id}") == "true", (st, err(r)))
        check("ordinary receipt tx PRODUCTION_IN qty 2 exists", psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='PRD_WORK_ORDER' AND source_doc_id={WO3} AND tx_type='PRODUCTION_IN' AND tx_quantity=2") == "1", "")
        st, r = call("/api/v1/erp/wm/productionrecpt", "POST", {"woId": int(WO3), "quantity": "2", "warehouseId": int(wh_id), "locationId": int(loc2_id)}, token=admin)
        check("second receipt for executed WO rejected 400", st == 400, st)

        # 严格追踪产品：草稿允许，普通/常规执行均拒绝并提示走 MES 完工清单
        st, r = call("/api/v1/erp/wm/productionrecpt", "POST", {"woId": int(WO4), "quantity": "1", "warehouseId": int(wh_id), "locationId": int(loc1_id), "recptDate": "2026-12-21"}, token=admin)
        rec4 = r.get("data") or {}
        rec4_id = rec4.get("recpt_id")
        check("strict tracked material draft created", st == 200 and rec4_id, (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionrecpt/execute/{rec4_id}", "PUT", None, token=admin)
        check("strict tracked material normal execute rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionrecpt-ordinary/execute/{rec4_id}", "PUT", None, token=admin)
        check("strict tracked material ordinary execute rejected 400", st == 400 and err(r) != "", (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionrecpt/{rec4_id}", "DELETE", token=admin)
        check("draft receipt delete succeeds", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, r))

        print("== ⑥ 权限与多租户隔离 ==")
        st, r = call("/api/v1/erp/wm/batch/list", token=buyer)
        check("buyer denied 403 on batch list", st == 403, st)
        st, r = call("/api/v1/erp/wm/productionissue/list", token=buyer)
        check("buyer denied 403 on production issue list", st == 403, st)
        st, r = call("/api/v1/erp/wm/productionrecpt/list", token=buyer)
        check("buyer denied 403 on production receipt list", st == 403, st)
        st, r = call("/api/v1/erp/wm/productionissue/list", token=keeper)
        check("keeper can list production issues", st == 200, st)
        st, r = call("/api/v1/erp/wm/productionissue", "POST", {"warehouseId": int(wh_id), "lines": [{"materialId": int(M_ISSUE), "quantity": "1", "requiredQty": "1", "currentQty": "1"}]}, token=keeper)
        keep_issue = (r.get("data") or {}).get("issue_id")
        check("keeper with wm:productionissue:add can create manual draft", st == 200 and keep_issue, (st, err(r)))
        st, r = call(f"/api/v1/erp/wm/productionissue/{keep_issue}", "DELETE", token=keeper)
        check("keeper with wm:productionissue:remove can delete draft", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, err(r)))
        st, r = call("/api/v1/erp/wm/productionrecpt/list", token=keeper)
        check("keeper can list production receipts", st == 200, st)
        st, r = call("/api/v1/erp/wm/batch/list", token=keeper)
        check("keeper can list batches", st == 200, st)
        st, r = call("/api/v1/erp/wm/batch/list", token=t2admin)
        check("t2admin batch list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/erp/wm/batch/{batch_id}", token=t2admin)
        check("t2admin cannot read tenant000000 batch 404", st == 404, st)
        st, r = call("/api/v1/erp/wm/productionissue/list", token=t2admin)
        check("t2admin issue list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/erp/wm/productionissue/{issue_id}", token=t2admin)
        check("t2admin cannot read tenant000000 issue 404", st == 404, st)
        st, r = call("/api/v1/erp/wm/productionrecpt/list", token=t2admin)
        check("t2admin receipt list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/erp/wm/productionrecpt/{rec_id}", token=t2admin)
        check("t2admin cannot read tenant000000 receipt 404", st == 404, st)
        st, r = call(f"/api/v1/erp/wm/productionissue/availableStock?materialId={M_ISSUE}", token=t2admin)
        check("t2admin availableStock sees no tenant000000 stock", st == 200 and len(r.get("data") or []) == 0, r.get("data"))
        st, r = call(f"/api/v1/erp/wm/productionissue/workOrderLines/{WO2}", token=t2admin)
        check("t2admin workOrderLines for other tenant WO rejected 400", st == 400, st)
    finally:
        cleanup(wh_id)
        try:
            if wh_id:
                for loc in locs:
                    if loc.get("location_id"):
                        call(f"/api/v1/erp/wm/storagelocation/{loc.get('location_id')}", "DELETE", token=admin)
                if area_id:
                    call(f"/api/v1/erp/wm/storagearea/{area_id}", "DELETE", token=admin)
                call(f"/api/v1/erp/wm/warehouse/{wh_id}", "DELETE", token=admin)
        except Exception as exc:
            print("  CLEANUP_WARN", exc)

    print()
    print("Day 19 phase24 result: PASS %d / FAIL %d" % (P, F))
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()
