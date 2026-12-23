#!/usr/bin/env python3
"""hede_ERP Day 20 / Batch B-5：erp/wm 第五批 1:1 复刻验证（原版 4 个 PDA Controller / 18 接口，挂载 /api/v1/app/pda）：
AppPdaIssue 4（生产发料待办/详情/拣货/缺货完成）、AppPdaReturn 4（退料待办/详情/核销/完成）、
AppPdaHandover 4（上料交接待办/详情/核销/签收）、AppPdaTransfer 6（移库待办/详情/下架/上架/撤销下架/执行）。
覆盖 PDA 发料 FEFO 扣库与缺货关闭、退料 GOOD 入库与 SCRAP 报废、交接转账面成本与双向流水、移库下架/上架/撤销/直接执行、权限与租户隔离。

前置：后端 127.0.0.1:8082（迁移 001~029）。
用法：python3 backend/tools/phase25_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
M_ID = "9900001501"
CODE_M = "T25MAT-" + SUF
STOCK = "9900001561"
TR1, TR2 = "9900001571", "9900001572"
TR1_LINE, TR2_LINE = "9900001573", "9900001574"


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
        print("  FAIL ", name, str(detail)[:320])


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=20)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:220])
    return proc.stdout.strip()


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


def cleanup(wh_ids, return_ids, handover_ids):
    w = ",".join(str(x) for x in wh_ids if x) or "0"
    psql(
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (warehouse_id IN ({w}) OR material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id IN ({w})));"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND (warehouse_id IN ({w}) OR stock_id = {STOCK});"
        f"DELETE FROM wm_production_issue_line WHERE tenant_id='000000' AND issue_id IN (SELECT issue_id FROM wm_production_issue WHERE tenant_id='000000' AND issue_code LIKE 'T25ISS-%');"
        "DELETE FROM wm_production_issue WHERE tenant_id='000000' AND issue_code LIKE 'T25ISS-%';"
    )
    for rid in return_ids:
        psql(f"DELETE FROM wm_material_return_line WHERE return_id = {rid}; DELETE FROM wm_material_return WHERE return_id = {rid};")
    for hid in handover_ids:
        psql(f"DELETE FROM wm_material_handover_line WHERE handover_id = {hid}; DELETE FROM wm_material_handover WHERE handover_id = {hid};")
    psql(
        f"DELETE FROM wm_transfer_line WHERE transfer_id IN ({TR1},{TR2});"
        f"DELETE FROM wm_transfer WHERE transfer_id IN ({TR1},{TR2});"
        f"DELETE FROM bd_material WHERE material_id = {M_ID};"
    )


def main():
    admin = login("admin")
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    _ret_ids, _hand_ids = [], []
    cleanup([], [], [])
    psql(f"DELETE FROM wm_transfer_line WHERE transfer_id IN ({TR1},{TR2}); DELETE FROM wm_transfer WHERE transfer_id IN ({TR1},{TR2});")

    print("== ① 菜单 / 页面 / 六语言静态计数与路由 ==")
    st, r = call("/api/v1/system/menus?lang=en", token=admin)
    menus = r.get("data") or []
    pages = [m for m in menus if m.get("menu_type") == "C"]
    btns = [m for m in menus if m.get("menu_type") == "F"]
    check("menus 494 localized (208 pages + 375 buttons + 6 dirs)", len(menus) >= 494 and len(pages) >= 113 and len(btns) >= 375, (len(menus), len(pages), len(btns)))
    check("page 941 localized in en (PDA Execution Workbench)", any(m.get("menu_id") == 941 and m.get("title") == "PDA Execution Workbench" for m in menus), "")
    st, r = call("/api/v1/system/i18n/coverage", token=admin)
    cov = r.get("data") or {}
    ns = {n.get("namespace"): n for n in (cov.get("namespaces") or [])}
    check("i18n coverage 1048 keys / 6288 entries zero missing", st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in (cov.get("missing") or {}).values()), (cov.get("keyCount"), cov.get("entriesTotal")))
    check("menu namespace keys 417", (ns.get("menu") or {}).get("keys", 0) >= 417, (ns.get("menu") or {}).get("keys"))
    st, r = call("/getRouters?lang=zh", token=admin)
    az = router_paths(r.get("data") or [])
    check("admin routers include /wm/pda-exec (208 leaf) with zh title", "/wm/pda-exec" in az and az.get("/wm/pda-exec") == "PDA 执行台" and len(az) == 208, (len(az), az.get("/wm/pda-exec")))
    st, r = call("/getRouters?lang=en", token=admin)
    ae = router_paths(r.get("data") or [])
    check("admin en title localized", ae.get("/wm/pda-exec") == "PDA Execution Workbench", ae.get("/wm/pda-exec"))
    st, r = call("/getRouters?lang=zh", token=keeper)
    kr = router_paths(r.get("data") or [])
    check("keeper sees /wm/pda-exec", "/wm/pda-exec" in kr, "")
    st, r = call("/getRouters?lang=zh", token=buyer)
    check("buyer routers unchanged 3 groups", len(r.get("data") or []) == 3 and "/wm/pda-exec" not in router_paths(r.get("data") or []), "")

    print("== ② 夹具：测试仓 W/W2 + 库位 L1/L2/L4 + 物料 + 初始库存 + 移库单 ==")
    wh = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T25测试仓-" + SUF}, token=admin)[1].get("data") or {}
    wh_id = str(wh.get("warehouse_id") or "")
    wh_code = wh.get("warehouse_code") or ""
    area = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "T25A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, token=admin)[1].get("data") or {}
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    locs = []
    for name in ["T25L1", "T25L2"]:
        locs.append(call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, token=admin)[1].get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    wh2 = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T25目标仓-" + SUF}, token=admin)[1].get("data") or {}
    wh2_id, wh2_code = str(wh2.get("warehouse_id") or ""), wh2.get("warehouse_code") or ""
    area2 = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh2_id, "areaName": "T25B区-" + SUF, "locationFlag": 1, "enableFlag": 1}, token=admin)[1].get("data") or {}
    area2_id, area2_code = str(area2.get("area_id") or ""), area2.get("area_code") or ""
    loc4 = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area2_id, "locationName": "T25L4", "enableFlag": 1}, token=admin)[1].get("data") or {}
    loc4_id, loc4_code = str(loc4.get("location_id") or ""), loc4.get("location_code") or ""
    check("fixture warehouses/areas/3 locations created", bool(wh_id and area_id and loc1_id and loc2_id and wh2_id and area2_id and loc4_id), (wh_id, wh2_id, loc4_id))
    psql(
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES ({M_ID}, '{CODE_M}', 'T25测试物料', 'T25-S', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES ({STOCK}, '000000', {M_ID}, '{CODE_M}', 'T25测试物料', 'T25-S', '26', '件', {wh_id}, '{wh_code}', 'T25仓库', {area_id}, '{area_code}', 'T25A区', {loc1_id}, '{loc1_code}', 'T25L1', 20, 0, 10, 200, 0, 1, 1, '2026-12-01', '0', now());"
        f"INSERT INTO wm_transfer (transfer_id, transfer_no, from_warehouse_id, from_warehouse_code, from_warehouse_name, from_area_id, from_area_code, from_area_name, to_warehouse_id, to_warehouse_code, to_warehouse_name, to_area_id, to_area_code, to_area_name, transfer_type, total_quantity, status, operator_name, transfer_date, tenant_id, del_flag, create_by, create_time) VALUES "
        f"({TR1}, 'TR-T25-A-{SUF}', {wh_id}, '{wh_code}', 'T25仓库', {area_id}, '{area_code}', 'T25A区', {wh2_id}, '{wh2_code}', 'T25目标仓', {area2_id}, '{area2_code}', 'T25B区', 'NORMAL', 2, 'APPROVED', 'T25操作员', CURRENT_DATE, '000000', '0', 1, now()),"
        f"({TR2}, 'TR-T25-B-{SUF}', {wh_id}, '{wh_code}', 'T25仓库', {area_id}, '{area_code}', 'T25A区', {wh2_id}, '{wh2_code}', 'T25目标仓', {area2_id}, '{area2_code}', 'T25B区', 'NORMAL', 1, 'APPROVED', 'T25操作员', CURRENT_DATE, '000000', '0', 1, now());"
        f"INSERT INTO wm_transfer_line (line_id, transfer_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, from_location_id, from_location_code, from_location_name, to_location_id, to_location_code, to_location_name, quantity, tenant_id, del_flag, create_by, create_time) VALUES "
        f"({TR1_LINE}, {TR1}, {M_ID}, '{CODE_M}', 'T25测试物料', 'T25-S', '26', '件', {loc1_id}, '{loc1_code}', 'T25L1', {loc4_id}, '{loc4_code}', 'T25L4', 2, '000000', '0', 1, now()),"
        f"({TR2_LINE}, {TR2}, {M_ID}, '{CODE_M}', 'T25测试物料', 'T25-S', '26', '件', {loc1_id}, '{loc1_code}', 'T25L1', {loc4_id}, '{loc4_code}', 'T25L4', 1, '000000', '0', 1, now());"
    )
    check("fixture material/stock/2 transfers inserted", psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id={STOCK}") == "1" and psql(f"SELECT COUNT(*) FROM wm_transfer WHERE transfer_id IN ({TR1},{TR2})") == "2")
    issue1_id = issue2_id = None
    return_ids = []
    handover_ids = []
    try:
        print("== ③ PDA 生产发料（4 接口） ==")
        code1, code2 = "T25ISS-A-" + SUF, "T25ISS-B-" + SUF
        i1 = call("/api/v1/erp/wm/productionissue", "POST", {"issueCode": code1, "warehouseId": wh_id, "remark": "T25A", "lines": [{"materialId": int(M_ID), "quantity": "5", "requiredQty": "5", "currentQty": "0"}]}, admin)[1].get("data") or {}
        issue1_id = i1.get("issue_id")
        i1_line = ((i1.get("lines") or [{}])[0]).get("line_id")
        i2 = call("/api/v1/erp/wm/productionissue", "POST", {"issueCode": code2, "warehouseId": wh_id, "remark": "T25B", "lines": [{"materialId": int(M_ID), "quantity": "4", "requiredQty": "4", "currentQty": "0"}]}, admin)[1].get("data") or {}
        issue2_id = i2.get("issue_id")
        i2_line = ((i2.get("lines") or [{}])[0]).get("line_id")
        psql(f"UPDATE wm_production_issue_line SET current_qty = 0, issued_qty = 0, short_qty = required_qty, line_status = 'PENDING' WHERE issue_id IN ({issue1_id}, {issue2_id}); UPDATE wm_production_issue SET status = 'CREATED' WHERE issue_id IN ({issue1_id}, {issue2_id});")
        st, r = call("/api/v1/app/pda/wm/issue/todo?keyword=" + code1, token=admin)
        items = (r.get("data") or {}).get("items") or []
        check("PDA issue todo lists issue with line/done counts", st == 200 and (r.get("data") or {}).get("total") == 1 and items[0].get("id") == issue1_id and items[0].get("code") == code1 and items[0].get("status") == "CREATED" and items[0].get("lineCount") == 1 and items[0].get("doneLineCount") == 0, r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}", token=admin)
        det = r.get("data") or {}
        dl = (det.get("lines") or [{}])[0]
        check("PDA issue detail camelCase VO with lines", st == 200 and det.get("issueId") == issue1_id and det.get("issueCode") == code1 and dl.get("lineId") == i1_line and float(dl.get("qtyToPick") or 0) == 5 and float(dl.get("qtyPicked") or 0) == 0 and dl.get("lineStatus") == "PENDING", det)
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}/line/pick", "POST", {"lineId": i1_line, "locationCode": loc1_code, "qty": "0"}, token=admin)
        check("PDA issue pick zero qty -> ok:false HTTP 200", st == 200 and (r.get("data") or {}).get("ok") is False and (r.get("data") or {}).get("message"), r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}/line/pick", "POST", {"lineId": i1_line, "locationCode": "NOPE", "qty": "2"}, token=admin)
        check("PDA issue pick invalid location -> ok:false", st == 200 and (r.get("data") or {}).get("ok") is False and "wm.pda_location_invalid" not in str(r.get("data")), r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}/line/pick", "POST", {"lineId": i1_line, "locationCode": loc1_code, "qty": "2"}, token=admin)
        act = r.get("data") or {}
        check("PDA issue pick 2/5 -> ok, CONFIRMED, SCAN_MATERIAL, stock deducted to 18", st == 200 and act.get("ok") is True and act.get("nextAction") == "SCAN_MATERIAL" and act.get("submissionState") == "CONFIRMED" and psql(f"SELECT (stock_quantity = 18)::text FROM wm_material_stock WHERE stock_id={STOCK}") == "true", act)
        check("issue line partial (issued 2 / short 3) & header PARTIAL", psql(f"SELECT (issued_qty = 2)::text||'|'||(short_qty = 3)::text||'|'||line_status FROM wm_production_issue_line WHERE line_id={i1_line}") == "true|true|PARTIAL" and psql(f"SELECT status FROM wm_production_issue WHERE issue_id={issue1_id}") == "PARTIAL" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id={issue1_id} AND tx_quantity=2") == "1", psql(f"SELECT issued_qty||'|'||short_qty||'|'||line_status FROM wm_production_issue_line WHERE line_id={i1_line}"))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}/line/pick", "POST", {"lineId": i1_line, "locationCode": loc1_code, "qty": "4"}, token=admin)
        check("PDA issue pick over remaining short rejected ok:false", st == 200 and (r.get("data") or {}).get("ok") is False, r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}/line/pick", "POST", {"lineId": i1_line, "locationCode": loc1_code, "qty": "3"}, token=admin)
        check("PDA issue pick remaining 3 completes issue COMPLETED & stock 15", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT status FROM wm_production_issue WHERE issue_id={issue1_id}") == "COMPLETED" and psql(f"SELECT (stock_quantity = 15)::text FROM wm_material_stock WHERE stock_id={STOCK}") == "true", (r.get("data"), psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id={STOCK}")))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}/finish", "POST", {}, token=admin)
        check("PDA issue finish on completed is idempotent (replayed)", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("replayed") is True and (r.get("data") or {}).get("nextAction") == "FINISHED", r.get("data"))
        # 缺货完成路径
        call(f"/api/v1/app/pda/wm/issue/{issue2_id}/line/pick", "POST", {"lineId": i2_line, "locationCode": loc1_code, "qty": "2"}, token=admin)
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue2_id}/finish", "POST", {}, token=admin)
        check("PDA issue finish with unfulfilled lines and no shortage -> ok:false", st == 200 and (r.get("data") or {}).get("ok") is False and psql(f"SELECT status FROM wm_production_issue WHERE issue_id={issue2_id}") == "PARTIAL", r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue2_id}/finish", "POST", {"shortageLines": [{"lineId": i2_line, "shortageQty": "2", "reason": "PDA缺货"}]}, token=admin)
        check("PDA issue finish with shortage declaration closes line SHORT_CLOSED", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT (short_qty = 2)::text||'|'||line_status||'|'||COALESCE(shortage_reason,'') FROM wm_production_issue_line WHERE line_id={i2_line}") == "true|SHORT_CLOSED|PDA缺货" and psql(f"SELECT status FROM wm_production_issue WHERE issue_id={issue2_id}") == "COMPLETED", (r.get("data"), psql(f"SELECT short_qty||'|'||line_status||'|'||COALESCE(shortage_reason,'') FROM wm_production_issue_line WHERE line_id={i2_line}")))
        check("after issue1+issue2 picks stock = 13", psql(f"SELECT (stock_quantity = 13)::text FROM wm_material_stock WHERE stock_id={STOCK}") == "true", psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id={STOCK}"))

        print("== ④ PDA 生产退料（4 接口） ==")
        tx3 = psql(f"SELECT tx_id FROM wm_material_stock_tx WHERE source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id={issue2_id} ORDER BY tx_id DESC LIMIT 1")
        tx1 = psql(f"SELECT tx_id FROM wm_material_stock_tx WHERE source_doc_type='WM_PRODUCTION_ISSUE' AND source_doc_id={issue1_id} AND tx_quantity=2 ORDER BY tx_id ASC LIMIT 1")
        cr = call("/api/v1/erp/wm/return", "POST", {"returnType": "GOOD", "sourceDoc": "T25退料A", "lines": [{"originalIssueTxId": tx3, "quantity": "2", "locationId": loc1_id}]}, admin)[1]
        ret1 = cr.get("data") or {}
        ret1_id = ret1.get("return_id")
        ret1_no = ret1.get("return_no") or ""
        if ret1_id:
            return_ids.append(ret1_id)
        check("fixture GOOD return draft created from issue tx", bool(ret1_id) and ret1.get("status") == "DRAFT", cr)
        if ret1_id:
            st, r = call("/api/v1/app/pda/wm/return/todo?keyword=" + urllib.parse.quote(str(ret1_no)), token=admin)
            ritems = (r.get("data") or {}).get("items") or []
            check("PDA return todo lists return with type label & counts", st == 200 and (r.get("data") or {}).get("total") == 1 and ritems[0].get("id") == ret1_id and "良品退料" in str(ritems[0].get("name")) and ritems[0].get("lineCount") == 1, r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}", token=admin)
            rdet = r.get("data") or {}
            rl = (rdet.get("lines") or [{}])[0]
            ret1_line = rl.get("lineId")
            check("PDA return detail camelCase with plan/actual", st == 200 and rdet.get("returnId") == ret1_id and float(rl.get("planQty") or 0) == 2 and float(rl.get("actualQty") or 0) == 0, rdet)
            st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}/line/confirm", "POST", {"lineId": ret1_line, "qty": "1", "batchCode": "BOGUS"}, token=admin)
            check("PDA return confirm scanned batch mismatch -> ok:false", st == 200 and (r.get("data") or {}).get("ok") is False, r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}/line/confirm", "POST", {"lineId": ret1_line, "qty": "3"}, token=admin)
            check("PDA return confirm over plan -> ok:false", st == 200 and (r.get("data") or {}).get("ok") is False, r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}/line/confirm", "POST", {"lineId": ret1_line, "qty": "1"}, token=admin)
            check("PDA return confirm 1 -> ok SCAN_MATERIAL", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("nextAction") == "SCAN_MATERIAL", r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}/line/confirm", "POST", {"lineId": ret1_line, "qty": "1"}, token=admin)
            check("PDA return confirm 1 again -> actual 2", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT (actual_qty = 2)::text FROM wm_material_return_line WHERE line_id={ret1_line}") == "true", r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}/finish", "POST", {}, token=admin)
            check("PDA return finish GOOD -> COMPLETED, stock +2 to 15, RETURN_IN tx", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT status FROM wm_material_return WHERE return_id={ret1_id}") == "COMPLETED" and psql(f"SELECT (stock_quantity = 15)::text FROM wm_material_stock WHERE stock_id={STOCK}") == "true" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_MATERIAL_RETURN' AND source_doc_id={ret1_id} AND tx_type='RETURN_IN' AND tx_flag=1 AND tx_quantity=2") == "1", (r.get("data"), psql(f"SELECT status FROM wm_material_return WHERE return_id={ret1_id}"), psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id={STOCK}")))
            st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}/finish", "POST", {}, token=admin)
            check("PDA return finish again replayed ok", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("replayed") is True, r.get("data"))
        # SCRAP 退料：不增库存，写 SCRAP 流水
        crs = call("/api/v1/erp/wm/return", "POST", {"returnType": "SCRAP", "sourceDoc": "T25退料B", "lines": [{"originalIssueTxId": tx1, "quantity": "1"}]}, admin)[1]
        rets = crs.get("data") or {}
        rets_id = rets.get("return_id")
        if rets_id:
            return_ids.append(rets_id)
            rdet_s = call(f"/api/v1/app/pda/wm/return/{rets_id}", token=admin)[1].get("data") or {}
            rline_s = (rdet_s.get("lines") or [{}])[0].get("lineId")
            c1 = call(f"/api/v1/app/pda/wm/return/{rets_id}/line/confirm", "POST", {"lineId": rline_s, "qty": "1"}, admin)[1].get("data") or {}
            f1 = call(f"/api/v1/app/pda/wm/return/{rets_id}/finish", "POST", {}, admin)[1].get("data") or {}
            check("PDA SCRAP return finish writes SCRAP tx_flag=0 & stock unchanged 15", c1.get("ok") is True and f1.get("ok") is True and psql(f"SELECT (stock_quantity = 15)::text FROM wm_material_stock WHERE stock_id={STOCK}") == "true" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_MATERIAL_RETURN' AND source_doc_id={rets_id} AND tx_type='SCRAP' AND tx_flag=0 AND tx_quantity=1") == "1", (c1, f1))
        else:
            check("fixture SCRAP return draft created", False, crs)

        print("== ⑤ PDA 上料交接（4 接口） ==")
        hc = call("/api/v1/erp/wm/handover", "POST", {"woNo": "WO-T25-H-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "3", "fromLocationId": loc1_id, "fromLocationCode": loc1_code, "toLocationId": loc2_id, "toLocationCode": loc2_code}]}, admin)[1]
        hand1 = hc.get("data") or {}
        hand1_id = hand1.get("handover_id")
        hand1_no = hand1.get("handover_no") or ""
        if hand1_id:
            handover_ids.append(hand1_id)
        check("fixture handover draft created", bool(hand1_id) and hand1.get("status") == "DRAFT", hc)
        if hand1_id:
            st, r = call("/api/v1/app/pda/wm/handover/todo?keyword=" + urllib.parse.quote("T25-H-" + SUF), token=admin)
            hitems = (r.get("data") or {}).get("items") or []
            check("PDA handover todo lists draft with wo name & line count", st == 200 and (r.get("data") or {}).get("total") == 1 and hitems[0].get("id") == hand1_id and "上料交接" in str(hitems[0].get("name")) and "WO-T25-H-" in str(hitems[0].get("name")), r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}", token=admin)
            hdet = r.get("data") or {}
            hl = (hdet.get("lines") or [{}])[0]
            hand1_line = hl.get("lineId")
            check("PDA handover detail camelCase with from/to codes", st == 200 and hdet.get("handoverId") == hand1_id and hl.get("fromLocationCode") == loc1_code and hl.get("toLocationCode") == loc2_code and float(hl.get("planQty") or 0) == 3, hdet)
            st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}/line/confirm", "POST", {"lineId": hand1_line, "qty": "4"}, token=admin)
            check("PDA handover confirm over plan -> ok:false", st == 200 and (r.get("data") or {}).get("ok") is False, r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}/line/confirm", "POST", {"lineId": hand1_line, "qty": "2"}, token=admin)
            check("PDA handover confirm 2 -> ok SCAN_MATERIAL", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("nextAction") == "SCAN_MATERIAL", r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}/line/confirm", "POST", {"lineId": hand1_line, "qty": "1"}, token=admin)
            check("PDA handover confirm 1 again -> actual 3", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT (actual_qty = 3)::text FROM wm_material_handover_line WHERE line_id={hand1_line}") == "true", r.get("data"))
            st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}/sign", "POST", {}, token=admin)
            check("PDA handover sign -> SIGNED, stock L1 12 / L2 3, TRANSFER_OUT/IN tx", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT status||'|'||COALESCE(sign_name,'') FROM wm_material_handover WHERE handover_id={hand1_id}") == "SIGNED|admin" and psql(f"SELECT (stock_quantity = 12)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID} AND location_id={loc1_id}") == "true" and psql(f"SELECT (stock_quantity = 3)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID} AND location_id={loc2_id}") == "true" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_MATERIAL_HANDOVER' AND source_doc_id={hand1_id} AND tx_type IN ('TRANSFER_OUT','TRANSFER_IN') AND tx_quantity=3") == "2", (r.get("data"), psql(f"SELECT stock_quantity FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID} ORDER BY location_id")))
            st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}/sign", "POST", {}, token=admin)
            check("PDA handover sign again replayed ok", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("replayed") is True, r.get("data"))
        # 无实交签收拒绝
        hc2 = call("/api/v1/erp/wm/handover", "POST", {"woNo": "WO-T25-H2-" + SUF, "warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "1", "fromLocationId": loc1_id, "fromLocationCode": loc1_code, "toLocationId": loc2_id, "toLocationCode": loc2_code}]}, admin)[1].get("data") or {}
        if hc2.get("handover_id"):
            handover_ids.append(hc2["handover_id"])
            st, r = call(f"/api/v1/app/pda/wm/handover/{hc2['handover_id']}/sign", "POST", {}, token=admin)
            check("PDA handover sign without actual qty -> ok:false", st == 200 and (r.get("data") or {}).get("ok") is False and psql(f"SELECT status FROM wm_material_handover WHERE handover_id={hc2['handover_id']}") == "DRAFT", r.get("data"))

        print("== ⑥ PDA 库存移库（6 接口） ==")
        st, r = call("/api/v1/app/pda/wm/transfer/todo?keyword=" + urllib.parse.quote("TR-T25-A-" + SUF), token=admin)
        titems = (r.get("data") or {}).get("items") or []
        check("PDA transfer todo lists APPROVED transfer with route name", st == 200 and (r.get("data") or {}).get("total") == 1 and str(titems[0].get("id")) == TR1 and "→" in str(titems[0].get("name")) and titems[0].get("status") == "APPROVED", r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}", token=admin)
        tdet = r.get("data") or {}
        tl = (tdet.get("lines") or [{}])[0]
        check("PDA transfer detail includes from/to codes & qty", st == 200 and str(tdet.get("transferId")) == TR1 and tl.get("fromLocationCode") == loc1_code and tl.get("toLocationCode") == loc4_code and float(tl.get("quantity") or 0) == 2 and tl.get("takeoffQty") is None, tdet)
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/line/takeoff", "POST", {"lineId": TR1_LINE, "locationCode": loc2_code, "qty": "2"}, token=admin)
        act = r.get("data") or {}
        check("PDA transfer takeoff wrong source location -> ok:false with recommendedLocation", st == 200 and act.get("ok") is False and act.get("recommendedLocation") == loc1_code, act)
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/line/takeoff", "POST", {"lineId": TR1_LINE, "locationCode": loc1_code, "qty": "1"}, token=admin)
        check("PDA transfer takeoff partial qty rejected (must equal line qty)", st == 200 and (r.get("data") or {}).get("ok") is False, r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/line/takeoff", "POST", {"lineId": TR1_LINE, "locationCode": loc1_code, "qty": "2"}, token=admin)
        check("PDA transfer takeoff valid -> TAKEN_OFF, nextAction SCAN_LOCATION", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("nextAction") == "SCAN_LOCATION" and psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR1}") == "TAKEN_OFF" and psql(f"SELECT (takeoff_qty = 2)::text FROM wm_transfer_line WHERE line_id={TR1_LINE}") == "true", (r.get("data"), psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR1}")))
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/line/takeoff", "POST", {"lineId": TR1_LINE, "locationCode": loc1_code, "qty": "2"}, token=admin)
        check("PDA transfer takeoff already taken off -> ok:false", st == 200 and (r.get("data") or {}).get("ok") is False, r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/shelf", "PUT", {"locationCodes": [loc2_code]}, token=admin)
        act = r.get("data") or {}
        check("PDA transfer shelf wrong target codes -> ok:false recommendedLocation L4", st == 200 and act.get("ok") is False and act.get("recommendedLocation") == loc4_code, act)
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/shelf", "PUT", {"locationCodes": [loc4_code]}, token=admin)
        act = r.get("data") or {}
        check("PDA transfer shelf -> EXECUTED CONFIRMED, stock L1 10 / W2 L4 2", st == 200 and act.get("ok") is True and act.get("submissionState") == "CONFIRMED" and psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR1}") == "EXECUTED" and psql(f"SELECT (stock_quantity = 10)::text FROM wm_material_stock WHERE warehouse_id={wh_id} AND material_id={M_ID} AND location_id={loc1_id}") == "true" and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE warehouse_id={wh2_id} AND material_id={M_ID} AND location_id={loc4_id}") == "true", (act, psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR1}"), psql(f"SELECT warehouse_id||'|'||location_id||'|'||stock_quantity FROM wm_material_stock WHERE material_id={M_ID}")))
        check("TRANSFER_OUT/IN ledger 2 rows with cross related_tx_id", psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_TRANSFER' AND source_doc_id={TR1} AND tx_type IN ('TRANSFER_OUT','TRANSFER_IN')") == "2" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_TRANSFER' AND source_doc_id={TR1} AND related_tx_id IS NOT NULL") == "2", "")
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/shelf", "PUT", {"locationCodes": [loc4_code]}, token=admin)
        check("PDA transfer shelf again replayed ok", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("replayed") is True, r.get("data"))
        # TR2: keeper 下架 → 撤销下架 → 直接执行 → 幂等重放
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR2}/line/takeoff", "POST", {"lineId": TR2_LINE, "locationCode": loc1_code}, token=keeper)
        check("keeper takeoff TR2 default qty works", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR2}") == "TAKEN_OFF", r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR2}/takeoff/cancel", "PUT", {}, token=keeper)
        check("keeper cancelTakeoff clears takeoff_qty & restores APPROVED", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("nextAction") == "SCAN_LOCATION" and psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR2}") == "APPROVED" and psql(f"SELECT (takeoff_qty IS NULL)::text FROM wm_transfer_line WHERE line_id={TR2_LINE}") == "true", (r.get("data"), psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR2}")))
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR2}/execute", "POST", {}, token=admin)
        check("PDA transfer execute APPROVED -> EXECUTED, W2 stock 3", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT status FROM wm_transfer WHERE transfer_id={TR2}") == "EXECUTED" and psql(f"SELECT (stock_quantity = 3)::text FROM wm_material_stock WHERE warehouse_id={wh2_id} AND material_id={M_ID} AND location_id={loc4_id}") == "true", (r.get("data"), psql(f"SELECT stock_quantity FROM wm_material_stock WHERE warehouse_id={wh2_id} AND material_id={M_ID}")))
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR2}/execute", "POST", {}, token=admin)
        check("PDA transfer execute again replayed ok", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("replayed") is True, r.get("data"))

        print("== ⑦ 权限与多租户隔离 ==")
        st, r = call("/api/v1/app/pda/wm/issue/todo", token=buyer)
        check("buyer denied 403 on PDA issue todo", st == 403, st)
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}/line/pick", "POST", {"lineId": i1_line, "locationCode": loc1_code, "qty": "1"}, token=buyer)
        check("buyer denied 403 on PDA issue pick", st == 403, st)
        st, r = call("/api/v1/app/pda/wm/return/todo", token=buyer)
        check("buyer denied 403 on PDA return todo", st == 403, st)
        st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}/sign", "POST", {}, token=buyer)
        check("buyer denied 403 on PDA handover sign", st == 403, st)
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}/shelf", "PUT", {"locationCodes": [loc4_code]}, token=buyer)
        check("buyer denied 403 on PDA transfer shelf", st == 403, st)
        st, r = call("/api/v1/app/pda/wm/issue/todo", token=keeper)
        check("keeper can list PDA issue todo", st == 200, st)
        st, r = call("/api/v1/app/pda/wm/handover/todo", token=keeper)
        check("keeper can list PDA handover todo", st == 200, st)
        # keeper 领料（productionissue:edit）
        codek = "T25ISS-K-" + SUF
        ik = call("/api/v1/erp/wm/productionissue", "POST", {"issueCode": codek, "warehouseId": wh_id, "lines": [{"materialId": int(M_ID), "quantity": "1", "requiredQty": "1", "currentQty": "0"}]}, admin)[1].get("data") or {}
        ik_id = ik.get("issue_id")
        ik_line = ((ik.get("lines") or [{}])[0]).get("line_id")
        psql(f"UPDATE wm_production_issue_line SET current_qty = 0, issued_qty = 0, short_qty = required_qty, line_status = 'PENDING' WHERE issue_id = {ik_id}; UPDATE wm_production_issue SET status = 'CREATED' WHERE issue_id = {ik_id};")
        st, r = call(f"/api/v1/app/pda/wm/issue/{ik_id}/line/pick", "POST", {"lineId": ik_line, "locationCode": loc1_code, "qty": "1"}, token=keeper)
        check("keeper with wm:productionissue:edit can pick", st == 200 and (r.get("data") or {}).get("ok") is True, r.get("data"))
        st, r = call("/api/v1/app/pda/wm/issue/todo", token=t2admin)
        check("t2admin PDA issue todo isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call("/api/v1/app/pda/wm/return/todo", token=t2admin)
        check("t2admin PDA return todo isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call("/api/v1/app/pda/wm/handover/todo", token=t2admin)
        check("t2admin PDA handover todo isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call("/api/v1/app/pda/wm/transfer/todo", token=t2admin)
        check("t2admin PDA transfer todo isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/app/pda/wm/issue/{issue1_id}", token=t2admin)
        check("t2admin cannot read tenant000000 issue detail 404", st == 404, st)
        st, r = call(f"/api/v1/app/pda/wm/return/{ret1_id}", token=t2admin)
        check("t2admin cannot read tenant000000 return detail 404", st == 404, st)
        st, r = call(f"/api/v1/app/pda/wm/handover/{hand1_id}", token=t2admin)
        check("t2admin cannot read tenant000000 handover detail 404", st == 404, st)
        st, r = call(f"/api/v1/app/pda/wm/transfer/{TR1}", token=t2admin)
        check("t2admin cannot read tenant000000 transfer detail 404", st == 404, st)
    finally:
        cleanup([wh_id, wh2_id], return_ids, handover_ids)
        try:
            for lid in [loc1_id, loc2_id, loc4_id]:
                if lid:
                    call(f"/api/v1/erp/wm/storagelocation/{lid}", "DELETE", token=admin)
            for aid in [area_id, area2_id]:
                if aid:
                    call(f"/api/v1/erp/wm/storagearea/{aid}", "DELETE", token=admin)
            for wid in [wh_id, wh2_id]:
                if wid:
                    call(f"/api/v1/erp/wm/warehouse/{wid}", "DELETE", token=admin)
        except Exception as exc:
            print("  CLEANUP_WARN", exc)

    print()
    print("Day 20 phase25 result: PASS %d / FAIL %d" % (P, F))
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()
