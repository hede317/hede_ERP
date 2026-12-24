#!/usr/bin/env python3
"""hede_ERP Day 115 深化验证：
行级数据作用域访问闭环——Day 113 接入作用域的 7 类销售/采购单据在详情(GET)/更新(PUT)/删除(DELETE)接口同样校验作用域。
- SELF 作用域下 buyer：本人记录可读/可改/可删；同部门他人或隐藏部门记录 GET/PUT/DELETE 一律 403 auth.forbidden；
- 批量删除包含越权 ID 时整体拒绝且不删除本人记录；
- ALL 作用域 buyer 与 admin 可访问全部夹具；不存在记录返回 404；
- 夹具独立 ID 并在 finally 清理。

前置：后端 127.0.0.1:8082 + PostgreSQL。用法：python3 backend/tools/phase116_test.py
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

DEPT_ROOT = 103
DEPT_CHILD = 993104
DEPT_HIDDEN = 993199
ROLE_BUYER = 2
USER_BUYER = 2
USER_OTHER = 993101
MENUS = [212, 213, 216, 217, 626, 627, 628, 633, 634, 635, 650, 651, 652, 656, 657, 658]

DOCS = [
    # key, table, pk, base, api_base, update_field
    ("so_quotation", "so_quotation", "quotation_id", 9926100001, "/api/v1/erp/so/quotation", "quotationId"),
    ("so_contract", "so_contract", "contract_id", 9926200001, "/api/v1/erp/so/contract", "contractId"),
    ("so_return", "so_return", "return_id", 9926300001, "/api/v1/erp/so/return", "returnId"),
    ("so_invoice", "so_invoice", "invoice_id", 9926400001, "/api/v1/erp/so/invoice", "invoiceId"),
    ("pu_contract", "pu_contract", "contract_id", 9926500001, "/api/v1/erp/pu/contract", "contractId"),
    ("pu_invoice", "pu_invoice", "invoice_id", 9926600001, "/api/v1/erp/pu/invoice", "invoiceId"),
    ("pu_purchase_return", "pu_purchase_return", "return_id", 9926700001, "/api/v1/erp/pu/return", "returnId"),
]
SCOPES = {doc[0]: 992161 + idx for idx, doc in enumerate(DOCS)}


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
        raw = err.read().decode("utf-8", "replace")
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
        "/auth/login?lang=zh-CN", "POST",
        {"tenantId": "000000", "username": username, "password": password,
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase116-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def set_scope(resource, scope_type):
    psql(f"UPDATE sys_data_scope SET scope_type='{scope_type}' WHERE scope_id={SCOPES[resource]}")


def fixture_row(doc, rid, owner, dept, idx):
    key, table, pk, base, api_base, _ = doc
    if table == "so_quotation":
        psql(f"INSERT INTO so_quotation (quotation_id, tenant_id, quotation_no, client_id, sales_rep_id, status, create_by, create_dept, del_flag, remark, create_time) "
             f"VALUES ({rid}, '000000', 'P116Q{idx}_{SUF}', 1, {owner}, 'DRAFT', {owner}, {dept}, '0', 'P116', now())")
    elif table == "so_contract":
        psql(f"INSERT INTO so_contract (contract_id, tenant_id, contract_no, contract_name, client_id, sales_rep_id, status, create_by, create_dept, del_flag, remark, create_time) "
             f"VALUES ({rid}, '000000', 'P116SC{idx}_{SUF}', 'P116合同', 1, {owner}, 'DRAFT', {owner}, {dept}, '0', 'P116', now())")
    elif table == "so_return":
        psql(f"INSERT INTO so_return (return_id, tenant_id, return_no, client_id, sales_rep_id, status, create_by, create_dept, del_flag, remark, create_time) "
             f"VALUES ({rid}, '000000', 'P116SR{idx}_{SUF}', 1, {owner}, 'DRAFT', {owner}, {dept}, '0', 'P116', now())")
    elif table == "so_invoice":
        psql(f"INSERT INTO so_invoice (invoice_id, tenant_id, invoice_no, client_id, status, create_by, create_dept, del_flag, remark, create_time) "
             f"VALUES ({rid}, '000000', 'P116SI{idx}_{SUF}', 1, 'DRAFT', {owner}, {dept}, '0', 'P116', now())")
    elif table == "pu_contract":
        psql(f"INSERT INTO pu_contract (contract_id, tenant_id, contract_no, contract_name, vendor_id, status, create_by, create_dept, del_flag, remark, create_time) "
             f"VALUES ({rid}, '000000', 'P116PC{idx}_{SUF}', 'P116采购合同', 1, 'DRAFT', {owner}, {dept}, '0', 'P116', now())")
    elif table == "pu_invoice":
        psql(f"INSERT INTO pu_invoice (invoice_id, tenant_id, invoice_no, supplier_invoice_no, vendor_id, status, create_by, create_dept, del_flag, remark, create_time) "
             f"VALUES ({rid}, '000000', 'P116PI{idx}_{SUF}', 'P116SUP{idx}_{SUF}', 1, 'DRAFT', {owner}, {dept}, '0', 'P116', now())")
    elif table == "pu_purchase_return":
        psql(f"INSERT INTO pu_purchase_return (return_id, tenant_id, return_no, vendor_id, status, create_by, create_dept, del_flag, remark, create_time) "
             f"VALUES ({rid}, '000000', 'P116PR{idx}_{SUF}', 1, 'DRAFT', {owner}, {dept}, '0', 'P116', now())")


def cleanup():
    for key, table, pk, base, *_ in DOCS:
        psql(f"DELETE FROM {table} WHERE {pk} BETWEEN {base+1} AND {base+9}")


admin = login("admin")
buyer = login("buyer")
check("admin & buyer login", bool(admin) and bool(buyer))

dept_root_preexisted = psql(f"SELECT 1 FROM sys_dept WHERE dept_id={DEPT_ROOT}") == "1"
menu_preexisted = {m: psql(f"SELECT 1 FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}") == "1" for m in MENUS}

try:
    cleanup()
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")
    psql(
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_ROOT}, '000000', 0, '0', 'Phase116Root', 0, '0', '0', 'P116ROOT') ON CONFLICT (dept_id) DO NOTHING;"
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_CHILD}, '000000', {DEPT_ROOT}, '0,{DEPT_ROOT}', 'Phase116Child', 0, '0', '0', 'P116CHILD');"
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_HIDDEN}, '000000', 0, '0', 'Phase116Hidden', 0, '0', '0', 'P116HID');"
    )
    for m in MENUS:
        psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {m}) ON CONFLICT DO NOTHING;")
    for resource, sid in SCOPES.items():
        psql(f"INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
             f"VALUES ({sid}, '000000', 'buyer', '{resource}', 'SELF', 'phase116', 1, now(), now())")
    rows = [(USER_BUYER, DEPT_ROOT), (USER_OTHER, DEPT_CHILD), (USER_OTHER, DEPT_HIDDEN)]
    for doc in DOCS:
        for idx, (owner, dept) in enumerate(rows):
            fixture_row(doc, doc[3] + idx + 1, owner, dept, idx + 1)

    for doc in DOCS:
        key, table, pk, base, api_base, id_field = doc
        self_id, dept_id, hidden_id = base + 1, base + 2, base + 3
        set_scope(key, "SELF")

        st, r = call(f"{api_base}/{self_id}", token=buyer)
        check(f"{key} SELF: detail own record 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:160]}")
        st, r = call(f"{api_base}/{dept_id}", token=buyer)
        check(f"{key} SELF: detail same-dept other's record 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(f"{api_base}/{hidden_id}", token=buyer)
        check(f"{key} SELF: detail hidden-dept record 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(f"{api_base}/999999999", token=buyer)
        check(f"{key} SELF: detail nonexistent record 404", st == 404, f"{st} {str(r)[:160]}")

        st, r = call(api_base, "PUT", {id_field: dept_id, "remark": "P116越权修改"}, token=buyer)
        check(f"{key} SELF: update other's record 403", st == 403, f"{st} {str(r)[:160]}")
        remark_dept = psql(f"SELECT COALESCE(remark,'') FROM {table} WHERE {pk}={dept_id}")
        check(f"{key} SELF: denied update leaves data untouched", remark_dept == "P116", remark_dept)

        st_self, r_self = call(f"{api_base}/{self_id}", token=buyer)
        upd_body = {k: v for k, v in (r_self.get("data") or {}).items() if k != "lines"}
        upd_body["remark"] = "P116已修改"
        st, r = call(api_base, "PUT", upd_body, token=buyer)
        remark_self = psql(f"SELECT COALESCE(remark,'') FROM {table} WHERE {pk}={self_id}")
        check(f"{key} SELF: update own record 200 and persisted", st_self == 200 and st == 200 and r.get("ok") is True and remark_self == "P116已修改",
              f"get={st_self} put={st} remark={remark_self} resp={str(r)[:200]}")

        st, r = call(f"{api_base}/{dept_id}", "DELETE", token=buyer)
        check(f"{key} SELF: delete other's record 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(f"{api_base}/{self_id},{dept_id}", "DELETE", token=buyer)
        remain = psql(f"SELECT count(*) FROM {table} WHERE {pk} IN ({self_id},{dept_id}) AND del_flag='0'")
        check(f"{key} SELF: batch delete with out-of-scope id 403 and nothing deleted", st == 403 and remain == "2",
              f"{st} remain={remain} {str(r)[:160]}")
        st, r = call(f"{api_base}/{self_id}", "DELETE", token=buyer)
        st_after, r_after = call(f"{api_base}/{self_id}", token=buyer)
        check(f"{key} SELF: delete own record 200 then detail 404", st == 200 and st_after == 404,
              f"del={st} after={st_after} {str(r)[:120]}")

        # ALL：buyer 与 admin 均可访问非本人记录
        set_scope(key, "ALL")
        st, r = call(f"{api_base}/{hidden_id}", token=buyer)
        check(f"{key} ALL: buyer detail hidden record 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:120]}")
        st, r = call(f"{api_base}/{hidden_id}", token=admin)
        check(f"{key} admin: detail hidden record 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:120]}")

finally:
    cleanup()
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    for m in MENUS:
        if not menu_preexisted.get(m):
            psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")
    if not dept_root_preexisted:
        psql(f"DELETE FROM sys_dept WHERE dept_id={DEPT_ROOT} AND dept_code='P116ROOT'")

print(f"Day 115 phase116 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
