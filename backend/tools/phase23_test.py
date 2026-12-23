#!/usr/bin/env python3
"""hede_ERP Day 18 / Batch B-3：erp/wm 第三批 1:1 复刻验证（原版 4 控制器 38 路由，含 PDA /api/v1/app/pda）：
物料收货单（WmMaterialReceiveController 13：CRUD/提交/上架确认/执行入库/序列号库位更正/采购回写/流程实例）、
收货行（WmMaterialReceiveLineController 6）、收货上架明细（WmMaterialReceiveDetailController 6）、
PDA 收货（AppPdaReceiveController 5）、PDA 盘点（AppPdaStocktakingController 6，复用盘点核心）、
PDA 基础数据同步（AppPdaBasedataController 1）、PDA 待办汇总（AppPdaTodoController 1）；
覆盖与到货通知/采购订单回写/序列号联动的真实库存过账，以及权限与多租户隔离。

前置：后端 127.0.0.1:8082（迁移 001~027）。
用法：python3 backend/tools/phase23_test.py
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
M_P = "9900001101"
M_S = "9900001102"
CODE_P = "T23PLAIN-" + SUF
CODE_S = "T23SERIAL-" + SUF
SN_ID = "9900001111"
SN_CODE = "SN-T23-" + SUF
PO_ID, PO_LINE = "9900001121", "9900001122"
PO_NO = "PO-T23-" + SUF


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
        print("  PSQL_ERR", proc.stderr.strip()[:220])
    return proc.stdout.strip()


def recv_ids_sql():
    return (
        "SELECT receive_id FROM wm_material_receive WHERE receive_name LIKE 'T23%' OR receive_id IN "
        "(SELECT receive_id FROM wm_material_receive WHERE notice_id IN (SELECT notice_id FROM wm_arrival_notice WHERE notice_name LIKE 'T23%'))"
    )


def cleanup(wh_id=None):
    ids_sub = recv_ids_sql()
    sql = (
        f"DELETE FROM wm_material_stock_tx WHERE source_doc_type = 'WM_MATERIAL_RECEIVE' AND source_doc_id IN ({ids_sub});"
        f"DELETE FROM wm_purchase_receive_writeback WHERE receive_id IN ({ids_sub});"
        f"DELETE FROM wm_material_receive_detail WHERE receive_id IN ({ids_sub});"
        f"DELETE FROM wm_material_receive_line WHERE receive_id IN ({ids_sub});"
        f"DELETE FROM wm_material_receive WHERE receive_id IN ({ids_sub});"
        "DELETE FROM wm_arrival_notice_line WHERE notice_id IN (SELECT notice_id FROM wm_arrival_notice WHERE notice_name LIKE 'T23%');"
        "DELETE FROM wm_arrival_notice WHERE notice_name LIKE 'T23%';"
        "DELETE FROM wm_stock_taking_audit WHERE plan_id IN (SELECT plan_id FROM wm_stock_taking_plan WHERE plan_name LIKE 'T23%');"
        "DELETE FROM wm_stock_taking_line WHERE plan_id IN (SELECT plan_id FROM wm_stock_taking_plan WHERE plan_name LIKE 'T23%');"
        "DELETE FROM wm_stock_taking_plan WHERE plan_name LIKE 'T23%';"
        "DELETE FROM wm_stock_alert_run WHERE tenant_id = '000000';"
        f"DELETE FROM wm_purchase_receive_writeback WHERE receive_id IN (SELECT receive_id FROM wm_material_receive WHERE receive_name LIKE 'T18%');"
        "DELETE FROM wm_material_receive_detail WHERE receive_id IN (SELECT receive_id FROM wm_material_receive WHERE receive_name LIKE 'T18%');"
        "DELETE FROM wm_material_receive_line WHERE receive_id IN (SELECT receive_id FROM wm_material_receive WHERE receive_name LIKE 'T18%');"
        "DELETE FROM wm_material_receive WHERE receive_name LIKE 'T18%';"
        f"UPDATE wm_sn SET stock_id = NULL, warehouse_id = NULL, warehouse_code = NULL, warehouse_name = NULL, location_id = NULL, location_code = NULL, status = 'REGISTERED' WHERE sn_id = {SN_ID};"
    )
    if wh_id:
        sql += f"DELETE FROM wm_material_stock_tx WHERE material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id = {wh_id}); DELETE FROM wm_material_stock WHERE warehouse_id = {wh_id};"
    sql += (
        f"DELETE FROM pu_purchase_order_line WHERE line_id = {PO_LINE};"
        f"DELETE FROM pu_purchase_order WHERE order_id = {PO_ID};"
        f"DELETE FROM wm_sn WHERE sn_id = {SN_ID};"
        f"DELETE FROM bd_material WHERE material_id IN ({M_P}, {M_S});"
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


def line_by_code(detail, code):
    for line in detail.get("lines") or []:
        if line.get("material_code") == code:
            return line
    return {}


admin = login("admin")
keeper = login("keeper")
finance = login("finance")
buyer = login("buyer")
t2admin = login("t2admin", tenant="100001")
check("demo users login (admin/keeper/finance/buyer/t2admin)", all([admin, keeper, finance, buyer, t2admin]))

# 预清理（含遗留）
psql("DELETE FROM wm_material_receive_detail WHERE receive_id = 1; DELETE FROM wm_material_receive_line WHERE receive_id = 1; DELETE FROM wm_material_receive WHERE receive_id = 1;")
cleanup()

print("== ① 菜单 / 页面 / 六语言静态计数与路由 ==")
st, r = call("/api/v1/system/menus?lang=en", token=admin)
menus = r.get("data") or []
pages = [m for m in menus if m.get("menu_type") == "C"]
btns = [m for m in menus if m.get("menu_type") == "F"]
check("menus 494 localized (122 pages + 375 buttons + 6 dirs)", len(menus) >= 494 and len(pages) >= 113 and len(btns) >= 375, (len(menus), len(pages), len(btns)))
check("Day18 menus localized in en (Material Receiving / PDA Workbench)",
      any(m.get("menu_id") == 888 and m.get("title") == "Material Receiving" for m in menus)
      and any(m.get("menu_id") == 889 and m.get("title") == "PDA Workbench" for m in menus), "")
st, r = call("/api/v1/system/i18n/coverage", token=admin)
cov = r.get("data") or {}
ns = {n.get("namespace"): n for n in (cov.get("namespaces") or [])}
check("i18n coverage 1048 keys / 6288 entries x 6 zero missing",
      st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in (cov.get("missing") or {}).values()),
      (cov.get("keyCount"), cov.get("entriesTotal")))
check("menu namespace keys 417", (ns.get("menu") or {}).get("keys", 0) >= 417, (ns.get("menu") or {}).get("keys"))
st, r = call("/getRouters?lang=zh", token=admin)
az = router_paths(r.get("data") or [])
check("admin routers include 2 new wm pages (122 leaf)", "/wm/receive" in az and "/wm/pda" in az and len(az) == 122, (len(az), az.get("/wm/receive"), az.get("/wm/pda")))
check("admin zh titles localized", az.get("/wm/receive") == "收货入库" and az.get("/wm/pda") == "PDA 作业台", (az.get("/wm/receive"), az.get("/wm/pda")))
st, r = call("/getRouters?lang=en", token=admin)
ae = router_paths(r.get("data") or [])
check("admin en titles localized", ae.get("/wm/receive") == "Material Receiving" and ae.get("/wm/pda") == "PDA Workbench", (ae.get("/wm/receive"), ae.get("/wm/pda")))
st, r = call("/getRouters?lang=zh", token=keeper)
kr = router_paths(r.get("data") or [])
check("keeper sees Day18 pages", "/wm/receive" in kr and "/wm/pda" in kr, "")
st, r = call("/getRouters?lang=zh", token=buyer)
br = r.get("data") or []
bpaths = router_paths(br)
check("buyer routers unchanged: 3 groups, no new pages", len(br) == 3 and "/wm/receive" not in bpaths and "/wm/pda" not in bpaths, len(br))

print("== ② 夹具：测试仓/库区/库位 + 物料 + 序列号 + 采购订单 ==")
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T23测试仓-" + SUF}, token=admin)
wh = r.get("data") or {}
wh_id = str(wh.get("warehouse_id") or "")
wh_code = wh.get("warehouse_code") or ""
st, r = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "T23A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, token=admin)
area = r.get("data") or {}
area_id = str(area.get("area_id") or "")
locs = []
for name in ["T23L1", "T23L2"]:
    lr = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, admin)[1].get("data") or {}
    locs.append(lr)
loc1, loc2 = locs[0], locs[1]
loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
check("fixture warehouse/area/2 locations created", bool(wh_id and area_id and loc1_id and loc2_id), (wh_id, loc1_id))
psql(
    f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
    f"({M_P}, '{CODE_P}', 'T23普通物料', 'T23SPEC', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0'),"
    f"({M_S}, '{CODE_S}', 'T23序列物料', 'T23SPEC-S', 1, 1, 0, 1, 26, 1, 1, 0, 0, 0, 0, '000000', now(), '0');"
    f"INSERT INTO wm_sn (sn_id, tenant_id, sn_code, material_id, material_code, material_name, material_spec, status, identity_version, del_flag, create_time) VALUES "
    f"({SN_ID}, '000000', '{SN_CODE}', {M_S}, '{CODE_S}', 'T23序列物料', 'T23SPEC-S', 'REGISTERED', 1, '0', now());"
    f"INSERT INTO pu_purchase_order (order_id, order_no, vendor_name, order_date, status, total_amount, tenant_id, del_flag, create_time) VALUES "
    f"({PO_ID}, '{PO_NO}', 'T23供应商', now(), 'APPROVED', 60, '000000', '0', now());"
    f"INSERT INTO pu_purchase_order_line (line_id, order_id, material_id, material_code, material_name, material_spec, unit, order_quantity, received_quantity, unit_price, tenant_id, del_flag, create_time) VALUES "
    f"({PO_LINE}, {PO_ID}, {M_P}, '{CODE_P}', 'T23普通物料', 'T23SPEC', '件', 5, 0, 12, '000000', '0', now());"
)
check("fixture materials/SN/purchase order inserted", psql(f"SELECT COUNT(*) FROM bd_material WHERE material_id IN ({M_P},{M_S})") == "2" and psql(f"SELECT COUNT(*) FROM wm_sn WHERE sn_id={SN_ID}") == "1")

try:
    print("== ③ 收货单创建/查询/更新/删除 ==")
    st, r = call("/api/v1/erp/wm/receive", "POST", {
        "receiveName": "T23主收货-" + SUF, "warehouseId": wh_id, "vendorName": "T23供应商", "receiveDate": "2026-12-21",
        "purId": int(PO_ID), "purCode": PO_NO, "selectFlowId": 4,
        "lines": [
            {"materialId": int(M_P), "quantityReceived": "5", "purchaseLineId": int(PO_LINE)},
            {"materialId": int(M_S), "quantityReceived": "1", "details": [{"quantity": "1", "snId": int(SN_ID), "snCode": SN_CODE}]},
        ],
    }, token=admin)
    recv = r.get("data") or {}
    rid = recv.get("receive_id")
    check("receive create auto RC code, DRAFT, lines+details nested", st == 200 and rid and str(recv.get("receive_code", "")).startswith("RC") and recv.get("status") == "DRAFT" and recv.get("line_count") == 2 and recv.get("detail_count") == 1 and float(recv.get("total_qty") or 0) == 6, (recv.get("receive_code"), recv.get("line_count"), recv.get("detail_count")))
    plain_line = line_by_code(recv, CODE_P)
    serial_line = line_by_code(recv, CODE_S)
    check("serial line detail stores SN snapshot; plain line no detail", len(serial_line.get("details") or []) == 1 and (serial_line["details"][0].get("sn_code") == SN_CODE) and len(plain_line.get("details") or []) == 0 and plain_line.get("purchase_line_id") == int(PO_LINE), (plain_line.get("purchase_line_id"), len(serial_line.get("details") or [])))
    st, r = call("/api/v1/erp/wm/receive", "POST", {"warehouseId": wh_id}, token=admin)
    check("receive create without name rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call("/api/v1/erp/wm/receive", "POST", {"receiveName": "T23坏数量", "warehouseId": wh_id, "lines": [{"materialId": int(M_P), "quantityReceived": "0"}]}, token=admin)
    check("receive line zero qty rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call(f"/api/v1/erp/wm/receive/{rid}", token=admin)
    check("receive get detail with lines & details", st == 200 and r["data"]["receive_id"] == rid and len(r["data"].get("lines") or []) == 2, st)
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/proc", token=admin)
    check("proc of unsubmitted receive returns empty string", st == 200 and r.get("data") == "", r.get("data"))
    st, r = call("/api/v1/erp/wm/receive", "PUT", {
        "receiveId": rid, "receiveName": "T23主收货改-" + SUF, "warehouseId": wh_id, "vendorName": "T23供应商", "receiveDate": "2026-12-21",
        "purId": int(PO_ID), "purCode": PO_NO, "selectFlowId": 4,
        "lines": [
            {"materialId": int(M_P), "quantityReceived": "5", "purchaseLineId": int(PO_LINE)},
            {"materialId": int(M_S), "quantityReceived": "1", "details": [{"quantity": "1", "snId": int(SN_ID), "snCode": SN_CODE}]},
        ],
    }, token=admin)
    check("receive draft update replaces lines preserving nested details", st == 200 and r["data"]["receive_name"].startswith("T23主收货改-") and r["data"]["line_count"] == 2 and r["data"]["detail_count"] == 1, (r.get("data") or {}).get("line_count"))

    st, r = call("/api/v1/erp/wm/receive", "POST", {"receiveName": "T23无流程-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_P), "quantityReceived": "1"}]}, token=admin)
    tmp_id = (r.get("data") or {}).get("receive_id")
    st, r = call(f"/api/v1/erp/wm/receive/{tmp_id}/submit", "POST", None, token=admin)
    check("submit without any flow rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call(f"/api/v1/erp/wm/receive/{tmp_id}", "DELETE", token=admin)
    check("draft receive delete succeeds", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)

    print("== ④ 提交/上架确认/执行入库/采购回写/序列号库位 ==")
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/submit", "POST", None, token=admin)
    sub = r.get("data") or {}
    check("submit with plan flow -> APPROVED & proc id", st == 200 and sub.get("status") == "APPROVED" and sub.get("select_flow_id") == 4 and sub.get("proc_ins_id") == f"RC-{rid}-4", sub)
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/proc", token=admin)
    check("proc returns stored flow instance id", st == 200 and r.get("data") == f"RC-{rid}-4", r.get("data"))
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/submit", "POST", None, token=admin)
    check("submit twice rejected 400", st == 400, st)
    st, r = call("/api/v1/erp/wm/receive", "PUT", {"receiveId": rid, "receiveName": "x"}, token=admin)
    check("approved receive cannot be updated (locked)", st == 400 and err(r) != "", st)
    st, r = call(f"/api/v1/erp/wm/receive/{rid}", "DELETE", token=admin)
    check("approved receive cannot be deleted (locked)", st == 400 and err(r) != "", st)

    st, r = call(f"/api/v1/erp/wm/receive/{rid}", token=admin)
    d = r.get("data") or {}
    plain_line = line_by_code(d, CODE_P)
    serial_line = line_by_code(d, CODE_S)
    st, r = call(f"/api/v1/erp/wm/receive/shelf/{rid}", "PUT", {}, token=admin)
    check("shelf without details/location rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call(f"/api/v1/erp/wm/receive/shelf/{rid}", "PUT", {"locationId": 999999999}, token=admin)
    check("shelf with invalid location rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call(f"/api/v1/erp/wm/receive/shelf/{rid}", "PUT", {"locationId": int(loc1_id), "lines": [{"lineId": plain_line["line_id"], "locationId": int(loc2_id)}]}, token=admin)
    check("shelf confirms with per-line & default location -> SHELVED", st == 200 and (r.get("data") or {}).get("status") == "SHELVED", r.get("data"))
    st, r = call(f"/api/v1/erp/wm/receive/{rid}", token=admin)
    d = r.get("data") or {}
    plain_line = line_by_code(d, CODE_P)
    serial_line = line_by_code(d, CODE_S)
    p_det = (plain_line.get("details") or [{}])[0]
    s_det = (serial_line.get("details") or [{}])[0]
    check("shelf created plain detail at L2 and assigned serial detail to L1", st == 200 and p_det.get("location_id") == int(loc2_id) and s_det.get("location_id") == int(loc1_id) and round(float(p_det.get("quantity") or 0), 2) == 5.0, (p_det.get("location_code"), s_det.get("location_code")))
    st, r = call(f"/api/v1/erp/wm/receive/execute/{rid}", "POST", {}, token=admin)
    check("execute receive -> FINISHED with 2 posted items", st == 200 and (r.get("data") or {}).get("status") == "FINISHED" and (r.get("data") or {}).get("posted_items") == 2, r.get("data"))
    st, r = call(f"/api/v1/erp/wm/receive/execute/{rid}", "POST", {}, token=admin)
    check("execute twice rejected 400", st == 400 and err(r) != "", st)
    check("stock posted: plain 5@L2 cost 12 (=60) & serial 1@L1", psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_P} AND location_id={loc2_id} AND stock_quantity=5 AND unit_cost=12 AND total_cost=60") == "1" and psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_S} AND location_id={loc1_id} AND stock_quantity=1 AND sn_id={SN_ID}") == "1", psql(f"SELECT material_id||'|'||stock_quantity||'|'||COALESCE(unit_cost,0)||'|'||COALESCE(location_id,0) FROM wm_material_stock WHERE warehouse_id={wh_id}"))
    check("RECEIVE_IN ledger tx created for both lines", psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_MATERIAL_RECEIVE' AND source_doc_id={rid} AND tx_type='RECEIVE_IN' AND tx_flag=1") == "2" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_MATERIAL_RECEIVE' AND source_doc_id={rid} AND tx_quantity IN (5,1)") == "2")
    check("SN updated to IN_STOCK with stock & location L1", psql(f"SELECT status||'|'||(location_id={loc1_id})::text||'|'||(stock_id IS NOT NULL)::text FROM wm_sn WHERE sn_id={SN_ID}") == "IN_STOCK|true|true", psql(f"SELECT status||'|'||COALESCE(location_id::text,'null') FROM wm_sn WHERE sn_id={SN_ID}"))
    check("purchase writeback applied: PO line received 5/FULL, PO RECEIVED, writeback COMPLETED", psql(f"SELECT received_quantity::text||'|'||receive_status FROM pu_purchase_order_line WHERE line_id={PO_LINE}") in ("5.0000|FULL", "5.000000|FULL") and psql(f"SELECT status FROM pu_purchase_order WHERE order_id={PO_ID}") == "RECEIVED" and psql(f"SELECT state FROM wm_purchase_receive_writeback WHERE receive_id={rid}") == "COMPLETED", psql(f"SELECT received_quantity::text||'|'||receive_status FROM pu_purchase_order_line WHERE line_id={PO_LINE}"))
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/purchase-writeback", token=admin)
    check("writeback status GET shows COMPLETED", st == 200 and (r.get("data") or {}).get("state") == "COMPLETED" and (r.get("data") or {}).get("purId") == int(PO_ID), r.get("data"))
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/purchase-writeback", "PUT", {}, token=admin)
    check("writeback retry idempotent (no double add)", st == 200 and (r.get("data") or {}).get("state") == "COMPLETED" and psql(f"SELECT (received_quantity = 5)::text FROM pu_purchase_order_line WHERE line_id={PO_LINE}") == "true", r.get("data"))
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/serial-location", "PUT", {"detailId": s_det["detail_id"], "locationId": int(loc2_id)}, token=admin)
    check("serial-location moves serial detail/SN/stock to L2", st == 200 and (r.get("data") or {}).get("location_id") == int(loc2_id) and psql(f"SELECT (location_id={loc2_id})::text FROM wm_sn WHERE sn_id={SN_ID}") == "true" and psql(f"SELECT (location_id={loc2_id})::text FROM wm_material_stock WHERE sn_id={SN_ID} AND warehouse_id={wh_id}") == "true", (r.get("data"), psql(f"SELECT location_id FROM wm_sn WHERE sn_id={SN_ID}")))

    # 错误夹具：数量不符 / 序列号物料无明细 / 非完成态 serial-location
    st, r = call("/api/v1/erp/wm/receive", "POST", {"receiveName": "T23数量不符-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_P), "quantityReceived": "5", "details": [{"quantity": "2", "locationId": int(loc1_id)}]}]}, token=admin)
    mism_id = (r.get("data") or {}).get("receive_id")
    call(f"/api/v1/erp/wm/receive/{mism_id}/submit", "POST", {"selectFlowId": 1}, token=admin)
    st, r = call(f"/api/v1/erp/wm/receive/shelf/{mism_id}", "PUT", {}, token=admin)
    check("shelf detail qty sum mismatch rejected 400", st == 400, (st, r))
    st, r = call("/api/v1/erp/wm/receive", "POST", {"receiveName": "T23序列缺明细-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_S), "quantityReceived": "1"}]}, token=admin)
    serr_id = (r.get("data") or {}).get("receive_id")
    call(f"/api/v1/erp/wm/receive/{serr_id}/submit", "POST", {"selectFlowId": 1}, token=admin)
    st, r = call(f"/api/v1/erp/wm/receive/shelf/{serr_id}", "PUT", {"locationId": int(loc1_id)}, token=admin)
    st2, r2 = call(f"/api/v1/erp/wm/receive/execute/{serr_id}", "POST", {}, token=admin)
    check("serial material without SN detail rejected at execute 400", st == 200 and st2 == 400 and "序列号" in err(r2), (st, st2, err(r2)))

    print("== ⑤ 收货行与上架明细 CRUD、导出与列表 ==")
    st, r = call("/api/v1/erp/wm/receive", "POST", {"receiveName": "T23行明细草稿-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_P), "quantityReceived": "1"}]}, token=admin)
    draft = r.get("data") or {}
    dr_id = draft.get("receive_id")
    dr_line = (draft.get("lines") or [{}])[0].get("line_id")
    st, r = call("/api/v1/erp/wm/receiveline", "POST", {"receiveId": dr_id, "materialId": int(M_P), "quantityReceived": "3"}, token=admin)
    new_line = r.get("data") or {}
    new_line_id = new_line.get("line_id")
    check("receiveline create snapshots material & receive code", st == 200 and new_line_id and new_line.get("material_code") == CODE_P and round(float(new_line.get("quantity_received") or 0), 2) == 3.0 and new_line.get("receive_code"), new_line)
    st, r = call("/api/v1/erp/wm/receiveline", "PUT", {"lineId": new_line_id, "quantityReceived": "4", "remark": "u"}, token=admin)
    check("receiveline update qty 4 + remark", st == 200 and round(float(r["data"]["quantity_received"] or 0), 2) == 4.0 and r["data"]["remark"] == "u", r.get("data", {}).get("quantity_received"))
    st, r = call(f"/api/v1/erp/wm/receiveline/{new_line_id}", token=admin)
    check("receiveline get detail", st == 200 and r["data"]["line_id"] == new_line_id, r.get("data", {}).get("line_id"))
    st, r = call(f"/api/v1/erp/wm/receiveline/list?receiveId={dr_id}", token=admin)
    check("receiveline list by receive", st == 200 and (r.get("data") or {}).get("total") == 2, r.get("data", {}).get("total"))
    st, hdrs, raw = call_raw("/api/v1/erp/wm/receiveline/export", "POST", {}, token=admin)
    check("receiveline export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and "material_code" in xlsx_text(raw), st)
    st, r = call("/api/v1/erp/wm/receiveline/999999999999", token=admin)
    check("receiveline missing id -> 404", st == 404, st)
    st, r = call("/api/v1/erp/wm/detail", "POST", {"lineId": dr_line, "quantity": "2", "locationId": int(loc1_id)}, token=admin)
    det = r.get("data") or {}
    det_id = det.get("detail_id")
    check("detail create inherits material & validates location", st == 200 and det_id and det.get("material_code") == CODE_P and det.get("location_id") == int(loc1_id), det)
    st, r = call("/api/v1/erp/wm/detail", "PUT", {"detailId": det_id, "quantity": "3", "remark": "d"}, token=admin)
    check("detail update qty 3 + remark", st == 200 and round(float(r["data"]["quantity"] or 0), 2) == 3.0 and r["data"]["remark"] == "d", r.get("data", {}).get("quantity"))
    st, r = call("/api/v1/erp/wm/detail", "POST", {"lineId": dr_line, "quantity": "1", "locationId": 999999999}, token=admin)
    check("detail create invalid location rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call(f"/api/v1/erp/wm/detail/{det_id}", token=admin)
    check("detail get", st == 200 and r["data"]["detail_id"] == det_id, st)
    st, r = call(f"/api/v1/erp/wm/detail/list?receiveId={dr_id}&lineId={dr_line}", token=admin)
    check("detail list by receive & line", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
    st, hdrs, raw = call_raw("/api/v1/erp/wm/detail/export", "POST", {}, token=admin)
    check("detail export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", ""), st)
    st, r = call(f"/api/v1/erp/wm/detail/{det_id}", "DELETE", token=admin)
    check("detail delete", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
    st, r = call(f"/api/v1/erp/wm/receiveline/{new_line_id}", "DELETE", token=admin)
    check("receiveline delete", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
    st, r = call("/api/v1/erp/wm/receiveline", "POST", {"receiveId": rid, "materialId": int(M_P), "quantityReceived": "1"}, token=admin)
    check("receiveline create on FINISHED receive rejected 400", st == 400 and err(r) != "", st)
    st, r = call(f"/api/v1/erp/wm/receiveline/{plain_line['line_id']}", "DELETE", token=admin)
    check("receiveline delete on FINISHED receive rejected 400", st == 400 and err(r) != "", st)
    st, r = call(f"/api/v1/erp/wm/receive/{dr_id}", "DELETE", token=admin)
    check("draft temp receive delete", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
    st, r = call("/api/v1/erp/wm/receive/list?page=1&pageSize=10&keyword=" + urllib.parse.quote("T23主收货改"), token=admin)
    check("receive list keyword filter", st == 200 and (r.get("data") or {}).get("total") == 1 and (r["data"]["items"][0].get("status") == "FINISHED"), r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/receive/list?page=1&pageSize=10&status=FINISHED", token=admin)
    check("receive list status filter", st == 200 and any(x.get("receive_id") == rid for x in (r.get("data") or {}).get("items") or []), r.get("data", {}).get("total"))
    st, hdrs, raw = call_raw("/api/v1/erp/wm/receive/export", "POST", {}, token=admin)
    check("receive export xlsx contains code", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and recv.get("receive_code") in xlsx_text(raw), st)
    st, r = call("/api/v1/erp/wm/receive/999999999999", token=admin)
    check("receive missing id -> 404", st == 404, st)

    print("== ⑥ 到货通知转收货 → 通知进度回写联动 ==")
    st, r = call("/api/v1/erp/wm/arrivalnotice", "POST", {"noticeName": "T23到货通知-" + SUF, "selectFlowId": 1, "lines": [{"materialId": int(M_P), "quantityArrival": "3"}]}, token=admin)
    notice = r.get("data") or {}
    nid = notice.get("notice_id")
    call(f"/api/v1/erp/wm/arrivalnotice/{nid}/submit", "POST", None, token=admin)
    st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}/receive", "POST", {}, token=admin)
    nrid = r.get("data")
    st, r = call(f"/api/v1/erp/wm/receive/{nrid}", token=admin)
    nrecv = r.get("data") or {}
    nline0 = (nrecv.get("lines") or [{}])[0]
    check("notice receive creates draft with notice_line_id", st == 200 and nrecv.get("notice_id") == nid and nline0.get("notice_line_id"), nrecv.get("receive_name"))
    st, r = call("/api/v1/erp/wm/receive", "PUT", {"receiveId": nrid, "receiveName": "T23通知收货-" + SUF, "warehouseId": wh_id, "vendorName": "T23供应商", "receiveDate": "2026-12-21"}, token=admin)
    check("update notice draft receive (header only keeps line)", st == 200 and r["data"]["line_count"] == 1 and (r["data"]["lines"][0].get("notice_line_id") == nline0.get("notice_line_id")) and r["data"]["warehouse_id"] == int(wh_id), (r.get("data") or {}).get("line_count"))
    call(f"/api/v1/erp/wm/receive/{nrid}/submit", "POST", {"selectFlowId": 2}, token=admin)
    st, r = call(f"/api/v1/erp/wm/receive/shelf/{nrid}", "PUT", {"locationId": int(loc1_id)}, token=admin)
    check("notice-linked receive shelf -> SHELVED", st == 200 and (r.get("data") or {}).get("status") == "SHELVED", r.get("data"))
    st, r = call(f"/api/v1/erp/wm/receive/execute/{nrid}", "POST", {}, token=admin)
    check("notice-linked receive execute -> FINISHED", st == 200 and (r.get("data") or {}).get("status") == "FINISHED", r.get("data"))
    check("arrival notice progress updated to RECEIVED with received_qty 3", psql(f"SELECT status FROM wm_arrival_notice WHERE notice_id={nid}") == "RECEIVED" and psql(f"SELECT (received_qty = 3)::text FROM wm_arrival_notice_line WHERE notice_id={nid}") == "true", (psql(f"SELECT status FROM wm_arrival_notice WHERE notice_id={nid}"), psql(f"SELECT received_qty FROM wm_arrival_notice_line WHERE notice_id={nid}")))
    st, r = call(f"/api/v1/erp/wm/receive/{nrid}/purchase-writeback", token=admin)
    check("writeback GET for non-purchase receive -> NOT_APPLICABLE", st == 200 and (r.get("data") or {}).get("state") == "NOT_APPLICABLE", r.get("data"))
    st, r = call(f"/api/v1/erp/wm/receive/{nrid}/purchase-writeback", "PUT", {}, token=admin)
    check("writeback PUT for non-purchase receive rejected 400", st == 400 and err(r) != "", (st, err(r)))

    print("== ⑦ PDA 收货（待办/确认行/上架/完成） ==")
    st, r = call("/api/v1/erp/wm/receive", "POST", {"receiveName": "T23PDA收货-" + SUF, "warehouseId": wh_id, "vendorName": "T23供应商", "lines": [{"materialId": int(M_P), "quantityReceived": "4"}]}, token=admin)
    pda_recv = r.get("data") or {}
    pr_id = pda_recv.get("receive_id")
    pr_line = (pda_recv.get("lines") or [{}])[0].get("line_id")
    call(f"/api/v1/erp/wm/receive/{pr_id}/submit", "POST", {"selectFlowId": 5}, token=admin)
    st, r = call("/api/v1/app/pda/wm/receive/todo?keyword=" + urllib.parse.quote("T23PDA收货"), token=admin)
    check("PDA receive todo lists APPROVED receive", st == 200 and (r.get("data") or {}).get("total") == 1 and ((r.get("data") or {}).get("items") or [{}])[0].get("receive_id") == pr_id, r.get("data", {}).get("total"))
    st, r = call(f"/api/v1/app/pda/wm/receive/{pr_id}", token=admin)
    check("PDA receive detail returns lines", st == 200 and len(r["data"].get("lines") or []) == 1 and r["data"]["lines"][0].get("line_id") == pr_line, st)
    st, r = call(f"/api/v1/app/pda/wm/receive/{pr_id}/line/confirm", "POST", {"lineId": pr_line, "quantityReceived": "3", "details": [{"quantity": "2", "locationId": int(loc1_id)}]}, token=admin)
    check("PDA line confirm detail sum mismatch rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call(f"/api/v1/app/pda/wm/receive/{pr_id}/line/confirm", "POST", {"lineId": pr_line, "quantityReceived": "3", "details": [{"quantity": "3", "locationId": int(loc1_id)}]}, token=admin)
    check("PDA line confirm updates qty 3 & creates detail", st == 200 and r["data"]["detail_count"] == 1 and round(float(r["data"]["lines"][0].get("quantity_received") or 0), 2) == 3.0, r.get("data", {}).get("detail_count"))
    st, r = call(f"/api/v1/app/pda/wm/receive/{pr_id}/shelf", "PUT", {}, token=admin)
    check("PDA shelf with existing detail -> SHELVED", st == 200 and (r.get("data") or {}).get("status") == "SHELVED", r.get("data"))
    st, r = call(f"/api/v1/app/pda/wm/receive/{pr_id}/finish", "POST", {}, token=admin)
    check("PDA finish posts stock -> FINISHED", st == 200 and (r.get("data") or {}).get("status") == "FINISHED" and psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_P} AND location_id={loc1_id} AND stock_quantity=6") == "6.0000", (r.get("data"), psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_P} AND location_id={loc1_id}")))
    st, r = call(f"/api/v1/app/pda/wm/receive/{pr_id}/line/confirm", "POST", {"lineId": pr_line, "quantityReceived": "1"}, token=admin)
    check("PDA line confirm after FINISHED rejected 400", st == 400 and err(r) != "", st)

    print("== ⑧ PDA 盘点（待办/创建/生成/计数/过账/复盘）与基础数据/待办汇总 ==")
    st, r = call("/api/v1/app/pda/wm/stocktaking/create", "POST", {"planName": "T23PDA盘点-" + SUF, "warehouseId": wh_id}, token=admin)
    pda_plan = r.get("data") or {}
    pid = pda_plan.get("plan_id")
    check("PDA stocktaking create -> DRAFT", st == 200 and pid and pda_plan.get("status") == "DRAFT", pda_plan.get("plan_code"))
    st, r = call(f"/api/v1/app/pda/wm/stocktaking/{pid}/generateLines", "PUT", {}, token=admin)
    generated = (r.get("data") or {}).get("generated")
    check("PDA generateLines snapshots warehouse stocks", st == 200 and (generated or 0) >= 3, r.get("data"))
    st, r = call(f"/api/v1/app/pda/wm/stocktaking/{pid}", token=admin)
    plines = (r.get("data") or {}).get("lines") or []
    check("PDA stocktaking get returns generated lines", st == 200 and len(plines) == generated and all(x.get("book_quantity") is not None for x in plines), len(plines))
    st, r = call("/api/v1/app/pda/wm/stocktaking/todo?keyword=" + urllib.parse.quote("T23PDA盘点"), token=admin)
    check("PDA stocktaking todo lists GENERATED plan", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
    first = plines[0]
    fb = float(first.get("book_quantity") or 0)
    st, r = call(f"/api/v1/app/pda/wm/stocktaking/{pid}/line/count", "POST", {"lineId": first["line_id"], "actualQuantity": str(fb + 1), "countRevision": 0}, token=admin)
    check("PDA line count updates actual & diff", st == 200 and round(float((r.get("data") or {}).get("difference_quantity") or 0), 2) == 1.0, r.get("data"))
    st, r = call(f"/api/v1/app/pda/wm/stocktaking/{pid}/line/count", "POST", {"lineId": first["line_id"], "actualQuantity": str(fb + 1), "countRevision": 9}, token=admin)
    check("PDA line count stale revision rejected 400", st == 400 and err(r) != "", (st, err(r)))
    st, r = call(f"/api/v1/app/pda/wm/stocktaking/{pid}/recount", "POST", {"lineIds": [first["line_id"]]}, token=admin)
    check("PDA recount endpoint works", st == 200 and (r.get("data") or {}).get("recounted") == 1, r.get("data"))
    st, r = call(f"/api/v1/erp/wm/stocktaking/{pid}/recount", "PUT", {"lineIds": [first["line_id"]]}, token=admin)
    check("ERP recount endpoint still available", st == 200 and (r.get("data") or {}).get("recounted") == 1, r.get("data"))
    st, r = call(f"/api/v1/app/pda/wm/stocktaking/{pid}", token=admin)
    plines2 = (r.get("data") or {}).get("lines") or []
    for line in plines2:
        st, rr = call(f"/api/v1/app/pda/wm/stocktaking/{pid}/line/count", "POST", {"lineId": line["line_id"], "actualQuantity": str(line.get("book_quantity")), "countRevision": line.get("count_revision", 0)}, token=admin)
    st, r = call(f"/api/v1/app/pda/wm/stocktaking/{pid}/post", "POST", {}, token=admin)
    check("PDA post after all lines counted -> POSTED", st == 200 and (r.get("data") or {}).get("status") == "POSTED", r.get("data"))

    st, r = call("/api/v1/app/pda/basedata/sync", token=admin)
    bd = r.get("data") or {}
    codes = [m.get("material_code") for m in (bd.get("materials") or [])]
    check("PDA basedata sync returns materials/warehouses/locations with counts", st == 200 and bd.get("material_count") == len(bd.get("materials") or []) and bd.get("warehouse_count") == len(bd.get("warehouses") or []) and bd.get("location_count") == len(bd.get("locations") or []) and CODE_P in codes and CODE_S in codes and any(str(w.get("warehouse_id")) == wh_id for w in bd.get("warehouses") or []) and any(str(l.get("location_id")) == loc1_id for l in bd.get("locations") or []), {k: bd.get(k) for k in ["material_count", "warehouse_count", "location_count"]})
    st, r = call("/api/v1/app/pda/todo/summary", token=admin)
    td = r.get("data") or {}
    exp_receive = int(psql("SELECT COUNT(*) FROM wm_material_receive WHERE tenant_id='000000' AND del_flag='0' AND status IN ('APPROVED','SHELVED')"))
    exp_st = int(psql("SELECT COUNT(*) FROM wm_stock_taking_plan WHERE tenant_id='000000' AND del_flag='0' AND status IN ('GENERATED','RECOUNT_REQUIRED')"))
    check("PDA todo summary equals DB counts and total sum", st == 200 and td.get("receive") == exp_receive and td.get("stocktaking") == exp_st and td.get("total") == sum(td.get(k, 0) for k in ["receive", "stocktaking", "materialReturn", "handover", "productionIssue"]) and td.get("receive", 0) >= 2, (td, exp_receive, exp_st))

    print("== ⑨ 权限与多租户隔离 ==")
    st, r = call("/api/v1/erp/wm/receive/list", token=buyer)
    check("buyer denied 403 on receive list", st == 403, st)
    st, r = call("/api/v1/app/pda/todo/summary", token=buyer)
    check("buyer denied 403 on PDA todo summary", st == 403, st)
    st, r = call("/api/v1/app/pda/wm/receive/todo", token=finance)
    check("finance denied 403 on PDA receive todo", st == 403, st)
    st, r = call("/api/v1/erp/wm/receive/list", token=keeper)
    check("keeper can list receives", st == 200, st)
    st, r = call("/api/v1/erp/wm/receive", "POST", {"receiveName": "T23仓管收货-" + SUF, "warehouseId": wh_id}, token=keeper)
    kp_id = (r.get("data") or {}).get("receive_id")
    check("keeper with wm:receive:add can create draft", st == 200 and kp_id, (st, err(r)))
    st, r = call(f"/api/v1/erp/wm/receive/{kp_id}", "DELETE", token=keeper)
    check("keeper with wm:receive:remove can delete draft", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, err(r)))
    st, r = call("/api/v1/app/pda/basedata/sync", token=keeper)
    check("keeper can sync PDA basedata", st == 200 and (r.get("data") or {}).get("material_count", 0) >= 2, st)
    st, r = call("/api/v1/erp/wm/receive/list", token=t2admin)
    check("t2admin receive list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call(f"/api/v1/erp/wm/receive/{rid}", token=t2admin)
    check("t2admin cannot read tenant000000 receive (404)", st == 404, st)
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/proc", token=t2admin)
    check("t2admin cannot read receive proc (404)", st == 404, st)
    st, r = call(f"/api/v1/erp/wm/receive/{rid}/purchase-writeback", token=t2admin)
    check("t2admin cannot read receive writeback (404)", st == 404, st)
    st, r = call("/api/v1/erp/wm/receiveline/list", token=t2admin)
    check("t2admin receiveline list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/erp/wm/detail/list", token=t2admin)
    check("t2admin detail list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/app/pda/wm/receive/todo", token=t2admin)
    check("t2admin PDA receive todo isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/app/pda/wm/stocktaking/todo", token=t2admin)
    check("t2admin PDA stocktaking todo isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
    st, r = call("/api/v1/app/pda/basedata/sync", token=t2admin)
    t2_codes = [m.get("material_code") for m in ((r.get("data") or {}).get("materials") or [])]
    check("t2admin PDA basedata does not leak tenant000000 materials", st == 200 and CODE_P not in t2_codes and CODE_S not in t2_codes, len(t2_codes))
    st, r = call("/api/v1/app/pda/todo/summary", token=t2admin)
    check("t2admin PDA todo summary all zero", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data"))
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
print("Day 18 phase23 result: PASS %d / FAIL %d" % (P, F))
raise SystemExit(0 if F == 0 else 1)
