#!/usr/bin/env python3
"""hede_ERP Day 22 / Batch B-7：erp/wm SN 身份 / 序列选择冻结 / 追溯授权 / 收货金额更正（4 Controller / 10 接口）。
覆盖：
- SerialIdentityController 3：/sn/reserve 手工 ERP_MANUAL 发号（规则、批次、序列窗口与重放）、/sn/{id}/retire 未使用手工SN退休（版本CAS、生命周期审计、整单退休取消预留）、/sn/{id}/aliases 外部别名登记
- WmSerialSelectionController 2：GET /serial-selections/version 快照（摘要/策略/修订）、POST /serial-selections STRICT 单件SN冻结（幂等重放、指纹、冻结后拒绝改写）
- WmTraceAuthorizationController 3：POST/GET /trace-authorization/production-lot（工单批次授权、MES引用、累计不超计划、legacy幂等回放）、POST /trace-authorization/backflush-reservation（倒冲需求与STRICT实际库存预留、单件SN唯一在库、余额CAS、outbox事件）
- WmReceiptAmountCorrectionController 2：POST /receipt-amount-correction（零金额原流水追加不可变回执、意图幂等、来源链核验）、GET /receipt-amount-correction/{txId}；并验证库存流水投影 amount_corrected/纠正金额。

前置：后端 127.0.0.1:8082（迁移 001~029）。
用法：python3 backend/tools/phase28_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone, timedelta

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)

MS1, MB1, MBATCH, MRECV, MNO = ("9900002801", "9900002802", "9900002803", "9900002804", "9900002805")
R_SN, R_BATCH = "9900002811", "9900002812"
WO1, WO2, WO3, WO4 = "9900002821", "9900002822", "9900002823", "9900002824"
MES1, MES2, MES3, MES4 = "9900002841", "9900002842", "9900002843", "9900002844"
REQ1, DETAIL1, DETAIL2 = "9900002832", "9900002851", "9900002852"
B_B, S_B1, S_B2 = "9900002871", "9900002861", "9900002862"
SN_B1, SN_B2 = "9900002881", "9900002882"
MR_HEAD, MR_LINE = "9900002893", "9900002894"
RCV_HEAD, RCV_LINE, RCV_DETAIL, PUR_ORDER, PUR_LINE = "9900002895", "9900002897", "9900002899", "9900002896", "9900002898"
S_R, TX_R, TX_RES, SO_REF, SO_LINE_REF = "9900002901", "9900002902", "9900002903", "9900002904", "9900002905"
S_N = "9900002906"
MATS = f"{MS1},{MB1},{MBATCH},{MRECV},{MNO}"
TODAY = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y%m%d")


def call(path, method="GET", body=None, token=None):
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


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:340])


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
        f"posting_group_id IN (SELECT posting_group_id FROM wm_trace_posting_group WHERE tenant_id='000000' AND source_doc_id IN ({MR_HEAD})) "
        f"OR identity_id IN ({SN_B1},{SN_B2}) OR source_doc_id IN ({MR_HEAD}));"
        f"DELETE FROM wm_trace_posting_group WHERE tenant_id='000000' AND source_doc_id IN ({MR_HEAD}) AND source_doc_type='WM_MISC_RECPT';"
        f"DELETE FROM wm_trace_outbox WHERE tenant_id='000000' AND (payload LIKE '%T28-%' OR (event_type='ERP_BACKFLUSH_ALLOCATION_AUTHORIZED' AND payload LIKE '%9900002802%') OR aggregate_id IN (SELECT batch_id FROM wm_batch WHERE tenant_id='000000' AND (source_doc_id IN ({WO1},{WO2},{WO3},{WO4}) OR rule_id IN ({R_BATCH}))));"
        f"DELETE FROM wm_trace_material_reservation_line WHERE tenant_id='000000' AND (source_stock_id IN ({S_B1},{S_B2}) "
        f"OR reservation_id IN (SELECT reservation_id FROM wm_trace_material_reservation WHERE tenant_id='000000' AND requirement_detail_id IN ({DETAIL1},{DETAIL2})));"
        f"DELETE FROM wm_trace_material_reservation WHERE tenant_id='000000' AND requirement_detail_id IN ({DETAIL1},{DETAIL2});"
        f"DELETE FROM wm_sn_alias WHERE tenant_id='000000' AND (command_id LIKE 'T28-AL-%' OR material_id IN ({MATS}));"
        f"DELETE FROM wm_serial_lifecycle_command WHERE tenant_id='000000' AND (command_id LIKE 'T28-RET-%' OR identity_id IN ({SN_B1},{SN_B2}) "
        f"OR identity_id IN (SELECT sn_id FROM wm_sn WHERE tenant_id='000000' AND registration_command LIKE 'T28-RES-%'));"
        f"DELETE FROM wm_serial_reservation WHERE tenant_id='000000' AND command_id LIKE 'T28-RES-%';"
        f"DELETE FROM wm_receipt_amount_correction WHERE tenant_id='000000' AND related_tx_id IN ({TX_R},{TX_RES}) AND reason LIKE '%T28%' OR (tenant_id='000000' AND reason='价格更正T28');"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (tx_id IN ({TX_R},{TX_RES}) OR material_stock_id IN ({S_B1},{S_B2},{S_R},{S_N}) "
        f"OR source_doc_id IN ({MR_HEAD},{RCV_HEAD}) OR warehouse_id=CAST({w} AS bigint));"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND (stock_id IN ({S_B1},{S_B2},{S_R},{S_N}) OR warehouse_id=CAST({w} AS bigint));"
        f"DELETE FROM wm_sn WHERE tenant_id='000000' AND (sn_id IN ({SN_B1},{SN_B2}) OR material_id IN ({MATS}) OR registration_command LIKE 'T28-RES-%');"
        f"DELETE FROM wm_serial_sequence WHERE tenant_id='000000' AND namespace IN ('SERIAL','BATCH');"
        f"DELETE FROM wm_batch WHERE tenant_id='000000' AND (batch_id IN ({B_B}) OR source_doc_id IN ({WO1},{WO2},{WO3},{WO4}) OR rule_id IN ({R_BATCH}));"
        f"DELETE FROM wm_misc_recpt_line WHERE tenant_id='000000' AND recpt_id IN ({MR_HEAD});"
        f"DELETE FROM wm_misc_recpt WHERE tenant_id='000000' AND recpt_id IN ({MR_HEAD});"
        f"DELETE FROM wm_material_receive_detail WHERE tenant_id='000000' AND receive_id IN ({RCV_HEAD});"
        f"DELETE FROM wm_material_receive_line WHERE tenant_id='000000' AND receive_id IN ({RCV_HEAD});"
        f"DELETE FROM wm_material_receive WHERE tenant_id='000000' AND receive_id IN ({RCV_HEAD});"
        f"DELETE FROM prd_material_requirement_detail WHERE tenant_id='000000' AND detail_id IN ({DETAIL1},{DETAIL2});"
        f"DELETE FROM prd_material_requirement WHERE tenant_id='000000' AND requirement_id IN ({REQ1});"
        f"DELETE FROM prd_work_order WHERE tenant_id='000000' AND wo_id IN ({WO1},{WO2},{WO3},{WO4});"
        f"DELETE FROM pro_work_order WHERE tenant_id='000000' AND mes_wo_id IN ({MES1},{MES2},{MES3},{MES4});"
        f"DELETE FROM bd_serial_number_rule WHERE tenant_id='000000' AND rule_id IN ({R_SN},{R_BATCH});"
        f"DELETE FROM bd_material WHERE tenant_id='000000' AND material_id IN ({MATS});"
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
    check("menus 494 (160 pages + 375 buttons + 6 dirs)",
          len(menus) >= 494 and len([m for m in menus if m.get("menu_type") == "C"]) >= 113
          and len([m for m in menus if m.get("menu_type") == "F"]) >= 375, len(menus))
    st, r = call("/api/v1/system/i18n/coverage", token=admin)
    cov = r.get("data") or {}
    check("i18n coverage 1048 keys / 6288 entries zero missing",
          cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288
          and all(v == 0 for v in (cov.get("missing") or {}).values()), (cov.get("keyCount"), cov.get("entriesTotal")))

    print("== ② 夹具：仓库/库位 + 物料/编号规则/工单/MES引用/需求行/库存/SN/收货流水 ==")
    wh = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T28测试仓-" + SUF}, admin)[1].get("data") or {}
    wh_id, wh_code = str(wh.get("warehouse_id") or ""), wh.get("warehouse_code") or ""
    area = call("/api/v1/erp/wm/storagearea", "POST", {
        "warehouseId": wh_id, "areaName": "T28A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin)[1].get("data") or {}
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    locs = []
    for name in ["T28L1", "T28L2"]:
        locs.append(call("/api/v1/erp/wm/storagelocation", "POST", {
            "areaId": area_id, "locationName": name, "enableFlag": 1}, admin)[1].get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    check("fixture warehouse/area/2 locations", bool(wh_id and area_id and loc1_id and loc2_id))

    psql(
        "INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, "
        "seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version, create_time) VALUES "
        f"({R_SN}, '000000', 'T28SN', 'T28 SN Rule', 'PRODUCT_SN', 'T28SN-', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now()),"
        f"({R_BATCH}, '000000', 'T28BT', 'T28 Batch Rule', 'BATCH_NO', 'T28B-', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now());"
        "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, "
        "tracking_version, tracking_stage, base_uom_id, status, is_serial_manage, is_batch_manage, inspection_required, sn_rule_id, batch_rule_id, "
        "safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({MS1}, 'T28M1-{SUF}', 'T28手工SN物料', 'T28-A', 1, 1, 0, 1, 'AUDIT', 26, 1, 1, 0, 0, {R_SN}, NULL, 0, 0, 0, '000000', now(), '0'),"
        f"({MB1}, 'T28M2-{SUF}', 'T28严格序列物料', 'T28-B', 1, 1, 0, 2, 'STRICT', 26, 1, 1, 1, 0, {R_SN}, NULL, 0, 0, 0, '000000', now(), '0'),"
        f"({MBATCH}, 'T28M3-{SUF}', 'T28批次成品', 'T28-C', 1, 1, 0, 2, 'AUDIT', 26, 1, 0, 1, 0, NULL, {R_BATCH}, 0, 0, 0, '000000', now(), '0'),"
        f"({MRECV}, 'T28M4-{SUF}', 'T28收货物料', 'T28-D', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, NULL, NULL, 0, 0, 0, '000000', now(), '0'),"
        f"({MNO}, 'T28M5-{SUF}', 'T28无规则物料', 'T28-E', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, NULL, NULL, 0, 0, 0, '000000', now(), '0');"
        "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, plan_id, material_id, material_code, material_name, material_spec, "
        "planned_qty, completed_qty, scrap_qty, wo_status, backflush_flag, unit_id, del_flag, create_time) VALUES "
        f"({WO1}, '000000', 'WO-T28-1', 9900002831, {MBATCH}, 'T28M3-{SUF}', 'T28批次成品', 'T28-C', 10, 0, 0, 'RELEASED', 0, 26, '0', now()),"
        f"({WO2}, '000000', 'WO-T28-2', 9900002833, {MBATCH}, 'T28M3-{SUF}', 'T28批次成品', 'T28-C', 5, 0, 0, 'IN_PROGRESS', 1, 26, '0', now()),"
        f"({WO3}, '000000', 'WO-T28-3', 9900002834, {MBATCH}, 'T28M3-{SUF}', 'T28批次成品', 'T28-C', 5, 0, 0, 'DRAFT', 0, 26, '0', now()),"
        f"({WO4}, '000000', 'WO-T28-4', 9900002835, {MBATCH}, 'T28M3-{SUF}', 'T28批次成品', 'T28-C', 3, 0, 0, 'RELEASED', 0, 26, '0', now());"
        "INSERT INTO pro_work_order (mes_wo_id, tenant_id, erp_wo_id, wo_no, material_id, planned_qty, wo_status, del_flag, create_time) VALUES "
        f"({MES1}, '000000', {WO1}, 'MES-T28-1', {MBATCH}, 10, 'RELEASED', '0', now()),"
        f"({MES2}, '000000', {WO2}, 'MES-T28-2', {MBATCH}, 5, 'IN_PROGRESS', '0', now()),"
        f"({MES3}, '000000', {WO3}, 'MES-T28-3', {MBATCH}, 5, 'RELEASED', '0', now()),"
        f"({MES4}, '000000', {WO4}, 'MES-T28-4', {MBATCH}, 3, 'RELEASED', '0', now());"
        "INSERT INTO prd_material_requirement (requirement_id, tenant_id, requirement_no, plan_id, del_flag, create_time) VALUES "
        f"({REQ1}, '000000', 'REQ-T28-1', 9900002833, '0', now());"
        "INSERT INTO prd_material_requirement_detail (detail_id, tenant_id, requirement_id, material_id, material_code, material_name, "
        "unit, required_quantity, issued_quantity, backflush_flag, del_flag, create_time) VALUES "
        f"({DETAIL1}, '000000', {REQ1}, {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', '件', 10, 0, 1, '0', now()),"
        f"({DETAIL2}, '000000', {REQ1}, {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', '件', 3, 0, 1, '0', now());"
        "INSERT INTO wm_batch (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, warehouse_id, "
        "warehouse_code, warehouse_name, quantity, received_qty, issued_qty, status, qc_status, del_flag, create_time) VALUES "
        f"({B_B}, '000000', 'T28BATCH1', {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', 'T28-B', {wh_id}, '{wh_code}', 'T28仓', 2, 2, 0, 'ACTIVE', 'QUALIFIED', '0', now());"
        "INSERT INTO wm_sn (sn_id, tenant_id, sn_code, material_id, material_code, material_name, material_spec, batch_id, batch_code, "
        "warehouse_id, warehouse_code, warehouse_name, location_id, location_code, stock_id, status, identity_version, del_flag, create_time) VALUES "
        f"({SN_B1}, '000000', 'T28SNB1-{SUF}', {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', 'T28-B', {B_B}, 'T28BATCH1', {wh_id}, '{wh_code}', 'T28仓', {loc1_id}, '{loc1_code}', {S_B1}, 'IN_STOCK', 1, '0', now()),"
        f"({SN_B2}, '000000', 'T28SNB2-{SUF}', {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', 'T28-B', {B_B}, 'T28BATCH1', {wh_id}, '{wh_code}', 'T28仓', {loc1_id}, '{loc1_code}', {S_B2}, 'IN_STOCK', 1, '0', now());"
        "INSERT INTO wm_material_stock (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, "
        "stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, sn_id, active_sn_id, recpt_date, del_flag, create_time) VALUES "
        f"({S_B1}, '000000', 1, {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', 'T28-B', '26', '件', {B_B}, 'T28BATCH1', {wh_id}, '{wh_code}', 'T28仓', {area_id}, '{area_code}', 'T28A区', {loc1_id}, '{loc1_code}', 'T28L1', 1, 0, 10, 10, 0, 1, 2, {SN_B1}, {SN_B1}, '2026-12-01', '0', now()),"
        f"({S_B2}, '000000', 1, {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', 'T28-B', '26', '件', {B_B}, 'T28BATCH1', {wh_id}, '{wh_code}', 'T28仓', {area_id}, '{area_code}', 'T28A区', {loc1_id}, '{loc1_code}', 'T28L1', 1, 0, 10, 10, 0, 1, 2, {SN_B2}, {SN_B2}, '2026-12-01', '0', now());"
        "INSERT INTO wm_misc_recpt (recpt_id, recpt_code, recpt_type, warehouse_id, warehouse_code, warehouse_name, recpt_date, status, tenant_id, create_time, del_flag) VALUES "
        f"({MR_HEAD}, 'T28-MR-{SUF}', 'OTHER', {wh_id}, '{wh_code}', 'T28仓', now(), 'DRAFT', '000000', now(), '0');"
        "INSERT INTO wm_misc_recpt_line (line_id, recpt_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "batch_id, batch_code, quantity, unit_price, amount, tenant_id, create_time, del_flag) VALUES "
        f"({MR_LINE}, {MR_HEAD}, {MB1}, 'T28M2-{SUF}', 'T28严格序列物料', 'T28-B', '26', '件', {B_B}, 'T28BATCH1', 2, 10, 20, '000000', now(), '0');"
        "INSERT INTO wm_material_receive (receive_id, tenant_id, receive_code, receive_name, pur_id, pur_code, vendor_id, vendor_name, warehouse_id, warehouse_code, warehouse_name, status, del_flag, create_time) VALUES "
        f"({RCV_HEAD}, '000000', 'T28-RCV-{SUF}', 'T28收货验收', {PUR_ORDER}, 'PO-T28', 1, 'T28供应商', {wh_id}, '{wh_code}', 'T28仓', 'FINISHED', '0', now());"
        "INSERT INTO wm_material_receive_line (line_id, receive_id, purchase_line_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "quantity_received, warehouse_id, area_id, location_id, tenant_id, del_flag, create_time) VALUES "
        f"({RCV_LINE}, {RCV_HEAD}, {PUR_LINE}, {MRECV}, 'T28M4-{SUF}', 'T28收货物料', 'T28-D', '26', '件', 5, {wh_id}, {area_id}, {loc1_id}, '000000', '0', now());"
        "INSERT INTO wm_material_receive_detail (detail_id, line_id, receive_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "quantity, warehouse_id, area_id, location_id, tenant_id, del_flag, create_time) VALUES "
        f"({RCV_DETAIL}, {RCV_LINE}, {RCV_HEAD}, {MRECV}, 'T28M4-{SUF}', 'T28收货物料', 'T28-D', '26', '件', 5, {wh_id}, {area_id}, {loc1_id}, '000000', '0', now());"
        "INSERT INTO wm_material_stock (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, "
        "unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES "
        f"({S_R}, '000000', 1, {MRECV}, 'T28M4-{SUF}', 'T28收货物料', 'T28-D', '26', '件', {wh_id}, '{wh_code}', 'T28仓', {area_id}, '{area_code}', 'T28A区', {loc1_id}, '{loc1_code}', 'T28L1', 5, 5, 8, 40, 0, 1, 1, '2026-12-01', '0', now());"
        "INSERT INTO wm_material_stock_tx (tx_id, tx_type, tx_flag, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, material_stock_id, "
        "source_doc_type, source_doc_id, source_doc_line_id, related_tx_id, source_doc_code, tx_quantity, unit_cost, tx_amount, before_quantity, after_quantity, tx_date, tenant_id, del_flag, create_time) VALUES "
        f"({TX_R}, 'RECEIVE_IN', 1, {MRECV}, 'T28M4-{SUF}', 'T28收货物料', 'T28-D', '26', '件', {wh_id}, '{wh_code}', 'T28仓', {area_id}, '{area_code}', 'T28A区', {loc1_id}, '{loc1_code}', 'T28L1', {S_R}, "
        f"'WM_MATERIAL_RECEIVE', {RCV_HEAD}, {RCV_LINE}, NULL, 'T28-RCV-{SUF}', 5, 8, 0, 0, 5, now(), '000000', '0', now()),"
        f"({TX_RES}, 'RESERVE', 0, {MRECV}, 'T28M4-{SUF}', 'T28收货物料', 'T28-D', '26', '件', {wh_id}, '{wh_code}', 'T28仓', {area_id}, '{area_code}', 'T28A区', {loc1_id}, '{loc1_code}', 'T28L1', {S_R}, "
        f"'SALES_ORDER', {SO_REF}, {SO_LINE_REF}, {TX_R}, NULL, 5, 0, 0, 5, 5, now(), '000000', '0', now());"
    )
    check("fixture rows inserted",
          psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id IN ({S_B1},{S_B2},{S_R})") == "3"
          and psql(f"SELECT COUNT(*) FROM prd_work_order WHERE wo_id IN ({WO1},{WO2},{WO3},{WO4})") == "4"
          and psql(f"SELECT COUNT(*) FROM pro_work_order WHERE mes_wo_id IN ({MES1},{MES2},{MES3},{MES4})") == "4")

    try:
        print("== ③ SerialIdentity /sn/reserve（手工 ERP_MANUAL 发号） ==")
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-1", "materialId": int(MS1), "quantity": 3, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, admin)
        d = r.get("data") or {}
        ids = d.get("identities") or []
        codes = [x.get("sn_code") or "" for x in ids]
        expected_prefix = f"T28SN-{TODAY}-"
        check("sn/reserve creates 3 REGISTERED SN with rule codes",
              st == 200 and d.get("status") == "RESERVED" and len(ids) == 3
              and codes == [expected_prefix + "0001", expected_prefix + "0002", expected_prefix + "0003"]
              and len(d.get("fingerprint") or "") == 64 and bool(d.get("reservation_id")), (st, d, msg_of(r)))
        sn_db = psql(f"SELECT COUNT(*) FROM wm_sn WHERE tenant_id='000000' AND registration_command='T28-RES-1' AND status='REGISTERED' AND source_doc_type='ERP_MANUAL' AND identity_version=1")
        res_db = psql(f"SELECT status||'|'||quantity FROM wm_serial_reservation WHERE tenant_id='000000' AND command_id='T28-RES-1'")
        check("sn/reserve persists reservation + wm_sn rows", sn_db == "3" and res_db == "RESERVED|3", (sn_db, res_db))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-1", "materialId": int(MS1), "quantity": 3, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, admin)
        d2 = r.get("data") or {}
        check("sn/reserve same command replays identical reservation",
              st == 200 and d2.get("reservation_id") == d.get("reservation_id") and len(d2.get("identities") or []) == 3
              and [x.get("sn_code") for x in d2.get("identities")] == codes, (st, d2))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-1", "materialId": int(MS1), "quantity": 2, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, admin)
        check("sn/reserve same command different payload rejected", st == 400 and "不能修改" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-2", "materialId": int(MS1), "quantity": 2, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, admin)
        d3 = r.get("data") or {}
        codes3 = [x.get("sn_code") for x in (d3.get("identities") or [])]
        check("sn/reserve advances sequence window", st == 200 and codes3 == [expected_prefix + "0004", expected_prefix + "0005"], (st, codes3))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-X", "materialId": int(MS1), "quantity": 10001, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, admin)
        check("sn/reserve quantity > 10000 rejected", st == 400 and "10000" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-X", "materialId": int(MS1), "quantity": 0, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, admin)
        check("sn/reserve invalid quantity rejected", st == 400, st)
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-X", "materialId": int(MS1), "quantity": 1, "ruleId": int(R_SN), "sourceType": "MES",
        }, admin)
        check("sn/reserve non-manual source rejected", st == 400 and "ERP_MANUAL" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-X", "materialId": int(MS1), "quantity": 1, "ruleId": 999999999, "sourceType": "ERP_MANUAL",
        }, admin)
        check("sn/reserve inactive/missing rule rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-B", "materialId": int(MB1), "quantity": 1, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, admin)
        check("sn/reserve batch-managed material requires batch", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-D", "materialId": int(MNO), "quantity": 1, "sourceType": "ERP_MANUAL",
        }, admin)
        check("sn/reserve material without default rule rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sn/reserve", "POST", {
            "commandId": "T28-RES-X", "materialId": int(MS1), "quantity": 1, "ruleId": int(R_SN), "sourceType": "ERP_MANUAL",
        }, buyer)
        check("buyer denied 403 on sn/reserve", st == 403, st)

        print("== ④ SerialIdentity /sn/{id}/retire（未使用手工SN退休） ==")
        sn_first = str(ids[0].get("identity_id"))
        st, r = call(f"/api/v1/erp/wm/sn/{sn_first}/retire", "POST", {
            "commandId": "T28-RET-1", "expectedVersion": 1, "reason": "T28 测试退休",
        }, admin)
        rr = r.get("data") or {}
        sn_status = psql(f"SELECT status||'|'||identity_version FROM wm_sn WHERE sn_id={sn_first}")
        life = psql(f"SELECT action||'|'||after_status||'|'||source_type FROM wm_serial_lifecycle_command WHERE tenant_id='000000' AND command_id='T28-RET-1'")
        check("sn retire marks RETIRED & audits lifecycle",
              st == 200 and rr.get("status") == "RETIRED" and rr.get("version") == 2
              and rr.get("reservation_status") == "RESERVED" and sn_status == "RETIRED|2"
              and life == "RETIRE_UNUSED_MANUAL|RETIRED|ERP_MANUAL", (st, rr, sn_status, life, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sn/{sn_first}/retire", "POST", {
            "commandId": "T28-RET-1", "expectedVersion": 1, "reason": "T28 测试退休",
        }, admin)
        check("sn retire same command replays same operation",
              st == 200 and (r.get("data") or {}).get("operation_id") == rr.get("operation_id")
              and (r.get("data") or {}).get("identity_id") == rr.get("identity_id"), (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/sn/{sn_first}/retire", "POST", {
            "commandId": "T28-RET-1", "expectedVersion": 1, "reason": "T28 不同原因",
        }, admin)
        check("sn retire same command different content rejected", st == 400 and "不能修改" in msg_of(r), (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sn/{sn_first}/retire", "POST", {
            "commandId": "T28-RET-1X", "expectedVersion": 9, "reason": "T28 测试退休",
        }, admin)
        check("sn retire wrong expectedVersion rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sn/999999989/retire", "POST", {
            "commandId": "T28-RET-NONE", "expectedVersion": 1, "reason": "T28 缺失",
        }, admin)
        check("sn retire missing identity rejected", st == 400, (st, msg_of(r)))
        sn_second = str(ids[1].get("identity_id"))
        sn_third = str(ids[2].get("identity_id"))
        st, r = call(f"/api/v1/erp/wm/sn/{sn_second}/retire", "POST", {
            "commandId": "T28-RET-2", "expectedVersion": 1, "reason": "T28 退休2",
        }, admin)
        check("sn retire second keeps reservation RESERVED", st == 200 and (r.get("data") or {}).get("reservation_status") == "RESERVED", (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/sn/{sn_third}/retire", "POST", {
            "commandId": "T28-RET-3", "expectedVersion": 1, "reason": "T28 退休3",
        }, admin)
        res_status = psql(f"SELECT status FROM wm_serial_reservation WHERE reservation_id={d.get('reservation_id')}")
        check("sn retire last cancels reservation",
              st == 200 and (r.get("data") or {}).get("reservation_status") == "CANCELLED" and res_status == "CANCELLED",
              (st, r.get("data"), res_status))
        used_sn = str((d3.get("identities") or [{}])[0].get("identity_id"))
        psql(
            "INSERT INTO wm_material_stock (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
            "warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, "
            "unit_cost, total_cost, frozen_flag, version, tracking_version, sn_id, active_sn_id, recpt_date, del_flag, create_time) VALUES "
            f"({S_N}, '000000', 1, {MS1}, 'T28M1-{SUF}', 'T28手工SN物料', 'T28-A', '26', '件', {wh_id}, '{wh_code}', 'T28仓', {area_id}, '{area_code}', 'T28A区', {loc1_id}, '{loc1_code}', 'T28L1', 1, 0, 5, 5, 0, 1, 2, {used_sn}, {used_sn}, '2026-12-01', '0', now());"
        )
        st, r = call(f"/api/v1/erp/wm/sn/{used_sn}/retire", "POST", {
            "commandId": "T28-RET-4", "expectedVersion": 1, "reason": "T28 使用中",
        }, admin)
        check("sn retire rejects identity with usage evidence", st == 400 and "证据" in msg_of(r), (st, msg_of(r)))

        print("== ⑤ SerialIdentity /sn/{id}/aliases（外部别名登记） ==")
        alias_sn = str((d3.get("identities") or [{}])[1].get("identity_id"))
        st, r = call(f"/api/v1/erp/wm/sn/{alias_sn}/aliases", "POST", {
            "commandId": "T28-AL-1", "sourceType": "SUPPLIER", "sourceId": 88, "code": "T28SUP-0001",
        }, admin)
        alias_db = psql(f"SELECT source_type||'|'||source_id||'|'||alias_code||'|'||material_id FROM wm_sn_alias WHERE tenant_id='000000' AND command_id='T28-AL-1'")
        check("sn alias inserts contextual alias", st == 200 and r.get("data") is None
              and alias_db == f"SUPPLIER|88|T28SUP-0001|{MS1}", (st, r, alias_db))
        st, r = call(f"/api/v1/erp/wm/sn/{alias_sn}/aliases", "POST", {
            "commandId": "T28-AL-1", "sourceType": "SUPPLIER", "sourceId": 88, "code": "T28SUP-0001",
        }, admin)
        check("sn alias same command replays", st == 200 and psql(f"SELECT COUNT(*) FROM wm_sn_alias WHERE tenant_id='000000' AND command_id='T28-AL-1'") == "1", st)
        st, r = call(f"/api/v1/erp/wm/sn/{alias_sn}/aliases", "POST", {
            "commandId": "T28-AL-1", "sourceType": "SUPPLIER", "sourceId": 88, "code": "T28SUP-0002",
        }, admin)
        check("sn alias same command different code rejected", st == 400 and "不能修改" in msg_of(r), (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sn/{alias_sn}/aliases", "POST", {
            "commandId": "T28-AL-2", "sourceType": "BAD", "sourceId": 1, "code": "X",
        }, admin)
        check("sn alias invalid source type rejected", st == 400, st)
        st, r = call(f"/api/v1/erp/wm/sn/{alias_sn}/aliases", "POST", {
            "commandId": "T28-AL-3", "sourceType": "CUSTOMER", "code": "X",
        }, admin)
        check("sn alias customer requires sourceId", st == 400, st)
        st, r = call("/api/v1/erp/wm/sn/999999989/aliases", "POST", {
            "commandId": "T28-AL-4", "sourceType": "LEGACY_ERP", "code": "X",
        }, admin)
        check("sn alias missing SN 404", st == 404, st)
        st, r = call(f"/api/v1/erp/wm/sn/{alias_sn}/aliases", "POST", {
            "commandId": "T28-AL-5", "sourceType": "LEGACY_ERP", "code": "X",
        }, buyer)
        check("buyer denied 403 on sn alias", st == 403, st)

        print("== ⑥ WmSerialSelection 快照与冻结 ==")
        st, r = call(f"/api/v1/erp/wm/serial-selections/version?sourceDocType=WM_MISC_RECPT&sourceDocId={MR_HEAD}&lineId={MR_LINE}", token=admin)
        snap = r.get("data") or {}
        policy = snap.get("policy") or {}
        dv = snap.get("detail_version") or ""
        check("serial-selections/version returns hash + policy + revision",
              st == 200 and len(dv) == 64 and policy.get("stage") == "STRICT" and policy.get("serial_managed") is True
              and policy.get("batch_managed") is True and policy.get("version") == 2 and snap.get("revision") == 1,
              (st, snap, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/serial-selections/version?sourceDocType=WM_MISC_RECPT&sourceDocId={MR_HEAD}&lineId={MR_LINE}", token=buyer)
        check("buyer denied 403 on serial-selections/version", st == 403, st)
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_MISC_RECPT", "sourceDocId": int(MR_HEAD), "lineId": int(MR_LINE),
            "commandId": "T28-SEL-1", "detailVersion": "bad-version", "revision": 1, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B1), "batchId": int(B_B)}, {"identityId": int(SN_B2), "batchId": int(B_B)}],
        }, admin)
        check("serial-selections wrong detailVersion rejected", st == 400 and "版本已改变" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_MISC_RECPT", "sourceDocId": int(MR_HEAD), "lineId": int(MR_LINE),
            "commandId": "T28-SEL-1", "detailVersion": dv, "revision": 1, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B1), "batchId": int(B_B)}, {"identityId": int(SN_B2), "batchId": int(B_B)}],
        }, admin)
        group_id = r.get("data")
        grp = psql(f"SELECT status||'|'||quantity::text||'|'||detail_version::text||'|'||length(content_hash::text) FROM wm_trace_posting_group WHERE tenant_id='000000' AND command_id='T28-SEL-1'")
        items_db = psql(f"SELECT COUNT(*)||'|'||MIN(line_no)||'|'||MAX(line_no) FROM wm_document_sn WHERE tenant_id='000000' AND posting_group_id={group_id if isinstance(group_id, int) else 0}")
        check("serial-selections freezes posting group + document items",
              st == 200 and isinstance(group_id, int) and grp == "PREPARED|2.0000|1|64" and items_db == "2|1|2",
              (st, group_id, grp, items_db, msg_of(r)))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_MISC_RECPT", "sourceDocId": int(MR_HEAD), "lineId": int(MR_LINE),
            "commandId": "T28-SEL-1", "detailVersion": dv, "revision": 1, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B2), "batchId": int(B_B)}, {"identityId": int(SN_B1), "batchId": int(B_B)}],
        }, admin)
        check("serial-selections same command replays same group", st == 200 and r.get("data") == group_id, (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_MISC_RECPT", "sourceDocId": int(MR_HEAD), "lineId": int(MR_LINE),
            "commandId": "T28-SEL-1", "detailVersion": dv, "revision": 2, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B1), "batchId": int(B_B)}, {"identityId": int(SN_B2), "batchId": int(B_B)}],
        }, admin)
        check("serial-selections same command changed revision rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_MISC_RECPT", "sourceDocId": int(MR_HEAD), "lineId": int(MR_LINE),
            "commandId": "T28-SEL-2", "detailVersion": dv, "revision": 1, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B1), "batchId": int(B_B)}, {"identityId": int(SN_B2), "batchId": int(B_B)}],
        }, admin)
        check("serial-selections second command on frozen line rejected", st == 400 and "已冻结" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_MISC_RECPT", "sourceDocId": int(MR_HEAD), "lineId": int(MR_LINE),
            "commandId": "T28-SEL-3", "detailVersion": dv, "revision": 1, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B1), "batchId": int(B_B)}, {"identityId": int(SN_B1), "batchId": int(B_B)}],
        }, admin)
        check("serial-selections duplicate SN item rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_MISC_RECPT", "sourceDocId": int(MR_HEAD), "lineId": int(MR_LINE),
            "commandId": "T28-SEL-4", "detailVersion": dv, "revision": 1, "policyVersion": 1,
            "snItems": [{"identityId": int(SN_B1), "batchId": int(B_B)}, {"identityId": int(SN_B2), "batchId": int(B_B)}],
        }, admin)
        check("serial-selections wrong policyVersion rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "FOO", "sourceDocId": 1, "lineId": 1,
            "commandId": "T28-SEL-5", "detailVersion": dv, "revision": 1, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B1)}],
        }, admin)
        check("serial-selections unknown source type rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/serial-selections", "POST", {
            "sourceDocType": "WM_SUBCONTRACT_RECEIVE", "sourceDocId": 1, "lineId": 1,
            "commandId": "T28-SEL-6", "detailVersion": dv, "revision": 1, "policyVersion": 2,
            "snItems": [{"identityId": int(SN_B1)}],
        }, admin)
        check("serial-selections subcontract receive rejected", st == 400 and "委外" in msg_of(r), (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/serial-selections/version?sourceDocType=WM_MISC_RECPT&sourceDocId={MR_HEAD}&lineId={MR_LINE}", token=admin)
        check("serial-selections version revision stable while PREPARED", st == 200 and (r.get("data") or {}).get("revision") == 1, r.get("data"))

        print("== ⑦ WmTraceAuthorization production-lot ==")
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-LOT-1", "lotQuantity": 6,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        lot = r.get("data") or {}
        batch_id = lot.get("erp_batch_id")
        code1 = lot.get("batch_code") or ""
        ob = psql(f"SELECT event_type||'|'||aggregate_type||'|'||source_module FROM wm_trace_outbox WHERE tenant_id='000000' AND event_id='{lot.get('event_id')}'")
        bq = psql(f"SELECT quantity::text||'|'||source_doc_type||'|'||source_doc_id FROM wm_batch WHERE batch_id={batch_id if batch_id else 0}")
        check("production-lot creates batch + outbox authorization",
              st == 200 and lot.get("event_id") == f"ERP-LOT-{batch_id}" and code1.startswith(f"T28B-{TODAY}-")
              and code1.endswith("0001") and len(lot.get("content_hash") or "") == 64
              and ob == "ERP_PRODUCTION_LOT_AUTHORIZED|PRODUCTION_LOT|ERP" and bq == f"6.0000|PRD_WORK_ORDER|{WO1}",
              (st, lot, ob, bq, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-LOT-1", "lotQuantity": 6,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        check("production-lot same command replays original lot",
              st == 200 and (r.get("data") or {}).get("erp_batch_id") == batch_id
              and (r.get("data") or {}).get("event_id") == lot.get("event_id"), (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-LOT-1", "lotQuantity": 5,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        check("production-lot same command changed quantity rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-LOT-2", "lotQuantity": 2,
            "warehouseId": int(wh_id), "locationId": int(loc2_id), "policyVersion": 2,
        }, admin)
        check("production-lot frozen MES/warehouse/location target rejected", st == 400 and "已冻结" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-LOT-3", "lotQuantity": 5,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        check("production-lot exceeding planned quantity rejected", st == 400 and "超过工单计划量" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-LOT-4", "lotQuantity": 4,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        lot2 = r.get("data") or {}
        check("production-lot authorizes remaining planned quantity", st == 200 and lot2.get("erp_batch_id") != batch_id
              and (lot2.get("batch_code") or "").endswith("0002"), (st, lot2))
        st, r = call(f"/api/v1/erp/wm/trace-authorization/production-lot?erpWoId={WO1}&mesWoId={MES1}", token=admin)
        lots = r.get("data") or []
        check("production-lot GET lists authorized lots with quantities",
              st == 200 and len(lots) == 2 and [x.get("quantity") for x in lots] == ["6", "4"]
              and all(x.get("batch_code") for x in lots), (st, lots))
        st, r = call(f"/api/v1/erp/wm/trace-authorization/production-lot?erpWoId={WO1}&mesWoId=999999", token=admin)
        check("production-lot GET invalid MES reference rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/trace-authorization/production-lot?erpWoId={WO1}&mesWoId={MES1}", token=buyer)
        check("buyer denied 403 on production-lot read", st == 403, st)
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO3), "mesWoId": int(MES3), "commandId": "T28-LOT-5", "lotQuantity": 2,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        check("production-lot draft work order rejected", st == 400 and "已下达" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO4), "mesWoId": int(MES4), "commandId": "T28-LOT-6", "lotQuantity": 3,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 1,
        }, admin)
        check("production-lot policy version mismatch rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO4), "mesWoId": int(MES4), "commandId": "T28-LOT-6", "lotQuantity": 3,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        lot4 = r.get("data") or {}
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO4), "mesWoId": int(MES4), "commandId": "T28-LOT-7",
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, admin)
        check("production-lot legacy no-quantity returns original lot",
              st == 200 and (r.get("data") or {}).get("erp_batch_id") == lot4.get("erp_batch_id"), (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/trace-authorization/production-lot", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-LOT-8", "lotQuantity": 1,
            "warehouseId": int(wh_id), "locationId": int(loc1_id), "policyVersion": 2,
        }, buyer)
        check("buyer denied 403 on production-lot write", st == 403, st)

        print("== ⑧ WmTraceAuthorization backflush-reservation ==")
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO2), "mesWoId": int(MES2), "commandId": "T28-BF-1", "warehouseId": int(wh_id),
            "locationId": int(loc1_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL1),
            "selections": [
                {"sourceStockId": int(S_B1), "identityId": int(SN_B1), "erpBatchId": int(B_B), "quantity": 1},
                {"sourceStockId": int(S_B2), "identityId": int(SN_B2), "erpBatchId": int(B_B), "quantity": 1},
            ],
        }, admin)
        auths = r.get("data") or []
        res2 = psql(f"SELECT status||'|'||quantity::text||'|'||length(content_hash::text) FROM wm_trace_material_reservation WHERE tenant_id='000000' AND command_id='T28-BF-1'")
        lines = psql(f"SELECT COUNT(*)||'|'||COUNT(identity_id)||'|'||MIN(erp_batch_id) FROM wm_trace_material_reservation_line WHERE tenant_id='000000' AND reservation_id IN (SELECT reservation_id FROM wm_trace_material_reservation WHERE tenant_id='000000' AND command_id='T28-BF-1')")
        stocks = psql(f"SELECT string_agg(reserved_quantity::text||'/'||version::text, ',' ORDER BY stock_id) FROM wm_material_stock WHERE stock_id IN ({S_B1},{S_B2})")
        ob2 = psql(f"SELECT COUNT(*) FROM wm_trace_outbox WHERE tenant_id='000000' AND event_type='ERP_BACKFLUSH_ALLOCATION_AUTHORIZED' AND payload LIKE '%9900002802%'")
        check("backflush reserve creates reservation + lines + outbox + stock holds",
              st == 200 and len(auths) == 2 and all((x.get("event_id") or "").startswith("ERP-RESERVE-") for x in auths)
              and res2 == "RESERVED|2.0000|64" and lines == f"2|2|{B_B}" and stocks == "1.0000/2,1.0000/2" and ob2 == "2",
              (st, auths, res2, lines, stocks, ob2, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO2), "mesWoId": int(MES2), "commandId": "T28-BF-1", "warehouseId": int(wh_id),
            "locationId": int(loc1_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL1),
            "selections": [
                {"sourceStockId": int(S_B2), "identityId": int(SN_B2), "erpBatchId": int(B_B), "quantity": 1},
                {"sourceStockId": int(S_B1), "identityId": int(SN_B1), "erpBatchId": int(B_B), "quantity": 1},
            ],
        }, admin)
        check("backflush reserve same command replays authorizations",
              st == 200 and len(r.get("data") or []) == 2
              and (r.get("data") or [{}])[0].get("source_id") == (auths[0].get("source_id") if auths else -1), (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO2), "mesWoId": int(MES2), "commandId": "T28-BF-1", "warehouseId": int(wh_id),
            "locationId": int(loc1_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL1),
            "selections": [{"sourceStockId": int(S_B1), "identityId": int(SN_B1), "erpBatchId": int(B_B), "quantity": 1}],
        }, admin)
        check("backflush reserve same command changed selections rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO2), "mesWoId": int(MES2), "commandId": "T28-BF-2", "warehouseId": int(wh_id),
            "locationId": int(loc1_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL2),
            "selections": [{"sourceStockId": int(S_B1), "identityId": int(SN_B1), "erpBatchId": int(B_B), "quantity": 4}],
        }, admin)
        check("backflush reserve exceeding requirement rejected", st == 400 and "需求行" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO2), "mesWoId": int(MES2), "commandId": "T28-BF-3", "warehouseId": int(wh_id),
            "locationId": int(loc1_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL1),
            "selections": [{"sourceStockId": int(S_B1), "identityId": int(SN_B2), "erpBatchId": int(B_B), "quantity": 1}],
        }, admin)
        check("backflush reserve mismatched serial identity rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO2), "mesWoId": int(MES2), "commandId": "T28-BF-4", "warehouseId": int(wh_id),
            "locationId": int(loc2_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL1),
            "selections": [{"sourceStockId": int(S_B1), "identityId": int(SN_B1), "erpBatchId": int(B_B), "quantity": 1}],
        }, admin)
        check("backflush reserve out-of-range stock rejected", st == 400 and "仓储范围" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO1), "mesWoId": int(MES1), "commandId": "T28-BF-5", "warehouseId": int(wh_id),
            "locationId": int(loc1_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL1),
            "selections": [{"sourceStockId": int(S_B1), "identityId": int(SN_B1), "erpBatchId": int(B_B), "quantity": 1}],
        }, admin)
        check("backflush reserve non-backflush work order rejected", st == 400 and "倒冲" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/trace-authorization/backflush-reservation", "POST", {
            "erpWoId": int(WO2), "mesWoId": int(MES2), "commandId": "T28-BF-X", "warehouseId": int(wh_id),
            "locationId": int(loc1_id), "policyVersion": 2, "materialId": int(MB1), "requirementDetailId": int(DETAIL1),
            "selections": [{"sourceStockId": int(S_B1), "identityId": int(SN_B1), "erpBatchId": int(B_B), "quantity": 1}],
        }, buyer)
        check("buyer denied 403 on backflush reserve", st == 403, st)

        print("== ⑨ WmReceiptAmountCorrection ==")
        st, r = call(f"/api/v1/erp/wm/receipt-amount-correction/{TX_R}", token=admin)
        check("amount correction read before create returns null", st == 200 and r.get("data") is None, (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": int(TX_R), "reason": " 价格更正T28 "}, admin)
        corr = r.get("data") or {}
        check("amount correction creates immutable receipt",
              st == 200 and corr.get("correction_type") == "RECEIPT_TX_AMOUNT_CORRECTION_V1"
              and str(corr.get("related_tx_id")) == TX_R and str(corr.get("receive_id")) == RCV_HEAD
              and str(corr.get("receive_line_id")) == RCV_LINE and str(corr.get("order_id")) == PUR_ORDER
              and str(corr.get("stock_id")) == S_R and str(corr.get("material_id")) == MRECV
              and float(corr.get("quantity_snapshot") or 0) == 5.0 and float(corr.get("unit_cost_snapshot") or 0) == 8.0
              and float(corr.get("recorded_tx_amount") or 0) == 0.0 and float(corr.get("corrected_tx_amount") or 0) == 40.0
              and float(corr.get("amount_difference") or 0) == 40.0 and corr.get("reason") == "价格更正T28"
              and len(corr.get("intent_hash") or "") == 64 and len(corr.get("source_hash") or "") == 64
              and len(corr.get("evidence_hash") or "") == 64, (st, corr, msg_of(r)))
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": int(TX_R), "reason": "价格更正T28"}, admin)
        check("amount correction same intent returns same receipt",
              st == 200 and (r.get("data") or {}).get("correction_id") == corr.get("correction_id"), (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": int(TX_R), "reason": "另一个原因"}, admin)
        check("amount correction different reason rejected", st == 400 and "不同原因" in msg_of(r), (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/receipt-amount-correction/{TX_R}", token=admin)
        check("amount correction read returns saved receipt",
              st == 200 and (r.get("data") or {}).get("correction_id") == corr.get("correction_id")
              and float((r.get("data") or {}).get("amount_difference") or 0) == 40.0, (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/stocktx/{TX_R}", token=admin)
        txp = r.get("data") or {}
        check("stocktx projection shows correction audit",
              st == 200 and txp.get("amount_corrected") is True and str(txp.get("amount_correction_id")) == str(corr.get("correction_id"))
              and float(txp.get("recorded_tx_amount") or 0) == 0.0 and float(txp.get("corrected_tx_amount") or 0) == 40.0
              and float(txp.get("amount_difference") or 0) == 40.0 and float(txp.get("tx_amount") or 0) == 0.0, (st, txp))
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": int(TX_R), "reason": "x", "extra": 1}, admin)
        check("amount correction unknown field rejected", st == 400 and "仅允许" in msg_of(r), (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": 0, "reason": "x"}, admin)
        check("amount correction invalid txId rejected", st == 400, st)
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": int(TX_RES), "reason": "x"}, admin)
        check("amount correction non-RECEIVE_IN tx rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": 999999999, "reason": "x"}, admin)
        check("amount correction missing tx rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/receipt-amount-correction/{TX_R}", token=keeper)
        check("keeper denied 403 on amount correction (no amountCorrection perm)", st == 403, st)
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": int(TX_R), "reason": "价格更正T28"}, buyer)
        check("buyer denied 403 on amount correction write", st == 403, st)
        st, r = call(f"/api/v1/erp/wm/receipt-amount-correction/{TX_R}", token=t2admin)
        check("t2admin amount correction read isolated null", st == 200 and r.get("data") is None, (st, r.get("data")))
        st, r = call("/api/v1/erp/wm/receipt-amount-correction", "POST", {"txId": int(TX_R), "reason": "价格更正T28"}, t2admin)
        check("t2admin amount correction create isolated rejected", st == 400, (st, msg_of(r)))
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
    print("Day 22 phase28 result: PASS %d / FAIL %d" % (P, F))
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()
