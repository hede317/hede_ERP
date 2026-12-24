#!/usr/bin/env python3
"""hede_ERP Day 97 深化验证：
预留手工指定批次（POST /wm/reservations 支持 batch_id/batch_code）+
预留改派（POST /wm/reservations/{id}/reassign：整单跨仓改派、部分改派拆分、同批次/目标不足/不存在校验、历史无批次预留改派）。

前置：后端 127.0.0.1:8082（迁移 001~080）。
用法：python3 backend/tools/phase98_test.py
"""
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
MID = 993000000000000 + int(SUF)
MID2 = 993000000000100 + int(SUF)
W1 = 993001000000000 + int(SUF)
W2 = 993001000000001 + int(SUF)
S_A = 993002000000000 + int(SUF)
S_B = 993002000000001 + int(SUF)
S_C = 993002000000002 + int(SUF)
S_D = 993002000000003 + int(SUF)
S_F = 993002000000004 + int(SUF)
S_L1 = 993002000000010 + int(SUF)
S_L2 = 993002000000011 + int(SUF)
BA, BB, BC, BD, BF = f"P98A-{SUF}", f"P98B-{SUF}", f"P98C-{SUF}", f"P98D-{SUF}", f"P98F-{SUF}"
BL1, BL2 = f"P98L1-{SUF}", f"P98L2-{SUF}"


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def call(path, method="GET", body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=headers,
        method=method,
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, json.loads(resp.read().decode())
    except urllib.error.HTTPError as err:
        raw = err.read().decode()
        try:
            return err.code, json.loads(raw)
        except Exception:
            return err.code, {"error": raw}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def err(r):
    return r.get("error") or r.get("msg") or ""


def login(username, password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call(
        "/auth/login?lang=zh-CN",
        "POST",
        {"tenantId": "000000", "username": username, "password": password,
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase98-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def near(a, b, eps=0.02):
    try:
        return abs(float(a or 0) - float(b)) < eps
    except Exception:
        return False


def resv(sid):
    return float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={sid}") or 0)


def create_res(mid, wid, qty, token, **extra):
    body = {"materialId": mid, "warehouseId": wid, "quantity": str(qty),
            "sourceDocNo": f"P98-MAN-{SUF}", "remark": "Phase98 手工批次预留"}
    body.update(extra)
    return call("/api/v1/erp/wm/reservations", "POST", body, token=token)


def reassign(rid, body, token):
    return call(f"/api/v1/erp/wm/reservations/{rid}/reassign", "POST", body, token=token)


admin = login("admin")
check("admin login", bool(admin))
created_ids = []

try:
    psql(
        f"INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, del_flag) VALUES "
        f"({MID}, '000000', 'P98-MAT-{SUF}', 'P98 测试物料', 'SPEC', 51, '3', '0'),"
        f"({MID2}, '000000', 'P98-LEG-{SUF}', 'P98 历史物料', 'SPEC', 51, '3', '0');"
        f"INSERT INTO wm_warehouse (warehouse_id, warehouse_code, warehouse_name, tenant_id, status, del_flag) VALUES "
        f"({W1}, 'P98W1{SUF}', 'P98 一号仓', '000000', '0', '0'),"
        f"({W2}, 'P98W2{SUF}', 'P98 二号仓', '000000', '0', '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, warehouse_id, warehouse_code, warehouse_name, "
        f"stock_quantity, reserved_quantity, frozen_flag, version, tracking_version, del_flag, batch_id, batch_code, expire_date, production_date, recpt_date) VALUES "
        f"({S_A}, '000000', {MID}, 'P98-MAT-{SUF}', 'P98 测试物料', {W1}, 'P98W1{SUF}', 'P98 一号仓', 10, 0, 0, 1, 1, '0', 981, '{BA}', now() + interval '30 days', TIMESTAMPTZ '2026-01-01T00:00:00Z', TIMESTAMPTZ '2026-02-01T00:00:00Z'),"
        f"({S_B}, '000000', {MID}, 'P98-MAT-{SUF}', 'P98 测试物料', {W1}, 'P98W1{SUF}', 'P98 一号仓', 4, 0, 0, 1, 1, '0', 982, '{BB}', now() + interval '60 days', NULL, NULL),"
        f"({S_C}, '000000', {MID}, 'P98-MAT-{SUF}', 'P98 测试物料', {W2}, 'P98W2{SUF}', 'P98 二号仓', 6, 0, 0, 1, 1, '0', 983, '{BC}', now() + interval '40 days', NULL, NULL),"
        f"({S_D}, '000000', {MID}, 'P98-MAT-{SUF}', 'P98 测试物料', {W1}, 'P98W1{SUF}', 'P98 一号仓', 1, 0, 0, 1, 1, '0', 984, '{BD}', now() + interval '50 days', NULL, NULL),"
        f"({S_F}, '000000', {MID}, 'P98-MAT-{SUF}', 'P98 测试物料', {W1}, 'P98W1{SUF}', 'P98 一号仓', 5, 0, 1, 1, 1, '0', 985, '{BF}', now() + interval '20 days', NULL, NULL),"
        f"({S_L1}, '000000', {MID2}, 'P98-LEG-{SUF}', 'P98 历史物料', {W1}, 'P98W1{SUF}', 'P98 一号仓', 5, 0, 0, 1, 1, '0', 986, '{BL1}', now() + interval '70 days', NULL, NULL),"
        f"({S_L2}, '000000', {MID2}, 'P98-LEG-{SUF}', 'P98 历史物料', {W1}, 'P98W1{SUF}', 'P98 一号仓', 5, 0, 0, 1, 1, '0', 987, '{BL2}', now() + interval '80 days', NULL, NULL);"
    )
    check("fixture 7 stock rows ready",
          psql(f"SELECT count(*) FROM wm_material_stock WHERE material_id IN ({MID},{MID2}) AND reserved_quantity=0") == "7")

    print("== ① 手工指定批次创建预留 ==")
    st, r = create_res(MID, W1, 3, admin, batchCode=BB)
    d1 = r.get("data") or {}
    rid_b = int(d1.get("reservation_id") or 0)
    if rid_b:
        created_ids.append(rid_b)
    check("create by batchCode -> 200 & records batch BB (id 982) + expire_date",
          st == 200 and int(d1.get("batch_id") or 0) == 982 and d1.get("batch_code") == BB and bool(d1.get("expire_date")) and near(d1.get("quantity"), 3),
          (st, r))
    check("only batch B locked (S_B=3, S_A=0)", near(resv(S_B), 3) and near(resv(S_A), 0) and near(resv(S_D), 0), (resv(S_A), resv(S_B)))

    st, r = create_res(MID, W1, 4, admin, batchId=981)
    d2 = r.get("data") or {}
    rid_a = int(d2.get("reservation_id") or 0)
    if rid_a:
        created_ids.append(rid_a)
    check("create by batchId -> 200 & records batch BA (id 981)",
          st == 200 and int(d2.get("batch_id") or 0) == 981 and d2.get("batch_code") == BA and near(d2.get("quantity"), 4), (st, r))
    check("batch A locked 4 (S_A=4, S_B=3)", near(resv(S_A), 4) and near(resv(S_B), 3), (resv(S_A), resv(S_B)))

    st, r = call(f"/api/v1/erp/wm/reservations/{rid_a}", token=admin)
    check("GET reservation returns batch info (batch_code=BA, expire_date)",
          st == 200 and (r.get("data") or {}).get("batch_code") == BA and bool((r.get("data") or {}).get("expire_date")), r)

    st, r = create_res(MID, W1, 7, admin, batchCode=BA, sourceDocNo=f"P98-FAIL-{SUF}")
    check("batch-scoped insufficiency (A usable 6 < 7 though warehouse has more) -> 400 库存不足",
          st == 400 and "库存" in err(r) and near(resv(S_A), 4), (st, err(r), resv(S_A)))
    st, r = create_res(MID, W1, 1, admin, batchCode=f"P98-NO-{SUF}")
    check("unknown batch -> 400 batch_not_found (批次)", st == 400 and "批次" in err(r), (st, err(r)))
    st, r = create_res(MID, W1, 1, admin, batchCode=BF)
    check("frozen batch -> 400 库存不足, frozen row untouched", st == 400 and "库存" in err(r) and near(resv(S_F), 0), (st, err(r), resv(S_F)))
    check("failed requests wrote no reservation rows",
          psql(f"SELECT count(*) FROM wm_stock_reservation WHERE material_id={MID} AND source_doc_no LIKE 'P98-FAIL-%'") == "0")

    print("== ② 整单跨仓改派 ==")
    st, r = reassign(rid_a, {"batchCode": BC, "warehouseId": W2}, admin)
    d = r.get("data") or {}
    rr = d.get("reservation") or {}
    check("reassign 4 from BA(W1) to BC(W2) -> 200 partial=false",
          st == 200 and d.get("partial") is False and rr.get("batch_code") == BC and int(rr.get("batch_id") or 0) == 983
          and int(rr.get("warehouse_id") or 0) == W2 and rr.get("warehouse_code") == f"P98W2{SUF}" and near(rr.get("quantity"), 4) and near(d.get("movedQuantity"), 4),
          (st, r))
    check("stock relocations: S_A=0, S_C=4, S_B=3", near(resv(S_A), 0) and near(resv(S_C), 4) and near(resv(S_B), 3), (resv(S_A), resv(S_B), resv(S_C)))

    print("== ③ 同批次/缺参/超量校验 + 部分改派拆分 ==")
    st, r = reassign(rid_b, {"batchCode": BB}, admin)
    check("reassign to same batch -> 400 (相同)", st == 400 and "相同" in err(r), (st, err(r)))
    st, r = reassign(rid_b, {}, admin)
    check("reassign without batch params -> 400", st == 400, st)
    st, r = reassign(rid_b, {"batchCode": BA, "quantity": "5"}, admin)
    check("reassign quantity > reservation qty -> 400", st == 400 and near(resv(S_B), 3) and near(resv(S_A), 0), (st, err(r), resv(S_B), resv(S_A)))

    st, r = reassign(rid_b, {"batchCode": BA, "quantity": "2"}, admin)
    d = r.get("data") or {}
    rr = d.get("reservation") or {}
    nr = d.get("newReservation") or {}
    rid_new = int(nr.get("reservation_id") or 0)
    if rid_new:
        created_ids.append(rid_new)
    check("partial reassign 2 of 3 from BB to BA -> 200 partial=true, movedQuantity=2",
          st == 200 and d.get("partial") is True and near(d.get("movedQuantity"), 2), (st, r))
    check("original keeps qty 1 on BB; new reservation qty 2 on BA ACTIVE",
          near(rr.get("quantity"), 1) and rr.get("batch_code") == BB and near(nr.get("quantity"), 2) and nr.get("batch_code") == BA
          and int(nr.get("batch_id") or 0) == 981 and nr.get("status") == "ACTIVE" and nr.get("source_doc_no") == f"P98-MAN-{SUF}"
          and nr.get("remark") == "REASSIGN" and bool(nr.get("expire_date")),
          (rr, nr))
    check("stock split: S_B=1, S_A=2, S_C=4", near(resv(S_B), 1) and near(resv(S_A), 2) and near(resv(S_C), 4), (resv(S_A), resv(S_B), resv(S_C)))

    print("== ④ 目标批次不足/不存在整体回滚 ==")
    st, r = reassign(rid_new, {"batchCode": BD, "quantity": "2"}, admin)
    check("target batch D only 1 < 2 -> 400 库存不足, rollback keeps BA=2 & D=0",
          st == 400 and "库存" in err(r) and near(resv(S_A), 2) and near(resv(S_D), 0), (st, err(r), resv(S_A), resv(S_D)))
    db_row = psql(f"SELECT COALESCE(batch_code,'') || '|' || quantity::text || '|' || status FROM wm_stock_reservation WHERE reservation_id={rid_new}")
    check("failed reassign did not alter reservation row", db_row.startswith(f"{BA}|2"), db_row)
    st, r = reassign(rid_new, {"batchCode": f"P98-NO2-{SUF}"}, admin)
    check("target batch nonexistent -> 400 batch_not_found, stocks unchanged",
          st == 400 and "批次" in err(r) and near(resv(S_A), 2), (st, err(r), resv(S_A)))

    print("== ⑤ 非 ACTIVE 预留不可改派 ==")
    st, r = call(f"/api/v1/erp/wm/reservations/{rid_new}/actions/release", "POST", token=admin)
    check("release split reservation -> RELEASED, S_A=0", st == 200 and near(resv(S_A), 0), (st, resv(S_A)))
    st, r = reassign(rid_new, {"batchCode": BB}, admin)
    check("reassign RELEASED reservation -> 400", st == 400, (st, err(r)))

    print("== ⑥ 历史无批次预留改派（仓库汇总回退 -> 指定批次占用） ==")
    st, r = create_res(MID2, W1, 2, admin, sourceDocNo=f"P98-LEG-{SUF}")
    d = r.get("data") or {}
    rid_leg = int(d.get("reservation_id") or 0)
    if rid_leg:
        created_ids.append(rid_leg)
    legacy_db = psql(f"SELECT COALESCE(batch_code,'<NULL>') FROM wm_stock_reservation WHERE reservation_id={rid_leg}")
    check("legacy create (no batch) -> batch_code NULL, FIFO locked S_L1=2 / S_L2=0",
          st == 200 and legacy_db == "<NULL>" and near(resv(S_L1), 2) and near(resv(S_L2), 0), (st, legacy_db, resv(S_L1), resv(S_L2)))
    st, r = reassign(rid_leg, {"batchCode": BL2}, admin)
    rr = (r.get("data") or {}).get("reservation") or {}
    check("reassign legacy -> BL2 (id 987), S_L1 back 0 & S_L2=2",
          st == 200 and rr.get("batch_code") == BL2 and int(rr.get("batch_id") or 0) == 987
          and near(resv(S_L1), 0) and near(resv(S_L2), 2), (st, r, resv(S_L1), resv(S_L2)))

    print("== ⑦ 全部释放精确回零 ==")
    for rid in (rid_b, rid_a, rid_leg):
        call(f"/api/v1/erp/wm/reservations/{rid}/actions/release", "POST", token=admin)
    vals = [resv(x) for x in (S_A, S_B, S_C, S_D, S_F, S_L1, S_L2)]
    check("release all ACTIVE -> every fixture stock reserved=0", all(near(v, 0) for v in vals), vals)
finally:
    if created_ids:
        id_csv = ",".join(str(x) for x in created_ids)
        psql(f"DELETE FROM wm_stock_reservation WHERE reservation_id IN ({id_csv});")
    psql(f"DELETE FROM wm_stock_reservation WHERE material_id IN ({MID},{MID2});")
    psql(f"DELETE FROM wm_material_stock WHERE material_id IN ({MID},{MID2});")
    psql(f"DELETE FROM wm_warehouse WHERE warehouse_id IN ({W1},{W2});")
    psql(f"DELETE FROM bd_material WHERE material_id IN ({MID},{MID2});")
    print("Day 96 phase98 result: PASS %d / FAIL %d" % (P, F))
sys.exit(1 if F else 0)
