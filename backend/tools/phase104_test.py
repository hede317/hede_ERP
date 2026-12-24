#!/usr/bin/env python3
"""hede_ERP Day 103 深化验证：
行级数据作用域扩表：采购订单 / 采购申请 / 生产工单列表（含 /pu/order/list、导出与创建归属）。
- buyer 角色对资源 pu_purchase_order、pu_purchase_requisition、prd_work_order 配置 SELF / DEPT / CUSTOM / ALL；
- SELF 仅归本人（buyer_id/create_by）；DEPT 含本部门及子部门（成员用户或部门）；CUSTOM 按 sys_role_dept 部门子树；ALL 不过滤；
- 采购订单创建记录 buyer_id/dept_id/create_by（取当前登录用户）；
- admin（无 scope 命中）不受过滤。

前置：后端 127.0.0.1:8082（迁移 001~083）。夹具使用专用 ID/部门/菜单并清理。
用法：python3 backend/tools/phase104_test.py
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

DEPT_ROOT = 103          # buyer 所属部门
DEPT_CHILD = 993104      # 临时子部门
DEPT_HIDDEN = 993199     # 无关部门
MENU_WO = 601            # 生产工单菜单
ROLE_BUYER = 2
USER_BUYER = 2
USER_OTHER = 993101
SCOPES = {
    "pu_purchase_order": 992101,
    "pu_purchase_requisition": 992102,
    "prd_work_order": 992103,
}
PO_BASE = 9924100000
REQ_BASE = 9924200000
WO_BASE = 9924300000
FIX_PO = [PO_BASE + 1, PO_BASE + 2, PO_BASE + 3]
FIX_REQ = [REQ_BASE + 1, REQ_BASE + 2, REQ_BASE + 3]
FIX_WO = [WO_BASE + 1, WO_BASE + 2, WO_BASE + 3]
CREATED_PO = []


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
            raw = resp.read().decode("utf-8", "replace")
            try:
                return resp.status, json.loads(raw)
            except Exception:
                return resp.status, {"raw": raw[:200]}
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


def login(username, password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call(
        "/auth/login?lang=zh-CN",
        "POST",
        {"tenantId": "000000", "username": username, "password": password,
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase104-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def total_of(resp):
    return int(((resp or {}).get("data") or {}).get("total") or 0)


def ids_of(resp):
    return [int(x.get("order_id") or x.get("requisition_id") or x.get("wo_id") or 0) for x in ((resp or {}).get("data") or {}).get("items") or []]


def set_scope(resource, scope_type):
    psql(f"UPDATE sys_data_scope SET scope_type='{scope_type}' WHERE scope_id={SCOPES[resource]}")

admin = login("admin")
buyer = login("buyer")
check("admin & buyer login", bool(admin) and bool(buyer))

dept_root_preexisted = psql(f"SELECT 1 FROM sys_dept WHERE dept_id={DEPT_ROOT}") == "1"
menu_preexisted = psql(f"SELECT 1 FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={MENU_WO}") == "1"

def expected_counts(table, owner_col, dept_col):
    common = f"del_flag='0' AND tenant_id='000000'"
    full = int(psql(f"SELECT count(*) FROM {table} WHERE {common}") or "0")
    self_n = int(psql(f"SELECT count(*) FROM {table} WHERE {common} AND {owner_col}={USER_BUYER}") or "0")
    dept_subtree = f"(WITH RECURSIVE t AS (SELECT dept_id FROM sys_dept WHERE dept_id={DEPT_ROOT} UNION SELECT d.dept_id FROM sys_dept d JOIN t ON d.parent_id=t.dept_id) SELECT dept_id FROM t)"
    dept_n = int(psql(
        f"SELECT count(*) FROM {table} WHERE {common} AND ({owner_col} IN (SELECT user_id FROM sys_user WHERE dept_id IN {dept_subtree}) "
        f"OR {dept_col} IN ({dept_subtree}))"
    ) or "0")
    custom_subtree = f"(WITH RECURSIVE t AS (SELECT dept_id FROM sys_dept WHERE dept_id={DEPT_CHILD} UNION SELECT d.dept_id FROM sys_dept d JOIN t ON d.parent_id=t.dept_id) SELECT dept_id FROM t)"
    custom_n = int(psql(
        f"SELECT count(*) FROM {table} WHERE {common} AND ({owner_col} IN (SELECT user_id FROM sys_user WHERE dept_id IN {custom_subtree}) "
        f"OR {dept_col} IN ({custom_subtree}))"
    ) or "0")
    return {"ALL": full, "SELF": self_n, "DEPT": dept_n, "CUSTOM": custom_n}

try:
    # 清理任何上次残留
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    psql(f"DELETE FROM pu_purchase_order WHERE order_id BETWEEN {PO_BASE+1} AND {PO_BASE+99}")
    psql(f"DELETE FROM pu_purchase_requisition WHERE requisition_id BETWEEN {REQ_BASE+1} AND {REQ_BASE+99}")
    psql(f"DELETE FROM prd_work_order WHERE wo_id BETWEEN {WO_BASE+1} AND {WO_BASE+99}")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")

    # 部门与菜单夹具
    psql(f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
         f"({DEPT_ROOT}, '000000', 0, '0', 'Phase104Root', 0, '0', '0', 'P104ROOT') ON CONFLICT (dept_id) DO NOTHING;"
         f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
         f"({DEPT_CHILD}, '000000', {DEPT_ROOT}, '0,{DEPT_ROOT}', 'Phase104Child', 0, '0', '0', 'P104CHILD') ON CONFLICT (dept_id) DO NOTHING;"
         f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
         f"({DEPT_HIDDEN}, '000000', 0, '0', 'Phase104Hidden', 0, '0', '0', 'P104HID');"
         f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {MENU_WO}) ON CONFLICT DO NOTHING;")
    # 作用域规则（初始 SELF）
    for resource, sid in SCOPES.items():
        psql(f"INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
             f"VALUES ({sid}, '000000', 'buyer', '{resource}', 'SELF', 'phase104', 1, now(), now())")
    psql(f"DELETE FROM sys_role_dept WHERE role_id={ROLE_BUYER} AND dept_id={DEPT_CHILD};"
         f"INSERT INTO sys_role_dept (role_id, dept_id) VALUES ({ROLE_BUYER}, {DEPT_CHILD}) ON CONFLICT DO NOTHING;")

    # 三张表夹具：SELF 可见（owner=2,dept=103）、仅部门可见（owner=99,dept=子部门）、隐藏（owner=99,dept=隐藏部门）
    po_rows = [(PO_BASE + 1, "P104PO1", USER_BUYER, DEPT_ROOT), (PO_BASE + 2, "P104PO2", USER_OTHER, DEPT_CHILD), (PO_BASE + 3, "P104PO3", USER_OTHER, DEPT_HIDDEN)]
    for oid, no, owner, dept in po_rows:
        psql(f"INSERT INTO pu_purchase_order (order_id, tenant_id, order_no, vendor_id, vendor_name, order_date, total_amount, status, buyer_id, dept_id, create_by, create_dept, del_flag, create_time) "
             f"VALUES ({oid}, '000000', '{no}_{SUF}', 1, 'P104Vendor', now(), 10, 'DRAFT', {owner}, {dept}, {owner}, {dept}, '0', now())")
    req_rows = [(REQ_BASE + 1, "P104RQ1", USER_BUYER, DEPT_ROOT), (REQ_BASE + 2, "P104RQ2", USER_OTHER, DEPT_CHILD), (REQ_BASE + 3, "P104RQ3", USER_OTHER, DEPT_HIDDEN)]
    for rid, no, owner, dept in req_rows:
        psql(f"INSERT INTO pu_purchase_requisition (requisition_id, tenant_id, requisition_no, requisition_name, status, create_by, create_dept, dept_id, del_flag, create_time) "
             f"VALUES ({rid}, '000000', '{no}_{SUF}', '{no}', 'DRAFT', {owner}, {dept}, {dept}, '0', now())")
    wo_rows = [(WO_BASE + 1, "P104WO1", USER_BUYER, DEPT_ROOT), (WO_BASE + 2, "P104WO2", USER_OTHER, DEPT_CHILD), (WO_BASE + 3, "P104WO3", USER_OTHER, DEPT_HIDDEN)]
    for wid, no, owner, dept in wo_rows:
        psql(f"INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, planned_qty, wo_status, plan_start_date, create_by, create_dept, del_flag, create_time) "
             f"VALUES ({wid}, '000000', '{no}_{SUF}', 1, 'M1', 'P104Mat', 1, 'CREATED', now(), {owner}, {dept}, '0', now())")

    targets = [
        ("pu_purchase_order", "/api/v1/erp/pu/orders?page=1&pageSize=500", "pu_purchase_order", "buyer_id", "dept_id", FIX_PO, PO_BASE + 1, PO_BASE + 2, PO_BASE + 3),
        ("pu_purchase_requisition", "/api/v1/erp/pu/requisition/list?page=1&pageSize=500", "pu_purchase_requisition", "create_by", "dept_id", FIX_REQ, REQ_BASE + 1, REQ_BASE + 2, REQ_BASE + 3),
        ("prd_work_order", "/api/v1/erp/prd/work-orders?page=1&pageSize=500", "prd_work_order", "create_by", "create_dept", FIX_WO, WO_BASE + 1, WO_BASE + 2, WO_BASE + 3),
    ]

    st, r = call("/api/v1/erp/prd/work-orders?page=1&pageSize=5", token=buyer)
    check("buyer granted temporary work-order menu access", st == 200, f"{st} {r}")

    for scope_name in ["SELF", "DEPT", "CUSTOM", "ALL"]:
        for resource, path, table, owner_col, dept_col, fix, i_self, i_dept, i_hidden in targets:
            set_scope(resource, scope_name)
            exp = expected_counts(table, owner_col, dept_col)
            st, r = call(path, token=buyer)
            ids = ids_of(r)
            ok = st == 200 and total_of(r) == exp[scope_name]
            if scope_name in ("SELF", "DEPT", "CUSTOM", "ALL"):
                pass
            check(f"{resource} {scope_name}: total matches SQL expectation ({exp[scope_name]})", ok, f"st={st} api_total={total_of(r)} exp={exp[scope_name]} err={r.get('error') if isinstance(r,dict) else ''}")
            tag = f"{resource} {scope_name}"
            if scope_name == "SELF":
                vis_self = i_self in ids
                vis_dept = i_dept in ids
                vis_hidden = i_hidden in ids
                check(f"{tag}: fixture self visible, dept/hidden excluded", vis_self and not vis_dept and not vis_hidden, f"self={vis_self} dept={vis_dept} hidden={vis_hidden}")
            elif scope_name == "DEPT":
                vis_self = i_self in ids
                vis_dept = i_dept in ids
                vis_hidden = i_hidden in ids
                check(f"{tag}: fixture self+child-dept visible, hidden excluded", vis_self and vis_dept and not vis_hidden, f"self={vis_self} dept={vis_dept} hidden={vis_hidden}")
            elif scope_name == "CUSTOM":
                vis_self = i_self in ids
                vis_dept = i_dept in ids
                vis_hidden = i_hidden in ids
                check(f"{tag}: fixture custom-dept only visible", (not vis_self) and vis_dept and (not vis_hidden), f"self={vis_self} dept={vis_dept} hidden={vis_hidden}")
            elif scope_name == "ALL":
                vis_all = all(x in ids for x in fix)
                check(f"{tag}: all 3 fixtures visible", vis_all, f"{ids[:5]}...")

    # /pu/order/list 别名一致
    set_scope("pu_purchase_order", "SELF")
    exp_po_self = expected_counts("pu_purchase_order", "buyer_id", "dept_id")["SELF"]
    st, r = call("/api/v1/erp/pu/order/list?page=1&pageSize=500", token=buyer)
    check("/pu/order/list alias applies same SELF scope", st == 200 and total_of(r) == exp_po_self, f"{st} {total_of(r)} != {exp_po_self}")

    # admin 不受作用域影响
    exp_po_all = expected_counts("pu_purchase_order", "buyer_id", "dept_id")["ALL"]
    st, r = call("/api/v1/erp/pu/orders?page=1&pageSize=500", token=admin)
    check("admin sees all purchase orders (no scope restriction)", st == 200 and total_of(r) == exp_po_all, f"{total_of(r)} != {exp_po_all}")

    # 导出接口在 SELF 作用域下可正常返回（200，非空）
    set_scope("pu_purchase_order", "SELF")
    st, r = call("/api/v1/erp/pu/order/export", "POST", {}, token=buyer)
    check("pu/order/export with scope returns 200", st == 200, f"{st} {str(r)[:200]}")
    set_scope("pu_purchase_order", "ALL")
    st_admin_exp, _ = call("/api/v1/erp/pu/order/export", "POST", {}, token=admin)
    check("pu/order/export admin returns 200", st_admin_exp == 200, st_admin_exp)

    # 创建归属：admin 创建采购订单应写入 buyer_id/create_by=1
    st, r = call("/api/v1/erp/pu/orders", "POST", {
        "vendorId": 1, "orderDate": "2026-12-24",
        "lines": [{"materialId": 1, "quantity": 2, "unitPrice": 5}],
    }, admin)
    created = (r or {}).get("data") or {}
    new_id = created.get("order_id") or created.get("orderId")
    if new_id:
        CREATED_PO.append(int(new_id))
    own = psql(f"SELECT COALESCE(buyer_id::text,'')||'|'||COALESCE(create_by::text,'')||'|'||COALESCE(dept_id::text,'null') FROM pu_purchase_order WHERE order_id={int(new_id or 0)}")
    check("purchase order create records owner buyer_id/create_by from auth", st == 200 and bool(new_id) and own.startswith("1|1|"), f"{st} {own} {r}")

finally:
    for oid in CREATED_PO:
        psql(f"DELETE FROM pu_purchase_order_line WHERE order_id={oid}; DELETE FROM pu_purchase_order WHERE order_id={oid};")
    psql(f"DELETE FROM pu_purchase_order WHERE order_id BETWEEN {PO_BASE+1} AND {PO_BASE+99}")
    psql(f"DELETE FROM pu_purchase_requisition WHERE requisition_id BETWEEN {REQ_BASE+1} AND {REQ_BASE+99}")
    psql(f"DELETE FROM prd_work_order WHERE wo_id BETWEEN {WO_BASE+1} AND {WO_BASE+99}")
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    psql(f"DELETE FROM sys_role_dept WHERE role_id={ROLE_BUYER} AND dept_id={DEPT_CHILD}")
    if not menu_preexisted:
        psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={MENU_WO}")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")
    if not dept_root_preexisted:
        psql(f"DELETE FROM sys_dept WHERE dept_id={DEPT_ROOT} AND dept_code='P104ROOT'")

print(f"Day 103 phase104 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
