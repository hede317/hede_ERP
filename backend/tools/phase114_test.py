#!/usr/bin/env python3
"""hede_ERP Day 113 深化验证：
行级数据作用域扩表第二轮：销售报价 / 销售合同 / 销售退货 / 销售发票 / 采购合同 / 采购发票 / 采购退货。
- buyer 角色对 7 个资源配置 SELF / DEPT / CUSTOM / ALL；
- SELF 仅本人（销售三单按 sales_rep_id，其余按 create_by）；DEPT 本部门及子部门；CUSTOM 按 sys_role_dept 部门子树；ALL 不过滤；
- 列表 total 与 SQL 期望一致、夹具可见性正确、导出 200、admin 不受限；
- 创建归属写入当前登录用户（create_by/create_dept，销售报价/合同/退货同时写 sales_rep_id）。

前置：后端 127.0.0.1:8082（迁移 001~087）。夹具使用专用 ID/部门/菜单并清理。
用法：python3 backend/tools/phase114_test.py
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
MENUS = [212, 213, 216, 217, 626, 627, 628, 633, 634, 635, 650, 651, 652, 656, 657, 658, 574, 575, 576, 581, 582, 583, 586, 587, 588]

DOCS = [
    # key, table, pk, line_table, fk, owner_col, dept_col, base, list_path, export_path, create_path, create_body
    ("so_quotation", "so_quotation", "quotation_id", "so_quotation_line", "quotation_id", "sales_rep_id", "create_dept",
     9925100001, "/api/v1/erp/so/quotation/list?page=1&pageSize=500", "/api/v1/erp/so/quotation/export", "/api/v1/erp/so/quotation",
     {"clientId": 1, "remark": "P114QUOT", "lines": [{"materialId": 2, "quantity": 1, "unitPrice": 10, "taxRate": 13}]}),
    ("so_contract", "so_contract", "contract_id", "so_contract_line", "contract_id", "sales_rep_id", "create_dept",
     9925200001, "/api/v1/erp/so/contract/list?page=1&pageSize=500", "/api/v1/erp/so/contract/export", "/api/v1/erp/so/contract",
     {"contractName": "P114销售合同", "clientId": 1, "remark": "P114SCON", "lines": [{"materialId": 2, "quantity": 1, "unitPrice": 10, "taxRate": 13}]}),
    ("so_return", "so_return", "return_id", "so_return_line", "return_id", "sales_rep_id", "create_dept",
     9925300001, "/api/v1/erp/so/return/list?page=1&pageSize=500", "/api/v1/erp/so/return/export", "/api/v1/erp/so/return",
     {"clientId": 1, "returnReason": "P114SRET", "remark": "P114SRET", "lines": [{"materialId": 2, "returnQuantity": 1, "unitPrice": 10, "taxRate": 13}]}),
    ("so_invoice", "so_invoice", "invoice_id", "so_invoice_line", "invoice_id", "create_by", "create_dept",
     9925400001, "/api/v1/erp/so/invoice/list?page=1&pageSize=500", "/api/v1/erp/so/invoice/export", "/api/v1/erp/so/invoice",
     {"clientId": 1, "remark": "P114SINV", "lines": [{"materialId": 2, "quantity": 1, "unitPrice": 10, "taxRate": 13}]}),
    ("pu_contract", "pu_contract", "contract_id", "pu_contract_line", "contract_id", "create_by", "create_dept",
     9925500001, "/api/v1/erp/pu/contract/list?page=1&pageSize=500", "/api/v1/erp/pu/contract/export", "/api/v1/erp/pu/contract",
     {"contractName": "P114采购合同", "vendorId": 1, "remark": "P114PUC", "lines": [{"materialId": 2, "quantity": 1, "unitPrice": 10}]}),
    ("pu_invoice", "pu_invoice", "invoice_id", "pu_invoice_line", "invoice_id", "create_by", "create_dept",
     9925600001, "/api/v1/erp/pu/invoice/list?page=1&pageSize=500", "/api/v1/erp/pu/invoice/export", "/api/v1/erp/pu/invoice",
     {"supplierInvoiceNo": "P114PINV", "vendorId": 1, "remark": "P114PINV", "lines": [{"materialId": 2, "quantity": 1, "unitPrice": 10, "taxRate": 13}]}),
    ("pu_purchase_return", "pu_purchase_return", "return_id", "pu_purchase_return_line", "return_id", "create_by", "create_dept",
     9925700001, "/api/v1/erp/pu/return/list?page=1&pageSize=500", "/api/v1/erp/pu/return/export", "/api/v1/erp/pu/return",
     {"vendorId": 1, "returnReason": "P114PRET", "remark": "P114PRET", "lines": [{"materialId": 2, "returnQuantity": 1, "unitPrice": 10, "taxRate": 13}]}),
]
SCOPES = {doc[0]: 992111 + idx for idx, doc in enumerate(DOCS)}


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def call(path, method="GET", body=None, token=None, raw=False):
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
            content = resp.read()
            if raw:
                return resp.status, content
            text = content.decode("utf-8", "replace")
            try:
                return resp.status, json.loads(text)
            except Exception:
                return resp.status, {"raw": text[:200]}
    except urllib.error.HTTPError as err:
        content = err.read()
        if raw:
            return err.code, content
        text = content.decode("utf-8", "replace")
        try:
            return err.code, json.loads(text)
        except Exception:
            return err.code, {"error": text}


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
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase114-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def total_of(resp):
    return int(((resp or {}).get("data") or {}).get("total") or 0)


def ids_of(resp, pk):
    return [int(x.get(pk) or 0) for x in ((resp or {}).get("data") or {}).get("items") or []]


def set_scope(resource, scope_type):
    psql(f"UPDATE sys_data_scope SET scope_type='{scope_type}' WHERE scope_id={SCOPES[resource]}")


admin = login("admin")
buyer = login("buyer")
check("admin & buyer login", bool(admin) and bool(buyer))

dept_root_preexisted = psql(f"SELECT 1 FROM sys_dept WHERE dept_id={DEPT_ROOT}") == "1"
menu_preexisted = {m: psql(f"SELECT 1 FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}") == "1" for m in MENUS}
created = {doc[0]: [] for doc in DOCS}


def expected_counts(table, owner_col, dept_col):
    common = "del_flag='0' AND tenant_id='000000'"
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


def fixture_insert(doc, rows):
    key, table, pk, line_table, fk, owner_col, dept_col, base, *_ = doc
    for i, (owner, dept) in enumerate(rows):
        rid = base + i + 1
        if table in ("so_quotation",):
            psql(f"INSERT INTO so_quotation (quotation_id, tenant_id, quotation_no, client_id, sales_rep_id, status, create_by, create_dept, del_flag, create_time) "
                 f"VALUES ({rid}, '000000', 'P114Q{i+1}_{SUF}', 1, {owner}, 'DRAFT', {owner}, {dept}, '0', now())")
        elif table == "so_contract":
            psql(f"INSERT INTO so_contract (contract_id, tenant_id, contract_no, contract_name, client_id, sales_rep_id, status, create_by, create_dept, del_flag, create_time) "
                 f"VALUES ({rid}, '000000', 'P114SC{i+1}_{SUF}', 'P114合同{i+1}', 1, {owner}, 'DRAFT', {owner}, {dept}, '0', now())")
        elif table == "so_return":
            psql(f"INSERT INTO so_return (return_id, tenant_id, return_no, client_id, sales_rep_id, status, create_by, create_dept, del_flag, create_time) "
                 f"VALUES ({rid}, '000000', 'P114SR{i+1}_{SUF}', 1, {owner}, 'DRAFT', {owner}, {dept}, '0', now())")
        elif table == "so_invoice":
            psql(f"INSERT INTO so_invoice (invoice_id, tenant_id, invoice_no, client_id, status, create_by, create_dept, del_flag, create_time) "
                 f"VALUES ({rid}, '000000', 'P114SI{i+1}_{SUF}', 1, 'DRAFT', {owner}, {dept}, '0', now())")
        elif table == "pu_contract":
            psql(f"INSERT INTO pu_contract (contract_id, tenant_id, contract_no, contract_name, vendor_id, status, create_by, create_dept, del_flag, create_time) "
                 f"VALUES ({rid}, '000000', 'P114PC{i+1}_{SUF}', 'P114采购合同{i+1}', 1, 'DRAFT', {owner}, {dept}, '0', now())")
        elif table == "pu_invoice":
            psql(f"INSERT INTO pu_invoice (invoice_id, tenant_id, invoice_no, supplier_invoice_no, vendor_id, status, create_by, create_dept, del_flag, create_time) "
                 f"VALUES ({rid}, '000000', 'P114PI{i+1}_{SUF}', 'P114SUP{i+1}_{SUF}', 1, 'DRAFT', {owner}, {dept}, '0', now())")
        elif table == "pu_purchase_return":
            psql(f"INSERT INTO pu_purchase_return (return_id, tenant_id, return_no, vendor_id, status, create_by, create_dept, del_flag, create_time) "
                 f"VALUES ({rid}, '000000', 'P114PR{i+1}_{SUF}', 1, 'DRAFT', {owner}, {dept}, '0', now())")


def cleanup_fixtures():
    for doc in DOCS:
        key, table, pk, line_table, fk, owner_col, dept_col, base, *_ = doc
        psql(f"DELETE FROM {line_table} WHERE {fk} BETWEEN {base+1} AND {base+99}")
        psql(f"DELETE FROM {table} WHERE {pk} BETWEEN {base+1} AND {base+99}")
        for rid in created[key]:
            psql(f"DELETE FROM {line_table} WHERE {fk}={rid}")
            psql(f"DELETE FROM {table} WHERE {pk}={rid}")


try:
    cleanup_fixtures()
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")

    # 部门 / 菜单 / 作用域 / 部门授权夹具
    psql(
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_ROOT}, '000000', 0, '0', 'Phase114Root', 0, '0', '0', 'P114ROOT') ON CONFLICT (dept_id) DO NOTHING;"
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_CHILD}, '000000', {DEPT_ROOT}, '0,{DEPT_ROOT}', 'Phase114Child', 0, '0', '0', 'P114CHILD');"
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_HIDDEN}, '000000', 0, '0', 'Phase114Hidden', 0, '0', '0', 'P114HID');"
    )
    for m in MENUS:
        psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {m}) ON CONFLICT DO NOTHING;")
    for resource, sid in SCOPES.items():
        psql(f"INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
             f"VALUES ({sid}, '000000', 'buyer', '{resource}', 'SELF', 'phase114', 1, now(), now())")
    psql(f"DELETE FROM sys_role_dept WHERE role_id={ROLE_BUYER} AND dept_id={DEPT_CHILD};"
         f"INSERT INTO sys_role_dept (role_id, dept_id) VALUES ({ROLE_BUYER}, {DEPT_CHILD}) ON CONFLICT DO NOTHING;")

    # 每张表 3 条夹具：本人、仅子部门可见、隐藏部门
    owner_rows = [(USER_BUYER, DEPT_ROOT), (USER_OTHER, DEPT_CHILD), (USER_OTHER, DEPT_HIDDEN)]
    for doc in DOCS:
        fixture_insert(doc, owner_rows)

    # 买家菜单访问校验
    st, r = call(DOCS[0][8], token=buyer)
    check("buyer granted sales menus (quotation list accessible)", st == 200, f"{st} {str(r)[:200]}")

    for scope_name in ["SELF", "DEPT", "CUSTOM", "ALL"]:
        for doc in DOCS:
            resource, table, pk, line_table, fk, owner_col, dept_col, base, list_path, export_path, create_path, create_body = doc
            set_scope(resource, scope_name)
            exp = expected_counts(table, owner_col, dept_col)
            st, r = call(list_path, token=buyer)
            ids = ids_of(r, pk)
            i_self, i_dept, i_hidden = base + 1, base + 2, base + 3
            ok = st == 200 and total_of(r) == exp[scope_name]
            check(f"{resource} {scope_name}: total matches SQL expectation ({exp[scope_name]})", ok,
                  f"st={st} api_total={total_of(r)} exp={exp[scope_name]} err={r.get('error') if isinstance(r, dict) else ''}")
            tag = f"{resource} {scope_name}"
            if scope_name == "SELF":
                check(f"{tag}: fixture self visible, dept/hidden excluded",
                      (i_self in ids) and (i_dept not in ids) and (i_hidden not in ids),
                      f"self={i_self in ids} dept={i_dept in ids} hidden={i_hidden in ids}")
            elif scope_name == "DEPT":
                check(f"{tag}: fixture self+child-dept visible, hidden excluded",
                      (i_self in ids) and (i_dept in ids) and (i_hidden not in ids),
                      f"self={i_self in ids} dept={i_dept in ids} hidden={i_hidden in ids}")
            elif scope_name == "CUSTOM":
                check(f"{tag}: fixture custom-dept only visible",
                      (i_self not in ids) and (i_dept in ids) and (i_hidden not in ids),
                      f"self={i_self in ids} dept={i_dept in ids} hidden={i_hidden in ids}")
            else:
                check(f"{tag}: all 3 fixtures visible",
                      all(x in ids for x in (i_self, i_dept, i_hidden)),
                      f"{[x for x in (i_self, i_dept, i_hidden) if x in ids]}")
            if scope_name == "SELF":
                st_e, raw = call(export_path, "POST", {}, token=buyer, raw=True)
                check(f"{resource} export under SELF returns xlsx 200", st_e == 200 and raw[:2] == b"PK",
                      f"st={st_e} head={raw[:20]!r}")

    # admin 不受作用域影响（此时最后一个 scope 为 ALL，再明确恢复 ALL）
    for doc in DOCS:
        resource, table, pk, line_table, fk, owner_col, dept_col, base, list_path, *_ = doc
        set_scope(resource, "ALL")
        exp_all = expected_counts(table, owner_col, dept_col)["ALL"]
        st, r = call(list_path, token=admin)
        check(f"admin sees all {resource} (no scope restriction)", st == 200 and total_of(r) == exp_all,
              f"st={st} api={total_of(r)} exp={exp_all}")

    # 创建归属：buyer 创建 7 类单据，create_by/create_dept=2/103，销售三单 sales_rep_id=2
    for doc in DOCS:
        resource, table, pk, line_table, fk, owner_col, dept_col, base, list_path, export_path, create_path, create_body = doc
        set_scope(resource, "ALL")
        st, r = call(create_path, "POST", dict(create_body), token=buyer)
        data = (r or {}).get("data") or {}
        new_id = data.get(pk)
        if new_id:
            created[resource].append(int(new_id))
        own_sql = f"SELECT COALESCE(create_by::text,'')||'|'||COALESCE(create_dept::text,'')||'|'||COALESCE({owner_col}::text,'') FROM {table} WHERE {pk}={int(new_id or 0)}"
        own = psql(own_sql)
        expected_owner = "2|103|2" if owner_col == "sales_rep_id" else "2|103|2"
        check(f"{resource} create records owner from auth ({expected_owner})", st == 200 and bool(new_id) and own == expected_owner,
              f"st={st} id={new_id} own={own} resp={str(r)[:200]}")

finally:
    cleanup_fixtures()
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    psql(f"DELETE FROM sys_role_dept WHERE role_id={ROLE_BUYER} AND dept_id={DEPT_CHILD}")
    for m in MENUS:
        if not menu_preexisted.get(m):
            psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")
    if not dept_root_preexisted:
        psql(f"DELETE FROM sys_dept WHERE dept_id={DEPT_ROOT} AND dept_code='P114ROOT'")

print(f"Day 113 phase114 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
