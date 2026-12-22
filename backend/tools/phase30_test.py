#!/usr/bin/env python3
"""hede_ERP Day 23 / Batch B-9：认证到货 / 收货四件套 + 只读工作台（5 Controller / 17 接口）。
覆盖：
- WmCertifiedArrivalNoticeController 3：create（永久命令 + 请求哈希 + 重放 + 冲突）/submit /synchronize（实流程状态）；
- WmCertifiedReceiptDraftController 3：draft（订单版本、仓储父链、通知绑定、余额守卫、重放）/submit /shelf-data（批次与明细）；
- WmCertifiedReceiptPostingController 2：shelf / execute（原生库存流水 + 采购回写 + 永久过账指纹 + 重放）；
- WmCertifiedReceiptRecoveryController 1：recovery（消费事件）；
- WmCertifiedWarehouseReadController 8：两个域的 workflow-context / purchase-orders / order / document workflow-detail。
- 权限 403（buyer）/租户隔离（t2admin）。

前置：后端 127.0.0.1:8082（迁移 001~030）。
用法：python3 backend/tools/phase30_test.py
"""
import json
import random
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
TODAY = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y-%m-%d")

FIXTURE_SEED = random.randint(40_000_000_000_000, 99_999_999_999_999)
M = str(FIXTURE_SEED + 1)
ORDER = str(FIXTURE_SEED + 2)
LINE = str(FIXTURE_SEED + 3)
WF_INST = str(FIXTURE_SEED + 4)
WF_BIZ = str(FIXTURE_SEED + 5)
ARR_REQ = f"CERT-ARR-{SUF}"
REC_REQ = f"CERT-REC-{SUF}"

FIELDS = (
    "wm_certified_arrival_command", "wm_certified_receive_command",
    "wm_certified_receipt_posting", "wm_material_receive_detail",
    "wm_material_receive_line", "wm_material_receive",
    "wm_arrival_notice_line", "wm_arrival_notice",
)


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


def cleanup(wh_id, area_id, loc_id, receive_ids=()):
    rids = ",".join(str(x) for x in receive_ids if x) or "0"
    # 清理可能由其他测试遗留的孤儿过账记录（收货头已删除）
    psql("DELETE FROM wm_certified_receipt_posting WHERE tenant_id='000000' AND receive_id NOT IN (SELECT receive_id FROM wm_material_receive);")
    psql(
        f"DELETE FROM wm_certified_receipt_posting WHERE tenant_id='000000' AND receive_id IN ({rids});"
        "DELETE FROM wf_my_business WHERE tenant_id='000000' AND (data_id IN ('" + str(ORDER) + "') "
        "OR data_id IN (SELECT notice_id::text FROM wm_arrival_notice WHERE purchase_order_id=" + str(ORDER) + "));"
        f"DELETE FROM wf_bpmn_instance WHERE tenant_id='000000' AND instance_id={WF_INST};"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND material_id={M};"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND material_id={M};"
        f"DELETE FROM wm_batch WHERE tenant_id='000000' AND material_id={M};"
        f"DELETE FROM wm_material_receive_detail WHERE tenant_id='000000' AND receive_id IN (SELECT receive_id FROM wm_material_receive WHERE pur_id={ORDER});"
        f"DELETE FROM wm_material_receive_line WHERE tenant_id='000000' AND receive_id IN (SELECT receive_id FROM wm_material_receive WHERE pur_id={ORDER});"
        f"DELETE FROM wm_material_receive WHERE tenant_id='000000' AND pur_id={ORDER};"
        f"DELETE FROM wm_purchase_receive_writeback WHERE tenant_id='000000' AND (order_id={ORDER} OR receive_id NOT IN (SELECT receive_id FROM wm_material_receive));"
        f"DELETE FROM wm_certified_receipt_posting WHERE tenant_id='000000' AND receive_id IN (SELECT receive_id FROM wm_material_receive WHERE pur_id={ORDER});"
        f"DELETE FROM wm_certified_receive_command WHERE tenant_id='000000' AND order_id={ORDER};"
        f"DELETE FROM wm_material_receive_detail WHERE tenant_id='000000' AND receive_id IN (SELECT receive_id FROM wm_material_receive WHERE pur_id={ORDER});"
        f"DELETE FROM wm_certified_arrival_command WHERE tenant_id='000000' AND order_id={ORDER};"
        f"DELETE FROM wm_arrival_notice_line WHERE tenant_id='000000' AND notice_id IN (SELECT notice_id FROM wm_arrival_notice WHERE purchase_order_id={ORDER});"
        f"DELETE FROM wm_arrival_notice WHERE tenant_id='000000' AND purchase_order_id={ORDER};"
        f"DELETE FROM pu_purchase_order_line WHERE tenant_id='000000' AND order_id={ORDER};"
        f"DELETE FROM pu_purchase_order WHERE tenant_id='000000' AND order_id={ORDER};"
        f"DELETE FROM bd_material WHERE tenant_id='000000' AND material_id={M};"
        f"DELETE FROM wm_storage_location WHERE tenant_id='000000' AND location_id={loc_id};"
        f"DELETE FROM wm_storage_area WHERE tenant_id='000000' AND area_id={area_id};"
        f"DELETE FROM wm_warehouse WHERE tenant_id='000000' AND warehouse_id={wh_id};"
    )


def main():
    admin = login("admin")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, buyer, t2admin]))
    cleanup("0", "0", "0")

    print("== ① 夹具：认证采购订单 + 仓储父链 ==")
    wh = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T30认证仓-" + SUF}, admin)[1].get("data") or {}
    wh_id = str(wh.get("warehouse_id") or "")
    area = call("/api/v1/erp/wm/storagearea", "POST", {
        "warehouseId": wh_id, "areaName": "T30A区-" + SUF, "locationFlag": 1, "enableFlag": 1}, admin)[1].get("data") or {}
    area_id = str(area.get("area_id") or "")
    loc = call("/api/v1/erp/wm/storagelocation", "POST", {
        "areaId": area_id, "locationName": "T30L1", "enableFlag": 1}, admin)[1].get("data") or {}
    loc_id = str(loc.get("location_id") or "")
    check("fixture warehouse/area/location", bool(wh_id and area_id and loc_id), (wh_id, area_id, loc_id))
    psql(
        "INSERT INTO bd_material (material_id, material_code, material_name, material_spec, category_id, material_type, "
        "tracking_version, tracking_stage, base_uom_id, status, is_serial_manage, is_batch_manage, inspection_required, "
        "standard_cost, tenant_id, create_time, del_flag) VALUES "
        f"({M}, 'T30MAT-{SUF}', 'T30认证收货件', 'T30-M', 1, 2, 1, 'AUDIT', 26, 1, 0, 0, 0, 5, '000000', now(), '0');"
        "INSERT INTO pu_purchase_order (order_id, order_no, vendor_id, vendor_code, vendor_name, order_date, currency, "
        "exchange_rate, total_amount, status, certified_version, source_type, tenant_id, del_flag, create_time) VALUES "
        f"({ORDER}, 'PO-T30-{SUF}', 1, 'V1', 'T30认证供应商', now(), 'CNY', 1, 25, 'APPROVED', 1, 'PURCHASE', '000000', '0', now());"
        "INSERT INTO pu_purchase_order_line (line_id, order_id, material_id, material_code, material_name, material_spec, "
        "unit, order_quantity, received_quantity, returned_quantity, unit_price, tenant_id, del_flag, create_time) VALUES "
        f"({LINE}, {ORDER}, {M}, 'T30MAT-{SUF}', 'T30认证收货件', 'T30-M', '件', 5, 0, 0, 5, '000000', '0', now());"
    )
    check("fixture certified order/line", psql(f"SELECT COUNT(*) FROM pu_purchase_order_line WHERE line_id={LINE}") == "1")
    receive_id = ""

    try:
        print("== ② 只读工作台（8 接口） ==")
        for domain in ("arrivalnotice", "receive"):
            st, r = call(f"/erp/wm/{domain}/certified/workflow-context", token=admin)
            d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
            check(f"{domain} workflow-context", st == 200 and d.get("domain") == domain and d.get("create_allowed") is True, (st, msg_of(r)))
            st, r = call(f"/erp/wm/{domain}/certified/purchase-orders?keyword=T30", token=admin)
            rows = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or []
            check(f"{domain} purchase-orders", st == 200 and any(str(x.get("order_id")) == ORDER for x in rows), (st, rows))
            st, r = call(f"/erp/wm/{domain}/certified/order/{ORDER}/workflow-detail", token=admin)
            d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
            check(f"{domain} order workflow-detail", st == 200 and d.get("protection") == "CERTIFIED", (st, msg_of(r)))

        print("== ③ 认证到货通知（3 接口） ==")
        arrival = {
            "requestKey": ARR_REQ, "orderId": int(ORDER), "expectedOrderVersion": 1,
            "purchaseLineId": int(LINE), "quantity": 3, "noticeName": "T30认证到货",
            "arrivalDate": TODAY, "remark": "phase30 fixture",
        }
        st, r = call("/erp/wm/arrivalnotice/certified", "POST", arrival, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        notice_id, notice_line = str(d.get("notice_id") or ""), str(d.get("notice_line_id") or "")
        check("arrival create", st == 200 and d.get("replayed") is False and d.get("status") == "DRAFT" and notice_id.isdigit(), (st, msg_of(r)))
        st, r = call("/erp/wm/arrivalnotice/certified", "POST", arrival, admin)
        d2 = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("arrival replay by request key", st == 200 and d2.get("replayed") is True and str(d2.get("notice_id")) == notice_id, (st, msg_of(r)))
        conflict = dict(arrival, quantity=4)
        st, r = call("/erp/wm/arrivalnotice/certified", "POST", conflict, admin)
        check("arrival request key conflict rejected", st >= 400, (st, msg_of(r)))
        overflow = dict(arrival, requestKey=ARR_REQ + "-OVER", quantity=99)
        st, r = call("/erp/wm/arrivalnotice/certified", "POST", overflow, admin)
        check("arrival over order balance rejected", st >= 400, (st, msg_of(r)))

        st, r = call(f"/erp/wm/arrivalnotice/certified/{notice_id}/submit?selectFlowId=1", "POST", {}, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("arrival submit starts workflow", st == 200 and d.get("status") == "APPROVING", (st, msg_of(r)))
        psql(f"DELETE FROM wf_my_business WHERE tenant_id='000000' AND data_id='{notice_id}';")
        psql(
            "INSERT INTO wf_bpmn_instance (instance_id, tenant_id, def_id, def_key, business_key, current_node_id, status, starter_id, create_time, end_time) VALUES "
            f"({WF_INST}, '000000', 1, 'wmCertifiedArrivalNoticeService', '{notice_id}', 'END', 'COMPLETED', 1, now(), now());"
            "INSERT INTO wf_my_business (id, create_by, create_time, data_id, process_definition_key, process_instance_id, "
            "service_impl_name, proposer, act_status, tenant_id) VALUES "
            f"({WF_BIZ}, '1', now(), '{notice_id}', 'wmCertifiedArrivalNoticeService', '{notice_id}', "
            "'wmCertifiedArrivalNoticeService', 'admin', 'pass', '000000');"
        )
        st, r = call(f"/erp/wm/arrivalnotice/certified/{notice_id}/synchronize", "POST", {}, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("arrival synchronize from real instance", st == 200 and d.get("status") == "APPROVED", (st, msg_of(r)))
        check("arrival status persisted", psql(f"SELECT status FROM wm_arrival_notice WHERE notice_id={notice_id}") == "APPROVED")
        st, r = call(f"/erp/wm/arrivalnotice/certified/{notice_id}/workflow-detail", token=admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("arrival document workflow-detail", st == 200 and d.get("source_complete") is True, (st, msg_of(r)))

        print("== ④ 认证收货草稿 / 上架 / 过账 / 恢复（6 接口） ==")
        receive = {
            "requestKey": REC_REQ, "orderId": int(ORDER), "expectedOrderVersion": 1,
            "purchaseLineId": int(LINE), "quantity": 2,
            "warehouseId": int(wh_id), "areaId": int(area_id), "locationId": int(loc_id),
            "actualArrivalDate": TODAY, "remark": "phase30 receive",
            "noticeId": int(notice_id), "noticeLineId": int(notice_line),
        }
        st, r = call("/erp/wm/receive/certified/draft", "POST", receive, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        receive_id, line_id = str(d.get("receive_id") or ""), str(d.get("line_id") or "")
        check("receive draft create", st == 200 and d.get("replayed") is False and d.get("status") == "DRAFT_CREATED", (st, msg_of(r)))
        st, r = call("/erp/wm/receive/certified/draft", "POST", receive, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("receive draft replay", st == 200 and d.get("replayed") is True, (st, msg_of(r)))
        bad = dict(receive, requestKey=REC_REQ + "-BAD", noticeId=int(notice_id), noticeLineId=999999)
        st, r = call("/erp/wm/receive/certified/draft", "POST", bad, admin)
        check("receive notice binding mismatch rejected", st >= 400, (st, msg_of(r)))

        st, r = call(f"/erp/wm/receive/certified/{receive_id}/submit?selectFlowId=1", "POST", {}, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("receive submit", st == 200 and d.get("status") == "APPROVED", (st, msg_of(r)))
        st, r = call(f"/erp/wm/receive/certified/{receive_id}/shelf-data", "POST", {
            "lineId": int(line_id), "expiryDate": "2027-12-31", "productionDate": "2026-12-01",
            "vendorBatchCode": "T30B-" + SUF,
        }, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("receive shelf-data creates batch/detail", st == 200 and d.get("batch_id") and d.get("expiry_date") == "2027-12-31", (st, msg_of(r)))
        st, r = call(f"/erp/wm/receive/certified/shelf/{receive_id}", "POST", {}, admin)
        check("receive shelf", st == 200 and psql(f"SELECT status FROM wm_material_receive WHERE receive_id={receive_id}") == "SHELVED", (st, msg_of(r)))
        st, r = call(f"/erp/wm/receive/certified/execute/{receive_id}", "POST", {}, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("receive execute posts stock", st == 200 and d.get("replay") is False and len(str(d.get("source_fingerprint") or "")) == 64, (st, msg_of(r)))
        check("stock tx written", psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND material_id={M}") == "1")
        check("purchase line written back", psql(f"SELECT received_quantity::text FROM pu_purchase_order_line WHERE line_id={LINE}").startswith("2"), psql(f"SELECT COALESCE(received_quantity::text,'NULL')||'|'||receive_status FROM pu_purchase_order_line WHERE line_id={LINE}"))
        st, r = call(f"/erp/wm/receive/certified/execute/{receive_id}", "POST", {}, admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("receive execute replay", st == 200 and d.get("replay") is True, (st, msg_of(r)))
        st, r = call(f"/erp/wm/receive/certified/recovery/{receive_id}", token=admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("receive recovery", st == 200 and d.get("consumption_state") == "CONSUMED" and len(d.get("consumption_events") or []) == 1, (st, msg_of(r)))
        st, r = call(f"/erp/wm/receive/certified/{receive_id}/workflow-detail", token=admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("receive document workflow-detail", st == 200 and d.get("source_complete") is True, (st, msg_of(r)))

        print("== ⑤ 权限 / 租户隔离 / 多语言 ==")
        st, r = call("/erp/wm/arrivalnotice/certified", "POST", arrival, buyer)
        check("buyer denied arrival create", st == 403, st)
        st, r = call(f"/erp/wm/receive/certified/{receive_id}/workflow-detail", token=buyer)
        check("buyer denied certified read", st == 403, st)
        st, r = call("/erp/wm/receive/certified/workflow-context", token=t2admin)
        d = ((r.get("data") or {}).get("data") if isinstance(r.get("data"), dict) else None) or {}
        check("t2admin confined to own tenant context", st == 200 and d.get("tenant_id") == "100001", (st, d))
        st, r = call("/erp/wm/receive/certified/workflow-context", token=admin, lang="en")
        check("i18n en certified context", st == 200 and msg_of(r) == "", (st, msg_of(r)))
    finally:
        cleanup(wh_id, area_id, loc_id, [receive_id] if receive_id else [])

    print(f"\nRESULT: PASS={P} FAIL={F}")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
