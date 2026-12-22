#!/usr/bin/env python3
"""hede_ERP Day 21 / Batch B-6：erp/wm 台账/预留/可供量/仓库孪生/单据原版路径闭环（9 Controller / 58 接口）。
覆盖：
- WmMaterialStockController 7（列表/导出/详情/新增/修改/删除拒绝 + 分类库存）
- WmMaterialStockTxController 6（列表/导出/详情 + 三个直写拒绝）
- WmStockReservationController 5（明细/汇总/FIFO 手工销售预留/释放/可用量）
- WmStockAvailabilityController 1（可供量解释：合格/冻结/过期/批次未核验）
- WmWarehouseTwinController 2（只读快照 + 库存/正式序列号项）
- WmMiscIssueController 7 / WmMiscRecptController 7（CRUD + 执行过账 + 幂等 + 拒绝）
- WmTransferController 10（CRUD + 审批提交 + 执行过账 + 撤销下架 + proc）
- WmSalesIssueController 13（CRUD + 审批提交/确认/完成出库 + OQC 凭证/复检 + 拣货更正 + 严格序列 + 禁用重复出库）

前置：后端 127.0.0.1:8082（迁移 001~029）。
用法：python3 backend/tools/phase27_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)

M1, M2, M3, M4, M5 = "9900001901", "9900001902", "9900001903", "9900001904", "9900001905"
S1, S2, S3, S4, S5, S6, S7, S8, S9 = (
    "9900001911", "9900001912", "9900001913", "9900001914", "9900001915",
    "9900001916", "9900001917", "9900001918", "9900001919",
)
S10, S11 = "9900001920", "9900001925"
B1 = "9900001931"
SN1, SN2 = "9900001921", "9900001922"
SO1, SO2, SO3 = "9900001941", "9900001942", "9900001943"
SL1, SL2, SL3, SL4, SL5 = "9900001951", "9900001952", "9900001953", "9900001954", "9900001955"
MATS = f"{M1},{M2},{M3},{M4},{M5}"
STOCKS = f"{S1},{S2},{S3},{S4},{S5},{S6},{S7},{S8},{S9},{S10},{S11}"
SOS = f"{SO1},{SO2},{SO3}"
SLS = f"{SL1},{SL2},{SL3},{SL4},{SL5}"


def call(path, method="GET", body=None, token=None, lang=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req) as r:
            raw = r.read().decode()
            try:
                return r.status, json.loads(raw)
            except Exception:
                return r.status, {"raw": raw[:200]}
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw[:300]}


def call_raw(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:320])


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {
        "tenantId": tenant, "username": u, "password": password,
        "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"],
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=25)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:250])
    return proc.stdout.strip()


def msg_of(r):
    return str(r.get("message") or r.get("msg") or r.get("error") or r.get("raw") or "")


def cleanup(wh_id):
    w = wh_id if wh_id else "0"
    psql(
        f"DELETE FROM wm_document_sn WHERE tenant_id='000000' AND ("
        f"source_doc_id IN (SELECT issue_id FROM wm_sales_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint)) "
        f"OR material_id IN ({MATS}) OR source_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint)));"
        f"DELETE FROM wm_sales_issue_oqc WHERE tenant_id='000000' AND issue_id IN (SELECT issue_id FROM wm_sales_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint));"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (warehouse_id=CAST({w} AS bigint) "
        f"OR material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE tenant_id='000000' AND (warehouse_id=CAST({w} AS bigint) OR stock_id IN ({STOCKS}))) "
        f"OR source_doc_id IN (SELECT issue_id FROM wm_sales_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint)) "
        f"OR source_doc_id IN (SELECT transfer_id FROM wm_transfer WHERE tenant_id='000000' AND (from_warehouse_id=CAST({w} AS bigint) OR to_warehouse_id=CAST({w} AS bigint))) "
        f"OR source_doc_id IN (SELECT issue_id FROM wm_misc_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint)) "
        f"OR source_doc_id IN (SELECT recpt_id FROM wm_misc_recpt WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint)));"
        f"DELETE FROM wm_sales_issue_line WHERE tenant_id='000000' AND issue_id IN (SELECT issue_id FROM wm_sales_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint));"
        f"DELETE FROM wm_sales_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint);"
        f"DELETE FROM wm_transfer_line WHERE tenant_id='000000' AND transfer_id IN (SELECT transfer_id FROM wm_transfer WHERE tenant_id='000000' AND (from_warehouse_id=CAST({w} AS bigint) OR to_warehouse_id=CAST({w} AS bigint)));"
        f"DELETE FROM wm_transfer WHERE tenant_id='000000' AND (from_warehouse_id=CAST({w} AS bigint) OR to_warehouse_id=CAST({w} AS bigint));"
        f"DELETE FROM wm_misc_issue_line WHERE tenant_id='000000' AND issue_id IN (SELECT issue_id FROM wm_misc_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint));"
        f"DELETE FROM wm_misc_issue WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint);"
        f"DELETE FROM wm_misc_recpt_line WHERE tenant_id='000000' AND recpt_id IN (SELECT recpt_id FROM wm_misc_recpt WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint));"
        f"DELETE FROM wm_misc_recpt WHERE tenant_id='000000' AND warehouse_id=CAST({w} AS bigint);"
    )
    psql(
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND (warehouse_id=CAST({w} AS bigint) OR stock_id IN ({STOCKS}));"
        f"DELETE FROM wm_batch WHERE batch_id IN ({B1});"
        f"DELETE FROM wm_sn WHERE sn_id IN ({SN1},{SN2});"
        f"DELETE FROM so_sales_order_line WHERE line_id IN ({SLS});"
        f"DELETE FROM so_sales_order_header WHERE so_id IN ({SOS});"
        f"DELETE FROM bd_material WHERE material_id IN ({MATS});"
    )


def main():
    admin = login("admin")
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    cleanup("0")

    print("== ① 静态计数（菜单与词条基线保持不变） ==")
    st, r = call("/api/v1/system/menus?lang=en", token=admin)
    menus = r.get("data") or []
    check("menus 494 localized (113 pages + 375 buttons + 6 dirs)",
          len(menus) >= 494 and len([m for m in menus if m.get("menu_type") == "C"]) >= 113
          and len([m for m in menus if m.get("menu_type") == "F"]) >= 375, (len(menus),))
    st, r = call("/api/v1/system/i18n/coverage", token=admin)
    cov = r.get("data") or {}
    check("i18n coverage 1048 keys / 6288 entries zero missing",
          st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288
          and all(v == 0 for v in (cov.get("missing") or {}).values()), (cov.get("keyCount"), cov.get("entriesTotal")))

    print("== ② 夹具：仓库/库区/两库位 + 5 物料 + 库存/批次/SN/销售订单 ==")
    wh = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T27测试仓-" + SUF}, admin)[1].get("data") or {}
    wh_id, wh_code = str(wh.get("warehouse_id") or ""), wh.get("warehouse_code") or ""
    area = call("/api/v1/erp/wm/storagearea", "POST", {
        "warehouseId": wh_id, "areaName": "T27A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin)[1].get("data") or {}
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    locs = []
    for name in ["T27L1", "T27L2"]:
        locs.append(call("/api/v1/erp/wm/storagelocation", "POST", {
            "areaId": area_id, "locationName": name, "enableFlag": 1}, admin)[1].get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    check("fixture warehouse/area/2 locations", bool(wh_id and area_id and loc1_id and loc2_id), (wh_id, loc1_id))

    psql(
        "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, "
        "allow_mixed_lot, tracking_version, tracking_stage, base_uom_id, status, is_serial_manage, is_batch_manage, "
        "inspection_required, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M1}, 'T27M1-{SUF}', 'T27普通物料', 'T27-P', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, 0, 0, 0, '000000', now(), '0'),"
        f"({M2}, 'T27M2-{SUF}', 'T27批次物料', 'T27-B', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 1, 0, 0, 0, 0, '000000', now(), '0'),"
        f"({M3}, 'T27M3-{SUF}', 'T27检验物料', 'T27-Q', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 1, 0, 0, 0, '000000', now(), '0'),"
        f"({M4}, 'T27M4-{SUF}', 'T27序列物料', 'T27-S', 1, 1, 0, 2, 'STRICT', 26, 1, 1, 0, 0, 0, 0, 0, '000000', now(), '0'),"
        f"({M5}, 'T27M5-{SUF}', 'T27预留物料', 'T27-R', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO wm_batch (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, "
        f"warehouse_id, warehouse_code, warehouse_name, quantity, received_qty, issued_qty, status, qc_status, del_flag, create_time) VALUES "
        f"({B1}, '000000', 'T27B1-{SUF}', {M2}, 'T27M2-{SUF}', 'T27批次物料', 'T27-B', {wh_id}, '{wh_code}', 'T27仓', 8, 8, 0, 'ACTIVE', 'QUALIFIED', '0', now());"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, "
        f"base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, "
        f"location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, "
        f"tracking_version, sn_id, active_sn_id, recpt_date, del_flag, create_time) VALUES "
        f"({S1}, '000000', 1, {M1}, 'T27M1-{SUF}', 'T27普通物料', 'T27-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 10, 0, 10, 100, 0, 1, 1, NULL, NULL, '2026-12-01', '0', now()),"
        f"({S2}, '000000', 1, {M1}, 'T27M1-{SUF}', 'T27普通物料', 'T27-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc2_id}, '{loc2_code}', 'T27L2', 6, 0, 12, 72, 0, 1, 1, NULL, NULL, '2026-12-01', '0', now()),"
        f"({S3}, '000000', 1, {M1}, 'T27M1-{SUF}', 'T27普通物料', 'T27-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 0, 0, 10, 0, 0, 1, 1, NULL, NULL, '2026-12-01', '0', now()),"
        f"({S4}, '000000', 1, {M1}, 'T27M1-{SUF}', 'T27普通物料', 'T27-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 2, 0, 10, 20, 1, 1, 1, NULL, NULL, '2026-12-01', '0', now()),"
        f"({S5}, '000000', 1, {M2}, 'T27M2-{SUF}', 'T27批次物料', 'T27-B', '26', '件', {B1}, 'T27B1-{SUF}', {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 8, 0, 4, 32, 0, 1, 1, NULL, NULL, '2026-12-01', '0', now()),"
        f"({S6}, '000000', 1, {M3}, 'T27M3-{SUF}', 'T27检验物料', 'T27-Q', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 4, 0, 5, 20, 0, 1, 1, NULL, NULL, '2026-12-01', '0', now()),"
        f"({S7}, '000000', 1, {M4}, 'T27M4-{SUF}', 'T27序列物料', 'T27-S', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 1, 0, 20, 20, 0, 1, 2, {SN1}, {SN1}, '2026-12-01', '0', now()),"
        f"({S8}, '000000', 1, {M4}, 'T27M4-{SUF}', 'T27序列物料', 'T27-S', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 1, 0, 20, 20, 0, 1, 2, {SN2}, {SN2}, '2026-12-01', '0', now()),"
        f"({S9}, '000000', 1, {M5}, 'T27M5-{SUF}', 'T27预留物料', 'T27-R', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 20, 0, 5, 100, 0, 1, 1, NULL, NULL, '2026-12-01', '0', now()),"
        f"({S10}, '000000', 1, {M1}, 'T27M1-{SUF}', 'T27普通物料', 'T27-P', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc1_id}, '{loc1_code}', 'T27L1', 3, 0, 10, 30, 0, 1, 1, NULL, NULL, '2026-12-10', '0', now()),"
        f"({S11}, '000000', 1, {M3}, 'T27M3-{SUF}', 'T27检验物料', 'T27-Q', '26', '件', NULL, NULL, {wh_id}, '{wh_code}', 'T27仓', {area_id}, '{area_code}', 'T27A区', {loc2_id}, '{loc2_code}', 'T27L2', 2, 0, 6, 12, 0, 1, 1, NULL, NULL, '2026-12-01', '0', now());"
        f"INSERT INTO wm_sn (sn_id, tenant_id, sn_code, material_id, material_code, material_name, material_spec, "
        f"warehouse_id, warehouse_code, warehouse_name, location_id, location_code, stock_id, status, identity_version, del_flag, create_time) VALUES "
        f"({SN1}, '000000', 'T27SN1-{SUF}', {M4}, 'T27M4-{SUF}', 'T27序列物料', 'T27-S', {wh_id}, '{wh_code}', 'T27仓', {loc1_id}, '{loc1_code}', {S7}, 'IN_STOCK', 1, '0', now()),"
        f"({SN2}, '000000', 'T27SN2-{SUF}', {M4}, 'T27M4-{SUF}', 'T27序列物料', 'T27-S', {wh_id}, '{wh_code}', 'T27仓', {loc1_id}, '{loc1_code}', {S8}, 'IN_STOCK', 1, '0', now());"
        f"INSERT INTO so_sales_order_header (so_id, tenant_id, so_no, client_id, client_name, order_status, del_flag, create_time) VALUES "
        f"({SO1}, '000000', 'SO-T27-1-{SUF}', 1, 'T27客户', 'CONFIRMED', '0', now()),"
        f"({SO2}, '000000', 'SO-T27-2-{SUF}', 1, 'T27客户', 'CONFIRMED', '0', now()),"
        f"({SO3}, '000000', 'SO-T27-3-{SUF}', 1, 'T27客户', 'CONFIRMED', '0', now());"
        f"INSERT INTO so_sales_order_line (line_id, tenant_id, so_id, line_no, material_id, material_code, material_name, "
        f"ordered_qty, delivered_qty, reserved_qty, line_status, unit, unit_price, del_flag, create_time) VALUES "
        f"({SL1}, '000000', {SO1}, '1', {M1}, 'T27M1-{SUF}', 'T27普通物料', 10, 0, 0, 'CONFIRMED', '件', 10, '0', now()),"
        f"({SL2}, '000000', {SO1}, '2', {M3}, 'T27M3-{SUF}', 'T27检验物料', 5, 0, 0, 'CONFIRMED', '件', 10, '0', now()),"
        f"({SL3}, '000000', {SO1}, '3', {M1}, 'T27M1-{SUF}', 'T27普通物料', 10, 0, 0, 'CONFIRMED', '件', 10, '0', now()),"
        f"({SL4}, '000000', {SO2}, '1', {M5}, 'T27M5-{SUF}', 'T27预留物料', 50, 0, 0, 'CONFIRMED', '件', 10, '0', now()),"
        f"({SL5}, '000000', {SO3}, '1', {M4}, 'T27M4-{SUF}', 'T27序列物料', 5, 0, 0, 'CONFIRMED', '件', 5, '0', now());"
    )
    check("fixture materials/stock/batch/sn/so inserted",
          psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id IN ({STOCKS})") == str(len(STOCKS.split(",")))
          and psql(f"SELECT COUNT(*) FROM so_sales_order_line WHERE line_id IN ({SLS})") == "5")

    try:
        print("== ③ 库存清单 WmMaterialStockController（7） ==")
        st, r = call(f"/api/v1/erp/wm/stock/list?warehouseId={wh_id}&page=1&pageSize=50", token=admin)
        data = r.get("data") or {}
        items = data.get("items") or []
        check("stock/list paginated with items", st == 200 and data.get("total", 0) >= 9 and len(items) >= 9, (st, data.get("total")))
        codes = {str(i.get("stock_id")) for i in items}
        check("stock/list contains fixture rows", {S1, S2, S4, S9}.issubset(codes), codes)
        st, r = call(f"/api/v1/erp/wm/stock/list?warehouseId={wh_id}&showZeroStock=false", token=admin)
        ids = {str(i.get("stock_id")) for i in ((r.get("data") or {}).get("items") or [])}
        check("stock/list showZeroStock=false hides zero stock row", st == 200 and S3 not in ids, ids)
        st, r = call(f"/api/v1/erp/wm/stock/list?warehouseId={wh_id}&materialCode=T27M1-{SUF}&materialName=%E6%99%AE%E9%80%9A", token=admin)
        items = (r.get("data") or {}).get("items") or []
        check("stock/list materialCode/materialName filters", st == 200 and len(items) == 5 and all(i.get("material_id") == int(M1) for i in items), len(items))
        st, r = call(f"/api/v1/erp/wm/stock/list?categoryTreeId=1&warehouseId={wh_id}", token=admin)
        check("stock/list categoryTreeId scope", st == 200 and (r.get("data") or {}).get("total", 0) >= 9, (st, (r.get("data") or {}).get("total")))
        st, r = call(f"/api/v1/erp/wm/stock/list?warehouseId={wh_id}&frozenFlag=1", token=admin)
        items = (r.get("data") or {}).get("items") or []
        check("stock/list frozenFlag filter", st == 200 and len(items) == 1 and str(items[0].get("stock_id")) == S4, len(items))
        st, r = call(f"/api/v1/erp/wm/stock/{S1}", token=admin)
        check("stock/{id} detail", st == 200 and str((r.get("data") or {}).get("stock_id")) == S1 and (r.get("data") or {}).get("material_code") == f"T27M1-{SUF}", (st, r))
        st, r = call("/api/v1/erp/wm/stock/999999999", token=admin)
        check("stock/{id} missing 404", st == 404, st)
        st, hdr, raw = call_raw(f"/api/v1/erp/wm/stock/export?warehouseId={wh_id}", "POST", token=admin)
        check("stock/export xlsx", st == 200 and "spreadsheetml" in (hdr.get("Content-Type") or hdr.get("content-type") or "") and len(raw) > 200, (st, len(raw)))
        st, r = call("/api/v1/erp/wm/stock", "POST", {"materialId": int(M1), "warehouseId": int(wh_id), "stockQuantity": 1}, admin)
        check("stock POST rejected (source-doc guard)", st == 400 and "来源单据" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/stock", "PUT", {"stockId": int(S1), "stockQuantity": 99}, admin)
        check("stock PUT rejected (source-doc guard)", st == 400 and "来源单据" in msg_of(r), (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/stock/{S1}", "DELETE", token=admin)
        check("stock DELETE rejected (source-doc guard)", st == 400 and "来源单据" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/stock/categoryStocks/1", token=admin)
        cd = r.get("data") or {}
        check("stock/categoryStocks returns categories + stocks",
              st == 200 and isinstance(cd.get("categories"), list) and len(cd["categories"]) >= 1
              and isinstance(cd.get("stocks"), list) and len(cd["stocks"]) >= 9, (st, len(cd.get("categories") or []), len(cd.get("stocks") or [])))
        st, r = call(f"/api/v1/erp/wm/stock/availability?materialId={M1}&warehouseId={wh_id}", token=admin)
        av = r.get("data") or {}
        lots = av.get("lots") or []
        check("stock/availability computes on_hand/reserved/eligible/frozen",
              st == 200 and float(av.get("on_hand_qty") or 0) == 21 and float(av.get("reserved_qty") or 0) == 0
              and float(av.get("eligible_qty") or 0) == 19 and float(av.get("frozen_qty") or 0) == 2
              and av.get("policy_version") == "STOCK_ELIGIBILITY_V3" and len(lots) == 5, (st, av.get("on_hand_qty"), av.get("eligible_qty"), av.get("frozen_qty"), len(lots)))
        frozen_lot = [l for l in lots if str(l.get("stock_id")) == S4]
        check("availability frozen lot carries FROZEN reason", bool(frozen_lot) and "FROZEN" in (frozen_lot[0].get("reasons") or []), frozen_lot)
        st, r = call(f"/api/v1/erp/wm/stock/availability?materialId=0", token=admin)
        check("availability invalid material 400", st == 400, st)

        print("== ④ 仓库孪生 WmWarehouseTwinController（2） ==")
        st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}/twin", token=admin)
        tw = r.get("data") or {}
        wh_obj = tw.get("warehouse") or {}
        areas = wh_obj.get("areas") or []
        loc_rows = areas[0].get("locations") if areas else []
        tw_items = tw.get("items") or []
        check("twin snapshot returns warehouse/areas/locations/items",
              st == 200 and tw.get("inventory_visible") is True and tw.get("truncated") is False
              and len(areas) == 1 and len(loc_rows or []) == 2 and wh_obj.get("total_locations") == 2
              and len(tw_items) >= 7 and bool(tw.get("as_of")), (st, len(areas), len(loc_rows or []), len(tw_items)))
        check("twin location status computed",
              sorted(l.get("status") for l in (loc_rows or [])) == ["LOCKED", "OCCUPIED"]
              and wh_obj.get("occupied_locations") == 1 and wh_obj.get("locked_locations") == 1,
              [l.get("status") for l in (loc_rows or [])])
        st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}/twin/items/STOCK/{S1}", token=admin)
        item = r.get("data") or {}
        check("twin STOCK item detail", st == 200 and str(item.get("stock_id")) == S1 and item.get("master_matched") in (True, 1)
              and item.get("batch_matched") in (False, 0), (st, item))
        st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}/twin/items/SN/{SN1}", token=admin)
        sn_item = r.get("data") or {}
        check("twin SN item detail", st == 200 and str(sn_item.get("sn_id")) == SN1 and (sn_item.get("sn_code") or "").startswith("T27SN1"), (st, sn_item))
        st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}/twin/items/STOCK/{S3}", token=admin)
        check("twin zero stock item 404", st == 404, st)
        st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}/twin/items/BAD/1", token=admin)
        check("twin invalid kind 400", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/warehouse/999999999/twin", token=admin)
        check("twin missing warehouse 404", st == 404, st)

        print("== ⑤ 杂项出库 WmMiscIssueController（7） ==")
        st, r = call("/api/v1/erp/wm/miscissue", "POST", {
            "issueType": "OTHER", "warehouseId": int(wh_id), "issueDate": "2026-12-22", "remark": "T27杂项出库1",
            "lines": [{"materialId": int(M1), "quantity": 3, "unitPrice": "10", "locationId": int(loc1_id)}],
        }, admin)
        mi = r.get("data") or {}
        mi_id = str(mi.get("issue_id") or "")
        check("miscissue create DRAFT with lines", st == 200 and mi.get("status") == "DRAFT" and len(mi.get("lines") or []) == 1
              and bool(mi.get("issue_code")), (st, mi))
        st, r = call(f"/api/v1/erp/wm/miscissue/list?status=DRAFT&issueCode={mi.get('issue_code')}", token=admin)
        check("miscissue list filters", st == 200 and (r.get("data") or {}).get("total") == 1, (st, (r.get("data") or {}).get("total")))
        st, r = call(f"/api/v1/erp/wm/miscissue/{mi_id}", token=admin)
        check("miscissue get detail", st == 200 and len((r.get("data") or {}).get("lines") or []) == 1, st)
        st, r = call("/api/v1/erp/wm/miscissue", "PUT", {
            "issueId": int(mi_id), "warehouseId": int(wh_id), "issueType": "OTHER", "remark": "T27杂项出库1改",
            "lines": [{"materialId": int(M1), "quantity": 4, "unitPrice": "10", "locationId": int(loc1_id)}],
        }, admin)
        check("miscissue update replaces lines", st == 200 and float((r.get("data") or {}).get("lines", [{}])[0].get("quantity") or 0) == 4, (st, r.get("data")))
        st, hdr, raw = call_raw(f"/api/v1/erp/wm/miscissue/export?warehouseId={wh_id}", "POST", token=admin)
        check("miscissue export xlsx", st == 200 and len(raw) > 100, (st, len(raw)))
        st, r = call(f"/api/v1/erp/wm/miscissue/execute/{mi_id}", "PUT", token=admin)
        mi = r.get("data") or {}
        s1_qty = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}")
        tx_row = psql(f"SELECT tx_type||'|'||tx_quantity::text||'|'||source_doc_code FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_MISC_ISSUE' AND source_doc_id={mi_id} LIMIT 1")
        check("miscissue execute posts stock & MISC_OUT tx",
              st == 200 and mi.get("status") == "EXECUTED" and float(s1_qty) == 6.0
              and tx_row.startswith("MISC_OUT|4") and mi.get("issue_code") in tx_row, (st, mi.get("status"), s1_qty, tx_row))
        st, r = call(f"/api/v1/erp/wm/miscissue/execute/{mi_id}", "PUT", token=admin)
        tx_cnt = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_MISC_ISSUE' AND source_doc_id={mi_id}")
        check("miscissue execute idempotent (no double posting)", st == 200 and (r.get("data") or {}).get("status") == "EXECUTED" and tx_cnt == "1", (st, tx_cnt))
        st, r = call(f"/api/v1/erp/wm/miscissue/{mi_id}", "DELETE", token=admin)
        check("miscissue delete executed rejected", st == 400, st)
        st, r = call("/api/v1/erp/wm/miscissue", "POST", {
            "issueType": "OTHER", "warehouseId": int(wh_id), "remark": "T27杂项出库2",
            "lines": [{"materialId": int(M1), "quantity": 1, "unitPrice": "10"}],
        }, admin)
        mi2 = str((r.get("data") or {}).get("issue_id") or "")
        st, r = call(f"/api/v1/erp/wm/miscissue/{mi2}", "DELETE", token=admin)
        deleted = psql(f"SELECT del_flag FROM wm_misc_issue WHERE issue_id={mi2}")
        check("miscissue delete draft soft-deletes", st == 200 and deleted == "1", (st, deleted))
        st, r = call("/api/v1/erp/wm/miscissue", "POST", {
            "issueType": "OTHER", "warehouseId": int(wh_id), "remark": "T27杂项出库3",
            "lines": [{"materialId": int(M1), "quantity": 9999, "unitPrice": "10"}],
        }, admin)
        mi3 = str((r.get("data") or {}).get("issue_id") or "")
        st, r = call(f"/api/v1/erp/wm/miscissue/execute/{mi3}", "PUT", token=admin)
        st3 = psql(f"SELECT status FROM wm_misc_issue WHERE issue_id={mi3}")
        check("miscissue execute insufficient stock rejected & rolled back", st == 400 and st3 == "DRAFT", (st, st3, msg_of(r)))
        st, r = call("/api/v1/erp/wm/miscissue", "POST", {"warehouseId": int(wh_id), "lines": []}, buyer)
        check("buyer denied 403 on miscissue write", st == 403, st)
        st, r = call(f"/api/v1/erp/wm/miscissue/list?warehouseId={wh_id}", token=keeper)
        check("keeper can list miscissue", st == 200, st)

        print("== ⑥ 杂项入库 WmMiscRecptController（7） ==")
        st, r = call("/api/v1/erp/wm/miscrecpt", "POST", {
            "recptType": "OTHER", "warehouseId": int(wh_id), "areaId": int(area_id), "recptDate": "2026-12-22",
            "remark": "T27杂项入库1",
            "lines": [{"materialId": int(M1), "quantity": 5, "unitPrice": "8", "locationId": int(loc2_id)},
                      {"materialId": int(M2), "quantity": 2, "unitPrice": "4", "batchId": int(B1), "locationId": int(loc1_id)}],
        }, admin)
        mr = r.get("data") or {}
        mr_id = str(mr.get("recpt_id") or "")
        check("miscrecpt create DRAFT with 2 lines", st == 200 and mr.get("status") == "DRAFT" and len(mr.get("lines") or []) == 2, (st, mr))
        st, r = call(f"/api/v1/erp/wm/miscrecpt/list?status=DRAFT&recptCode={mr.get('recpt_code')}", token=admin)
        check("miscrecpt list filters", st == 200 and (r.get("data") or {}).get("total") == 1, st)
        st, r = call(f"/api/v1/erp/wm/miscrecpt/{mr_id}", token=admin)
        check("miscrecpt get detail", st == 200 and len((r.get("data") or {}).get("lines") or []) == 2, st)
        st, hdr, raw = call_raw(f"/api/v1/erp/wm/miscrecpt/export?warehouseId={wh_id}", "POST", token=admin)
        check("miscrecpt export xlsx", st == 200 and len(raw) > 100, (st, len(raw)))
        st, r = call(f"/api/v1/erp/wm/miscrecpt/execute/{mr_id}", "PUT", token=admin)
        mr = r.get("data") or {}
        s2_qty = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S2}")
        s5_qty = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S5}")
        b1_recv = psql(f"SELECT received_qty::text FROM wm_batch WHERE batch_id={B1}")
        mr_tx = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND tx_type='MISC_IN' AND source_doc_id={mr_id}")
        check("miscrecpt execute adds stock & MISC_IN tx & batch received",
              st == 200 and mr.get("status") == "EXECUTED" and float(s2_qty) == 11.0 and float(s5_qty) == 10.0
              and float(b1_recv) == 10.0 and mr_tx == "2", (st, mr.get("status"), s2_qty, s5_qty, b1_recv, mr_tx))
        st, r = call(f"/api/v1/erp/wm/miscrecpt/execute/{mr_id}", "PUT", token=admin)
        mr_tx2 = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND tx_type='MISC_IN' AND source_doc_id={mr_id}")
        check("miscrecpt execute idempotent", st == 200 and mr_tx2 == "2", (st, mr_tx2))
        st, r = call("/api/v1/erp/wm/miscrecpt", "POST", {
            "recptType": "OTHER", "warehouseId": int(wh_id), "remark": "T27杂项入库2",
            "lines": [{"materialId": int(M2), "quantity": 1, "unitPrice": "4"}],
        }, admin)
        mr2 = str((r.get("data") or {}).get("recpt_id") or "")
        st, r = call(f"/api/v1/erp/wm/miscrecpt/execute/{mr2}", "PUT", token=admin)
        check("miscrecpt batch-managed material requires batch", st == 400 and "批次" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/miscrecpt", "PUT", {
            "recptId": int(mr_id), "warehouseId": int(wh_id), "remark": "x", "lines": [],
        }, admin)
        check("miscrecpt update executed rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/miscrecpt/{mr2}", "DELETE", token=admin)
        check("miscrecpt delete draft", st == 200 and psql(f"SELECT del_flag FROM wm_misc_recpt WHERE recpt_id={mr2}") == "1", st)

        print("== ⑦ 库存调拨 WmTransferController（10） ==")
        st, r = call("/api/v1/erp/wm/transfer", "POST", {
            "fromWarehouseId": int(wh_id), "toWarehouseId": int(wh_id), "transferType": "NORMAL",
            "remark": "T27调拨1",
            "lines": [{"materialId": int(M1), "quantity": 2, "fromLocationId": int(loc1_id), "toLocationId": int(loc2_id)}],
        }, admin)
        tr = r.get("data") or {}
        tr_id = str(tr.get("transfer_id") or "")
        line = (tr.get("lines") or [{}])[0]
        check("transfer create DRAFT with resolved locations",
              st == 200 and tr.get("status") == "DRAFT" and float(tr.get("total_quantity") or 0) == 2
              and str(line.get("from_location_id")) == loc1_id and str(line.get("to_location_id")) == loc2_id
              and tr.get("desktop_executable") is False, (st, tr))
        st, r = call(f"/api/v1/erp/wm/transfer/list?status=DRAFT&transferNo={tr.get('transfer_no')}", token=admin)
        check("transfer list filters", st == 200 and (r.get("data") or {}).get("total") == 1, st)
        st, r = call(f"/api/v1/erp/wm/transfer/{tr_id}", token=admin)
        check("transfer get detail", st == 200 and len((r.get("data") or {}).get("lines") or []) == 1, st)
        st, hdr, raw = call_raw(f"/api/v1/erp/wm/transfer/export?keyword=T27", "POST", token=admin)
        check("transfer export xlsx", st == 200 and len(raw) > 100, (st, len(raw)))
        st, r = call("/api/v1/erp/wm/transfer", "PUT", {
            "transferId": int(tr_id), "fromWarehouseId": int(wh_id), "toWarehouseId": int(wh_id), "remark": "T27调拨1改",
            "lines": [{"materialId": int(M1), "quantity": 1, "fromLocationId": int(loc1_id), "toLocationId": int(loc2_id)}],
        }, admin)
        check("transfer update replaces lines", st == 200 and float((r.get("data") or {}).get("total_quantity") or 0) == 1, (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/transfer", "POST", {
            "fromWarehouseId": int(wh_id), "toWarehouseId": int(wh_id), "remark": "T27调拨坏",
            "lines": [{"materialId": int(M1), "quantity": 1, "fromLocationId": int(loc1_id), "toLocationId": int(loc1_id)}],
        }, admin)
        check("transfer same location rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/transfer", "POST", {
            "fromWarehouseId": int(wh_id), "toWarehouseId": int(wh_id), "remark": "T27调拨空", "lines": [],
        }, admin)
        check("transfer empty lines rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/transfer/{tr_id}/submit", "POST", {}, admin)
        check("transfer submit requires flow", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/transfer/{tr_id}/submit", "POST", {"selectFlowId": 7}, admin)
        check("transfer submit sets APPROVED", st == 200 and (r.get("data") or {}).get("status") == "APPROVED", (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/transfer/{tr_id}/proc", token=admin)
        check("transfer proc returns flow id", st == 200 and str(r.get("data")) == "7", (st, r.get("data")))
        s1_before = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}"))
        s2_before = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S2}"))
        st, r = call(f"/api/v1/erp/wm/transfer/execute/{tr_id}", "PUT", token=admin)
        s1_after = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}"))
        s2_after = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S2}"))
        tr_tx = psql(f"SELECT string_agg(tx_type, ',' ORDER BY tx_id) FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_TRANSFER' AND source_doc_id={tr_id}")
        check("transfer execute moves stock & paired TRANSFER_OUT/IN tx",
              st == 200 and (r.get("data") or {}).get("status") == "EXECUTED"
              and s1_after == s1_before - 1 and s2_after == s2_before + 1
              and tr_tx == "TRANSFER_OUT,TRANSFER_IN", (st, s1_before, s1_after, s2_before, s2_after, tr_tx))
        st, r = call(f"/api/v1/erp/wm/transfer/execute/{tr_id}", "PUT", token=admin)
        check("transfer execute twice rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/transfer", "POST", {
            "fromWarehouseId": int(wh_id), "toWarehouseId": int(wh_id), "remark": "T27调拨2",
            "lines": [{"materialId": int(M1), "quantity": 1, "fromLocationId": int(loc1_id), "toLocationId": int(loc2_id)}],
        }, admin)
        tr2 = str((r.get("data") or {}).get("transfer_id") or "")
        call(f"/api/v1/erp/wm/transfer/{tr2}/submit", "POST", {"selectFlowId": 7}, admin)
        tx_any = psql(f"SELECT tx_id FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_TRANSFER' AND source_doc_id={tr_id} ORDER BY tx_id LIMIT 1")
        st, r = call(f"/api/v1/erp/wm/transfer/{tr2}/takeoff/cancel", "PUT", {"reason": "T27归位", "rows": []}, admin)
        check("transfer cancel takeoff requires rows", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/transfer/{tr2}/takeoff/cancel", "PUT", {
            "reason": "T27归位", "rows": [{"reservationTxId": int(tx_any or 1), "stockId": int(S1), "locationCode": loc1_code, "quantity": 1}],
        }, admin)
        check("transfer cancel takeoff clears takeoff & keeps APPROVED", st == 200 and (r.get("data") or {}).get("status") == "APPROVED", (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/transfer/{tr2}", "DELETE", token=admin)
        check("transfer delete approved rejected", st == 400, st)
        st, r = call("/api/v1/erp/wm/transfer", "POST", {
            "fromWarehouseId": int(wh_id), "toWarehouseId": int(wh_id), "remark": "T27调拨3",
            "lines": [{"materialId": int(M1), "quantity": 1, "fromLocationId": int(loc1_id), "toLocationId": int(loc2_id)}],
        }, admin)
        tr3 = str((r.get("data") or {}).get("transfer_id") or "")
        st, r = call(f"/api/v1/erp/wm/transfer/{tr3}", "DELETE", token=admin)
        check("transfer delete draft soft-deletes", st == 200 and psql(f"SELECT del_flag FROM wm_transfer WHERE transfer_id={tr3}") == "1", st)

        print("== ⑧ 库存预留 WmStockReservationController（5） ==")
        st, r = call("/api/v1/erp/wm/reservation/available/9900001905", token=admin)
        check("reservation available before reserve = 20", st == 200 and float(r.get("data") or 0) == 20.0, (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/reservation/reserve", "POST", {
            "materialId": int(M5), "warehouseId": int(wh_id), "reserveQty": 6,
            "sourceDocType": "SALES_ORDER", "sourceDocId": int(SO2), "sourceDocLineId": int(SL4),
        }, admin)
        s9_res = float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={S9}"))
        so_res = float(psql(f"SELECT reserved_qty::text FROM so_sales_order_line WHERE line_id={SL4}"))
        res_tx = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND tx_type='RESERVE' AND source_doc_type='SALES_ORDER' AND source_doc_id={SO2} AND material_stock_id={S9}")
        check("reservation reserve FIFO updates stock & SO line & RESERVE tx",
              st == 200 and float(r.get("data") or 0) == 6.0 and s9_res == 6.0 and so_res == 6.0 and res_tx == "1",
              (st, r.get("data"), s9_res, so_res, res_tx))
        st, r = call("/api/v1/erp/wm/reservation/available/9900001905", token=admin)
        check("reservation available after reserve = 14", st == 200 and float(r.get("data") or 0) == 14.0, r.get("data"))
        st, r = call(f"/api/v1/erp/wm/reservation/summary?warehouseId={wh_id}&materialId={M5}", token=admin)
        summ = (r.get("data") or {}).get("items") or []
        check("reservation summary shows reserved quantity", st == 200 and len(summ) == 1 and float(summ[0].get("reserved_quantity") or 0) == 6.0, (st, summ))
        st, r = call(f"/api/v1/erp/wm/reservation/list?sourceDocType=SALES_ORDER&sourceDocId={SO2}", token=admin)
        led = (r.get("data") or {}).get("items") or []
        check("reservation list ledger returns RESERVE row", st == 200 and (r.get("data") or {}).get("total") == 1 and led[0].get("tx_type") == "RESERVE", (st, led[:1]))
        st, r = call("/api/v1/erp/wm/reservation/list?txType=OTHER", token=admin)
        check("reservation list rejects non-ledger tx type", st == 400, st)
        st, r = call("/api/v1/erp/wm/reservation/reserve", "POST", {
            "materialId": int(M5), "warehouseId": int(wh_id), "reserveQty": 0,
            "sourceDocType": "SALES_ORDER", "sourceDocId": int(SO2), "sourceDocLineId": int(SL4),
        }, admin)
        check("reservation invalid quantity 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/reservation/reserve", "POST", {
            "materialId": int(M5), "warehouseId": int(wh_id), "reserveQty": 2,
            "sourceDocType": "PURCHASE", "sourceDocId": 1,
        }, admin)
        check("reservation unsupported source 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/reservation/reserve", "POST", {
            "materialId": int(M5), "warehouseId": int(wh_id), "reserveQty": 999,
            "sourceDocType": "SALES_ORDER", "sourceDocId": int(SO2), "sourceDocLineId": int(SL4),
        }, admin)
        check("reservation insufficient rejected", st == 400 and float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={S9}")) == 6.0, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/reservation/unreserve", "POST", {
            "sourceDocType": "SALES_ORDER", "sourceDocId": int(SO2), "sourceDocLineId": int(SL4),
            "releaseScope": "LINE", "confirmed": False,
        }, admin)
        check("reservation unreserve requires confirmation", st == 400, st)
        st, r = call("/api/v1/erp/wm/reservation/unreserve", "POST", {
            "sourceDocType": "SALES_ORDER", "sourceDocId": int(SO2), "releaseScope": "LINE", "confirmed": True,
        }, admin)
        check("reservation unreserve scope/line mismatch 400", st == 400, st)
        st, r = call("/api/v1/erp/wm/reservation/unreserve", "POST", {
            "sourceDocType": "SALES_ORDER", "sourceDocId": int(SO2), "sourceDocLineId": int(SL4),
            "releaseScope": "LINE", "confirmed": True,
        }, admin)
        s9_res2 = float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={S9}"))
        so_res2 = float(psql(f"SELECT reserved_qty::text FROM so_sales_order_line WHERE line_id={SL4}"))
        un_tx = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND tx_type='UNRESERVE' AND source_doc_id={SO2}")
        check("reservation unreserve releases stock & SO line & writes UNRESERVE tx",
              st == 200 and float(r.get("data") or 0) == 6.0 and s9_res2 == 0.0 and so_res2 == 0.0 and un_tx == "1",
              (st, r.get("data"), s9_res2, so_res2, un_tx))

        print("== ⑨ 销售出库 WmSalesIssueController（13） ==")
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {
            "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "issueDate": "2026-12-22", "remark": "T27销售1",
            "lines": [{"materialId": int(M1), "sourceDocLineId": int(SL1), "quantityIssue": 2, "unitPrice": "10"}],
        }, admin)
        si = r.get("data") or {}
        si_id = str(si.get("issue_id") or "")
        si_line = (si.get("lines") or [{}])[0]
        check("salesIssue create DRAFT with totals & detail_version",
              st == 200 and si.get("status") == "DRAFT" and float(si.get("total_quantity") or 0) == 2
              and float(si.get("total_amount") or 0) == 20 and bool(si_line.get("detail_version"))
              and si_line.get("serial_ids") == [], (st, si))
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {
            "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "remark": "T27销售坏来源",
            "lines": [{"materialId": int(M1), "sourceDocLineId": int(SL2), "quantityIssue": 1, "unitPrice": "10"}],
        }, admin)
        check("salesIssue create rejects mismatched SO source line", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/list?soId={SO1}&status=DRAFT", token=admin)
        check("salesIssue list filters", st == 200 and (r.get("data") or {}).get("total") == 1, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si_id}", token=admin)
        check("salesIssue get detail with line detail_version", st == 200 and bool((((r.get("data") or {}).get("lines") or [{}])[0]).get("detail_version")), st)
        st, hdr, raw = call_raw(f"/api/v1/erp/wm/salesIssue/export?warehouseId={wh_id}", "POST", token=admin)
        check("salesIssue export xlsx", st == 200 and len(raw) > 100, (st, len(raw)))
        st, r = call("/api/v1/erp/wm/salesIssue", "PUT", {
            "issueId": int(si_id), "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "remark": "T27销售1改",
            "lines": [{"materialId": int(M1), "sourceDocLineId": int(SL1), "quantityIssue": 3, "unitPrice": "10"}],
        }, admin)
        check("salesIssue update updates totals", st == 200 and float((r.get("data") or {}).get("total_quantity") or 0) == 3, (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si_id}/submit", "POST", {}, admin)
        check("salesIssue submit requires flow", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si_id}/submit", "POST", {"selectFlowId": 5}, admin)
        check("salesIssue submit sets APPROVED", st == 200 and (r.get("data") or {}).get("status") == "APPROVED", (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si_id}/proc", token=admin)
        check("salesIssue proc returns flow id", st == 200 and str(r.get("data")) == "5", (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/salesIssue", "PUT", {
            "issueId": int(si_id), "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "remark": "T27销售1改2",
            "lines": [{"materialId": int(M1), "sourceDocLineId": int(SL1), "quantityIssue": 3, "unitPrice": "10"}],
        }, admin)
        check("salesIssue update approved rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/confirm/{si_id}", "PUT", token=admin)
        check("salesIssue confirm -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", (st, r.get("data")))
        s1_before = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}"))
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{si_id}", "PUT", token=admin)
        s1_after = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}"))
        so_line_qty = psql(f"SELECT delivered_qty::text||'|'||fulfilled_qty::text||'|'||line_status FROM so_sales_order_line WHERE line_id={SL1}")
        so_parts = so_line_qty.split("|") if so_line_qty else ["", "", ""]
        sales_tx = psql(f"SELECT hash_agg FROM (SELECT string_agg(tx_type||':'||tx_quantity::text, ',' ORDER BY tx_id) AS hash_agg FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_SALES_ISSUE' AND source_doc_id={si_id}) x")
        check("salesIssue complete deducts stock & SALES_OUT tx & writeback SO line",
              st == 200 and (r.get("data") or {}).get("status") == "COMPLETED" and s1_after == s1_before - 3
              and len(so_parts) == 3 and float(so_parts[0] or 0) == 3.0 and float(so_parts[1] or 0) == 3.0
              and so_parts[2] == "PARTIALLY_FULFILLED" and "SALES_OUT:3" in sales_tx,
              (st, msg_of(r), (r.get("data") or {}).get("status"), s1_before, s1_after, so_line_qty, sales_tx))
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{si_id}", "PUT", token=admin)
        check("salesIssue complete twice rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si_id}", "DELETE", token=admin)
        check("salesIssue delete completed rejected", st == 400, st)
        # 拣货更正 + 指定库存扣减
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {
            "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "issueDate": "2026-12-22", "remark": "T27销售2",
            "lines": [{"materialId": int(M1), "sourceDocLineId": int(SL3), "quantityIssue": 1, "unitPrice": "10"}],
        }, admin)
        si2 = r.get("data") or {}
        si2_id = str(si2.get("issue_id") or "")
        si2_line = (si2.get("lines") or [{}])[0]
        si2_line_id = str(si2_line.get("line_id") or "")
        dv = si2_line.get("detail_version") or ""
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si2_id}/picking", "PUT", {
            "lineId": int(si2_line_id), "detailVersion": dv, "keepCoordinates": False, "stockId": int(S2),
        }, admin)
        check("salesIssue picking on DRAFT rejected", st == 400, st)
        call(f"/api/v1/erp/wm/salesIssue/{si2_id}/submit", "POST", {"selectFlowId": 5}, admin)
        call(f"/api/v1/erp/wm/salesIssue/confirm/{si2_id}", "PUT", token=admin)
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si2_id}/picking", "PUT", {
            "lineId": int(si2_line_id), "detailVersion": "bogus", "keepCoordinates": False, "stockId": int(S2),
        }, admin)
        check("salesIssue picking stale detailVersion rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si2_id}/picking", "PUT", {
            "lineId": int(si2_line_id), "detailVersion": dv, "keepCoordinates": True, "stockId": int(S2),
        }, admin)
        check("salesIssue picking keep+stock conflict rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si2_id}/picking", "PUT", {
            "lineId": int(si2_line_id), "detailVersion": dv, "serialIds": [int(SN1)],
        }, admin)
        check("salesIssue picking serialIds on quantity line rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si2_id}/picking", "PUT", {
            "lineId": int(si2_line_id), "detailVersion": dv, "keepCoordinates": False, "stockId": int(S2),
        }, admin)
        picked = (((r.get("data") or {}).get("lines") or [{}])[0])
        check("salesIssue picking changes coordinates & version",
              st == 200 and str(picked.get("location_id")) == loc2_id and picked.get("detail_version") != dv,
              (st, picked.get("location_id"), dv, picked.get("detail_version")))
        s2_before = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S2}"))
        s1_before2 = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}"))
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{si2_id}", "PUT", token=admin)
        s2_after = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S2}"))
        s1_after2 = float(psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}"))
        check("salesIssue complete uses picked stock row only",
              st == 200 and s2_after == s2_before - 1 and s1_after2 == s1_before2,
              (st, s2_before, s2_after, s1_before2, s1_after2))
        # 禁用重复出库：已有流水但状态回退 CONFIRMED
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {
            "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "issueDate": "2026-12-22", "remark": "T27销售3",
            "lines": [{"materialId": int(M1), "sourceDocLineId": int(SL1), "quantityIssue": 1, "unitPrice": "10"}],
        }, admin)
        si3_id = str((r.get("data") or {}).get("issue_id") or "")
        call(f"/api/v1/erp/wm/salesIssue/{si3_id}/submit", "POST", {"selectFlowId": 5}, admin)
        call(f"/api/v1/erp/wm/salesIssue/confirm/{si3_id}", "PUT", token=admin)
        fake_tx = psql("SELECT COALESCE(MAX(tx_id),0)+1 FROM wm_material_stock_tx")
        psql(f"INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, warehouse_id, material_stock_id, source_doc_type, source_doc_id, tenant_id, tx_flag, tx_quantity, unit_cost, tx_amount, tx_date, del_flag, create_time) "
             f"VALUES ({fake_tx}, 'SALES_OUT', {M1}, {wh_id}, {S1}, 'WM_SALES_ISSUE', {si3_id}, '000000', -1, 1, 1, 1, '2020-01-01', '0', '2020-01-01')")
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{si3_id}", "PUT", token=admin)
        check("salesIssue complete rejects existing stock tx", st == 400, (st, msg_of(r)))
        # 删除草稿
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {
            "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "issueDate": "2026-12-22", "remark": "T27销售4",
            "lines": [{"materialId": int(M1), "sourceDocLineId": int(SL3), "quantityIssue": 1, "unitPrice": "10"}],
        }, admin)
        si4_id = str((r.get("data") or {}).get("issue_id") or "")
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si4_id}", "DELETE", token=admin)
        check("salesIssue delete draft soft-deletes", st == 200 and psql(f"SELECT del_flag FROM wm_sales_issue WHERE issue_id={si4_id}") == "1", st)
        # OQC：需检验物料
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {
            "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "issueDate": "2026-12-22", "remark": "T27销售OQC",
            "lines": [{"materialId": int(M3), "sourceDocLineId": int(SL2), "quantityIssue": 2, "unitPrice": "10"}],
        }, admin)
        oqc_issue = str((r.get("data") or {}).get("issue_id") or "")
        call(f"/api/v1/erp/wm/salesIssue/{oqc_issue}/submit", "POST", {"selectFlowId": 5}, admin)
        call(f"/api/v1/erp/wm/salesIssue/confirm/{oqc_issue}", "PUT", token=admin)
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{oqc_issue}", "PUT", token=admin)
        check("salesIssue OQC line complete before prepare rejected", st == 400 and "检验" in msg_of(r), (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/salesIssue/{oqc_issue}/oqc", "POST", token=admin)
        receipts = r.get("data") or []
        check("salesIssue OQC prepare creates PENDING receipt",
              st == 200 and len(receipts) == 1 and receipts[0].get("status") == "PENDING"
              and float(receipts[0].get("quantity") or 0) == 2.0 and (receipts[0].get("scope") or {}).get("issue_id") == oqc_issue, (st, receipts))
        st, r = call(f"/api/v1/erp/wm/salesIssue/{oqc_issue}/oqc", token=admin)
        recs = r.get("data") or []
        check("salesIssue OQC receipts listed", st == 200 and len(recs) == 1 and recs[0].get("status") == "PENDING", (st, recs))
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{oqc_issue}", "PUT", token=admin)
        check("salesIssue OQC line complete with PENDING rejected", st == 400 and "合格" in msg_of(r), (st, msg_of(r)))
        psql(f"UPDATE wm_sales_issue_oqc SET inspect_result='QUALIFIED', oqc_id=990001, oqc_code='OQC-T27', inspect_time=now() "
             f"WHERE tenant_id='000000' AND issue_id={oqc_issue}")
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{oqc_issue}", "PUT", token=admin)
        used = psql(f"SELECT COUNT(*) FROM wm_sales_issue_oqc WHERE tenant_id='000000' AND issue_id={oqc_issue} AND used_time IS NOT NULL")
        oqc_flag = psql(f"SELECT oqc_required_at_posting::text FROM wm_sales_issue_line WHERE issue_id={oqc_issue} LIMIT 1")
        check("salesIssue OQC line complete after QUALIFIED consumes receipt",
              st == 200 and (r.get("data") or {}).get("status") == "COMPLETED" and used == "1" and oqc_flag == "1",
              (st, (r.get("data") or {}).get("status"), used, oqc_flag))
        # 严格序列出库
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {
            "soId": int(SO3), "clientId": 1, "warehouseId": int(wh_id), "issueDate": "2026-12-22", "remark": "T27销售序列",
            "lines": [{"materialId": int(M4), "sourceDocLineId": int(SL5), "quantityIssue": 2, "unitPrice": "5"}],
        }, admin)
        ser = r.get("data") or {}
        ser_id = str(ser.get("issue_id") or "")
        ser_line = (ser.get("lines") or [{}])[0]
        ser_line_id = str(ser_line.get("line_id") or "")
        ser_dv = ser_line.get("detail_version") or ""
        call(f"/api/v1/erp/wm/salesIssue/{ser_id}/submit", "POST", {"selectFlowId": 5}, admin)
        call(f"/api/v1/erp/wm/salesIssue/confirm/{ser_id}", "PUT", token=admin)
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{ser_id}", "PUT", token=admin)
        check("salesIssue strict serial complete without SN rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/salesIssue/{ser_id}/picking", "PUT", {
            "lineId": int(ser_line_id), "detailVersion": ser_dv, "keepCoordinates": True,
            "originalSerialIds": [], "serialIds": [int(SN2), int(SN1)],
        }, admin)
        picked_ser = (((r.get("data") or {}).get("lines") or [{}])[0]).get("serial_ids") or []
        check("salesIssue strict serial picking saves sorted serial selection",
              st == 200 and sorted(picked_ser) == sorted([int(SN1), int(SN2)]), (st, picked_ser, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{ser_id}", "PUT", token=admin)
        sn_after = psql(f"SELECT string_agg(status, ',' ORDER BY sn_id) FROM wm_sn WHERE sn_id IN ({SN1},{SN2})")
        ser_stock = psql(f"SELECT COALESCE(SUM(stock_quantity),0)::text FROM wm_material_stock WHERE stock_id IN ({S7},{S8})")
        sn_tx = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_SALES_ISSUE' AND source_doc_id={ser_id} AND sn_id IS NOT NULL")
        check("salesIssue strict serial complete issues SN rows & writes SN tx",
              st == 200 and (r.get("data") or {}).get("status") == "COMPLETED" and sn_after == "ISSUED,ISSUED"
              and float(ser_stock) == 0.0 and sn_tx == "2", (st, (r.get("data") or {}).get("status"), sn_after, ser_stock, sn_tx))
        # 租户隔离与权限
        st, r = call(f"/api/v1/erp/wm/salesIssue/{si_id}", token=t2admin)
        check("t2admin cannot read tenant000000 salesIssue 404", st == 404, st)
        st, r = call(f"/api/v1/erp/wm/salesIssue/list?warehouseId={wh_id}", token=t2admin)
        check("t2admin salesIssue list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/erp/wm/stock/list?warehouseId={wh_id}", token=t2admin)
        check("t2admin stock list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}/twin", token=t2admin)
        check("t2admin twin other tenant 404", st == 404, st)
        st, r = call("/api/v1/erp/wm/salesIssue", "POST", {"warehouseId": int(wh_id), "lines": []}, buyer)
        check("buyer denied 403 on salesIssue write", st == 403, st)
        # 缺省流程提交已批准后不能修改
        st, r = call("/api/v1/erp/wm/salesIssue", "PUT", {
            "issueId": int(oqc_issue), "soId": int(SO1), "clientId": 1, "warehouseId": int(wh_id), "remark": "x",
            "lines": [{"materialId": int(M3), "sourceDocLineId": int(SL2), "quantityIssue": 1, "unitPrice": "10"}],
        }, admin)
        check("salesIssue update completed rejected", st == 400, st)

        print("== ⑩ 库存事务 WmMaterialStockTxController（6） ==")
        st, r = call(f"/api/v1/erp/wm/stocktx/list?materialId={M1}&page=1&pageSize=50", token=admin)
        tx_items = (r.get("data") or {}).get("items") or []
        tx_types = {t.get("tx_type") for t in tx_items}
        check("stocktx list returns MISC_OUT/TRANSFER_OUT/SALES_OUT rows",
              st == 200 and {"MISC_OUT", "SALES_OUT", "TRANSFER_OUT", "TRANSFER_IN"}.issubset(tx_types)
              and any(t.get("unit_cost") is not None for t in tx_items)
              and all(t.get("amount_corrected") is False for t in tx_items),
              (st, tx_types, tx_items[:1]))
        st, r = call(f"/api/v1/erp/wm/stocktx/list?txType=MISC_OUT&materialId={M1}", token=admin)
        mi_tx_items = (r.get("data") or {}).get("items") or []
        check("stocktx list txType filter", st == 200 and len(mi_tx_items) >= 1 and all(t.get("tx_type") == "MISC_OUT" for t in mi_tx_items), len(mi_tx_items))
        st, r = call(f"/api/v1/erp/wm/stocktx/list?sourceDocCode={mi.get('issue_code')}", token=admin)
        check("stocktx list sourceDocCode filter", st == 200 and (r.get("data") or {}).get("total") == 1, (st, (r.get("data") or {}).get("total")))
        tx_id = (mi_tx_items[0].get("tx_id") if mi_tx_items else None)
        st, r = call(f"/api/v1/erp/wm/stocktx/{tx_id}", token=admin)
        check("stocktx get detail", st == 200 and (r.get("data") or {}).get("tx_id") == tx_id, (st, r.get("data")))
        st, hdr, raw = call_raw(f"/api/v1/erp/wm/stocktx/export?materialId={M1}", "POST", token=admin)
        check("stocktx export xlsx", st == 200 and len(raw) > 100, (st, len(raw)))
        st, r = call("/api/v1/erp/wm/stocktx", "POST", {"txType": "MISC_IN"}, admin)
        check("stocktx POST rejected", st == 400 and "来源单据" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/stocktx", "PUT", {"txId": int(tx_id or 0)}, admin)
        check("stocktx PUT rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/stocktx/{tx_id}", "DELETE", token=admin)
        check("stocktx DELETE rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/stocktx/list?materialId={M1}", token=t2admin)
        check("t2admin stocktx list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/erp/wm/stock/list?warehouseId={wh_id}", token=keeper)
        check("keeper can list stock (legacy wm perms compatible)", st == 200, st)
    finally:
        cleanup(wh_id)
        try:
            for lid in [loc1_id, loc2_id]:
                if lid:
                    call(f"/api/v1/erp/wm/storagelocation/{lid}", "DELETE", token=admin)
            if area_id:
                call(f"/api/v1/erp/wm/storagearea/{area_id}", "DELETE", token=admin)
            if wh_id:
                call(f"/api/v1/erp/wm/warehouse/{wh_id}", "DELETE", token=admin)
        except Exception as exc:
            print("  CLEANUP_WARN", exc)

    print()
    print("Day 21 phase27 result: PASS %d / FAIL %d" % (P, F))
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()
