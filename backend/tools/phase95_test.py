#!/usr/bin/env python3
"""hede_ERP Day 94 深化验证：
库存预留升级为“批次/效期 FIFO 优先”并按批次落预留记录：
1) 同一仓库内按 expire_date ASC NULLS LAST, stock_id ASC 占用库存行；跨库存行时逐条生成预留记录并落 batch_id/batch_code/expire_date；
2) 取消订单按预留记录对应批次精确回退 reserved_quantity；
3) 历史无批次预留记录（batch_id/batch_code 为空）释放时回退旧逻辑；
4) 接口预留列表返回 batch_code / batch_id / expire_date。

前置：后端 127.0.0.1:8082（迁移 001~079）。
用法：python3 backend/tools/phase95_test.py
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
TODAY = time.strftime("%Y-%m-%d") + "T00:00:00Z"
MID = 992940000000000 + int(SUF)
WID = 992941000000000 + int(SUF)
S1 = 992942000000000 + int(SUF)
S2 = 992943000000000 + int(SUF)
S3 = 992944000000000 + int(SUF)
B1 = f"P95B1-{SUF}"
B2 = f"P95B2-{SUF}"
BID1 = 991000001
BID2 = 991000002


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
        {
            "tenantId": "000000",
            "username": username,
            "password": password,
            "code": data["debugCode"],
            "uuid": data["uuid"],
            "clientId": "phase95-test",
        },
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def near(a, b, eps=0.02):
    try:
        return abs(float(a or 0) - float(b)) < eps
    except Exception:
        return False


def resv(stock_id):
    return float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={stock_id}") or 0)


def reserved_now():
    return (resv(S1), resv(S2), resv(S3))


admin = login("admin")
check("admin login", bool(admin))

so_ids = []

try:
    psql(
        f"INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, del_flag) "
        f"VALUES ({MID}, '000000', 'P95-MAT-{SUF}', 'P95 测试物料', 'SPEC', 51, '3', '0');"
        f"INSERT INTO wm_warehouse (warehouse_id, warehouse_code, warehouse_name, tenant_id, status, del_flag) "
        f"VALUES ({WID}, 'P95WH{SUF}', 'P95 测试仓', '000000', '0', '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, warehouse_id, warehouse_code, warehouse_name, "
        f"stock_quantity, reserved_quantity, frozen_flag, version, tracking_version, del_flag, batch_id, batch_code, expire_date) VALUES "
        f"({S1}, '000000', {MID}, 'P95-MAT-{SUF}', 'P95 测试物料', {WID}, 'P95WH{SUF}', 'P95 测试仓', 5, 0, 0, 1, 1, '0', {BID1}, '{B1}', now() + interval '7 days'),"
        f"({S2}, '000000', {MID}, 'P95-MAT-{SUF}', 'P95 测试物料', {WID}, 'P95WH{SUF}', 'P95 测试仓', 4, 0, 0, 1, 1, '0', {BID2}, '{B2}', now() + interval '180 days'),"
        f"({S3}, '000000', {MID}, 'P95-MAT-{SUF}', 'P95 测试物料', {WID}, 'P95WH{SUF}', 'P95 测试仓', 10, 0, 0, 1, 1, '0', NULL, NULL, NULL);"
    )
    check(
        "fixture material/warehouse/3 stock rows ready (near batch 5, far batch 4, no-batch 10)",
        psql(f"SELECT count(*) FROM wm_material_stock WHERE material_id={MID} AND reserved_quantity=0 AND stock_quantity IN (5,4,10)") == "3",
    )

    def create_so(no, qty):
        body = {
            "soNo": no,
            "clientId": 2,
            "clientName": "上海精工自动化设备有限公司",
            "orderDate": TODAY,
            "currency": "CNY",
            "exchangeRate": "1",
            "remark": "Phase95 批次预留测试",
            "soSalesOrderLineList": [
                {
                    "materialId": MID,
                    "materialCode": f"P95-MAT-{SUF}",
                    "materialName": "P95 测试物料",
                    "materialSpec": "SPEC",
                    "orderedQty": str(qty),
                    "unit": "PCS",
                    "unitPrice": "1",
                    "taxRate": "0",
                }
            ],
        }
        st, r = call("/api/v1/erp/so/orderheader", "POST", body, token=admin)
        hdr = (r.get("data") or {}).get("header") or {}
        if hdr.get("soId"):
            so_ids.append(int(hdr["soId"]))
        return st, hdr, r

    def confirm(so_id):
        return call(f"/api/v1/erp/so/orderheader/confirm/{so_id}", "PUT", {}, token=admin)

    def cancel(so_id):
        return call(f"/api/v1/erp/so/orderheader/cancel/{so_id}", "PUT", {}, token=admin)

    def rsv_rows(so_no):
        text = psql(
            f"SELECT COALESCE(batch_code, '') || '|' || quantity::text || '|' || (expire_date IS NOT NULL)::text || '|' || "
            f"COALESCE(batch_id::text, '') || '|' || status FROM wm_stock_reservation "
            f"WHERE tenant_id='000000' AND source_doc_no='{so_no}' AND del_flag='0' ORDER BY reservation_id"
        )
        return [line.split("|") for line in text.splitlines() if line.strip()]

    print("== ① 需求量 <= 近效期批次：只产 1 条预留记录并落批次字段 ==")
    SO_A = f"P95-SO-A-{SUF}"
    st, hdr, raw = create_so(SO_A, 3)
    so_a = hdr.get("soId")
    check("create draft order A (qty 3)", st in (200, 201) and so_a, raw)
    st, r = confirm(so_a)
    rows = rsv_rows(SO_A)
    check("confirm A -> active reservation on nearest-expiry batch only", st == 200 and len(rows) == 1, (st, rsv_rows(SO_A)))
    check(
        "reservation row carries batch_code/batch_id/expire_date",
        len(rows) == 1 and rows[0][0] == B1 and near(rows[0][1], 3) and rows[0][2] == "true" and rows[0][3] == str(BID1) and rows[0][4] == "ACTIVE",
        rows,
    )
    check("stock reserved after confirm A: S1=3, S2=0, S3=0", reserved_now() == (3.0, 0.0, 0.0), reserved_now())

    print("== ② 取消订单按批次精确回退 ==")
    st, r = cancel(so_a)
    rows = rsv_rows(SO_A)
    check("cancel A -> RELEASED + release_time set", st == 200 and len(rows) == 1 and rows[0][4] == "RELEASED", (st, rows))
    release_time_ok = psql(
        f"SELECT (release_time IS NOT NULL)::text FROM wm_stock_reservation WHERE source_doc_no='{SO_A}' AND del_flag='0'"
    )
    check("cancel A -> release_time written", release_time_ok == "true", release_time_ok)
    check("stock reserved after cancel A all zero", reserved_now() == (0.0, 0.0, 0.0), reserved_now())

    print("== ③ 跨批次需求：近效期先出，过期/无批次排最后，逐条落记录 ==")
    SO_B = f"P95-SO-B-{SUF}"
    st, hdr, raw = create_so(SO_B, 10)
    so_b = hdr.get("soId")
    st, r = confirm(so_b)
    rows = rsv_rows(SO_B)
    check("confirm B (qty 10) -> 3 reservation rows across batches", st == 200 and len(rows) == 3, (st, rsv_rows(SO_B)))
    check(
        "FIFO by expiry: B1(5) then B2(4) then no-batch/NULL-expiry(1)",
        len(rows) == 3
        and rows[0][0] == B1 and near(rows[0][1], 5) and rows[0][2] == "true"
        and rows[1][0] == B2 and near(rows[1][1], 4) and rows[1][2] == "true"
        and rows[2][0] == "" and near(rows[2][1], 1) and rows[2][2] == "false",
        rows,
    )
    check("stock reserved after confirm B: S1=5, S2=4, S3=1", reserved_now() == (5.0, 4.0, 1.0), reserved_now())

    st, r = call(f"/api/v1/erp/wm/reservations?keyword={SO_B}", token=admin)
    items = ((r.get("data") or {}).get("items")) or []
    total = (r.get("data") or {}).get("total")
    check(
        "reservation API list returns 3 items with batch fields (snake_case)",
        st == 200 and total == 3 and len(items) == 3
        and all(k in items[0] for k in ("batch_id", "batch_code", "expire_date"))
        and any(it.get("batch_code") == B1 for it in items),
        (total, list(items[0].keys()) if items else []),
    )

    st, r = cancel(so_b)
    rows = rsv_rows(SO_B)
    check(
        "cancel B -> all 3 rows RELEASED",
        st == 200 and len(rows) == 3 and all(x[4] == "RELEASED" for x in rows),
        rows,
    )
    check("stock reserved after cancel B all zero", reserved_now() == (0.0, 0.0, 0.0), reserved_now())

    print("== ④ 历史无批次预留释放兼容旧逻辑 ==")
    SO_D = f"P95-SO-D-{SUF}"
    st, hdr, raw = create_so(SO_D, 2)
    so_d = hdr.get("soId")
    next_id = psql("SELECT COALESCE(MAX(reservation_id), 0) + 1 FROM wm_stock_reservation")
    psql(
        f"INSERT INTO wm_stock_reservation (reservation_id, tenant_id, reservation_no, material_id, material_code, material_name, material_spec, "
        f"base_uom_name, warehouse_id, warehouse_code, warehouse_name, quantity, status, source_doc_type, source_doc_no, remark, create_time, update_time, del_flag) "
        f"VALUES ({next_id}, '000000', 'RSVLEG{SUF}', {MID}, 'P95-MAT-{SUF}', 'P95 测试物料', 'SPEC', 'PCS', {WID}, 'P95WH{SUF}', 'P95 测试仓', "
        f"2, 'ACTIVE', 'SALES_ORDER', '{SO_D}', 'LEGACY-NO-BATCH', now(), now(), '0');"
        f"UPDATE wm_material_stock SET reserved_quantity = 2 WHERE stock_id={S3};"
    )
    st, r = confirm(so_d)
    rows = rsv_rows(SO_D)
    check(
        "legacy ACTIVE reservation counts toward idempotency (confirm adds no new row)",
        st == 200 and len(rows) == 1 and rows[0][0] == "" and near(rows[0][1], 2),
        (st, rows),
    )
    check("legacy reserved stock still 2 on S3 before cancel", reserved_now() == (0.0, 0.0, 2.0), reserved_now())
    st, r = cancel(so_d)
    rows = rsv_rows(SO_D)
    check("cancel legacy order -> RELEASED", st == 200 and len(rows) == 1 and rows[0][4] == "RELEASED", (st, rows))
    check("legacy release falls back to warehouse-level release (S3 back to 0)", reserved_now() == (0.0, 0.0, 0.0), reserved_now())

    print("== ⑤ 可用量不足整体回滚 ==")
    SO_E = f"P95-SO-E-{SUF}"
    st, hdr, raw = create_so(SO_E, 100)
    so_e = hdr.get("soId")
    st, r = confirm(so_e)
    cnt = psql(f"SELECT count(*) FROM wm_stock_reservation WHERE source_doc_no='{SO_E}' AND del_flag='0'")
    check("confirm over-available order rejected with stock_not_enough & no reservation", st != 200 and cnt == "0", (st, err(r), cnt))
    check("stock untouched after failed confirm", reserved_now() == (0.0, 0.0, 0.0), reserved_now())
finally:
    if so_ids:
        id_csv = ",".join(str(x) for x in so_ids)
        psql(
            f"DELETE FROM wm_stock_reservation WHERE tenant_id='000000' AND (source_doc_no LIKE 'P95-SO-{SUF}%' OR material_id={MID});"
            f"DELETE FROM so_sales_order_line WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_sales_order_header WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_credit_usage WHERE so_id IN ({id_csv});"
        )
    psql(
        f"DELETE FROM wm_material_stock WHERE stock_id IN ({S1},{S2},{S3});"
        f"DELETE FROM wm_warehouse WHERE warehouse_id={WID};"
        f"DELETE FROM bd_material WHERE material_id={MID};"
    )

left = psql(
    f"SELECT (SELECT count(*) FROM bd_material WHERE material_id={MID}) + "
    f"(SELECT count(*) FROM wm_warehouse WHERE warehouse_id={WID}) + "
    f"(SELECT count(*) FROM wm_material_stock WHERE material_id={MID}) + "
    f"(SELECT count(*) FROM wm_stock_reservation WHERE material_id={MID})"
)
check("phase95 fixture cleanup", left == "0", left)

print(f"\nDay 94 phase95 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)