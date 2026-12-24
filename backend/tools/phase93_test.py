#!/usr/bin/env python3
"""hede_ERP Day 92 深化验证：
1) 销售订单确认自动预留库存（同物料多行合并、重复确认幂等、可用量不足整体回滚），取消/关闭释放预留并回退 reserved_quantity；
2) 事件队列独立后台 worker：到期 PENDING 消息被原子领取并消费为 CONSUMED，非法载荷重试耗尽置 FAILED。

前置：后端 127.0.0.1:8082（迁移 001~077）。
用法：python3 backend/tools/phase93_test.py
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
MID = 992930000000000 + int(SUF)
WID = 992931000000000 + int(SUF)
SID = 992932000000000 + int(SUF)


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
            "clientId": "phase93-test",
        },
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def near(a, b, eps=0.02):
    try:
        return abs(float(a or 0) - float(b)) < eps
    except Exception:
        return False


def reserved_qty():
    return float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={SID}") or 0)


admin = login("admin")
check("admin login", bool(admin))

so_ids = []
msg_ids = []

try:
    psql(
        f"INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, del_flag) "
        f"VALUES ({MID}, '000000', 'P93-MAT-{SUF}', 'P93 测试物料', 'SPEC', 51, '3', '0');"
        f"INSERT INTO wm_warehouse (warehouse_id, warehouse_code, warehouse_name, tenant_id, status, del_flag) "
        f"VALUES ({WID}, 'P93WH{SUF}', 'P93 测试仓', '000000', '0', '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, warehouse_id, warehouse_code, warehouse_name, "
        f"stock_quantity, reserved_quantity, frozen_flag, version, tracking_version, del_flag) "
        f"VALUES ({SID}, '000000', {MID}, 'P93-MAT-{SUF}', 'P93 测试物料', {WID}, 'P93WH{SUF}', 'P93 测试仓', 10, 0, 0, 1, 1, '0');"
    )
    check(
        "fixture material/warehouse/stock ready",
        psql(f"SELECT count(*) FROM wm_material_stock WHERE stock_id={SID} AND stock_quantity=10 AND reserved_quantity=0") == "1",
    )

    def create_so(no, qty_list):
        lines = [
            {
                "materialId": MID,
                "materialCode": f"P93-MAT-{SUF}",
                "materialName": "P93 测试物料",
                "materialSpec": "SPEC",
                "orderedQty": q,
                "unit": "PCS",
                "unitPrice": "1",
                "taxRate": "0",
            }
            for q in qty_list
        ]
        body = {
            "soNo": no,
            "clientId": 2,
            "clientName": "上海精工自动化设备有限公司",
            "orderDate": TODAY,
            "currency": "CNY",
            "exchangeRate": "1",
            "remark": "Phase93 预留测试",
            "soSalesOrderLineList": lines,
        }
        st, r = call("/api/v1/erp/so/orderheader", "POST", body, token=admin)
        hdr = (r.get("data") or {}).get("header") or {}
        if hdr.get("soId"):
            so_ids.append(int(hdr["soId"]))
        return st, hdr, r

    print("== ① 销售订单确认自动预留 / 取消 / 关闭释放 ==")
    SO_MERGE = f"P93-SO-A-{SUF}"
    st, hdr, raw = create_so(SO_MERGE, ["3", "2"])
    so_a = hdr.get("soId")
    check("create draft sales order with two lines (same material)", st in (200, 201) and so_a, raw)

    st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_a}", "PUT", {}, token=admin)
    hdr_c = (r.get("data") or {}).get("header") or {}
    check("confirm order -> CONFIRMED", st == 200 and hdr_c.get("orderStatus") == "CONFIRMED", (st, r))

    res_row = psql(
        f"SELECT reservation_no || '|' || status || '|' || quantity::text || '|' || material_id || '|' || warehouse_id "
        f"FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no='{SO_MERGE}' AND del_flag='0'"
    )
    parts = res_row.split("|") if res_row else []
    check(
        "active reservation created (2 lines merged -> qty 5, auto reservation_no)",
        len(parts) >= 5
        and parts[0].startswith("RSV")
        and parts[1] == "ACTIVE"
        and near(parts[2], 5)
        and parts[3] == str(MID)
        and parts[4] == str(WID),
        res_row,
    )
    r_after_confirm = reserved_qty()
    check("stock reserved_quantity locked +5", near(r_after_confirm, 5), r_after_confirm)

    st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_a}", "PUT", {}, token=admin)
    active_cnt = int(
        psql(
            f"SELECT count(*) FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no='{SO_MERGE}' AND status='ACTIVE' AND del_flag='0'"
        )
        or 0
    )
    r_after_repeat = reserved_qty()
    check(
        "repeat confirm rejected & reservation idempotent (no duplicate reserve)",
        st == 400 and active_cnt == 1 and near(r_after_repeat, 5),
        (st, active_cnt, r_after_repeat, err(r)),
    )

    st, r = call(f"/api/v1/erp/so/orderheader/cancel/{so_a}", "PUT", {}, token=admin)
    hdr_x = (r.get("data") or {}).get("header") or {}
    rel_state = psql(
        f"SELECT status || '|' || (release_time IS NOT NULL)::text FROM wm_stock_reservation "
        f"WHERE tenant_id='000000' AND source_doc_no='{SO_MERGE}'"
    )
    r_after_cancel = reserved_qty()
    check(
        "cancel releases reservation (RELEASED + release_time) and restores stock",
        st == 200
        and hdr_x.get("orderStatus") == "CANCELLED"
        and rel_state == "RELEASED|true"
        and near(r_after_cancel, 0),
        (st, hdr_x.get("orderStatus"), rel_state, r_after_cancel),
    )

    SO_SHORT = f"P93-SO-B-{SUF}"
    st, hdr_b, raw_b = create_so(SO_SHORT, ["20"])
    so_b = hdr_b.get("soId")
    check("create draft sales order exceeding stock", st in (200, 201) and so_b, raw_b)
    st_z, r_z = call(f"/api/v1/erp/so/orderheader/confirm/{so_b}?lang=zh", "PUT", {}, token=admin)
    st_e, r_e = call(f"/api/v1/erp/so/orderheader/confirm/{so_b}?lang=en", "PUT", {}, token=admin)
    check("insufficient stock confirm -> 400 localized zh", st_z == 400 and "库存可用量不足" in err(r_z), (st_z, err(r_z)))
    check("insufficient stock confirm -> 400 localized en", st_e == 400 and "Insufficient available stock" in err(r_e), (st_e, err(r_e)))
    status_b = psql(f"SELECT order_status FROM so_sales_order_header WHERE so_id={so_b}")
    res_b = psql(f"SELECT count(*) FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no='{SO_SHORT}'")
    act_b = psql(f"SELECT count(*) FROM wm_stock_reservation WHERE tenant_id='000000' AND material_id={MID} AND status='ACTIVE'")
    r_short = reserved_qty()
    check(
        "insufficient confirm rolls back: order DRAFT, no reservation, stock unchanged",
        status_b == "DRAFT" and res_b == "0" and act_b == "0" and near(r_short, 0),
        (status_b, res_b, act_b, r_short),
    )

    SO_CLOSE = f"P93-SO-C-{SUF}"
    st, hdr_c, raw_c = create_so(SO_CLOSE, ["2"])
    so_c = hdr_c.get("soId")
    st_cf, r_cf = call(f"/api/v1/erp/so/orderheader/confirm/{so_c}", "PUT", {}, token=admin)
    r_close_reserved = reserved_qty()
    st_cl, r_cl = call(f"/api/v1/erp/so/orderheader/close/{so_c}", "PUT", {}, token=admin)
    hdr_cl = (r_cl.get("data") or {}).get("header") or {}
    rel_cl = psql(
        f"SELECT status || '|' || (release_time IS NOT NULL)::text FROM wm_stock_reservation "
        f"WHERE tenant_id='000000' AND source_doc_no='{SO_CLOSE}'"
    )
    r_closed = reserved_qty()
    check(
        "close order releases reservation and restores stock",
        st_cf == 200
        and near(r_close_reserved, 2)
        and st_cl == 200
        and hdr_cl.get("orderStatus") == "CLOSED"
        and rel_cl == "RELEASED|true"
        and near(r_closed, 0),
        (st_cf, r_close_reserved, st_cl, hdr_cl.get("orderStatus"), rel_cl, r_closed),
    )

    print("== ② 事件队列独立后台 worker ==")
    ok_payload = json.dumps({"phase": 93, "kind": "ok"})
    ok_id = psql(
        f"INSERT INTO ext_event_message (message_id, tenant_id, topic, tag, payload, status, retry_count, max_retry, consumer_group, available_time, create_time, update_time) "
        f"VALUES ((SELECT COALESCE(MAX(message_id), 0) + 1 FROM ext_event_message), '000000', 'P93-EVT-OK-{SUF}', 'ok', '{ok_payload}', "
        f"'PENDING', 0, 3, 'p93-worker', now(), now(), now()) RETURNING message_id"
    )
    if ok_id:
        msg_ids.append(int(ok_id))
    fail_id = psql(
        f"INSERT INTO ext_event_message (message_id, tenant_id, topic, tag, payload, status, retry_count, max_retry, consumer_group, available_time, create_time, update_time) "
        f"VALUES ((SELECT COALESCE(MAX(message_id), 0) + 1 FROM ext_event_message), '000000', 'P93-EVT-FAIL-{SUF}', 'bad', 'P93-NOT-JSON', "
        f"'PENDING', 0, 1, 'p93-worker', now(), now(), now()) RETURNING message_id"
    )
    if fail_id:
        msg_ids.append(int(fail_id))
    future_id = psql(
        f"INSERT INTO ext_event_message (message_id, tenant_id, topic, tag, payload, status, retry_count, max_retry, consumer_group, available_time, create_time, update_time) "
        f"VALUES ((SELECT COALESCE(MAX(message_id), 0) + 1 FROM ext_event_message), '000000', 'P93-EVT-FUTURE-{SUF}', 'future', '{ok_payload}', "
        f"'PENDING', 0, 3, 'p93-worker', now() + interval '1 hour', now(), now()) RETURNING message_id"
    )
    if future_id:
        msg_ids.append(int(future_id))
    check("event worker fixtures inserted", bool(ok_id and fail_id and future_id), (ok_id, fail_id, future_id))

    ok_state = ""
    fail_state = ""
    deadline = time.time() + 30
    while time.time() < deadline:
        ok_state = psql(
            f"SELECT status || '|' || (consumed_at IS NOT NULL)::text FROM ext_event_message WHERE message_id={int(ok_id or 0)}"
        )
        fail_state = psql(
            f"SELECT status || '|' || retry_count::text FROM ext_event_message WHERE message_id={int(fail_id or 0)}"
        )
        if ok_state == "CONSUMED|true" and fail_state.startswith("FAILED"):
            break
        time.sleep(0.5)
    future_state = psql(f"SELECT status FROM ext_event_message WHERE message_id={int(future_id or 0)}")
    check("worker consumes due PENDING message -> CONSUMED + consumed_at", ok_state == "CONSUMED|true", ok_state)
    check("worker retries exhausted invalid payload -> FAILED (retry_count 1)", fail_state == "FAILED|1", fail_state)
    check("future available_time message stays PENDING", future_state == "PENDING", future_state)
finally:
    if so_ids:
        id_csv = ",".join(str(x) for x in so_ids)
        psql(
            f"DELETE FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no LIKE 'P93-SO-{SUF}%';"
            f"DELETE FROM so_sales_order_line WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_sales_order_header WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_credit_usage WHERE so_id IN ({id_csv});"
        )
    psql(
        f"DELETE FROM wm_stock_reservation WHERE tenant_id='000000' AND material_id={MID};"
        f"DELETE FROM wm_material_stock WHERE stock_id={SID};"
        f"DELETE FROM wm_warehouse WHERE warehouse_id={WID};"
        f"DELETE FROM bd_material WHERE material_id={MID};"
    )
    if msg_ids:
        mid_csv = ",".join(str(x) for x in msg_ids)
        psql(f"DELETE FROM ext_event_message WHERE message_id IN ({mid_csv});")

left = psql(
    f"SELECT (SELECT count(*) FROM bd_material WHERE material_id={MID}) + "
    f"(SELECT count(*) FROM wm_warehouse WHERE warehouse_id={WID}) + "
    f"(SELECT count(*) FROM wm_material_stock WHERE stock_id={SID}) + "
    f"(SELECT count(*) FROM wm_stock_reservation WHERE material_id={MID})"
)
check("phase93 fixture cleanup", left == "0", left)

print(f"\nDay 92 phase93 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
