#!/usr/bin/env python3
"""hede_ERP Day 120 深化验证：采购订单 / 采购申请 / 生产工单 行级数据作用域全链路。
- 资源 pu_purchase_order / pu_purchase_requisition / prd_work_order 配置 SELF / DEPT / ALL；
- 列表、详情 GET、更新 PUT、删除 DELETE、全部状态动作均按归属校验：越权 403、跨租户/不存在 404、admin 不受限；
- 本人单据读写删与状态流转闭环；拒绝越权写后数据库状态保持不变。
用法：python3 backend/tools/phase121_test.py
"""
import json, os, shutil, subprocess, sys, time, urllib.error, urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = F = 0
SUF = str(int(time.time()) % 100000)
ROLE_BUYER = 2
USER_BUYER = 2
USER_DEPT_PEER = 3
USER_HIDDEN = 993101
DEPT_BUYER = 103
DEPT_HIDDEN = 993199
SCOPES = {
    "pu_purchase_order": 992120,
    "pu_purchase_requisition": 992121,
    "prd_work_order": 992122,
}
MENUS = [501, 502, 601, 511, 512, 513, 514, 515, 516, 517,
         567, 568, 569, 570, 571, 572, 573, 531, 532, 533, 534, 535, 536, 537, 538]
# base ids per resource: own, dept-peer, hidden, own2(lifecycle)
IDS = {
    "order": 9926000000,
    "req": 9926100000,
    "wo": 9926200000,
}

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
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None,
                                 headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            txt = resp.read().decode("utf-8", "replace")
            try: return resp.status, json.loads(txt)
            except Exception: return resp.status, {"raw": txt[:200]}
    except urllib.error.HTTPError as err:
        txt = err.read().decode("utf-8", "replace")
        try: return err.code, json.loads(txt)
        except Exception: return err.code, {"error": txt[:200]}

def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1; print("  PASS ", name)
    else:
        F += 1; print("  FAIL ", name, str(detail)[:400])

def login(username, password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    d = code["data"]
    _, r = call("/auth/login?lang=zh-CN", "POST", {"tenantId": "000000", "username": username,
        "password": password, "code": d["debugCode"], "uuid": d["uuid"], "clientId": "phase121-test"})
    return ((r or {}).get("data") or {}).get("access_token")

def set_scope(res, scope):
    psql(f"UPDATE sys_data_scope SET scope_type='{scope}' WHERE scope_id={SCOPES[res]}")

admin = login("admin")
buyer = login("buyer")
check("admin & buyer login", bool(admin) and bool(buyer))

menu_pre = {m: psql(f"SELECT 1 FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}") == "1" for m in MENUS}
for m in MENUS:
    if not menu_pre[m]:
        psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {m}) ON CONFLICT DO NOTHING")

dept_preexist = {d: psql(f"SELECT 1 FROM sys_dept WHERE dept_id={d}") == "1" for d in (DEPT_BUYER, DEPT_HIDDEN)}
for d, name in [(DEPT_BUYER, '测试部'), (DEPT_HIDDEN, '隐藏部')]:
    if not dept_preexist[d]:
        psql(f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, create_time) "
             f"VALUES ({d}, '000000', 0, '0', '{name}', 1, '0', '0', now())")

# cleanup old fixtures first
for base in IDS.values():
    for i in range(1, 5):
        psql(f"DELETE FROM pu_purchase_order_line WHERE order_id={base+i}; DELETE FROM pu_purchase_order WHERE order_id={base+i}; "
             f"DELETE FROM pu_purchase_requisition_line WHERE requisition_id={base+i}; DELETE FROM pu_purchase_requisition WHERE requisition_id={base+i}; "
             f"DELETE FROM prd_work_order WHERE wo_id={base+i};")

def insert_order(oid, owner, dept, status="DRAFT"):
    psql(f"INSERT INTO pu_purchase_order (order_id, tenant_id, order_no, vendor_id, vendor_code, vendor_name, order_date, status, "
         f"total_amount, remark, create_dept, create_by, buyer_id, dept_id, del_flag, create_time, update_time) "
         f"VALUES ({oid}, '000000', 'P121PO{oid}', 1, 'V001', '供应商', now(), '{status}', 0, 'P121', {dept}, {owner}, {owner}, {dept}, '0', now(), now())")

def insert_req(rid, owner, dept, status="DRAFT"):
    psql(f"INSERT INTO pu_purchase_requisition (requisition_id, tenant_id, requisition_no, requisition_name, applicant_name, "
         f"requisition_date, status, remark, create_dept, create_by, dept_id, del_flag, create_time, update_time) "
         f"VALUES ({rid}, '000000', 'P121RQ{rid}', 'P121申请', '申请人', now(), '{status}', 'P121', {dept}, {owner}, {dept}, '0', now(), now())")

def insert_wo(wid, owner, dept, status="CREATED"):
    psql(f"INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, planned_qty, completed_qty, scrap_qty, "
         f"unit_name, wo_status, workshop_name, remark, create_dept, create_by, del_flag, create_time, update_time) "
         f"VALUES ({wid}, '000000', 'P121WO{wid}', 2, 'M001', '物料', 10, 0, 0, '个', '{status}', '车间', 'P121', {dept}, {owner}, '0', now(), now())")

for i, (owner, dept) in enumerate([(USER_BUYER, DEPT_BUYER), (USER_DEPT_PEER, DEPT_BUYER), (USER_HIDDEN, DEPT_HIDDEN)], start=1):
    insert_order(IDS['order'] + i, owner, dept)
    insert_req(IDS['req'] + i, owner, dept)
    insert_wo(IDS['wo'] + i, owner, dept)
# lifecycle own rows
insert_order(IDS['order'] + 4, USER_BUYER, DEPT_BUYER)
insert_req(IDS['req'] + 4, USER_BUYER, DEPT_BUYER)
insert_wo(IDS['wo'] + 4, USER_BUYER, DEPT_BUYER)

for res, sid in SCOPES.items():
    psql(f"DELETE FROM sys_data_scope WHERE scope_id={sid}; INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
         f"VALUES ({sid}, '000000', 'buyer', '{res}', 'SELF', 'phase121', 1, now(), now());")

O, R, W = IDS['order'], IDS['req'], IDS['wo']
try:
    # ---------- SELF ----------
    for res in SCOPES: set_scope(res, "SELF")
    # GET
    for name, path, own, peer, hid in [
        ("order", "/api/v1/erp/pu/orders/", O+1, O+2, O+3),
        ("req", "/api/v1/erp/pu/requisitions/", R+1, R+2, R+3),
        ("wo", "/api/v1/erp/prd/work-orders/", W+1, W+2, W+3),
    ]:
        st, _ = call(path + str(own), token=buyer)
        check(f"{name} SELF detail own 200", st == 200, st)
        st, _ = call(path + str(peer), token=buyer)
        check(f"{name} SELF detail dept-peer 403", st == 403, st)
        st, _ = call(path + str(hid), token=buyer)
        check(f"{name} SELF detail hidden 403", st == 403, st)
        st, _ = call(path + "999999999", token=buyer)
        check(f"{name} SELF detail missing 404", st == 404, st)
        st, _ = call(path + str(hid), token=admin)
        check(f"{name} admin detail hidden 200", st == 200, st)
    # list visibility SELF: own fixtures visible, dept-peer & hidden excluded
    for name, path, pk, base in [("order", "/api/v1/erp/pu/orders?page=1&pageSize=500", "order_id", O),
                                  ("req", "/api/v1/erp/pu/requisitions?page=1&pageSize=500", "requisition_id", R),
                                  ("wo", "/api/v1/erp/prd/work-orders?page=1&pageSize=500", "wo_id", W)]:
        st, r = call(path, token=buyer)
        items = ((r or {}).get("data") or {}).get("items") or []
        ids = {int(x.get(pk) or 0) for x in items}
        check(f"{name} SELF list own visible / peer+hidden absent", st == 200 and (base+1) in ids and (base+2) not in ids and (base+3) not in ids,
              f"{st} own={(base+1) in ids} peer={(base+2) in ids} hidden={(base+3) in ids}")
    # hidden update 403 before body validation; data unchanged
    for name, path, hid in [("order", "/api/v1/erp/pu/orders/", O+3), ("req", "/api/v1/erp/pu/requisitions/", R+3), ("wo", "/api/v1/erp/prd/work-orders/", W+3)]:
        st, _ = call(path + str(hid), "PUT", {}, token=buyer)
        check(f"{name} SELF update hidden 403", st == 403, st)
        st, _ = call(path + str(O+3 if name=='order' else R+3 if name=='req' else W+3), token=buyer)
        check(f"{name} hidden row still 403 after update attempt", st == 403, st)
    # hidden delete 403
    for name, path, hid in [("order", "/api/v1/erp/pu/orders/", O+3), ("req", "/api/v1/erp/pu/requisitions/", R+3), ("wo", "/api/v1/erp/prd/work-orders/", W+3)]:
        st, _ = call(path + str(hid), "DELETE", token=buyer)
        check(f"{name} SELF delete hidden 403", st == 403, st)
    # actions hidden 403
    for path in [f"/api/v1/erp/pu/orders/{O+3}/confirm", f"/api/v1/erp/pu/orders/{O+3}/cancel", f"/api/v1/erp/pu/orders/{O+3}/close",
                 f"/api/v1/erp/pu/requisitions/{R+3}/submit", f"/api/v1/erp/pu/requisitions/{R+3}/reject",
                 f"/api/v1/erp/pu/requisitions/{R+3}/approve", f"/api/v1/erp/pu/requisitions/{R+3}/cancel",
                 f"/api/v1/erp/pu/requisitions/{R+3}/convert",
                 f"/api/v1/erp/prd/work-orders/{W+3}/release", f"/api/v1/erp/prd/work-orders/{W+3}/start",
                 f"/api/v1/erp/prd/work-orders/{W+3}/complete", f"/api/v1/erp/prd/work-orders/{W+3}/close",
                 f"/api/v1/erp/prd/work-orders/{W+3}/cancel"]:
        body = {"vendorId": 1} if path.endswith("/convert") else {}
        st, _ = call(path, "POST", body, token=buyer)
        check(f"hidden action 403 {path.split('/api/v1/erp/')[-1]}", st == 403, st)
    # hidden order receive 403
    st, _ = call(f"/api/v1/erp/pu/orders/{O+3}/receive", "POST", {"warehouseId": 1, "lines": []}, token=buyer)
    check("hidden order receive 403", st == 403, st)
    # verify hidden order status unchanged
    hstat = psql(f"SELECT status FROM pu_purchase_order WHERE order_id={O+3}")
    check("hidden order status unchanged after action rejects", hstat == "DRAFT", hstat)

    # ---------- own lifecycle ----------
    st, r = call(f"/api/v1/erp/pu/orders/{O+4}/confirm", "POST", {}, token=buyer)
    check("own order confirm 200 -> CONFIRMED", st == 200 and (r.get('data') or {}).get('status') == 'CONFIRMED', f"{st} {str(r)[:120]}")
    st, r = call(f"/api/v1/erp/pu/orders/{O+4}/cancel", "POST", {}, token=buyer)
    check("own order cancel 200 -> CANCELLED", st == 200 and (r.get('data') or {}).get('status') == 'CANCELLED', f"{st} {str(r)[:120]}")

    st, r = call(f"/api/v1/erp/pu/requisitions/{R+4}/submit", "POST", {}, token=buyer)
    check("own req submit 200 -> SUBMITTED", st == 200 and (r.get('data') or {}).get('status') == 'SUBMITTED', f"{st} {str(r)[:120]}")
    st, r = call(f"/api/v1/erp/pu/requisitions/{R+4}/approve", "POST", {}, token=buyer)
    check("own req approve empty lines -> 400 nothing approved", st == 400, st)
    st, r = call(f"/api/v1/erp/pu/requisitions/{R+4}/cancel", "POST", {}, token=buyer)
    check("own req cancel 200 -> CANCELLED", st == 200 and (r.get('data') or {}).get('status') == 'CANCELLED', f"{st} {str(r)[:120]}")

    st, r = call(f"/api/v1/erp/prd/work-orders/{W+4}/release", "POST", {}, token=buyer)
    check("own wo release 200 -> RELEASED", st == 200 and (r.get('data') or {}).get('wo_status') == 'RELEASED', f"{st} {str(r)[:120]}")
    st, r = call(f"/api/v1/erp/prd/work-orders/{W+4}/start", "POST", {}, token=buyer)
    check("own wo start 200 -> IN_PROGRESS", st == 200 and (r.get('data') or {}).get('wo_status') == 'IN_PROGRESS', f"{st} {str(r)[:120]}")
    st, r = call(f"/api/v1/erp/prd/work-orders/{W+4}/complete", "POST", {"completedQty": 10}, token=buyer)
    check("own wo complete 200 -> COMPLETED", st == 200 and (r.get('data') or {}).get('wo_status') == 'COMPLETED', f"{st} {str(r)[:120]}")
    st, r = call(f"/api/v1/erp/prd/work-orders/{W+4}/close", "POST", {}, token=buyer)
    check("own wo close 200 -> CLOSED", st == 200 and (r.get('data') or {}).get('wo_status') == 'CLOSED', f"{st} {str(r)[:120]}")

    # own delete draft (use own row O+1 actual DRAFT; req R+1; wo W+1)
    for name, path, oid in [("order", "/api/v1/erp/pu/orders/", O+1), ("req", "/api/v1/erp/pu/requisitions/", R+1), ("wo", "/api/v1/erp/prd/work-orders/", W+1)]:
        st, _ = call(path + str(oid), "DELETE", token=buyer)
        check(f"{name} own draft delete 200", st == 200, st)
        st, _ = call(path + str(oid), token=buyer)
        check(f"{name} deleted own detail 404", st == 404, st)

    # ---------- DEPT ----------
    for res in SCOPES: set_scope(res, "DEPT")
    for name, path in [("order", f"/api/v1/erp/pu/orders/{O+2}"), ("req", f"/api/v1/erp/pu/requisitions/{R+2}"), ("wo", f"/api/v1/erp/prd/work-orders/{W+2}")]:
        st, _ = call(path, token=buyer)
        check(f"{name} DEPT detail dept-peer 200", st == 200, st)
    for name, path in [("order", f"/api/v1/erp/pu/orders/{O+3}"), ("req", f"/api/v1/erp/pu/requisitions/{R+3}"), ("wo", f"/api/v1/erp/prd/work-orders/{W+3}")]:
        st, _ = call(path, token=buyer)
        check(f"{name} DEPT detail hidden 403", st == 403, st)

    # ---------- ALL ----------
    for res in SCOPES: set_scope(res, "ALL")
    for name, path in [("order", f"/api/v1/erp/pu/orders/{O+3}"), ("req", f"/api/v1/erp/pu/requisitions/{R+3}"), ("wo", f"/api/v1/erp/prd/work-orders/{W+3}")]:
        st, _ = call(path, token=buyer)
        check(f"{name} ALL detail hidden 200", st == 200, st)
    # admin action on hidden order confirm 200
    st, r = call(f"/api/v1/erp/pu/orders/{O+3}/confirm", "POST", {}, token=admin)
    check("admin confirm hidden order 200", st == 200, f"{st} {str(r)[:120]}")

finally:
    for base in IDS.values():
        for i in range(1, 5):
            psql(f"DELETE FROM pu_purchase_order_line WHERE order_id={base+i}; DELETE FROM pu_purchase_order WHERE order_id={base+i}; "
                 f"DELETE FROM pu_purchase_requisition_line WHERE requisition_id={base+i}; DELETE FROM pu_purchase_requisition WHERE requisition_id={base+i}; "
                 f"DELETE FROM prd_work_order WHERE wo_id={base+i};")
    for sid in SCOPES.values():
        psql(f"DELETE FROM sys_data_scope WHERE scope_id={sid};")
    for d, pre in dept_preexist.items():
        if not pre:
            psql(f"DELETE FROM sys_dept WHERE dept_id={d};")
    for m in MENUS:
        if not menu_pre[m]:
            psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m};")

print(f"PHASE121 RESULT: {P} passed / {F} failed")
sys.exit(1 if F else 0)
