#!/usr/bin/env python3
"""hede_ERP Day 23 / Batch B-8：erp/wm 委外发料 / 委外收货（2 Controller / 19 接口）。
覆盖：
- WmSubcontractIssueController 6：列表/详情/备料建议（FEFO-FIFO 可用库存）/创建（BOM快照行、超发守卫、单号）/删除（仅草稿）/
  过账（CAS、分配/自动扣库存、快照已发量守卫、自供行齐套自动下达工单）
- WmSubcontractReceiveController 13：列表/详情（IQC 状态/严格单件/处置来源/库位编码）/可选库位/处置视图/登记拒收处置（凭证幂等+冲突）/
  处置后续收货（额度、批次、重复凭证、撤销）/补货正式SN/创建收货草稿（默认目标仓、入库资格、必检自动建IQC）/删除草稿/
  补建 IQC/严格单件序列读取（扫码解析）与保存（冻结过账组+预留批次）/收货过账（IQC 合格门禁、CAS、批次或逐件入库、
  订单实收累加与达量完工）
- 权限 403（buyer）/租户隔离（t2admin）/静态计数基线。

前置：后端 127.0.0.1:8082（迁移 001~029）。
用法：python3 backend/tools/phase29_test.py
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
TODAY = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y%m%d")

R_SN, R_BATCH = "9900002991", "9900002992"
M_OUT, M_PROD, M_STRICT, M_INSP = "9900003001", "9900003002", "9900003003", "9900003004"
SC1, SC2, SC3, SC4, SC5, SC6 = "9900003011", "9900003012", "9900003013", "9900003014", "9900003015", "9900003016"
SC7, SC8 = "9900003017", "9900003018"
BL1, BL2, BL3 = "9900003021", "9900003022", "9900003023"
S1, S2 = "9900003031", "9900003032"
SN1, SN2, SN3, SN4 = "9900003041", "9900003042", "9900003043", "9900003044"
MATS = f"{M_OUT},{M_PROD},{M_STRICT},{M_INSP}"
ORDERS = f"{SC1},{SC2},{SC3},{SC4},{SC5},{SC6},{SC7},{SC8}"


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
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def msg_of(r):
    return str(r.get("message") or r.get("msg") or r.get("error") or r.get("raw") or "")


def cleanup():
    psql(
        f"DELETE FROM wm_trace_outbox WHERE tenant_id='000000' AND (aggregate_id IN ({ORDERS}) OR event_id LIKE 'SC-SN-%');"
        f"DELETE FROM wm_document_sn WHERE tenant_id='000000' AND (source_doc_id IN (SELECT issue_id FROM wm_subcontract_issue WHERE subcontract_id IN ({ORDERS})) "
        f"OR source_doc_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS})));"
        f"DELETE FROM wm_trace_posting_group WHERE tenant_id='000000' AND (source_doc_id IN (SELECT issue_id FROM wm_subcontract_issue WHERE subcontract_id IN ({ORDERS})) "
        f"OR source_doc_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS})));"
        f"DELETE FROM wm_subcontract_disposition_sn WHERE tenant_id='000000' AND original_receive_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS}));"
        f"DELETE FROM wm_subcontract_disposition_receipt WHERE tenant_id='000000' AND (disposition_id IN (SELECT disposition_id FROM wm_subcontract_disposition WHERE original_receive_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS}))) "
        f"OR receive_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS})));"
        f"DELETE FROM wm_subcontract_disposition WHERE tenant_id='000000' AND original_receive_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS}));"
        f"DELETE FROM qc_subcontract_iqc WHERE tenant_id='000000' AND receive_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS}));"
        f"DELETE FROM qc_iqc WHERE tenant_id='000000' AND material_id IN ({MATS});"
        f"DELETE FROM wm_subcontract_receive WHERE tenant_id='000000' AND subcontract_id IN ({ORDERS});"
        f"DELETE FROM wm_subcontract_issue_line WHERE tenant_id='000000' AND subcontract_id IN ({ORDERS});"
        f"DELETE FROM wm_subcontract_issue WHERE tenant_id='000000' AND subcontract_id IN ({ORDERS});"
        f"DELETE FROM wm_batch_number_receipt WHERE tenant_id='000000' AND (command_id LIKE 'SUBCONTRACT-RECEIVE%');"
        f"DELETE FROM wm_batch WHERE tenant_id='000000' AND (source_doc_type='SUBCONTRACT_RECEIVE' OR material_id IN ({MATS}));"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (material_id IN ({MATS}) OR material_stock_id IN ({S1},{S2}) "
        f"OR source_doc_id IN (SELECT issue_id FROM wm_subcontract_issue WHERE subcontract_id IN ({ORDERS})) "
        f"OR source_doc_id IN (SELECT receive_id FROM wm_subcontract_receive WHERE subcontract_id IN ({ORDERS})));"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND (stock_id IN ({S1},{S2}) OR material_id IN ({MATS}));"
        f"DELETE FROM wm_serial_reservation WHERE tenant_id='000000' AND (material_id IN ({MATS}) OR command_id LIKE 'SC_REPLACEMENT/%');"
        f"DELETE FROM wm_serial_lifecycle_command WHERE tenant_id='000000' AND identity_id IN (SELECT sn_id FROM wm_sn WHERE material_id IN ({MATS}));"
        f"DELETE FROM wm_sn WHERE tenant_id='000000' AND (sn_id IN ({SN1},{SN2},{SN3},{SN4}) OR material_id IN ({MATS}) OR registration_command LIKE 'SC_REPLACEMENT/%');"
        f"DELETE FROM wm_serial_sequence WHERE tenant_id='000000' AND namespace IN ('SERIAL','BATCH');"
        f"DELETE FROM prd_work_order WHERE tenant_id='000000' AND source_type='SUBCONTRACT' AND (wo_id IN (SELECT wo_id FROM prd_subcontract WHERE subcontract_id IN ({ORDERS}) AND wo_id IS NOT NULL) OR wo_no LIKE 'WO-SC-%-' || '{SUF}');"
        f"DELETE FROM prd_subcontract_bom_line WHERE tenant_id='000000' AND line_id IN ({BL1},{BL2},{BL3});"
        f"DELETE FROM prd_subcontract WHERE tenant_id='000000' AND subcontract_id IN ({ORDERS});"
        f"DELETE FROM bd_serial_number_rule WHERE tenant_id='000000' AND rule_id IN ({R_SN},{R_BATCH});"
        f"DELETE FROM bd_material WHERE tenant_id='000000' AND material_id IN ({MATS});"
    )


def main():
    admin = login("admin")
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    cleanup()

    print("== ① 静态计数（菜单与词条基线保持不变） ==")
    st, r = call("/api/v1/system/menus?lang=en", token=admin)
    menus = r.get("data") or []
    check("menus 494 (208 pages + 375 buttons + 6 dirs)",
          len(menus) >= 494
          and len([m for m in menus if m.get("menu_type") == "C"]) >= 113
          and len([m for m in menus if m.get("menu_type") == "F"]) >= 375, len(menus))
    st, r = call("/api/v1/system/i18n/coverage", token=admin)
    cov = r.get("data") or {}
    check("i18n coverage 1048 keys / 6288 entries zero missing",
          cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288
          and all(v == 0 for v in (cov.get("missing") or {}).values()), (cov.get("keyCount"), cov.get("entriesTotal")))

    print("== ② 夹具：仓库/库位/物料/规则/委外订单/BOM/库存/SN ==")
    wh = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T29测试仓-" + SUF}, admin)[1].get("data") or {}
    wh_id, wh_code = str(wh.get("warehouse_id") or ""), wh.get("warehouse_code") or ""
    area = call("/api/v1/erp/wm/storagearea", "POST", {
        "warehouseId": wh_id, "areaName": "T29A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin)[1].get("data") or {}
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    loc1 = call("/api/v1/erp/wm/storagelocation", "POST", {
        "areaId": area_id, "locationName": "T29L1", "enableFlag": 1}, admin)[1].get("data") or {}
    loc2 = call("/api/v1/erp/wm/storagelocation", "POST", {
        "areaId": area_id, "locationName": "T29L2", "enableFlag": 1}, admin)[1].get("data") or {}
    loc1_id, loc1_code = str(loc1.get("location_id") or ""), loc1.get("location_code") or ""
    loc2_id, loc2_code = str(loc2.get("location_id") or ""), loc2.get("location_code") or ""
    check("fixture warehouse/area/2 locations", bool(wh_id and area_id and loc1_id and loc2_id), (wh_id, area_id, loc1_id, loc2_id))

    psql(
        "INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, "
        "seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version, create_time) VALUES "
        f"({R_SN}, '000000', 'T29SN', 'T29 SN Rule', 'PRODUCT_SN', 'T29SN-', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now()),"
        f"({R_BATCH}, '000000', 'T29BT', 'T29 Batch Rule', 'BATCH_NO', 'T29B-', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now());"
        "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, "
        "tracking_version, tracking_stage, base_uom_id, status, is_serial_manage, is_batch_manage, inspection_required, sn_rule_id, batch_rule_id, "
        "standard_cost, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M_OUT}, 'T29OUT-{SUF}', 'T29委外发料件', 'T29-O', 1, 1, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, NULL, {R_BATCH}, 2, 0, 0, 0, '000000', now(), '0'),"
        f"({M_PROD}, 'T29PROD-{SUF}', 'T29委外产出件', 'T29-P', 1, 2, 0, 1, 'AUDIT', 26, 1, 0, 0, 0, NULL, {R_BATCH}, 8, 0, 0, 0, '000000', now(), '0'),"
        f"({M_STRICT}, 'T29STR-{SUF}', 'T29委外严序列件', 'T29-S', 1, 2, 0, 2, 'STRICT', 26, 1, 1, 1, 1, {R_SN}, {R_BATCH}, 12, 0, 0, 0, '000000', now(), '0'),"
        f"({M_INSP}, 'T29INSP-{SUF}', 'T29委外必检件', 'T29-I', 1, 2, 0, 1, 'AUDIT', 26, 1, 0, 0, 1, NULL, {R_BATCH}, 5, 0, 0, 0, '000000', now(), '0');"
        "INSERT INTO prd_subcontract (subcontract_id, tenant_id, subcontract_no, vendor_id, vendor_code, vendor_name, material_id, material_code, "
        "material_name, material_spec, base_uom_name, planned_qty, actual_qty, unit_price, total_amount, status, sn_generated_qty, "
        "target_warehouse_id, target_warehouse_name, del_flag, create_time, update_time) VALUES "
        f"({SC1}, '000000', 'SC-T29A-{SUF}', 1, 'V1', 'T29供应商', {M_PROD}, 'T29PROD-{SUF}', 'T29委外产出件', 'T29-P', '件', 5, 0, 3, 15, 'APPROVED', 0, {wh_id}, 'T29仓', '0', now(), now()),"
        f"({SC2}, '000000', 'SC-T29B-{SUF}', 1, 'V1', 'T29供应商', {M_PROD}, 'T29PROD-{SUF}', 'T29委外产出件', 'T29-P', '件', 5, 0, 3, 15, 'RELEASED', 0, {wh_id}, 'T29仓', '0', now(), now()),"
        f"({SC3}, '000000', 'SC-T29C-{SUF}', 1, 'V1', 'T29供应商', {M_STRICT}, 'T29STR-{SUF}', 'T29委外严序列件', 'T29-S', '件', 2, 0, 5, 10, 'RELEASED', 0, {wh_id}, 'T29仓', '0', now(), now()),"
        f"({SC4}, '000000', 'SC-T29D-{SUF}', 1, 'V1', 'T29供应商', {M_INSP}, 'T29INSP-{SUF}', 'T29委外必检件', 'T29-I', '件', 3, 0, 2, 6, 'RELEASED', 0, {wh_id}, 'T29仓', '0', now(), now()),"
        f"({SC5}, '000000', 'SC-T29E-{SUF}', 1, 'V1', 'T29供应商', {M_PROD}, 'T29PROD-{SUF}', 'T29委外产出件', 'T29-P', '件', 1, 0, 3, 3, 'DRAFT', 0, {wh_id}, 'T29仓', '0', now(), now()),"
        f"({SC6}, '000000', 'SC-T29F-{SUF}', 1, 'V1', 'T29供应商', {M_INSP}, 'T29INSP-{SUF}', 'T29委外必检件', 'T29-I', '件', 3, 0, 2, 6, 'RELEASED', 0, {wh_id}, 'T29仓', '0', now(), now()),"
        f"({SC7}, '000000', 'SC-T29G-{SUF}', 1, 'V1', 'T29供应商', {M_STRICT}, 'T29STR-{SUF}', 'T29委外严序列件', 'T29-S', '件', 2, 0, 5, 10, 'RELEASED', 0, {wh_id}, 'T29仓', '0', now(), now()),"
        f"({SC8}, '000000', 'SC-T29H-{SUF}', 1, 'V1', 'T29供应商', {M_PROD}, 'T29PROD-{SUF}', 'T29委外产出件', 'T29-P', '件', 3, 0, 3, 9, 'APPROVED', 0, {wh_id}, 'T29仓', '0', now(), now());"
        "INSERT INTO prd_subcontract_bom_line (line_id, tenant_id, subcontract_id, material_id, material_code, material_name, material_spec, "
        "base_uom_name, quantity_per, loss_rate, demand_qty, issued_qty, supply_type, del_flag, create_time) VALUES "
        f"({BL1}, '000000', {SC1}, {M_OUT}, 'T29OUT-{SUF}', 'T29委外发料件', 'T29-O', '件', 2, 0, 10, 0, 'SELF_PROVIDED', '0', now()),"
        f"({BL2}, '000000', {SC1}, {M_OUT}, 'T29OUT-{SUF}', 'T29委外发料件', 'T29-O', '件', 1, 0, 5, 0, 'SELF_PROVIDED', '0', now()),"
        f"({BL3}, '000000', {SC8}, {M_OUT}, 'T29OUT-{SUF}', 'T29委外发料件', 'T29-O', '件', 3, 0, 3, 0, 'SELF_PROVIDED', '0', now());"
        "INSERT INTO wm_material_stock (stock_id, tenant_id, category_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, "
        "stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES "
        f"({S1}, '000000', 1, {M_OUT}, 'T29OUT-{SUF}', 'T29委外发料件', 'T29-O', '26', '件', {wh_id}, '{wh_code}', 'T29仓', {area_id}, '{area_code}', 'T29A区', {loc1_id}, '{loc1_code}', 'T29L1', "
        "20, 0, 2, 40, 0, 1, 1, '2026-12-01', '0', now()),"
        f"({S2}, '000000', 1, {M_OUT}, 'T29OUT-{SUF}', 'T29委外发料件', 'T29-O', '26', '件', {wh_id}, '{wh_code}', 'T29仓', {area_id}, '{area_code}', 'T29A区', {loc2_id}, '{loc2_code}', 'T29L2', "
        "10, 0, 3, 30, 0, 1, 1, '2026-12-05', '0', now());"
        "INSERT INTO wm_sn (sn_id, tenant_id, sn_code, material_id, material_code, material_name, material_spec, status, "
        "source_doc_type, source_doc_id, identity_version, del_flag, create_time) VALUES "
        f"({SN1}, '000000', 'T29SN-A-{SUF}', {M_STRICT}, 'T29STR-{SUF}', 'T29委外严序列件', 'T29-S', 'REGISTERED', 'SUBCONTRACT', {SC3}, 1, '0', now()),"
        f"({SN2}, '000000', 'T29SN-B-{SUF}', {M_STRICT}, 'T29STR-{SUF}', 'T29委外严序列件', 'T29-S', 'REGISTERED', 'SUBCONTRACT', {SC3}, 1, '0', now()),"
        f"({SN3}, '000000', 'T29SN-C-{SUF}', {M_STRICT}, 'T29STR-{SUF}', 'T29委外严序列件', 'T29-S', 'REGISTERED', 'SUBCONTRACT', {SC7}, 1, '0', now()),"
        f"({SN4}, '000000', 'T29SN-D-{SUF}', {M_STRICT}, 'T29STR-{SUF}', 'T29委外严序列件', 'T29-S', 'REGISTERED', 'SUBCONTRACT', {SC7}, 1, '0', now());"
    )
    check("fixture rows inserted",
          psql(f"SELECT COUNT(*) FROM prd_subcontract WHERE subcontract_id IN ({ORDERS})") == "8"
          and psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id IN ({S1},{S2})") == "2"
          and psql(f"SELECT COUNT(*) FROM wm_sn WHERE sn_id IN ({SN1},{SN2})") == "2")

    try:
        print("== ③ 委外发料：备料建议 / 创建校验 / 过账 / 自动下达 ==")
        st, r = call(f"/api/v1/erp/wm/sc-issue/suggest/{SC1}", token=keeper)
        sug = r.get("data") or []
        s1 = sug[0] if len(sug) > 0 else {}
        s2 = sug[1] if len(sug) > 1 else {}
        check("suggest returns 2 self-provided BOM rows with FEFO allocation",
              st == 200 and len(sug) == 2 and s1.get("bom_line_id") == 9900003021
              and s1.get("demand_qty") == "10.000000" and s1.get("allocated_qty") == "10.000000"
              and s1.get("shortage") == "0.000000" and len(s1.get("allocations") or []) == 1
              and str((s1.get("allocations") or [{}])[0].get("stock_id")) == S1
              and s2.get("allocated_qty") == "5.000000", (st, sug, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-issue/suggest/999", token=keeper)
        check("suggest unknown order rejected", st >= 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {"subcontractId": int(SC1), "lines": []}, keeper)
        check("create issue with empty lines rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC1), "lines": [{"issueQty": 1}]}, keeper)
        check("create issue without bomLineId rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC1), "lines": [{"bomLineId": int(BL1), "issueQty": 11}]}, keeper)
        check("create issue over demand rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC5), "lines": [{"bomLineId": int(BL1), "issueQty": 1}]}, keeper)
        check("create issue on DRAFT order rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC1),
            "issuerName": "T29发料人",
            "lines": [{"bomLineId": int(BL1), "issueQty": 4}, {"bomLineId": int(BL2), "issueQty": 2}],
        }, keeper)
        tmp_issue = r.get("data")
        check("create draft issue returns id", st == 200 and bool(tmp_issue), (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-issue/{tmp_issue}", token=keeper)
        d = r.get("data") or {}
        check("issue detail returns issue + 2 lines with DRAFT status",
              st == 200 and (d.get("issue") or {}).get("status") == "DRAFT"
              and len(d.get("lines") or []) == 2
              and str((d.get("issue") or {}).get("issue_no") or "").startswith("SCO" + TODAY)
              and (d.get("issue") or {}).get("total_qty") == "6.0000", (st, d, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-issue/list/{SC1}", token=keeper)
        check("issue list by subcontract returns 1 row", st == 200 and len(r.get("data") or []) == 1, (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/sc-issue/{tmp_issue}", "DELETE", token=keeper)
        check("delete draft issue ok", st == 200 and (r.get("data") or {}).get("deleted") is True, (st, r))
        st, r = call(f"/api/v1/erp/wm/sc-issue/{tmp_issue}", token=keeper)
        check("deleted issue no longer found", st == 404, st)

        # 正式发料过账：BL1 10 + BL2 5 自动 FEFO 分配（先 S1 再 S2）
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC1),
            "lines": [{"bomLineId": int(BL1), "issueQty": 10}, {"bomLineId": int(BL2), "issueQty": 5}],
        }, keeper)
        issue_id = r.get("data")
        check("create issue 10+5 ok", st == 200 and bool(issue_id), (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-issue/post/{issue_id}", "PUT", token=keeper)
        check("post issue succeeds", st == 200 and (r.get("data") or {}).get("posted") is True, (st, r.get("message")))
        stock_after = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id IN ({S1},{S2}) ORDER BY stock_id").replace("\n", "|")
        tx_cnt = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_ISSUE' AND source_doc_id={issue_id} AND tx_type='SUBCONTRACT_ISSUE' AND tx_flag=-1")
        bom_after = psql(f"SELECT issued_qty::text FROM prd_subcontract_bom_line WHERE line_id IN ({BL1},{BL2}) ORDER BY line_id").replace("\n", "|")
        order1 = psql(f"SELECT status||'|'||COALESCE(wo_id::text,'')||'|'||COALESCE(wo_no,'') FROM prd_subcontract WHERE subcontract_id={SC1}")
        wo = psql(f"SELECT wo_status||'|'||source_type||'|'||planned_qty::text FROM prd_work_order WHERE tenant_id='000000' AND wo_no='WO-SC-SC-T29A-{SUF}'")
        # S1 20-10-5=5; S2 10-0=10；S1 优先因 recpt_date 较早
        check("post issue deducts FEFO stock and writes 2 SUBCONTRACT_ISSUE txs",
              stock_after == "5.0000|10.0000" and tx_cnt == "2", (stock_after, tx_cnt))
        check("post issue accumulates bom issued_qty", bom_after == "10.0000|5.0000", bom_after)
        check("all self lines fulfilled advances order to RELEASED with WO-SC work order",
              order1.startswith("RELEASED|") and f"|WO-SC-SC-T29A-{SUF}" in order1
              and wo == "RELEASED|SUBCONTRACT|5.0000", (order1, wo))
        st, r = call(f"/api/v1/erp/wm/sc-issue/post/{issue_id}", "PUT", token=keeper)
        stock_again = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id IN ({S1},{S2}) ORDER BY stock_id").replace("\n", "|")
        check("re-post issue replays idempotently without extra deduction",
              st == 200 and (r.get("data") or {}).get("replayed") is True and stock_again == stock_after, (st, r, stock_again))
        st, r = call(f"/api/v1/erp/wm/sc-issue/{issue_id}", "DELETE", token=keeper)
        check("delete posted issue rejected", st == 400, (st, msg_of(r)))

        # 显式分配冲突
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC1),
            "lines": [{"bomLineId": int(BL1), "issueQty": 1,
                       "allocJson": json.dumps([{"stockId": int(S1), "deductQty": 1}])}],
        }, keeper)
        check("create issue over remaining demand after posting rejected", st == 400, (st, msg_of(r)))

        print("== ④ 委外收货标准闭环：创建 / 库位 / 过账 / 达量完工 ==")
        st, r = call(f"/api/v1/erp/wm/sc-receive/locations/{wh_id}", token=keeper)
        locs = r.get("data") or []
        check("receive locations returns enabled ordinary locations",
              st == 200 and any(str(x.get("location_id")) == loc1_id for x in locs), (st, locs, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC2), "receivedQty": 2,
                                                           "targetLocationId": int(loc1_id)}, keeper)
        recv1 = r.get("data")
        check("create receive draft returns id", st == 200 and bool(recv1), (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{recv1}", token=keeper)
        d = r.get("data") or {}
        check("receive get returns EXEMPT iqc + warehouse snapshot",
              st == 200 and d.get("status") == "DRAFT" and d.get("iqc_status") == "EXEMPT"
              and str(d.get("receive_no") or "").startswith("SCR" + TODAY)
              and d.get("iqc_required_at_create") == 0 and d.get("received_qty") == "2.0000", (st, d, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC2), "receivedQty": 3,
                                                           "targetLocationId": int(loc1_id)}, keeper)
        recv2 = r.get("data")
        check("create second receive draft (3) ok", st == 200 and bool(recv2), (st, r.get("message")))
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC2), "receivedQty": 0.00001}, keeper)
        check("receive qty precision >4 decimals rejected", st == 400, (st, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC2), "receivedQty": 6}, keeper)
        check("receive qty over remaining rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/post/{recv1}", "PUT", {}, keeper)
        check("post receive (batch path) succeeds", st == 200 and (r.get("data") or {}).get("posted") is True, (st, r.get("message")))
        posted_row = psql(f"SELECT status||'|'||COALESCE(qualified_iqc_id::text,'') FROM wm_subcontract_receive WHERE receive_id={recv1}")
        batch_row = psql(f"SELECT status||'|'||source_doc_type||'|'||received_qty::text FROM wm_batch WHERE tenant_id='000000' AND source_doc_type='SUBCONTRACT_RECEIVE' AND source_doc_id={recv1}")
        tx_row = psql(f"SELECT tx_type||'|'||tx_flag||'|'||tx_quantity::text FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_RECEIVE' AND source_doc_id={recv1}")
        stock_prod = psql(f"SELECT COALESCE(SUM(stock_quantity),0)::text FROM wm_material_stock WHERE tenant_id='000000' AND material_id={M_PROD}")
        check("post receive creates ACTIVE batch, stock +2 and SUBCONTRACT_RECEIVE tx",
              posted_row == "POSTED|" and batch_row == "ACTIVE|SUBCONTRACT_RECEIVE|2.0000"
              and tx_row == "SUBCONTRACT_RECEIVE|1|2.0000" and stock_prod == "2.0000", (posted_row, batch_row, tx_row, stock_prod))
        st, r = call(f"/api/v1/erp/wm/sc-receive/post/{recv1}", "PUT", {}, keeper)
        stock_prod2 = psql(f"SELECT COALESCE(SUM(stock_quantity),0)::text FROM wm_material_stock WHERE tenant_id='000000' AND material_id={M_PROD}")
        check("re-post receive replays idempotently", st == 200 and (r.get("data") or {}).get("replayed") is True and stock_prod2 == stock_prod, (st, r, stock_prod2))
        st, r = call(f"/api/v1/erp/wm/sc-receive/post/{recv2}", "PUT", {}, keeper)
        order2 = psql(f"SELECT status||'|'||actual_qty::text||'|'||(actual_end_date IS NOT NULL)::text FROM prd_subcontract WHERE subcontract_id={SC2}")
        check("second receive posting reaches planned qty and completes order",
              st == 200 and order2 == "COMPLETED|5.0000|true", (st, order2, msg_of(r)))
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC2), "receivedQty": 1}, keeper)
        check("receive on COMPLETED order rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{recv1}", "DELETE", token=keeper)
        check("delete posted receive rejected", st == 400, (st, msg_of(r)))

        print("== ⑤ 必检收货 IQC：自动建检 / 不合格处置 / 后续收货 / 补建 ==")
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC4), "receivedQty": 3,
                                                           "targetLocationId": int(loc1_id)}, keeper)
        insp_recv = r.get("data")
        check("create inspection-required receive auto-creates IQC", st == 200 and bool(insp_recv), (st, r.get("message")))
        qc1 = psql(f"SELECT q.status||'|'||q.inspect_result FROM qc_subcontract_iqc b JOIN qc_iqc q ON q.tenant_id=b.tenant_id AND q.iqc_id=b.iqc_id WHERE b.receive_id={insp_recv}")
        check("auto IQC persisted as PENDING/PENDING", qc1 == "PENDING|PENDING", qc1)
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}", token=keeper)
        d = r.get("data") or {}
        check("receive get shows NEEDS_IQC/PENDING and iqc_no",
              st == 200 and d.get("iqc_status") == "PENDING" and bool(d.get("iqc_id")) and bool(d.get("iqc_no")), (st, d))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/iqc", "POST", token=keeper)
        check("POST /iqc returns same pending inspection", st == 200 and (r.get("data") or {}).get("status") == "PENDING"
              and (r.get("data") or {}).get("result") == "PENDING", (st, r.get("data"), msg_of(r)))
        qc_id = (d.get("iqc_id"))
        psql(f"UPDATE qc_iqc SET status='COMPLETED', inspect_result='UNQUALIFIED', update_time=now() WHERE iqc_id={qc_id}")
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", token=keeper)
        view = r.get("data") or {}
        check("dispositions view: remaining=3, can_record true, IQC UNQUALIFIED",
              st == 200 and view.get("remaining_qty") == "3.000000" and view.get("can_record") is True
              and view.get("can_receive") is True and view.get("order_remaining_qty") == "3.000000", (st, view, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/post/{insp_recv}", "PUT", {}, keeper)
        check("post unqualified receive rejected (409)", st == 409, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", "POST", {
            "action": "RETURN", "quantity": 1, "reference": "T29-RET-1", "reason": "外观损坏"}, keeper)
        disp1 = r.get("data")
        check("record partial RETURN disposition ok", st == 200 and bool(disp1), (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", "POST", {
            "action": "RETURN", "quantity": 1, "reference": "T29-RET-1", "reason": "外观损坏"}, keeper)
        check("same disposition reference replays", st == 200 and r.get("data") == disp1, (st, r.get("data"), disp1))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", "POST", {
            "action": "RETURN", "quantity": 2, "reference": "T29-RET-1", "reason": "外观损坏"}, keeper)
        check("same disposition reference with different qty conflicts", st == 409, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", "POST", {
            "action": "REPLACEMENT", "quantity": 2, "reference": "T29-REP-1", "reason": "整批更换"}, keeper)
        disp2 = r.get("data")
        check("record remaining REPLACEMENT disposition moves receive to DISPOSED",
              st == 200 and bool(disp2)
              and psql(f"SELECT status FROM wm_subcontract_receive WHERE receive_id={insp_recv}") == "DISPOSED", (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", "POST", {
            "action": "RETURN", "quantity": 1, "reference": "T29-RET-X", "reason": "超出"}, keeper)
        check("disposition on non-draft receive rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", token=keeper)
        view = r.get("data") or {}
        entries = view.get("entries") or []
        check("dispositions view lists 2 entries with remaining followup 0/2",
              view.get("remaining_qty") == "0.000000" and view.get("can_record") is False
              and len(entries) == 2 and entries[0].get("followup_remaining_qty") == "0.000000"
              and entries[1].get("followup_remaining_qty") == "2.000000"
              and len(entries[1].get("serials") or []) == 0, view)
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions/{disp1}/receipts", "POST", {
            "quantity": 1, "reference": "T29-F-0", "vendorBatchCode": "VB-X"}, keeper)
        check("followup on RETURN disposition rejected (no quota)", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions/{disp2}/receipts", "POST", {
            "quantity": 2, "reference": "T29-F-1"}, keeper)
        check("followup requires vendor batch code for REPLACEMENT", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions/{disp2}/receipts", "POST", {
            "quantity": 2, "reference": "T29-F-1", "vendorBatchCode": "VB-T29"}, keeper)
        follow1 = r.get("data")
        check("create followup receive draft ok", st == 200 and bool(follow1), (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions/{disp2}/receipts", "POST", {
            "quantity": 2, "reference": "T29-F-1", "vendorBatchCode": "VB-T29"}, keeper)
        check("same followup reference replays same receive id", st == 200 and r.get("data") == follow1, (st, r.get("data"), follow1))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions/{disp2}/receipts", "POST", {
            "quantity": 1, "reference": "T29-F-1", "vendorBatchCode": "VB-T29"}, keeper)
        check("same followup reference with different qty conflicts", st == 409, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{follow1}", token=keeper)
        frow = r.get("data") or {}
        check("followup receive shows disposition_origin and forced inspection",
              st == 200 and frow.get("status") == "DRAFT" and frow.get("iqc_required_at_create") == 1
              and (frow.get("disposition_origin") or {}).get("action") == "REPLACEMENT"
              and (frow.get("disposition_origin") or {}).get("disposition_id") == disp2, (st, frow))
        st, r = call(f"/api/v1/erp/wm/sc-receive/list/{SC4}", token=keeper)
        lst = r.get("data") or []
        check("receive list by subcontract includes originals and followup with disposition_origin",
              st == 200 and len(lst) == 2 and any((x.get("disposition_origin") or {}).get("action") == "REPLACEMENT" for x in lst), (st, lst))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", token=keeper)
        entries = (r.get("data") or {}).get("entries") or []
        check("dispositions entries show followup draft quantity",
              len(entries) == 2 and len(entries[1].get("followups") or []) == 1
              and entries[1]["followups"][0].get("status") == "DRAFT"
              and entries[1]["followups"][0].get("vendor_batch_code") == "VB-T29", entries)
        st, r = call(f"/api/v1/erp/wm/sc-receive/{follow1}", "DELETE", token=keeper)
        check("delete followup draft ok (IQC pending not rejected)", st == 200 and (r.get("data") or {}).get("deleted") is True, (st, r))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions", token=keeper)
        entries = (r.get("data") or {}).get("entries") or []
        check("withdrawn followup shows WITHDRAWN status",
              len(entries) == 2 and entries[1]["followups"][0].get("status") == "WITHDRAWN", entries)
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}/dispositions/{disp2}/receipts", "POST", {
            "quantity": 2, "reference": "T29-F-1", "vendorBatchCode": "VB-T29"}, keeper)
        check("reusing withdrawn followup reference rejected", st == 409, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv}", "DELETE", token=keeper)
        check("delete disposed receive rejected", st == 400, (st, msg_of(r)))

        # 第二张必检拒收单：不合格未处置时删除拒绝
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC4), "receivedQty": 1}, keeper)
        insp_recv2 = r.get("data")
        qc2 = psql(f"SELECT b.iqc_id FROM qc_subcontract_iqc b WHERE b.receive_id={insp_recv2}")
        psql(f"UPDATE qc_iqc SET status='COMPLETED', inspect_result='UNQUALIFIED' WHERE iqc_id={qc2}")
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv2}", "DELETE", token=keeper)
        check("delete rejected un-disposed receive rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{insp_recv2}/iqc", "POST", token=keeper)
        check("ensure IQC on unrelated pending scope returns same inspection? (rejected scope still matches)",
              st == 200 and (r.get("data") or {}).get("id") == int(qc2), (st, r.get("data"), qc2))

        print("== ⑥ 严格单件收货：扫码 / 保存冻结 / 预留批次 / 逐件过账 ==")
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC3), "receivedQty": 2,
                                                           "targetLocationId": int(loc2_id)}, keeper)
        strict_recv = r.get("data")
        check("create strict serial receive draft (no auto IQC yet)", st == 200 and bool(strict_recv)
              and psql(f"SELECT COUNT(*) FROM qc_subcontract_iqc WHERE receive_id={strict_recv}") == "0", (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}", token=keeper)
        d = r.get("data") or {}
        check("strict receive get reports strict_serial true and NEEDS_IQC",
              st == 200 and d.get("strict_serial") is True and d.get("iqc_status") == "NEEDS_IQC", (st, d))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials", token=keeper)
        d = r.get("data") or {}
        check("serials detail empty with EXEMPT? selection_status EMPTY",
              st == 200 and d.get("selection_status") == "EMPTY" and d.get("sn_items") == []
              and (d.get("policy") or {}).get("stage") == "STRICT"
              and (d.get("policy") or {}).get("serial_managed") is True, (st, d, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials?snCode=T29SN-A-{SUF}", token=keeper)
        d = r.get("data") or {}
        check("scan serial resolves identity",
              st == 200 and str(d.get("identity_id")) == SN1 and d.get("sn_code") == f"T29SN-A-{SUF}", (st, d, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials?snCode=NOPE-{SUF}", token=keeper)
        check("scan unknown serial rejected (409)", st == 409, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials", "PUT", {"identityIds": [int(SN1), int(SN1)]}, keeper)
        check("save serials rejects duplicates", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials", "PUT", {"identityIds": [int(SN1)]}, keeper)
        check("save serials rejects count mismatch", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials", "PUT", {"identityIds": [int(SN1), int(SN2)]}, keeper)
        d = r.get("data") or {}
        check("save serials freezes selection PREPARED with 2 items",
              st == 200 and d.get("selection_status") == "PREPARED" and len(d.get("sn_items") or []) == 2, (st, d, msg_of(r)))
        group_row = psql(f"SELECT status||'|'||tx_type||'|'||quantity::text||'|'||(LENGTH(content_hash)=64)::text FROM wm_trace_posting_group WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_RECEIVE' AND source_doc_id={strict_recv}")
        docsn = psql(f"SELECT COUNT(*) FROM wm_document_sn WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_RECEIVE' AND source_doc_id={strict_recv} AND posting_group_id IS NOT NULL")
        batch_locked = psql(f"SELECT b.status||'|'||b.received_qty::text||'|'||(r.batch_id=b.batch_id)::text FROM wm_batch b JOIN wm_batch_number_receipt r ON r.tenant_id=b.tenant_id AND r.command_id='SUBCONTRACT-RECEIVE-SN:{strict_recv}' WHERE b.tenant_id='000000' AND b.source_doc_id={strict_recv}")
        check("freeze writes PREPARED posting group + 2 document_sn + LOCKED reserved batch",
              group_row == "PREPARED|SUBCONTRACT_RECEIVE|2.0000|true" and docsn == "2"
              and batch_locked == "LOCKED|0.0000|true", (group_row, docsn, batch_locked))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials", "PUT", {"identityIds": [int(SN1), int(SN2)]}, keeper)
        check("re-save identical serials replays", st == 200 and (r.get("data") or {}).get("selection_status") == "PREPARED", (st, r.get("message")))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/serials", "PUT", {"identityIds": [int(SN1), int(999)]}, keeper)
        check("re-save different serials rejected", st >= 400, (st, msg_of(r)))
        iqc3 = psql(f"SELECT b.iqc_id||'|'||COALESCE(b.serial_hash,'') FROM qc_subcontract_iqc b WHERE b.receive_id={strict_recv}")
        iqc3_parts = iqc3.split("|")
        check("saving serials auto-creates IQC with serial_hash", len(iqc3_parts) == 2 and iqc3_parts[0].isdigit() and len(iqc3_parts[1]) == 64, iqc3)
        st, r = call(f"/api/v1/erp/wm/sc-receive/post/{strict_recv}", "PUT", {}, keeper)
        check("post strict receive without qualified IQC rejected (409)", st == 409, (st, msg_of(r)))
        psql(f"UPDATE qc_iqc SET status='COMPLETED', inspect_result='QUALIFIED' WHERE iqc_id={iqc3_parts[0]}")
        st, r = call(f"/api/v1/erp/wm/sc-receive/post/{strict_recv}", "PUT", {}, keeper)
        sn_rows = psql(f"SELECT COUNT(*)||'|'||SUM(CASE WHEN status='IN_STOCK' AND stock_id IS NOT NULL THEN 1 ELSE 0 END) FROM wm_sn WHERE sn_id IN ({SN1},{SN2})")
        sn_stock = psql(f"SELECT COUNT(*)||'|'||SUM(stock_quantity)::text||'|'||MAX(tracking_version)::text FROM wm_material_stock WHERE tenant_id='000000' AND sn_id IN ({SN1},{SN2})")
        sn_tx = psql(f"SELECT COUNT(*)||'|'||SUM(tx_quantity)::text FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_RECEIVE' AND source_doc_id={strict_recv} AND tx_type='SUBCONTRACT_RECEIVE'")
        order3 = psql(f"SELECT status||'|'||actual_qty::text FROM prd_subcontract WHERE subcontract_id={SC3}")
        batch_after = psql(f"SELECT status||'|'||received_qty::text FROM wm_batch WHERE tenant_id='000000' AND source_doc_type='SUBCONTRACT_RECEIVE' AND source_doc_id={strict_recv}")
        group_after = psql(f"SELECT status FROM wm_trace_posting_group WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_RECEIVE' AND source_doc_id={strict_recv}")
        check("post strict receive creates per-SN stock/tx, updates SN to IN_STOCK and completes order",
              st == 200 and sn_rows == "2|2" and sn_stock == "2|2.0000|2" and sn_tx == "2|2.0000"
              and order3 == "COMPLETED|2.0000" and batch_after == "ACTIVE|2.0000" and group_after == "POSTED",
              (st, msg_of(r), sn_rows, sn_stock, sn_tx, order3, batch_after, group_after))
        st, r = call(f"/api/v1/erp/wm/sc-receive/post/{strict_recv}", "PUT", {}, keeper)
        check("re-post strict receive replays without duplicates",
              st == 200 and (r.get("data") or {}).get("replayed") is True
              and psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE tenant_id='000000' AND sn_id IN ({SN1},{SN2})") == "2", (st, r))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict_recv}/replacement-serials", token=keeper)
        check("replacement-serials empty for non-replacement receive", st == 200 and r.get("data") == [], (st, r.get("data")))

        print("== ⑥b 显式批次分配 / 严格单件处置补货新SN ==")
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC8),
            "lines": [{"bomLineId": int(BL3), "issueQty": 3,
                       "allocJson": json.dumps([{"stockId": int(S2), "deductQty": 2}])}],
        }, keeper)
        bad_issue = r.get("data")
        stp, rp = call(f"/api/v1/erp/wm/sc-issue/post/{bad_issue}", "PUT", token=keeper) if bad_issue else (0, {})
        check("post issue with mismatched explicit allocation rejected", st == 200 and stp == 400, (st, stp, msg_of(rp)))
        if bad_issue:
            call(f"/api/v1/erp/wm/sc-issue/{bad_issue}", "DELETE", token=keeper)
        st, r = call("/api/v1/erp/wm/sc-issue", "POST", {
            "subcontractId": int(SC8),
            "lines": [{"bomLineId": int(BL3), "issueQty": 3,
                       "allocJson": json.dumps([{"stockId": int(S2), "deductQty": 3}])}],
        }, keeper)
        exp_issue = r.get("data")
        st2, r2 = call(f"/api/v1/erp/wm/sc-issue/post/{exp_issue}", "PUT", token=keeper) if exp_issue else (0, {})
        s2_after = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S2}")
        s1_now = psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={S1}")
        tx_exp = psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_ISSUE' AND source_doc_id={exp_issue} AND tx_type='SUBCONTRACT_ISSUE'")
        check("explicit allocation deducts designated stock only",
              st2 == 200 and s2_after == "7.0000" and tx_exp == "1", (st2, s2_after, s1_now, tx_exp, msg_of(r2)))

        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC7), "receivedQty": 2,
                                                           "targetLocationId": int(loc1_id)}, keeper)
        strict2 = r.get("data")
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict2}/serials", "PUT", {"identityIds": [int(SN3), int(SN4)]}, keeper)
        check("strict replacement fixture serials frozen", st == 200 and (r.get("data") or {}).get("selection_status") == "PREPARED", (st, r))
        iqc4 = psql(f"SELECT b.iqc_id FROM qc_subcontract_iqc b WHERE b.receive_id={strict2}")
        psql(f"UPDATE qc_iqc SET status='COMPLETED', inspect_result='UNQUALIFIED' WHERE iqc_id={iqc4}")
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict2}/dispositions", token=keeper)
        view = r.get("data") or {}
        check("strict rejected receive offers 2 available serials for disposition",
              st == 200 and view.get("can_record") is True and len(view.get("available_serials") or []) == 2, (st, view))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict2}/dispositions", "POST", {
            "action": "REPLACEMENT", "quantity": 1, "reference": "T29-SREP-1", "reason": "逐件更换",
            "identityIds": [int(SN3)]}, keeper)
        disp3 = r.get("data")
        check("strict disposition records selected SN in scope", st == 200 and bool(disp3), (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict2}/dispositions", "POST", {
            "action": "REPLACEMENT", "quantity": 1, "reference": "T29-SREP-2", "reason": "重复SN",
            "identityIds": [int(SN3)]}, keeper)
        check("strict disposition rejects already disposed SN", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict2}/dispositions/{disp3}/receipts", "POST", {
            "quantity": 1, "reference": "T29-SF-1", "vendorBatchCode": "VB-STR"}, keeper)
        follow2 = r.get("data")
        new_sn = psql(f"SELECT COUNT(*)||'|'||MIN(sn_code) FROM wm_sn WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_RECEIVE' AND source_doc_id={follow2}")
        resv = psql(f"SELECT COUNT(*) FROM wm_serial_reservation WHERE tenant_id='000000' AND command_id='SC_REPLACEMENT/{follow2}' AND status='RESERVED'")
        st, r = call(f"/api/v1/erp/wm/sc-receive/{follow2}/replacement-serials", token=keeper)
        rs = r.get("data") or []
        check("strict REPLACEMENT followup reserves a new SN and lists replacement serial",
              st == 200 and len(rs) == 1 and str(rs[0].get("sn_code") or "").startswith("T29SN-" + TODAY)
              and new_sn.endswith(rs[0].get("sn_code")) and resv == "1", (st, rs, new_sn, resv))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{strict2}/dispositions/{disp3}/receipts", "POST", {
            "quantity": 1, "reference": "T29-SF-1", "vendorBatchCode": "VB-STR"}, keeper)
        sn_cnt = psql(f"SELECT COUNT(*) FROM wm_sn WHERE tenant_id='000000' AND source_doc_type='WM_SUBCONTRACT_RECEIVE' AND source_doc_id={follow2}")
        check("same strict followup reference replays without extra SN",
              st == 200 and r.get("data") == follow2 and sn_cnt == "1", (st, r.get("data"), follow2, sn_cnt))

        print("== ⑦ 免检收货补建 IQC 拒绝 / 草稿删除 / 权限 / 租户隔离 ==")
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC1), "receivedQty": 1}, keeper)
        check("receive on RELEASED order (SC1 wo created) allowed?", st == 200, (st, msg_of(r)))
        tmp_r = r.get("data")
        if tmp_r:
            st, r = call(f"/api/v1/erp/wm/sc-receive/{tmp_r}/iqc", "POST", token=keeper)
            check("ensure IQC on exempt material rejected", st == 400, (st, msg_of(r)))
            st, r = call(f"/api/v1/erp/wm/sc-receive/{tmp_r}", "DELETE", token=keeper)
            check("delete draft exempt receive ok", st == 200 and (r.get("data") or {}).get("deleted") is True, (st, r))
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC5), "receivedQty": 1}, keeper)
        check("receive on DRAFT order rejected", st == 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-issue/{issue_id}", token=buyer)
        check("buyer denied 403 on issue read", st == 403, st)
        st, r = call(f"/api/v1/erp/wm/sc-issue/list/{SC1}", token=buyer)
        check("buyer denied 403 on issue list", st == 403, st)
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC2), "receivedQty": 1}, buyer)
        check("buyer denied 403 on receive write", st == 403, st)
        st, r = call(f"/api/v1/erp/wm/sc-receive/locations/{wh_id}", token=buyer)
        check("buyer denied 403 on receive locations", st == 403, st)
        st, r = call(f"/api/v1/erp/wm/sc-issue/list/{SC1}", token=t2admin)
        check("t2admin tenant isolation: issue list empty", st == 200 and r.get("data") == [], (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/sc-issue/{issue_id}", token=t2admin)
        check("t2admin tenant isolation: issue detail 404", st == 404, st)
        st, r = call(f"/api/v1/erp/wm/sc-receive/list/{SC2}", token=t2admin)
        check("t2admin tenant isolation: receive list empty", st == 200 and r.get("data") == [], (st, r.get("data")))
        st, r = call(f"/api/v1/erp/wm/sc-receive/{recv1}", token=t2admin)
        check("t2admin tenant isolation: receive detail 404", st == 404, st)
        st, r = call("/api/v1/erp/wm/sc-receive", "POST", {"subcontractId": int(SC2), "receivedQty": 1}, t2admin)
        check("t2admin tenant isolation: create receive on other tenant order rejected", st >= 400, (st, msg_of(r)))
        st, r = call(f"/api/v1/erp/wm/sc-issue/suggest/{SC1}", lang="en", token=keeper)
        check("i18n en locale response ok", st == 200 and len(r.get("data") or []) == 2, (st, msg_of(r)))
    finally:
        cleanup()
        try:
            for lid in [loc1_id, loc2_id]:
                if lid: call(f"/api/v1/erp/wm/storagelocation/{lid}", "DELETE", token=admin)
            if area_id: call(f"/api/v1/erp/wm/storagearea/{area_id}", "DELETE", token=admin)
            if wh_id: call(f"/api/v1/erp/wm/warehouse/{wh_id}", "DELETE", token=admin)
        except Exception as exc:
            print("  CLEANUP_WARN", exc)

    print(f"\nRESULT: PASS={P} FAIL={F}")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
