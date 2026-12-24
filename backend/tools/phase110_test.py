#!/usr/bin/env python3
"""hede_ERP Day 109 验证：销售出库过账核销预留（phase110）
- 迁移 086：wm_stock_reservation 新增 consumed_quantity / consumed_time / consumed_by_doc_type/id/no；
- 销售订单确认 + 自动预留生成 ACTIVE 预留；
- 销售出库过账（/wm/salesIssue/complete/{id}）按已消耗的库存预留量核销对应 SO 预留：
  部分核销扣减 quantity 并累计 consumed_quantity（保持 ACTIVE）；全额核销置 CONSUMED 并记录 consumed_* 审计字段；
  返回 detail 附加 reservationWriteoff 汇总；重复过账仍拒绝；不重复回退库存占用；
- 核销完成后再次调用 /wm/reservations/expire 不会误释放已 CONSUMED / 部分核销剩余量；
- 仅核销当前 SO 的预留，不影响 MANUAL 预留。

用法：python3 backend/tools/phase110_test.py
"""
import json, os, shutil, subprocess, urllib.error, urllib.request
from datetime import date

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = F = 0
MATERIAL_ID = 3
WAREHOUSE_ID = 1
STOCK_ID = 99411001
SUF = "11001"
SO1_NO, SO2_NO = f"T110SO1{SUF}", f"T110SO2{SUF}"


def psql(sql):
    b = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    p = subprocess.run([b, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if p.returncode != 0:
        print("  PSQL_ERR", p.stderr.strip()[:300])
    return p.stdout.strip()


def call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, json.loads(r.read().decode("utf-8", "replace"))
    except urllib.error.HTTPError as e:
        try:
            return e.code, json.loads(e.read().decode("utf-8", "replace"))
        except Exception:
            return e.code, {"error": str(e.reason)}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1; print("  PASS ", name)
    else:
        F += 1; print("  FAIL ", name, str(detail)[:600])


def login():
    _, c = call("/auth/code?lang=zh-CN")
    _, r = call("/auth/login?lang=zh-CN", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123",
        "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"], "clientId": "phase110-test"})
    return ((r or {}).get("data") or {}).get("access_token")


def err_of(r):
    return str((r or {}).get("error") or (r or {}).get("message") or (r or {}).get("msg") or "")


def stock_state():
    v = psql(f"SELECT stock_quantity::text||'|'||reserved_quantity::text FROM wm_material_stock WHERE stock_id={STOCK_ID}")
    return tuple(round(float(x), 4) for x in v.split("|")) if v else ()


def res_row(rid):
    cols = psql(f"SELECT status||'|'||quantity::text||'|'||COALESCE(consumed_quantity,0)::text||'|'||"
                f"COALESCE(consumed_by_doc_type,'')||'|'||COALESCE(consumed_by_doc_id::text,'')||'|'||"
                f"COALESCE(consumed_by_doc_no,'')||'|'||(consumed_time IS NOT NULL) FROM wm_stock_reservation WHERE reservation_id={rid}")
    return cols.split("|") if cols else []


def create_so(no, qty):
    body = {"soNo": no, "clientId": 1, "clientName": "北京北方机械制造有限公司", "orderDate": date.today().isoformat() + "T00:00:00Z",
            "currency": "CNY", "exchangeRate": "1",
            "soSalesOrderLineList": [{"materialId": MATERIAL_ID, "materialCode": "IF20260914003",
                                      "materialName": "压缩弹簧组", "orderedQty": str(qty), "unitPrice": "10", "taxRate": "0"}]}
    st, r = call("/api/v1/erp/so/orderheader", "POST", body, token=admin)
    h = (r.get("data") or {}).get("header") or {}
    lines = (r.get("data") or {}).get("lines") or (r.get("data") or {}).get("soSalesOrderLineList") or []
    return st, r, h.get("soId") or h.get("so_id"), (lines[0].get("lineId") or lines[0].get("line_id")) if lines else None


def make_issue(so_id, line_id, qty):
    st, r = call("/api/v1/erp/wm/salesIssue", "POST", {"soId": int(so_id), "clientId": 1, "warehouseId": WAREHOUSE_ID,
        "issueDate": date.today().isoformat(), "remark": "phase110",
        "lines": [{"materialId": MATERIAL_ID, "sourceDocLineId": int(line_id), "quantityIssue": qty, "unitPrice": "10"}]}, token=admin)
    d = r.get("data") or {}
    iid = d.get("issue_id") or d.get("issueId")
    if st != 200 or not iid:
        return st, r, None, None
    st2, r2 = call(f"/api/v1/erp/wm/salesIssue/{iid}/submit", "POST", {"selectFlowId": 5}, token=admin)
    st3, r3 = call(f"/api/v1/erp/wm/salesIssue/confirm/{iid}", "PUT", token=admin)
    stp, rp = call(f"/api/v1/erp/wm/salesIssue/{iid}/oqc", "POST", token=admin)
    if stp == 200:
        psql(f"UPDATE wm_sales_issue_oqc SET inspect_result='QUALIFIED', oqc_id=990110, oqc_code='OQC-P110', inspect_time=now(), update_time=now() "
             f"WHERE tenant_id='000000' AND issue_id={iid} AND inspect_result IS DISTINCT FROM 'QUALIFIED'")
    st4, r4 = call(f"/api/v1/erp/wm/salesIssue/complete/{iid}", "PUT", token=admin)
    return st4, r4, iid, d.get("issue_code") or d.get("issueCode")


def cleanup():
    like = f"T110%{SUF}"
    psql(f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND material_stock_id={STOCK_ID} AND source_doc_id IN (SELECT issue_id FROM wm_sales_issue WHERE tenant_id='000000' AND so_no LIKE '{like}');"
         f"DELETE FROM wm_stock_reservation WHERE tenant_id='000000' AND (source_doc_no LIKE '{like}' OR remark LIKE 'phase110%' OR material_id={MATERIAL_ID} AND warehouse_id={WAREHOUSE_ID} AND source_doc_type='MANUAL');"
         f"DELETE FROM wm_sales_issue_line WHERE tenant_id='000000' AND (issue_id IN (SELECT issue_id FROM wm_sales_issue WHERE tenant_id='000000' AND so_no LIKE '{like}') OR NOT EXISTS (SELECT 1 FROM wm_sales_issue i WHERE i.issue_id=wm_sales_issue_line.issue_id));"
         f"DELETE FROM wm_sales_issue_oqc WHERE tenant_id='000000' AND (issue_id IN (SELECT issue_id FROM wm_sales_issue WHERE tenant_id='000000' AND so_no LIKE '{like}') OR NOT EXISTS (SELECT 1 FROM wm_sales_issue i WHERE i.issue_id=wm_sales_issue_oqc.issue_id));"
         f"DELETE FROM wm_sales_issue WHERE tenant_id='000000' AND so_no LIKE '{like}';"
         f"DELETE FROM so_credit_usage WHERE tenant_id='000000' AND so_id IN (SELECT so_id FROM so_sales_order_header WHERE tenant_id='000000' AND so_no LIKE '{like}');"
         f"DELETE FROM so_sales_order_line WHERE tenant_id='000000' AND so_id IN (SELECT so_id FROM so_sales_order_header WHERE tenant_id='000000' AND so_no LIKE '{like}');"
         f"DELETE FROM so_sales_order_header WHERE tenant_id='000000' AND so_no LIKE '{like}';"
         f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND stock_id={STOCK_ID};")


admin = login()
check("admin login", bool(admin), admin)

# 迁移列与夹具
cols = psql("SELECT string_agg(column_name, ',' ORDER BY column_name) FROM information_schema.columns WHERE table_name='wm_stock_reservation' AND column_name IN ('consumed_quantity','consumed_time','consumed_by_doc_type','consumed_by_doc_id','consumed_by_doc_no')")
check("migration 086 adds consumed_* audit columns", cols == "consumed_by_doc_id,consumed_by_doc_no,consumed_by_doc_type,consumed_quantity,consumed_time", cols)
cleanup()
psql(f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, warehouse_id, warehouse_code, warehouse_name, stock_quantity, reserved_quantity, frozen_flag, create_time, update_time, del_flag) VALUES ({STOCK_ID}, '000000', {MATERIAL_ID}, 'IF20260914003', 'phase110-fixture', 'fixture', {WAREHOUSE_ID}, 'WH001', '原料仓库', 100, 0, 0, now(), now(), '0')")
check("fixture stock inserted", stock_state() == (100.0, 0.0), stock_state())

# 场景一：SO1 20，自动预留 20，分两次出库 8 + 12（部分核销 → 全额核销）
st, r, so1_id, so1_line = create_so(SO1_NO, 20)
check("create SO1", st in (200, 201) and bool(so1_id) and bool(so1_line), (st, r))
if so1_id:
    st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so1_id}", "PUT", {}, token=admin)
else:
    st, r = 0, None
check("confirm SO1 -> CONFIRMED with auto reservation", st == 200 and ((r.get("data") or {}).get("header") or {}).get("orderStatus") == "CONFIRMED", (st, r))
rid1 = psql(f"SELECT reservation_id FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no='{SO1_NO}' AND status='ACTIVE' AND del_flag='0' ORDER BY reservation_id DESC LIMIT 1")
check("SO1 confirm auto-reserved 20 ACTIVE", bool(rid1) and res_row(rid1)[:3] == ["ACTIVE", "20.000000", "0.000000"], (rid1, res_row(rid1)))
check("stock reserved=20 after confirm", stock_state() == (100.0, 20.0), stock_state())

st, r4, iid1, code1 = make_issue(so1_id, so1_line, 8)
d = r4.get("data") or {}
wo = d.get("reservationWriteoff") or {}
rec = (wo.get("records") or [{}])[0]
check("issue1 complete 8 with partial writeoff",
      st == 200 and d.get("status") == "COMPLETED" and wo.get("consumedCount") == 1 and wo.get("consumedQuantity") == "8.000000"
      and str(rec.get("reservationId")) == str(rid1) and rec.get("quantityBefore") == "20.000000" and rec.get("consumedQuantity") == "8.000000"
      and rec.get("remainingQuantity") == "12.000000" and rec.get("status") == "ACTIVE" and rec.get("issueId") == iid1 and rec.get("issueCode") == code1,
      (st, err_of(r4), wo, d.get("status")))
rr = res_row(rid1)
check("issue1 reservation partially consumed ACTIVE qty 12 consumed 8 audit",
      rr[:3] == ["ACTIVE", "12.000000", "8.000000"] and rr[3] == "WM_SALES_ISSUE" and rr[4] == str(iid1) and rr[5] == str(code1) and rr[6] == "true", rr)
stk = stock_state()
check("stock after issue1: qty 92 reserved 12", stk == (92.0, 12.0), stk)
txs = psql(f"SELECT string_agg(tx_type||':'||tx_quantity::text, ',' ORDER BY tx_id) FROM wm_material_stock_tx WHERE tenant_id='000000' AND material_stock_id={STOCK_ID} AND ((source_doc_type='WM_SALES_ISSUE' AND source_doc_id={iid1}) OR (source_doc_type='SALES_ORDER' AND source_doc_id={so1_id}))")
check("issue1 writes SALES_OUT:8 and CONSUME_RESERVE:8", "SALES_OUT:8" in txs and "CONSUME_RESERVE:8" in txs, txs)
st, r = call(f"/api/v1/erp/wm/salesIssue/complete/{iid1}", "PUT", token=admin)
check("issue1 complete twice rejected (no double writeoff)", st == 400 and res_row(rid1)[1:3] == ["12.000000", "8.000000"], (st, res_row(rid1)))
st, r = call(f"/api/v1/erp/wm/reservations?keyword={SO1_NO}&pageSize=50", token=admin)
items = (r.get("data") or {}).get("items") or []
hit = [x for x in items if str(x.get("reservation_id")) == str(rid1)]
check("reservation list exposes consumed fields", st == 200 and len(hit) == 1 and float(hit[0].get("consumed_quantity") or 0) == 8.0 and hit[0].get("consumed_by_doc_type") == "WM_SALES_ISSUE", (st, hit[:1]))
st, r = call("/api/v1/erp/wm/reservations/expire", "POST", {"limit": 200}, token=admin)
check("expire scan does not release partially consumed ACTIVE reservation", st == 200 and (r.get("data") or {}).get("expiredCount") == 0 and res_row(rid1)[:3] == ["ACTIVE", "12.000000", "8.000000"], (st, r.get("data"), res_row(rid1)))

st, r4, iid2, code2 = make_issue(so1_id, so1_line, 12)
d = r4.get("data") or {}
wo = d.get("reservationWriteoff") or {}
rec = (wo.get("records") or [{}])[0]
check("issue2 complete 12 with full writeoff",
      st == 200 and d.get("status") == "COMPLETED" and wo.get("consumedCount") == 1 and wo.get("consumedQuantity") == "12.000000"
      and str(rec.get("reservationId")) == str(rid1) and rec.get("quantityBefore") == "12.000000" and rec.get("consumedQuantity") == "12.000000"
      and rec.get("remainingQuantity") == "0.000000" and rec.get("status") == "CONSUMED",
      (st, err_of(r4), wo, d.get("status")))
rr = res_row(rid1)
check("issue2 reservation CONSUMED qty 0 consumed 20 audit doc issue2",
      rr[:3] == ["CONSUMED", "0.000000", "20.000000"] and rr[4] == str(iid2) and rr[5] == str(code2) and rr[6] == "true", rr)
stk = stock_state()
check("stock after issue2: qty 80 reserved 0", stk == (80.0, 0.0), stk)
line = psql(f"SELECT delivered_qty::text||'|'||fulfilled_qty::text||'|'||line_status FROM so_sales_order_line WHERE line_id={so1_line}")
check("SO1 line delivered/fulfilled 20 FULFILLED", line.startswith("20.000000|20.000000") or (line.split("|")[0].startswith("20") and line.split("|")[1].startswith("20") and line.endswith("FULFILLED")), line)
st, r = call("/api/v1/erp/wm/reservations/expire", "POST", {"limit": 200}, token=admin)
check("expire scan leaves CONSUMED reservation untouched and reserved 0", st == 200 and (r.get("data") or {}).get("expiredCount") == 0 and res_row(rid1)[:3] == ["CONSUMED", "0.000000", "20.000000"], (st, r.get("data")))

# 场景二：MANUAL 预留不受 SO2 核销影响
st, r = call("/api/v1/erp/wm/reservations", "POST", {"material_id": MATERIAL_ID, "warehouse_id": WAREHOUSE_ID, "quantity": 4, "remark": "phase110-manual"}, token=admin)
man = r.get("data") or {}
man_id = man.get("reservation_id")
check("manual reservation 4 ACTIVE", st == 200 and bool(man_id) and res_row(man_id)[:3] == ["ACTIVE", "4.000000", "0.000000"], (st, man))
st, r, so2_id, so2_line = create_so(SO2_NO, 10)
stc2, rc2 = call(f"/api/v1/erp/so/orderheader/confirm/{so2_id}", "PUT", {}, token=admin)
rid2 = psql(f"SELECT reservation_id FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no='{SO2_NO}' AND status='ACTIVE' AND del_flag='0' ORDER BY reservation_id DESC LIMIT 1")
check("SO2 confirm auto-reserves 10 alongside manual 4", stc2 == 200 and bool(rid2) and stock_state() == (80.0, 14.0), (stc2, rc2, rid2, stock_state()))
st, r4, iid3, _ = make_issue(so2_id, so2_line, 4)
wo = ((r4.get("data") or {}).get("reservationWriteoff") or {})
rec = (wo.get("records") or [{}])[0]
check("SO2 issue 4 consumes only SO2 reservation",
      st == 200 and wo.get("consumedCount") == 1 and str(rec.get("reservationId")) == str(rid2) and rec.get("consumedQuantity") == "4.000000"
      and rec.get("remainingQuantity") == "6.000000" and res_row(rid2)[:3] == ["ACTIVE", "6.000000", "4.000000"]
      and res_row(man_id)[:3] == ["ACTIVE", "4.000000", "0.000000"], (st, err_of(r4), wo, res_row(rid2), res_row(man_id)))
stk = stock_state()
check("stock after SO2 issue 4: qty 76 reserved 6+4=10", stk == (76.0, 10.0), stk)

cleanup()
print(f"\nphase110: {P} passed, {F} failed")
raise SystemExit(0 if F == 0 else 1)
