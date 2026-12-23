#!/usr/bin/env python3
"""hede_ERP Day 20 补充 / Batch B-5：PDA 销售出库（AppPdaSalesIssueController 5 接口，挂 /api/v1/app/pda/wm/sales-issue）：
GET todo、GET {issueId}、PUT {issueId}/lines/{lineId}/location、POST {issueId}/scan（X-Idempotent-Key + commandId 幂等）、POST {issueId}/complete。
覆盖 planHash 校验、拣货库位准备、扫码核对累计量、命令幂等重放/冲突、未核对完成拒绝、ERP 确认已过账单据不重复扣库、
未过账 CONFIRMED 单据由 PDA 完成时 FEFO 扣库并写 SALES_OUT、普通物料限制、权限与租户隔离。

前置：后端 127.0.0.1:8082（迁移 001~029）。
用法：python3 backend/tools/phase26_test.py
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
M_ID = "9900001701"
M_S = "9900001702"
CODE_M = "T26MAT-" + SUF
CODE_S = "T26SER-" + SUF
ST1, ST2 = "9900001761", "9900001762"


def call(path, method="GET", body=None, token=None, extra=None, lang=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    if extra:
        h.update(extra)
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


def cleanup(wh_ids, issue_ids):
    w = ",".join(str(x) for x in wh_ids if x) or "0"
    iids = ",".join(str(x) for x in issue_ids if x) or "0"
    ids = f"SELECT issue_id FROM wm_sales_issue WHERE issue_id IN ({iids}) OR tenant_id='000000' AND remark LIKE 'T26销售%'"
    psql(
        f"DELETE FROM wm_pda_sales_issue_command WHERE tenant_id='000000' AND issue_id IN ({ids});"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (warehouse_id IN ({w}) OR material_stock_id IN (SELECT stock_id FROM wm_material_stock WHERE warehouse_id IN ({w})) OR (source_doc_type='WM_SALES_ISSUE' AND source_doc_id IN ({ids})));"
    )
    psql(
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND warehouse_id IN ({w});"
        f"DELETE FROM wm_sales_issue_line WHERE issue_id IN ({ids});"
        f"DELETE FROM wm_sales_issue WHERE issue_id IN ({ids});"
        f"DELETE FROM bd_material WHERE material_id IN ({M_ID},{M_S});"
    )


def main():
    admin = login("admin")
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    cleanup([], [])

    print("== ① 静态计数（沿用 Day20 菜单与词条） ==")
    st, r = call("/api/v1/system/menus?lang=en", token=admin)
    menus = r.get("data") or []
    check("menus 494 localized (208 pages + 375 buttons + 6 dirs)", len(menus) >= 494 and len([m for m in menus if m.get("menu_type") == "C"]) >= 113 and len([m for m in menus if m.get("menu_type") == "F"]) >= 375, (len(menus),))
    st, r = call("/api/v1/system/i18n/coverage", token=admin)
    cov = r.get("data") or {}
    check("i18n coverage 1048 keys / 6288 entries zero missing", st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in (cov.get("missing") or {}).values()), (cov.get("keyCount"), cov.get("entriesTotal")))

    print("== ② 夹具：仓/库位 + 普通/序列物料 + 两库位库存 ==")
    wh = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T26测试仓-" + SUF}, token=admin)[1].get("data") or {}
    wh_id, wh_code = str(wh.get("warehouse_id") or ""), wh.get("warehouse_code") or ""
    area = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh_id, "areaName": "T26A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, token=admin)[1].get("data") or {}
    area_id, area_code = str(area.get("area_id") or ""), area.get("area_code") or ""
    locs = []
    for name in ["T26L1", "T26L2"]:
        locs.append(call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": name, "enableFlag": 1}, token=admin)[1].get("data") or {})
    loc1, loc2 = locs[0], locs[1]
    loc1_id, loc2_id = str(loc1.get("location_id") or ""), str(loc2.get("location_id") or "")
    loc1_code, loc2_code = loc1.get("location_code") or "", loc2.get("location_code") or ""
    check("fixture warehouse/area/2 locations", bool(wh_id and area_id and loc1_id and loc2_id), (wh_id, loc1_id))
    psql(
        f"INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, allow_mixed_lot, tracking_version, base_uom_id, status, is_serial_manage, is_batch_manage, safety_stock, min_stock, max_stock, tenant_id, create_time, del_flag) VALUES "
        f"({M_ID}, '{CODE_M}', 'T26普通物料', 'T26-P', 1, 1, 0, 1, 26, 1, 0, 0, 0, 0, 0, '000000', now(), '0'),"
        f"({M_S}, '{CODE_S}', 'T26序列物料', 'T26-S', 1, 1, 0, 1, 26, 1, 1, 0, 0, 0, 0, '000000', now(), '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES "
        f"({ST1}, '000000', {M_ID}, '{CODE_M}', 'T26普通物料', 'T26-P', '26', '件', {wh_id}, '{wh_code}', 'T26仓', {area_id}, '{area_code}', 'T26A区', {loc1_id}, '{loc1_code}', 'T26L1', 5, 0, 10, 50, 0, 1, 1, '2026-12-01', '0', now()),"
        f"({ST2}, '000000', {M_ID}, '{CODE_M}', 'T26普通物料', 'T26-P', '26', '件', {wh_id}, '{wh_code}', 'T26仓', {area_id}, '{area_code}', 'T26A区', {loc2_id}, '{loc2_code}', 'T26L2', 5, 0, 10, 50, 0, 1, 1, '2026-12-01', '0', now());"
    )
    check("fixture materials & stock inserted", psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE stock_id IN ({ST1},{ST2})") == "2")
    issue_ids = []
    try:
        print("== ③ PDA 销售出库（5 接口） ==")
        def create_issue(name, mid, qty, price="10"):
            response = call("/api/v1/erp/wm/sales-issues", "POST", {"clientId": 1, "clientCode": "C00001", "clientName": "北京北方机械制造有限公司", "soNo": "SO-T26-" + SUF, "remark": "T26销售-" + name, "warehouseId": wh_id, "lines": [{"materialId": int(mid), "quantity": qty, "unitPrice": price}]}, admin)[1]
            data = response.get("data") or {}
            iid = data.get("issue_id") or data.get("issueId")
            if iid:
                issue_ids.append(iid)
            lines = data.get("lines") or data.get("wmSalesIssueLineList") or []
            lid = lines[0].get("line_id") if lines else None
            return response, iid, lid, data.get("issue_code") or data.get("issueCode") or ""
        r_a, issue_a, line_a, code_a = create_issue("T26销售A", M_ID, "3")
        check("fixture sales issue A created draft", bool(issue_a and line_a and code_a), r_a)
        st, r = call(f"/api/v1/erp/wm/sales-issues/{issue_a}/confirm", "POST", {}, token=admin)
        check("ERP confirm posts SALES_OUT & sets CONFIRMED (stock L1 5->2)", st == 200 and psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_a}") == "CONFIRMED" and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE stock_id={ST1}") == "true" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_SALES_ISSUE' AND source_doc_id={issue_a}") == "1", (st, r, psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_a}")))
        st, r = call("/api/v1/app/pda/wm/sales-issue/todo?keyword=" + urllib.parse.quote(code_a), token=admin)
        items = (r.get("data") or {}).get("items") or []
        item = items[0] if items else {}
        check("PDA sales issue todo lists CONFIRMED issue as detail VO with planHash", st == 200 and (r.get("data") or {}).get("total") == 1 and str(item.get("issueId")) == str(issue_a) and len(str(item.get("planHash") or "")) == 64 and len(item.get("lines") or []) == 1 and item["lines"][0].get("planQty", "").startswith("3"), item)
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}", token=admin)
        det_a = r.get("data") or {}
        p1 = det_a.get("planHash") or ""
        dl_a = (det_a.get("lines") or [{}])[0]
        check("PDA sales issue detail returns planHash & line fields", st == 200 and str(det_a.get("issueId")) == str(issue_a) and len(p1) == 64 and dl_a.get("materialCode") == CODE_M and dl_a.get("checkedQty") == "0.000000" and dl_a.get("remainingCheckQty") == "3.000000", det_a)
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}/lines/{line_a}/location", "PUT", {"locationCode": loc2_code, "extra": 1}, token=admin)
        check("prepareLocation rejects extra body keys 400", st == 400, (st, r))
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}/lines/{line_a}/location", "PUT", {"locationCode": "NOPE"}, token=admin)
        check("prepareLocation invalid location 400", st == 400, (st, r))
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}/lines/{line_a}/location", "PUT", {"locationCode": loc2_code}, token=keeper)
        det2 = r.get("data") or {}
        p2 = det2.get("planHash") or ""
        check("keeper prepareLocation sets L2 & changes planHash", st == 200 and p2 and p2 != p1 and ((det2.get("lines") or [{}])[0]).get("locationCode") == loc2_code, (st, r))
        scan_url = f"/api/v1/app/pda/wm/sales-issue/{issue_a}/scan"
        st, r = call(scan_url, "POST", {"commandId": "T26CMD-A0-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": CODE_M, "locationCode": loc2_code, "qty": "2", "planHash": p2}, token=admin)
        check("scan without X-Idempotent-Key rejected 400", st == 400, (st, r))
        hdr = {"X-Idempotent-Key": "idem-a-" + SUF}
        st, r = call(scan_url, "POST", {"commandId": "T26CMD-A1-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": CODE_M, "locationCode": loc2_code, "qty": "2", "planHash": p1}, token=admin, extra=hdr)
        check("scan with stale planHash rejected 400", st == 400 and "计划" in str(r.get("error") or ""), (st, r))
        cmd1 = {"commandId": "T26CMD-A2-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": CODE_M, "locationCode": loc2_code, "qty": "2", "planHash": p2}
        st, r = call(scan_url, "POST", cmd1, token=admin, extra=hdr)
        res = r.get("data") or {}
        check("scan qty 2 accepted -> ok SCAN checkedQty 2", st == 200 and res.get("ok") is True and res.get("action") == "SCAN" and res.get("checkedQty") == "2.000000" and res.get("nextAction") == "SCAN_MATERIAL" and res.get("replayed") is False and res.get("receiptId"), res)
        st, r = call(scan_url, "POST", cmd1, token=admin, extra=hdr)
        check("same commandId replay returns replayed=true & no duplicate command", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("replayed") is True and psql(f"SELECT COUNT(*) FROM wm_pda_sales_issue_command WHERE issue_id={issue_a} AND command_id='{cmd1['commandId']}'") == "1", r.get("data"))
        conflict = dict(cmd1)
        conflict["qty"] = "1"
        st, r = call(scan_url, "POST", conflict, token=admin, extra=hdr)
        check("same commandId with different intent rejected 400", st == 400, (st, r))
        over = {"commandId": "T26CMD-A3-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": CODE_M, "locationCode": loc2_code, "qty": "2", "planHash": p2}
        st, r = call(scan_url, "POST", over, token=admin, extra=hdr)
        check("scan exceeding remaining qty -> ok:false QTY_EXCEED", st == 200 and (r.get("data") or {}).get("ok") is False and (r.get("data") or {}).get("rejectionCode") == "QTY_EXCEED", r.get("data"))
        bad_code = {"commandId": "T26CMD-A4-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": "BAD", "locationCode": loc2_code, "qty": "1", "planHash": p2}
        st, r = call(scan_url, "POST", bad_code, token=admin, extra=hdr)
        check("scan wrong material code -> ok:false PLAN_MISMATCH", st == 200 and (r.get("data") or {}).get("ok") is False and (r.get("data") or {}).get("rejectionCode") == "PLAN_MISMATCH", r.get("data"))
        bad_loc = {"commandId": "T26CMD-A5-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": CODE_M, "locationCode": loc1_code, "qty": "1", "planHash": p2}
        st, r = call(scan_url, "POST", bad_loc, token=admin, extra=hdr)
        check("scan wrong location -> ok:false PLAN_MISMATCH", st == 200 and (r.get("data") or {}).get("ok") is False and (r.get("data") or {}).get("rejectionCode") == "PLAN_MISMATCH", r.get("data"))
        complete_url = f"/api/v1/app/pda/wm/sales-issue/{issue_a}/complete"
        incom = {"commandId": "T26CMD-AC0-" + SUF, "protocolVersion": "1", "planHash": p2}
        st, r = call(complete_url, "POST", incom, token=admin, extra=hdr)
        check("complete before all checked -> ok:false CHECK_INCOMPLETE", st == 200 and (r.get("data") or {}).get("ok") is False and (r.get("data") or {}).get("rejectionCode") == "CHECK_INCOMPLETE", r.get("data"))
        rest = {"commandId": "T26CMD-A6-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": CODE_M, "locationCode": loc2_code, "qty": "1", "planHash": p2}
        st, r = call(scan_url, "POST", rest, token=admin, extra=hdr)
        check("scan remaining 1 accepted -> checkedQty 3", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("checkedQty") == "3.000000", r.get("data"))
        st, r = call(complete_url, "POST", {"commandId": "T26CMD-AC1-" + SUF, "protocolVersion": "1", "planHash": p2}, token=admin, extra=hdr)
        comp = r.get("data") or {}
        check("complete accepted -> ok COMPLETE, status COMPLETED, no double stock deduction (ERP tx existed)", st == 200 and comp.get("ok") is True and comp.get("action") == "COMPLETE" and comp.get("documentStatus") == "COMPLETED" and comp.get("checkedQty") == "3.000000" and psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_a}") == "COMPLETED" and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE stock_id={ST1}") == "true" and psql(f"SELECT (stock_quantity = 5)::text FROM wm_material_stock WHERE stock_id={ST2}") == "true" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_SALES_ISSUE' AND source_doc_id={issue_a}") == "1", (comp, psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id IN ({ST1},{ST2})"), psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_a}")))
        st, r = call(complete_url, "POST", {"commandId": "T26CMD-AC1-" + SUF, "protocolVersion": "1", "planHash": p2}, token=admin, extra=hdr)
        check("complete replay same commandId returns replayed=true", st == 200 and (r.get("data") or {}).get("ok") is True and (r.get("data") or {}).get("replayed") is True, r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}", token=admin)
        p3 = (r.get("data") or {}).get("planHash") or ""
        st, r = call(complete_url, "POST", {"commandId": "T26CMD-AC2-" + SUF, "protocolVersion": "1", "planHash": p3}, token=admin, extra=hdr)
        check("complete on already COMPLETED issue -> ok:false ALREADY_COMPLETED", st == 200 and (r.get("data") or {}).get("ok") is False and (r.get("data") or {}).get("rejectionCode") == "ALREADY_COMPLETED", r.get("data"))

        # Issue B：无 ERP 出库流水（直接 CONFIRMED），PDA 完成时 FEFO 扣库并写 SALES_OUT
        r_b, issue_b, line_b, code_b = create_issue("T26销售B", M_ID, "2")
        psql(f"UPDATE wm_sales_issue SET status='CONFIRMED' WHERE issue_id={issue_b};")
        check("fixture issue B forced CONFIRMED without ERP tx", bool(issue_b) and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_SALES_ISSUE' AND source_doc_id={issue_b}") == "0", r_b)
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_b}/lines/{line_b}/location", "PUT", {"locationCode": loc2_code}, token=admin)
        p_b = (r.get("data") or {}).get("planHash") or ""
        check("prepareLocation B sets L2", st == 200 and bool(p_b), (st, r))
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_b}/scan", "POST", {"commandId": "T26CMD-B1-" + SUF, "protocolVersion": "1", "lineId": str(line_b), "rawMaterialCode": CODE_M, "locationCode": loc2_code, "qty": "2", "planHash": p_b}, token=admin, extra=hdr)
        check("scan issue B qty 2 accepted", st == 200 and (r.get("data") or {}).get("ok") is True, r.get("data"))
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_b}/complete", "POST", {"commandId": "T26CMD-B2-" + SUF, "protocolVersion": "1", "planHash": p_b}, token=admin, extra=hdr)
        check("complete issue B posts FEFO SALES_OUT (stock L2 5->3) & COMPLETED", st == 200 and (r.get("data") or {}).get("ok") is True and psql(f"SELECT status FROM wm_sales_issue WHERE issue_id={issue_b}") == "COMPLETED" and psql(f"SELECT (stock_quantity = 3)::text FROM wm_material_stock WHERE stock_id={ST2}") == "true" and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE source_doc_type='WM_SALES_ISSUE' AND source_doc_id={issue_b} AND tx_type='SALES_OUT' AND tx_quantity=2") == "1", (r.get("data"), psql(f"SELECT stock_quantity FROM wm_material_stock WHERE stock_id={ST2}"), psql(f"SELECT tx_type||'|'||tx_quantity FROM wm_material_stock_tx WHERE source_doc_id={issue_b}")))
        # Issue C：序列物料不进入普通 PDA 销售出库
        r_c, issue_c, line_c, code_c = create_issue("T26销售C", M_S, "1")
        psql(f"UPDATE wm_sales_issue SET status='CONFIRMED' WHERE issue_id={issue_c};")
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_c}/lines/{line_c}/location", "PUT", {"locationCode": loc2_code}, token=admin)
        check("prepareLocation on serial-managed material rejected 400", st == 400, (st, r))
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_c}", token=admin)
        p_c = (r.get("data") or {}).get("planHash") or ""
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_c}/scan", "POST", {"commandId": "T26CMD-C1-" + SUF, "protocolVersion": "1", "lineId": str(line_c), "rawMaterialCode": CODE_S, "locationCode": loc2_code, "qty": "1", "planHash": p_c}, token=admin, extra=hdr)
        check("scan serial-managed material -> ok:false ORDINARY_MATERIAL_REQUIRED", st == 200 and (r.get("data") or {}).get("ok") is False and (r.get("data") or {}).get("rejectionCode") == "ORDINARY_MATERIAL_REQUIRED", r.get("data"))

        print("== ④ 权限与多租户隔离 ==")
        st, r = call("/api/v1/app/pda/wm/sales-issue/todo", token=buyer)
        check("buyer denied 403 on PDA sales issue todo", st == 403, st)
        st, r = call(scan_url, "POST", cmd1, token=buyer, extra=hdr)
        check("buyer denied 403 on PDA sales issue scan", st == 403, st)
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}/lines/{line_a}/location", "PUT", {"locationCode": loc2_code}, token=buyer)
        check("buyer denied 403 on prepareLocation", st == 403, st)
        st, r = call("/api/v1/app/pda/wm/sales-issue/todo", token=keeper)
        check("keeper can list PDA sales issue todo", st == 200, st)
        st, r = call("/api/v1/app/pda/wm/sales-issue/todo", token=t2admin)
        check("t2admin PDA sales issue todo isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}", token=t2admin)
        check("t2admin cannot read tenant000000 sales issue detail 404", st == 404, st)
        st, r = call(f"/api/v1/app/pda/wm/sales-issue/{issue_a}/scan", "POST", {"commandId": "T26CMD-T2-" + SUF, "protocolVersion": "1", "lineId": str(line_a), "rawMaterialCode": CODE_M, "locationCode": loc2_code, "qty": "1", "planHash": p2}, token=t2admin, extra=hdr)
        check("t2admin cannot scan tenant000000 sales issue 404", st == 404, st)
    finally:
        cleanup([wh_id], issue_ids)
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
    print("Day 20 phase26 result: PASS %d / FAIL %d" % (P, F))
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()
