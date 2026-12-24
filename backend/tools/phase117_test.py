#!/usr/bin/env python3
"""hede_ERP Day 116 作用域扩表第三轮验证（phase117）：
财务/质检/设备 7 张 BillSpec 表接入行级数据作用域：
  gl_voucher、fin_receipt、fa_asset、qc_iqc、qc_ipqc、qc_oqc、eq_equipment
- 列表/详情/创建/更新/删除均带 SELF/DEPT/CUSTOM/ALL 过滤与越权 403；
- 创建按当前登录用户写入 create_by/create_dept；admin 不受限；
- 自定义动作（凭证过账、收款确认、资产处置、IQC/IPQC/OQC 判定）同样做归属校验；
- 凭证/收款单导出走 scoped 版本返回 xlsx。
前置：后端 127.0.0.1:8082 + PostgreSQL。用法：python3 backend/tools/phase117_test.py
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
MENUS = [302, 303, 741, 730, 731, 732, 733, 752, 753, 754, 755, 796, 797, 798, 799, 800, 801, 802, 803, 541, 542, 543, 544, 545, 546]

# key, table, pk_col, api_base(list/get/create/update/remove root), resource, mutate_field, response_id_key, is_root_update
RESOURCES = [
    ("gl_voucher", "gl_voucher", "voucher_id", "/api/v1/erp/fin/gl/voucher", "gl_voucher", "remark", "voucher_id", True),
    ("fin_receipt", "fin_receipt", "receipt_id", "/api/v1/erp/fin/arap/receipt", "fin_receipt", "remark", "receipt_id", True),
    ("fa_asset", "fa_asset", "asset_id", "/api/v1/erp/fin/assets", "fa_asset", "location", "asset_id", False),
    ("qc_iqc", "qc_iqc", "iqc_id", "/api/v1/erp/qc/iqcs", "qc_iqc", "remark", "iqc_id", False),
    ("qc_ipqc", "qc_ipqc", "ipqc_id", "/api/v1/erp/qc/ipqc", "qc_ipqc", "remark", "ipqc_id", False),
    ("qc_oqc", "qc_oqc", "oqc_id", "/api/v1/erp/qc/oqc", "qc_oqc", "remark", "oqc_id", False),
    ("eq_equipment", "eq_equipment", "equipment_id", "/api/v1/erp/eq/equipments", "eq_equipment", "location", "equipment_id", False),
]
SCOPES = {r[4]: 992171 + i for i, r in enumerate(RESOURCES)}
created_ids = {r[1]: [] for r in RESOURCES}
ACCOUNTS = []


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def raw_call(path, method="GET", body=None, token=None):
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
            return resp.status, resp.read()
    except urllib.error.HTTPError as err:
        return err.code, err.read()


def call(path, method="GET", body=None, token=None):
    st, raw = raw_call(path, method, body, token)
    text = raw.decode("utf-8", "replace")
    try:
        return st, json.loads(text)
    except Exception:
        return st, {"raw": text[:200]}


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
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase117-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def payload(key, idx):
    marker = f"P117{idx}{SUF}"
    if key == "gl_voucher":
        return {
            "voucherDate": "2026-12-24", "remark": marker,
            "lines": [
                {"accountId": int(ACCOUNTS[0]), "debit": "100", "credit": "0"},
                {"accountId": int(ACCOUNTS[1]), "debit": "0", "credit": "100"},
            ],
        }
    if key == "fin_receipt":
        return {"direction": "IN", "amount": "100", "payerName": marker, "remark": marker}
    if key == "fa_asset":
        return {
            "assetNo": f"P117-A-{idx}-{SUF}", "assetName": f"P117资产{idx}", "categoryId": 1,
            "originalValue": "1000", "usefulLife": 5, "cumulativeDepreciation": "0", "netBookValue": "1000",
            "location": marker,
        }
    if key == "qc_iqc":
        return {"materialId": 2, "quantity": "10", "autoAql": False, "sampleQty": "5", "acceptQty": "1", "rejectQty": "2", "remark": marker}
    if key == "qc_ipqc":
        return {"mesWoId": 1, "materialId": 2, "inspectionQty": "10", "autoAql": False, "sampleQty": "5", "acceptQty": "1", "rejectQty": "2", "remark": marker}
    if key == "qc_oqc":
        return {"materialId": 2, "quantity": "10", "autoAql": False, "sampleQty": "5", "acceptQty": "1", "rejectQty": "2", "remark": marker}
    return {"equipmentCode": f"P117-E-{idx}-{SUF}", "equipmentName": f"P117设备{idx}", "location": marker}


def create_row(key, idx, token):
    item = next(r for r in RESOURCES if r[0] == key)
    api_base, id_key = item[3], item[6]
    st, r = call(api_base, "POST", payload(key, idx), token)
    rid = ((r or {}).get("data") or {}).get(id_key) if isinstance(r, dict) else None
    if rid is not None:
        created_ids[item[1]].append(int(rid))
    return st, r, rid


def update_url(item, rid):
    key, table, pk, api_base, resource, field, id_key, is_root = item
    return api_base if is_root else f"{api_base}/{rid}"


def detail_url(item, rid):
    return f"{item[3]}/{rid}"


def mutate_body(data, field, marker):
    body = {k: v for k, v in (data or {}).items() if k != "lines"}
    body[field] = marker
    if "lines" in (data or {}):
        # 根更新也需要主键字段，详情已含
        pass
    return body


def cleanup():
    for key, table, pk, *_ in RESOURCES:
        ids = created_ids.get(table) or []
        if ids:
            uniq = ",".join(str(i) for i in sorted(set(ids)))
            if table == "gl_voucher":
                psql(f"DELETE FROM gl_voucher_line WHERE voucher_id IN ({uniq})")
            psql(f"DELETE FROM {table} WHERE {pk} IN ({uniq})")


admin = login("admin")
buyer = login("buyer")
check("admin & buyer login", bool(admin) and bool(buyer))
acc = psql("SELECT account_id FROM gl_account WHERE del_flag='0' ORDER BY account_id LIMIT 2").split()
ACCOUNTS.extend(acc if len(acc) >= 2 else ["1", "2"])

dept_root_preexisted = psql(f"SELECT 1 FROM sys_dept WHERE dept_id={DEPT_ROOT}") == "1"
menu_preexisted = {m: psql(f"SELECT 1 FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}") == "1" for m in MENUS}

try:
    cleanup()
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")
    psql(
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_ROOT}, '000000', 0, '0', 'Phase117Root', 0, '0', '0', 'P117ROOT') ON CONFLICT (dept_id) DO NOTHING;"
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_CHILD}, '000000', {DEPT_ROOT}, '0,{DEPT_ROOT}', 'Phase117Child', 0, '0', '0', 'P117CHILD');"
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_HIDDEN}, '000000', 0, '0', 'Phase117Hidden', 0, '0', '0', 'P117HID');"
    )
    for m in MENUS:
        psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {m}) ON CONFLICT DO NOTHING;")
    for resource, sid in SCOPES.items():
        psql(f"INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
             f"VALUES ({sid}, '000000', 'buyer', '{resource}', 'SELF', 'phase117', 1, now(), now())")

    # 夹具：每资源 3 行（本人 / 同部门他人 / 隐藏部门）
    owners = [(USER_BUYER, DEPT_ROOT), (USER_OTHER, DEPT_CHILD), (USER_OTHER, DEPT_HIDDEN)]
    fixtures = {}
    for item in RESOURCES:
        key, table, pk = item[0], item[1], item[2]
        ids = []
        for idx, (owner, dept) in enumerate(owners):
            st, r, rid = create_row(key, idx, admin)
            if st != 200 or rid is None:
                check(f"{key} fixture create #{idx}", False, f"{st} {str(r)[:200]}")
                continue
            psql(f"UPDATE {table} SET create_by={owner}, create_dept={dept} WHERE {pk}={rid}")
            ids.append(int(rid))
        fixtures[key] = ids
        check(f"{key} 3 fixtures ready", len(ids) == 3, ids)

    for item in RESOURCES:
        key, table, pk, api_base, resource, field, id_key, is_root = item
        ids = fixtures.get(key) or []
        if len(ids) != 3:
            continue
        self_id, dept_id, hidden_id = ids
        buyer_created_id = None

        # 列表 SELF：total 与 SQL 口径一致（仅 create_by=2）
        st, r = call(f"{api_base}/list?page=1&pageSize=500" if not api_base.endswith("/assets") and not api_base.endswith("/equipments") and "/qc/" not in api_base else f"{api_base}?page=1&pageSize=500", token=buyer)
        api_total = int((((r or {}).get("data") or {}).get("total")) or 0) if isinstance(r, dict) else -1
        exp_self = int(psql(f"SELECT count(*) FROM {table} WHERE tenant_id='000000' AND del_flag='0' AND create_by={USER_BUYER}") or 0)
        check(f"{key} SELF: list total matches SQL ({exp_self})", st == 200 and api_total == exp_self, f"st={st} api={api_total} exp={exp_self} resp={str(r)[:160]}")

        # 详情
        st, r = call(detail_url(item, self_id), token=buyer)
        check(f"{key} SELF: detail own 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:160]}")
        st, r = call(detail_url(item, dept_id), token=buyer)
        check(f"{key} SELF: detail same-dept other 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(detail_url(item, hidden_id), token=buyer)
        check(f"{key} SELF: detail hidden 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(detail_url(item, 999999999), token=buyer)
        check(f"{key} SELF: detail nonexistent 404", st == 404, f"{st} {str(r)[:160]}")

        # 更新：越权 403 且数据不变；本人 200 且持久化
        _, dept_detail = call(detail_url(item, dept_id), token=admin)
        st, r = call(update_url(item, dept_id), "PUT", mutate_body(dept_detail.get("data"), field, "P117HACK"), token=buyer)
        check(f"{key} SELF: update other's record 403", st == 403, f"{st} {str(r)[:160]}")
        val_dept = psql(f"SELECT COALESCE({field},'') FROM {table} WHERE {pk}={dept_id}")
        check(f"{key} SELF: denied update leaves data untouched", not val_dept.startswith("P117HACK"), val_dept)

        _, self_detail = call(detail_url(item, self_id), token=admin)
        st, r = call(update_url(item, self_id), "PUT", mutate_body(self_detail.get("data"), field, "P117UPDATED"), token=buyer)
        val_self = psql(f"SELECT COALESCE({field},'') FROM {table} WHERE {pk}={self_id}")
        check(f"{key} SELF: update own record 200 and persisted", st == 200 and r.get("ok") is True and val_self == "P117UPDATED",
              f"{st} val={val_self} resp={str(r)[:200]}")

        # 删除：他人 403；本人 200 后详情 404
        st, r = call(detail_url(item, dept_id), "DELETE", token=buyer)
        check(f"{key} SELF: delete other's record 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(detail_url(item, self_id), "DELETE", token=buyer)
        st_after, _ = call(detail_url(item, self_id), token=buyer)
        check(f"{key} SELF: delete own 200 then detail 404", st == 200 and st_after == 404, f"del={st} after={st_after} {str(r)[:160]}")

        # 创建：buyer SELF 新建写入 create_by=2 / create_dept=103
        st, r, new_id = create_row(key, 9, buyer)
        buyer_created_id = new_id
        if new_id is not None:
            vals = psql(f"SELECT COALESCE(create_by::text,'')||'|'||COALESCE(create_dept::text,'') FROM {table} WHERE {pk}={new_id}")
            check(f"{key} SELF: create writes owner/dept (2|103)", st == 200 and vals == "2|103", f"st={st} owner_dept={vals} resp={str(r)[:160]}")
        else:
            check(f"{key} SELF: create writes owner/dept (2|103)", False, f"st={st} resp={str(r)[:200]}")

        # ALL：buyer 与 admin 可访问隐藏记录；buyer 列表 total 与全表一致
        psql(f"UPDATE sys_data_scope SET scope_type='ALL' WHERE scope_id={SCOPES[resource]}")
        st, r = call(detail_url(item, hidden_id), token=buyer)
        check(f"{key} ALL: buyer detail hidden 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:160]}")
        st, r = call(detail_url(item, hidden_id), token=admin)
        check(f"{key} admin: detail hidden 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:160]}")
        list_url = f"{api_base}/list?page=1&pageSize=500" if is_root else f"{api_base}?page=1&pageSize=500"
        st, r = call(list_url, token=buyer)
        api_total = int((((r or {}).get("data") or {}).get("total")) or 0) if isinstance(r, dict) else -1
        exp_all = int(psql(f"SELECT count(*) FROM {table} WHERE tenant_id='000000' AND del_flag='0'") or 0)
        check(f"{key} ALL: list total matches SQL ({exp_all})", st == 200 and api_total == exp_all, f"st={st} api={api_total} exp={exp_all}")

    # 自定义动作/判定越权校验（隐藏部门记录应 403，证明不是路由权限 403：buyer 已具备对应权限点）
    voucher_hidden = fixtures.get("gl_voucher", [0, 0, 0])[2]
    receipt_hidden = fixtures.get("fin_receipt", [0, 0, 0])[2]
    asset_hidden = fixtures.get("fa_asset", [0, 0, 0])[2]
    iqc_hidden = fixtures.get("qc_iqc", [0, 0, 0])[2]
    ipqc_hidden = fixtures.get("qc_ipqc", [0, 0, 0])[2]
    oqc_hidden = fixtures.get("qc_oqc", [0, 0, 0])[2]
    for name, path, method, body in [
        ("gl_voucher post", f"/api/v1/erp/fin/gl/voucher/post/{voucher_hidden}", "PUT", None),
        ("fin_receipt confirm", f"/api/v1/erp/fin/arap/receipt/confirm/{receipt_hidden}", "PUT", None),
        ("fa_asset dispose", f"/api/v1/erp/fin/assets/{asset_hidden}/actions/dispose", "POST", {}),
        ("qc_iqc judge", f"/api/v1/erp/qc/iqcs/{iqc_hidden}/judge", "POST", {"defectQty": 0}),
        ("qc_ipqc judge", f"/api/v1/erp/qc/ipqc/{ipqc_hidden}/judge", "POST", {"defectQty": 0}),
        ("qc_oqc judge", f"/api/v1/erp/qc/oqc/{oqc_hidden}/judge", "POST", {"defectQty": 0}),
    ]:
        psql("UPDATE sys_data_scope SET scope_type='SELF' WHERE role_key='buyer'")
        st, r = call(path, method, body, buyer)
        check(f"{name}: hidden record blocked by data scope 403", st == 403 and (not isinstance(r, dict) or "数据" in str(r.get("error", "")) or "权限" in str(r.get("error", ""))),
              f"{st} {str(r)[:160]}")

    # 导出：凭证 / 收款单 scoped 导出 200 且返回非空 xlsx（ZIP 头 PK）
    psql("UPDATE sys_data_scope SET scope_type='SELF' WHERE role_key='buyer'")
    for name, url in [("gl_voucher", "/api/v1/erp/fin/gl/voucher/export"), ("fin_receipt", "/api/v1/erp/fin/arap/receipt/export")]:
        st, raw = raw_call(url, "POST", None, buyer)
        check(f"{name} SELF: export 200 xlsx", st == 200 and len(raw) > 1000 and raw[:2] == b"PK", f"st={st} len={len(raw)} head={raw[:8]!r}")

finally:
    cleanup()
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(x) for x in SCOPES.values())})")
    for m in MENUS:
        if not menu_preexisted.get(m):
            psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")
    if not dept_root_preexisted:
        psql(f"DELETE FROM sys_dept WHERE dept_id={DEPT_ROOT} AND dept_code='P117ROOT'")

print(f"Day 116 phase117 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
