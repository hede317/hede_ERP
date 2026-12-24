#!/usr/bin/env python3
"""hede_ERP Day 95 深化验证：
预留 FEFO 补强 —— 排除冻结库存行（frozen_flag<>0）与已过期批次（expire_date < now()）；
同效期按生产日期/入库日期早者优先（production_date ASC, recpt_date ASC）。

前置：后端 127.0.0.1:8082（迁移 001~079）。
用法：python3 backend/tools/phase96_test.py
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
MID = 992950000000000 + int(SUF)
WID = 992951000000000 + int(SUF)
S_FRZ = 992952000000000 + int(SUF)
S_EXP = 992953000000000 + int(SUF)
S_A = 992954000000000 + int(SUF)
S_B = 992955000000000 + int(SUF)
S_C = 992956000000000 + int(SUF)
B_A = f"P96A-{SUF}"
B_B = f"P96B-{SUF}"
B_C = f"P96C-{SUF}"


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
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase96-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def near(a, b, eps=0.02):
    try:
        return abs(float(a or 0) - float(b)) < eps
    except Exception:
        return False


def resv(sid):
    return float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={sid}") or 0)


def reserved_now():
    return (resv(S_FRZ), resv(S_EXP), resv(S_A), resv(S_B), resv(S_C))


admin = login("admin")
check("admin login", bool(admin))
so_ids = []

try:
    psql(
        f"INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, del_flag) "
        f"VALUES ({MID}, '000000', 'P96-MAT-{SUF}', 'P96 测试物料', 'SPEC', 51, '3', '0');"
        f"INSERT INTO wm_warehouse (warehouse_id, warehouse_code, warehouse_name, tenant_id, status, del_flag) "
        f"VALUES ({WID}, 'P96WH{SUF}', 'P96 测试仓', '000000', '0', '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, warehouse_id, warehouse_code, warehouse_name, "
        f"stock_quantity, reserved_quantity, frozen_flag, version, tracking_version, del_flag, batch_id, batch_code, expire_date, production_date, recpt_date) VALUES "
        f"({S_FRZ}, '000000', {MID}, 'P96-MAT-{SUF}', 'P96 测试物料', {WID}, 'P96WH{SUF}', 'P96 测试仓', 5, 0, 1, 1, 1, '0', 961, 'P96-FRZ-{SUF}', now() + interval '2 days', now() - interval '30 days', now() - interval '10 days'),"
        f"({S_EXP}, '000000', {MID}, 'P96-MAT-{SUF}', 'P96 测试物料', {WID}, 'P96WH{SUF}', 'P96 测试仓', 5, 0, 0, 1, 1, '0', 962, 'P96-EXP-{SUF}', now() - interval '1 day', now() - interval '60 days', now() - interval '40 days'),"
        f"({S_A}, '000000', {MID}, 'P96-MAT-{SUF}', 'P96 测试物料', {WID}, 'P96WH{SUF}', 'P96 测试仓', 3, 0, 0, 1, 1, '0', 963, '{B_A}', now() + interval '30 days', TIMESTAMPTZ '2026-01-01T00:00:00Z', TIMESTAMPTZ '2026-02-01T00:00:00Z'),"
        f"({S_B}, '000000', {MID}, 'P96-MAT-{SUF}', 'P96 测试物料', {WID}, 'P96WH{SUF}', 'P96 测试仓', 4, 0, 0, 1, 1, '0', 964, '{B_B}', now() + interval '30 days', TIMESTAMPTZ '2026-06-01T00:00:00Z', TIMESTAMPTZ '2026-07-01T00:00:00Z'),"
        f"({S_C}, '000000', {MID}, 'P96-MAT-{SUF}', 'P96 测试物料', {WID}, 'P96WH{SUF}', 'P96 测试仓', 10, 0, 0, 1, 1, '0', 965, '{B_C}', now() + interval '90 days', NULL, NULL);"
    )
    check("fixture 5 stock rows ready (frozen/expired/same-expiry A,B/later C)",
          psql(f"SELECT count(*) FROM wm_material_stock WHERE material_id={MID} AND reserved_quantity=0") == "5")

    def create_so(no, qty):
        body = {
            "soNo": no, "clientId": 2, "clientName": "上海精工自动化设备有限公司",
            "orderDate": TODAY, "currency": "CNY", "exchangeRate": "1", "remark": "Phase96 FEFO 测试",
            "soSalesOrderLineList": [{
                "materialId": MID, "materialCode": f"P96-MAT-{SUF}", "materialName": "P96 测试物料",
                "materialSpec": "SPEC", "orderedQty": str(qty), "unit": "PCS", "unitPrice": "1", "taxRate": "0",
            }],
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
            f"SELECT COALESCE(batch_code,'') || '|' || quantity::text || '|' || status FROM wm_stock_reservation "
            f"WHERE tenant_id='000000' AND source_doc_no='{so_no}' AND del_flag='0' ORDER BY reservation_id"
        )
        return [line.split("|") for line in text.splitlines() if line.strip()]

    print("== ① 冻结/过期行被跳过，同效期取早生产批次 ==")
    SO1 = f"P96-SO-A-{SUF}"
    st, hdr, raw = create_so(SO1, 2)
    so1 = hdr.get("soId")
    st, r = confirm(so1)
    rows = rsv_rows(SO1)
    check("confirm qty 2 -> reservation on B_A only (frozen/expired skipped; B_A has earlier production_date than B_B)",
          st == 200 and len(rows) == 1 and rows[0][0] == B_A and near(rows[0][1], 2), (st, rsv_rows(SO1)))
    check("frozen & expired rows untouched; S_A=2", reserved_now() == (0.0, 0.0, 2.0, 0.0, 0.0), reserved_now())

    print("== ② 跨同效期两批次按生产日期次序扣减 ==")
    SO2 = f"P96-SO-B-{SUF}"
    st, hdr, raw = create_so(SO2, 4)
    so2 = hdr.get("soId")
    st, r = confirm(so2)
    rows = rsv_rows(SO2)
    check("confirm qty 4 -> B_A(1 left) then B_B(3)",
          st == 200 and len(rows) == 2 and rows[0][0] == B_A and near(rows[0][1], 1) and rows[1][0] == B_B and near(rows[1][1], 3),
          (st, rsv_rows(SO2)))
    check("stocks after SO2: S_A=3, S_B=3", reserved_now() == (0.0, 0.0, 3.0, 3.0, 0.0), reserved_now())

    print("== ③ 恰好等于剩余可用量（11）可确认：冻结 5 + 过期 5 不计入可用量 ==")
    SO3 = f"P96-SO-C-{SUF}"
    st, hdr, raw = create_so(SO3, 11)
    so3 = hdr.get("soId")
    st, r = confirm(so3)
    rows = rsv_rows(SO3)
    check("confirm qty 11 (=B_B 1 left + B_C 10; total usable 17) succeeds",
          st == 200 and len(rows) == 2 and rows[0][0] == B_B and near(rows[0][1], 1) and rows[1][0] == B_C and near(rows[1][1], 10),
          (st, rsv_rows(SO3)))
    check("frozen & expired never reserved after full usable consumption",
          reserved_now() == (0.0, 0.0, 3.0, 4.0, 10.0) and psql(f"SELECT count(*) FROM wm_stock_reservation WHERE source_doc_no='{SO3}' AND batch_code IN ('P96-FRZ-{SUF}','P96-EXP-{SUF}')") == "0",
          reserved_now())

    print("== ④ 超过可用量（含冻结/过期库存仍算不够）报错回滚 ==")
    SO4 = f"P96-SO-D-{SUF}"
    st, hdr, raw = create_so(SO4, 18)
    so4 = hdr.get("soId")
    st, r = confirm(so4)
    cnt = psql(f"SELECT count(*) FROM wm_stock_reservation WHERE source_doc_no='{SO4}' AND del_flag='0'")
    check("confirm qty 18 rejected (stock_not_enough) & no reservation", st != 200 and cnt == "0" and bool(err(r)), (st, err(r), cnt))

    print("== ⑤ 全部取消精确回退 ==")
    for so_id in (so1, so2, so3):
        cancel(so_id)
    check("cancel all -> stocks all zero", reserved_now() == (0.0, 0.0, 0.0, 0.0, 0.0), reserved_now())
    check("all reservation rows RELEASED",
          psql(f"SELECT count(*) FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no LIKE 'P96-SO-{SUF}%' AND status<>'RELEASED'") == "0")
finally:
    if so_ids:
        id_csv = ",".join(str(x) for x in so_ids)
        psql(
            f"DELETE FROM wm_stock_reservation WHERE tenant_id='000000' AND (source_doc_no LIKE 'P96-SO-{SUF}%' OR material_id={MID});"
            f"DELETE FROM so_sales_order_line WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_sales_order_header WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_credit_usage WHERE so_id IN ({id_csv});"
        )
    psql(
        f"DELETE FROM wm_material_stock WHERE material_id={MID};"
        f"DELETE FROM wm_warehouse WHERE warehouse_id={WID};"
        f"DELETE FROM bd_material WHERE material_id={MID};"
    )

left = psql(
    f"SELECT (SELECT count(*) FROM bd_material WHERE material_id={MID}) + "
    f"(SELECT count(*) FROM wm_warehouse WHERE warehouse_id={WID}) + "
    f"(SELECT count(*) FROM wm_material_stock WHERE material_id={MID}) + "
    f"(SELECT count(*) FROM wm_stock_reservation WHERE material_id={MID})"
)
check("phase96 fixture cleanup", left == "0", left)

print(f"\nDay 95 phase96 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)