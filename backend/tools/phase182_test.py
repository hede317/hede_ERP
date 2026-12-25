#!/usr/bin/env python3
"""hede_ERP Day 181 全业务表数据作用域验证（phase182）：
- generic 通用接口（bd_client）与 table_core 通用接口（mes/eq/equipment）统一接入行级作用域；
- 列表/详情/更新/删除按 SELF / DEPT / ALL 过滤，越权 403；
- 非 admin 创建时强制写入自己的 create_by/create_dept，忽略伪造归属。
前置：后端 127.0.0.1:8082 + PostgreSQL。用法：python3 backend/tools/phase182_test.py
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
SUF = str(int(time.time()))[-7:]

USER_BUYER = 2
USER_OTHER = 993101
DEPT_ROOT = 103
DEPT_CHILD = 993104
DEPT_HIDDEN = 993199
SCOPE_IDS = {"bd_client": 992180, "ai_sql_example": 992181}

TARGETS = [
    {
        "key": "generic",
        "table": "bd_client",
        "pk": "client_id",
        "base": "/api/v1/generic/bd_client",
        "list_suffix": "",
        "update_root": False,
        "field": "remark",
        "missing_status": 404,
        "create": lambda i: {"client_code": f"P182-{i}-{SUF}", "client_name": f"P182客户{i}"},
    },
    {
        "key": "table_core",
        "table": "ai_sql_example",
        "pk": "id",
        "base": "/api/v1/ai/sql-example",
        "list_suffix": "/list",
        "update_root": True,
        "field": "description",
        "missing_status": 200,
        "create": lambda i: {"question": f"P182问题{i}-{SUF}", "sql_template": "SELECT 1", "category": "P182"},
    },
]
cleanup_ids = {t["table"]: set() for t in TARGETS}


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
            raw = resp.read()
            status = resp.status
    except urllib.error.HTTPError as err:
        raw = err.read()
        status = err.code
    text = raw.decode("utf-8", "replace")
    try:
        return status, json.loads(text)
    except Exception:
        return status, {"raw": text[:200]}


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
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase182-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def items_of(r):
    data = (r or {}).get("data") if isinstance(r, dict) else None
    if isinstance(data, list):
        return data
    if isinstance(data, dict):
        return data.get("items") or []
    return []


def ids_of(r, pk):
    out = []
    for it in items_of(r):
        if isinstance(it, dict) and it.get(pk) is not None:
            out.append(str(it.get(pk)))
    return out


def rec_id(r, pk):
    data = (r or {}).get("data") if isinstance(r, dict) else None
    if isinstance(data, dict):
        return data.get(pk) or data.get("id")
    return None


def cleanup():
    psql(f"DELETE FROM sys_data_scope WHERE scope_id IN ({','.join(str(v) for v in SCOPE_IDS.values())})")
    for t in TARGETS:
        ids = cleanup_ids.get(t["table"]) or set()
        if ids:
            psql(f"DELETE FROM {t['table']} WHERE {t['pk']} IN ({','.join(sorted(ids))})")
    psql(f"DELETE FROM bd_client WHERE client_code LIKE 'P182-%{SUF}' OR client_code='P182PROBE'")
    psql(f"DELETE FROM ai_sql_example WHERE question LIKE 'P182%{SUF}'")
    psql(f"DELETE FROM sys_dept WHERE dept_id IN ({DEPT_CHILD},{DEPT_HIDDEN})")


created_root = False


def ensure_root_dept():
    global created_root
    if psql(f"SELECT 1 FROM sys_dept WHERE dept_id={DEPT_ROOT}") == "1":
        return
    psql(
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_ROOT}, '000000', 0, '0', 'Phase182Root', 0, '0', '0', 'P182ROOT') ON CONFLICT (dept_id) DO NOTHING"
    )
    created_root = True


admin = login("admin")
buyer = login("buyer")
check("admin & buyer login", bool(admin) and bool(buyer))

try:
    cleanup()
    ensure_root_dept()
    psql(
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_CHILD}, '000000', {DEPT_ROOT}, '0,{DEPT_ROOT}', 'Phase182Child', 0, '0', '0', 'P182CHILD') ON CONFLICT (dept_id) DO NOTHING;"
        f"INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) VALUES "
        f"({DEPT_HIDDEN}, '000000', 0, '0', 'Phase182Hidden', 0, '0', '0', 'P182HID') ON CONFLICT (dept_id) DO NOTHING;"
    )
    for resource, sid in SCOPE_IDS.items():
        psql(f"INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
             f"VALUES ({sid}, '000000', 'buyer', '{resource}', 'SELF', 'phase182', 1, now(), now())")

    fixtures = {}
    owners = [(USER_BUYER, DEPT_ROOT), (USER_OTHER, DEPT_ROOT), (USER_OTHER, DEPT_HIDDEN)]
    for t in TARGETS:
        ids = []
        for idx, (owner, dept) in enumerate(owners):
            payload = t["create"](idx)
            st, r = call(t["base"], "POST", payload, admin)
            rid = rec_id(r, t["pk"])
            check(f"{t['table']} fixture #{idx} create", st == 200 and rid is not None, f"{st} {str(r)[:220]}")
            if rid is None:
                continue
            rid_s = str(rid)
            cleanup_ids[t["table"]].add(rid_s)
            psql(f"UPDATE {t['table']} SET create_by={owner}, create_dept={dept} WHERE {t['pk']}={rid_s}")
            ids.append(rid_s)
        fixtures[t["table"]] = ids
        check(f"{t['table']} 3 fixtures ready", len(ids) == 3, ids)

    for t in TARGETS:
        table, pk, base = t["table"], t["pk"], t["base"]
        list_url = f"{base}{t.get('list_suffix', '')}?page=1&pageSize=1000"
        field = t.get("field", "remark")
        def update_url(rid):
            return base if t.get("update_root") else f"{base}/{rid}"
        ids = fixtures.get(table) or []
        if len(ids) != 3:
            continue
        own_id, dept_id, hidden_id = ids

        # ---------- SELF ----------
        st, r = call(list_url, token=buyer)
        got = ids_of(r, pk)
        check(f"{table} SELF: list only own", st == 200 and own_id in got and dept_id not in got and hidden_id not in got,
              f"st={st} got={got[:10]} own={own_id} dept={dept_id} hidden={hidden_id}")
        st, r = call(list_url, token=admin)
        got_admin = ids_of(r, pk)
        check(f"{table} admin list sees all fixtures", st == 200 and own_id in got_admin and dept_id in got_admin and hidden_id in got_admin,
              f"st={st} got={got_admin[:10]}")

        st, r = call(f"{base}/{own_id}", token=buyer)
        check(f"{table} SELF: detail own 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:160]}")
        st, r = call(f"{base}/{dept_id}", token=buyer)
        check(f"{table} SELF: detail same-dept other 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(f"{base}/{hidden_id}", token=buyer)
        check(f"{table} SELF: detail hidden 403", st == 403, f"{st} {str(r)[:160]}")
        st, r = call(f"{base}/999999999", token=buyer)
        if t.get("missing_status") == 200:
            check(f"{table} SELF: detail nonexistent returns null", st == 200 and r.get("data") is None, f"{st} {str(r)[:160]}")
        else:
            check(f"{table} SELF: detail nonexistent 404", st == 404, f"{st} {str(r)[:160]}")

        st, r = call(update_url(dept_id), "PUT", {field: "P182HACK", "id": dept_id} if t.get("update_root") else {field: "P182HACK"}, buyer)
        val = psql(f"SELECT COALESCE({field},'') FROM {table} WHERE {pk}={dept_id}")
        check(f"{table} SELF: update other 403", st == 403 and val != "P182HACK", f"{st} val={val} {str(r)[:120]}")
        st, r = call(update_url(hidden_id), "PUT", {field: "P182HACK", "id": hidden_id} if t.get("update_root") else {field: "P182HACK"}, buyer)
        check(f"{table} SELF: update hidden 403", st == 403, f"{st} {str(r)[:120]}")
        st, r = call(f"{base}/{hidden_id}", "DELETE", token=buyer)
        still = psql(f"SELECT 1 FROM {table} WHERE {pk}={hidden_id} AND del_flag='0'")
        check(f"{table} SELF: delete hidden 403", st == 403 and still == "1", f"{st} still={still}")

        st, r = call(update_url(own_id), "PUT", {field: "P182OWN", "id": own_id} if t.get("update_root") else {field: "P182OWN"}, buyer)
        val = psql(f"SELECT COALESCE({field},'') FROM {table} WHERE {pk}={own_id}")
        check(f"{table} SELF: update own 200 persisted", st == 200 and val == "P182OWN", f"{st} val={val} {str(r)[:140]}")

        # 非 admin 创建：伪造 create_by/create_dept 被忽略，强制写入本人/本部门
        payload = t["create"](99)
        payload.update({"create_by": 1, "create_dept": 1, field: "P182CREATE"})
        st, r = call(base, "POST", payload, buyer)
        new_id = rec_id(r, pk)
        owner_vals = psql(f"SELECT create_by||','||create_dept FROM {table} WHERE {pk}={new_id}") if new_id else ""
        if new_id:
            cleanup_ids[table].add(str(new_id))
        check(f"{table} buyer create own ownership (2,{DEPT_ROOT})", st == 200 and owner_vals == f"{USER_BUYER},{DEPT_ROOT}",
              f"{st} id={new_id} owner={owner_vals} {str(r)[:160]}")

        # ---------- DEPT ----------
        psql(f"UPDATE sys_data_scope SET scope_type='DEPT' WHERE scope_id={SCOPE_IDS[table]}")
        st, r = call(list_url, token=buyer)
        got = ids_of(r, pk)
        check(f"{table} DEPT: list own + same dept, hide hidden", st == 200 and own_id in got and dept_id in got and hidden_id not in got,
              f"st={st} got={got[:10]}")
        st, r = call(f"{base}/{dept_id}", token=buyer)
        check(f"{table} DEPT: detail same-dept other 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:140]}")
        st, r = call(update_url(dept_id), "PUT", {field: "P182DEPT", "id": dept_id} if t.get("update_root") else {field: "P182DEPT"}, buyer)
        val = psql(f"SELECT COALESCE({field},'') FROM {table} WHERE {pk}={dept_id}")
        check(f"{table} DEPT: update same-dept other 200", st == 200 and val == "P182DEPT", f"{st} val={val} {str(r)[:140]}")
        st, r = call(f"{base}/{hidden_id}", token=buyer)
        check(f"{table} DEPT: detail hidden 403", st == 403, f"{st} {str(r)[:140]}")
        st, r = call(update_url(hidden_id), "PUT", {field: "P182HACK", "id": hidden_id} if t.get("update_root") else {field: "P182HACK"}, buyer)
        check(f"{table} DEPT: update hidden 403", st == 403, f"{st} {str(r)[:140]}")
        st, r = call(f"{base}/{hidden_id}", "DELETE", token=buyer)
        check(f"{table} DEPT: delete hidden 403", st == 403, f"{st} {str(r)[:140]}")

        # ---------- ALL ----------
        psql(f"UPDATE sys_data_scope SET scope_type='ALL' WHERE scope_id={SCOPE_IDS[table]}")
        st, r = call(f"{base}/{hidden_id}", token=buyer)
        check(f"{table} ALL: detail hidden 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:140]}")
        st, r = call(list_url, token=buyer)
        got = ids_of(r, pk)
        check(f"{table} ALL: list sees all fixtures", st == 200 and own_id in got and dept_id in got and hidden_id in got, f"st={st} got={got[:10]}")

        # ---------- 回到 SELF 删除本人新建行 ----------
        psql(f"UPDATE sys_data_scope SET scope_type='SELF' WHERE scope_id={SCOPE_IDS[table]}")
        if new_id:
            st, r = call(f"{base}/{new_id}", "DELETE", token=buyer)
            raw = psql(f"SELECT COALESCE(del_flag,'') FROM {table} WHERE {pk}={new_id}")
            gone = psql(f"SELECT 1 FROM {table} WHERE {pk}={new_id} AND del_flag='0'") != "1"
            check(f"{table} SELF: delete own 200", st == 200 and (gone or raw == "1"), f"{st} del={raw} {str(r)[:140]}")
finally:
    cleanup()
    if created_root:
        psql(f"DELETE FROM sys_dept WHERE dept_id={DEPT_ROOT}")

print(f"\nDay181 phase test: {P} passed, {F} failed")
sys.exit(1 if F else 0)
