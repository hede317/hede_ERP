#!/usr/bin/env python3
"""hede_ERP Wave 0 收尾验证：按钮权限后端强制校验、登录失败锁定、字典管理、参数管理。

前置：后端运行在 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true）、数据库已执行迁移 001~009。
用法：python3 backend/tools/phase4_test.py
"""
import json
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
ADMIN_TOKEN = None


def call(path, method="GET", body=None, token=None, lang=None):
    h = {"Content-Type": "application/json"}
    if token == "none":
        pass
    elif token:
        h["Authorization"] = "Bearer " + token
    elif ADMIN_TOKEN:
        h["Authorization"] = "Bearer " + ADMIN_TOKEN
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:280])


def login(username="admin", password="admin123", lang="zh", token="none"):
    _, c = call(f"/auth/code?lang={lang}", token="none")
    d = c["data"]
    _, r = call(
        "/auth/login",
        "POST",
        {"tenantId": "000000", "username": username, "password": password, "code": d["debugCode"], "uuid": d["uuid"]},
        token=token,
        lang=lang,
    )
    tok = (r.get("data") or {}).get("access_token") if r.get("code") == 200 else None
    return tok, r


def main():
    global ADMIN_TOKEN
    admin, _ = login("admin")
    ADMIN_TOKEN = admin
    buyer, _ = login("buyer")
    keeper, _ = login("keeper")
    finance, _ = login("finance")
    check("demo logins", all([admin, buyer, keeper, finance]))

    # 预清理
    for u in call("/api/v1/system/users?page=1&pageSize=100")[1]["data"]["items"]:
        if u["user_name"] in ("puro", "lockuser", "dictviewer"):
            call(f"/api/v1/system/users/{u['user_id']}", "DELETE")
    for r in call("/api/v1/system/roles?page=1&pageSize=100")[1]["data"]["items"]:
        if r["role_key"] in ("pu_ro", "dict_view"):
            call(f"/api/v1/system/roles/{r['role_id']}", "DELETE")
    for tp in call("/api/v1/system/dicts/types?page=1&pageSize=100")[1]["data"]["items"]:
        if tp["dict_type"].startswith("erp_test_dict"):
            for d in call(f"/api/v1/system/dicts/data?dictType={tp['dict_type']}&page=1&pageSize=100")[1]["data"]["items"]:
                call(f"/api/v1/system/dicts/data/{d['dict_code']}", "DELETE")
            call(f"/api/v1/system/dicts/types/{tp['dict_id']}", "DELETE")
    for cfg in call("/api/v1/system/configs?page=1&pageSize=100")[1]["data"]["items"]:
        if cfg["config_key"] == "test.tmp.key":
            call(f"/api/v1/system/configs/{cfg['config_id']}", "DELETE")

    print("== 按钮级权限：后端强制校验 ==")
    options = call("/api/v1/erp/common/options")[1]["data"]
    vendor = options["vendors"][0]
    material = options["materials"][0]
    warehouse = options["warehouses"][0]
    client = options["clients"][0]
    po_body = {"vendorId": vendor["vendor_id"], "lines": [{"materialId": material["material_id"], "quantity": "1", "unitPrice": "2.50"}]}
    st, r = call("/api/v1/erp/pu/orders", "POST", po_body, token=buyer)
    check("buyer (has pu:order:add) can create PO", st == 200, r)
    po_id = r["data"]["order_id"] if st == 200 else 0
    st, r = call("/api/v1/erp/pu/orders/" + str(po_id), "PUT", po_body, token=keeper)
    check("keeper (no pu:order:edit) edit PO 403", st == 403, (st, r))
    st, _ = call("/api/v1/erp/pu/orders/" + str(po_id), "DELETE", token=keeper)
    check("keeper (no pu:order:delete) delete PO 403", st == 403)
    st, _ = call("/api/v1/erp/pu/orders/" + str(po_id) + "/confirm", "POST", token=keeper)
    check("keeper (no pu:order:confirm) confirm PO 403", st == 403)
    st, _ = call("/api/v1/erp/pu/orders/" + str(po_id) + "/cancel", "POST", token=keeper)
    check("keeper (no pu:order:cancel) cancel PO 403", st == 403)

    # 只读角色：有列表权限、无任何按钮权限
    role = call("/api/v1/system/roles", "POST", {"roleName": "采购只读", "roleKey": "pu_ro", "roleSort": 21, "menuIds": [1, 100, 500, 501]})[1]["data"]
    call("/api/v1/system/users", "POST", {"userName": "puro", "nickName": "采购只读", "password": "view1234", "roleIds": [role["role_id"]]})
    puro, _ = login("puro", "view1234")
    st, _ = call("/api/v1/erp/pu/orders?page=1&pageSize=1", token=puro)
    check("readonly role can list PO", st == 200)
    st, r = call("/api/v1/erp/pu/orders?lang=en", "POST", po_body, token=puro)
    check("readonly role create PO 403 localized", st == 403 and "permission" in (r.get("error") or "").lower(), (st, r))
    st, _ = call("/api/v1/erp/pu/orders/" + str(po_id), "PUT", po_body, token=puro)
    check("readonly role edit PO 403", st == 403)
    st, _ = call("/api/v1/erp/pu/orders/" + str(po_id) + "/confirm", "POST", token=puro)
    check("readonly role confirm PO 403", st == 403)
    st, _ = call("/api/v1/erp/pu/orders/" + str(po_id), "DELETE", token=puro)
    check("readonly role delete PO 403", st == 403)
    st, _ = call("/api/v1/erp/pu/orders", "POST", po_body, token=finance)
    check("finance (no pu perms) create PO 403", st == 403)

    # keeper：可建/取消/删除销售出库（有 erp:issue:* 按钮）
    issue_body = {"clientId": client["client_id"], "warehouseId": warehouse["warehouse_id"], "lines": [{"materialId": material["material_id"], "quantity": "1", "unitPrice": "1.00"}]}
    st, r = call("/api/v1/erp/wm/sales-issues", "POST", issue_body, token=keeper)
    check("keeper (has erp:issue:add) create issue", st == 200, r)
    issue_id = r["data"]["issue_id"] if st == 200 else 0
    st, _ = call(f"/api/v1/erp/wm/sales-issues/{issue_id}", "DELETE", token=keeper)
    check("keeper (has erp:issue:delete) delete draft issue", st == 200)
    st, r = call("/api/v1/erp/wm/sales-issues", "POST", issue_body, token=keeper)
    issue_id2 = r["data"]["issue_id"] if st == 200 else 0
    st, r = call(f"/api/v1/erp/wm/sales-issues/{issue_id2}/cancel", "POST", token=keeper)
    check("keeper (has erp:issue:cancel) cancel issue", st == 200 and r["data"]["status"] == "CANCELLED", r)
    st, _ = call("/api/v1/erp/wm/sales-issues", "POST", issue_body, token=buyer)
    check("buyer (no erp:issue:add) create issue 403", st == 403)

    # finance：可建/删科目（fin:account:add/delete）
    st, r = call("/api/v1/erp/fin/accounts", "POST", {"accountCode": "9988", "name": "临时测试科目", "accountType": "EXPENSE", "balanceDir": "DEBIT", "currency": "CNY"}, token=finance)
    check("finance (has fin:account:add) create account", st == 200, r)
    acc_id = r["data"]["account_id"] if st == 200 else 0
    st, _ = call(f"/api/v1/erp/fin/accounts/{acc_id}", "DELETE", token=finance)
    check("finance (has fin:account:delete) delete account", st == 200)
    st, _ = call("/api/v1/erp/fin/accounts", "POST", {"accountCode": "9987", "name": "x"}, token=buyer)
    check("buyer create account 403", st == 403)
    # buyer 清理自己创建的 PO（有 pu:order:delete）
    st, _ = call(f"/api/v1/erp/pu/orders/{po_id}", "DELETE", token=buyer)
    check("buyer (has pu:order:delete) delete draft PO", st == 200)

    print("== 登录失败锁定 ==")
    call("/api/v1/system/users", "POST", {"userName": "lockuser", "nickName": "锁定测试", "password": "lock1234", "roleIds": [4]})
    for i in range(5):
        _, r = login("lockuser", "bad-password")
        if i == 0:
            check("wrong password rejected", r.get("code") == 500 and "密码" in (r.get("msg") or ""), r)
    tok, r = login("lockuser", "lock1234", lang="zh")
    check("6th attempt with correct password is locked (zh)", tok is None and "锁定" in (r.get("msg") or ""), r)
    tok, r = login("lockuser", "lock1234", lang="en")
    check("locked message localized (en)", tok is None and "locked" in (r.get("msg") or "").lower(), r)
    tok, r = login("buyer", "admin123")
    check("other accounts unaffected by lock", bool(tok))

    print("== 字典管理 ==")
    st, r = call("/api/v1/system/dicts/types?page=1&pageSize=50")
    types = r["data"]["items"]
    check("dict types seeded", st == 200 and r["data"]["total"] >= 3 and any(x["dict_type"] == "sys_normal_disable" and x["data_count"] == 2 for x in types), [(x["dict_type"], x["data_count"]) for x in types])
    st, r = call("/api/v1/dict/erp_receipt_type", token=buyer)
    check("dict by type available to any user", st == 200 and len(r["data"]["items"]) == 2 and r["data"]["items"][0]["dict_label"] == "银行", r)
    st, _ = call("/api/v1/dict/erp_receipt_type", token="none")
    check("dict by type requires auth", st == 401)
    st, _ = call("/api/v1/system/dicts/types", token=buyer)
    check("dict admin API forbidden for buyer", st == 403)
    st, r = call("/api/v1/system/dicts/types", "POST", {"dictName": "测试字典", "dictType": "erp_test_dict", "remark": "tmp"})
    check("create dict type", st == 200 and r["data"]["dict_type"] == "erp_test_dict", r)
    tid = r["data"]["dict_id"] if st == 200 else 0
    st, r = call("/api/v1/system/dicts/types", "POST", {"dictName": "dup", "dictType": "erp_test_dict"})
    check("duplicate dict type rejected", st == 400, r)
    st, r = call("/api/v1/system/dicts/types", "POST", {"dictName": "", "dictType": ""})
    check("dict type required validated", st == 400, r)
    st, r = call("/api/v1/system/dicts/data", "POST", {"dictType": "erp_test_dict", "dictLabel": "选项A", "dictValue": "A", "dictSort": 1, "listClass": "primary", "isDefault": "Y"})
    check("create dict data A", st == 200 and r["data"]["dict_label"] == "选项A", r)
    da = r["data"]["dict_code"] if st == 200 else 0
    st, r = call("/api/v1/system/dicts/data", "POST", {"dictType": "erp_test_dict", "dictLabel": "选项B", "dictValue": "B", "dictSort": 2})
    db_code = r["data"]["dict_code"] if st == 200 else 0
    check("create dict data B", st == 200, r)
    st, r = call("/api/v1/system/dicts/data", "POST", {"dictType": "no_such_type", "dictLabel": "x", "dictValue": "x"})
    check("dict data of unknown type rejected", st == 404, r)
    st, r = call("/api/v1/system/dicts/data?dictType=erp_test_dict&page=1&pageSize=20")
    check("list dict data by type", st == 200 and r["data"]["total"] == 2, r["data"].get("total"))
    st, r = call(f"/api/v1/system/dicts/data/{da}", "PUT", {"dictLabel": "选项A改", "dictValue": "A", "listClass": "success"})
    check("update dict data", st == 200 and r["data"]["dict_label"] == "选项A改" and r["data"]["list_class"] == "success", r)
    st, r = call(f"/api/v1/system/dicts/types/{tid}", "PUT", {"dictType": "erp_test_dict2"})
    check("rename dict type cascades to data", st == 200 and r["data"]["dict_type"] == "erp_test_dict2" and r["data"]["data_count"] == 2, r)
    st, r = call("/api/v1/dict/erp_test_dict2", token=buyer)
    check("dict lookup follows renamed type", st == 200 and len(r["data"]["items"]) == 2, r)
    st, r = call(f"/api/v1/system/dicts/types/{tid}", "DELETE")
    check("delete dict type with data rejected", st == 400 and "字典数据" in (r.get("error") or ""), r)
    st, _ = call(f"/api/v1/system/dicts/data/{da}", "DELETE")
    check("delete dict data A", st == 200)
    st, _ = call(f"/api/v1/system/dicts/data/{db_code}", "DELETE")
    check("delete dict data B", st == 200)
    st, _ = call(f"/api/v1/system/dicts/types/{tid}", "DELETE")
    check("delete empty dict type", st == 200)

    print("== 参数管理 ==")
    st, r = call("/api/v1/system/configs?page=1&pageSize=50")
    check("configs seeded", st == 200 and r["data"]["total"] >= 3 and any(x["config_key"] == "system.site.name" and x["config_value"] == "hede_ERP" for x in r["data"]["items"]), r["data"].get("total"))
    st, _ = call("/api/v1/system/configs", token=buyer)
    check("configs admin API forbidden for buyer", st == 403)
    st, r = call("/api/v1/system/configs", "POST", {"configName": "测试参数", "configKey": "test.tmp.key", "configValue": "v1", "configType": "N", "remark": "tmp"})
    check("create config", st == 200 and r["data"]["config_value"] == "v1", r)
    cid = r["data"]["config_id"] if st == 200 else 0
    st, r = call("/api/v1/system/configs", "POST", {"configName": "dup", "configKey": "test.tmp.key"})
    check("duplicate config key rejected", st == 400, r)
    st, r = call("/api/v1/system/configs?lang=zh", "POST", {"configName": "", "configKey": ""})
    check("config required validated (zh)", st == 400 and "不能为空" in (r.get("error") or ""), r)
    st, r = call(f"/api/v1/system/configs/{cid}", "PUT", {"configValue": "v2", "configType": "Y"})
    check("update config", st == 200 and r["data"]["config_value"] == "v2" and r["data"]["config_type"] == "Y", r)
    st, r = call("/api/v1/system/configs?keyword=test.tmp.key")
    check("config keyword search", st == 200 and r["data"]["total"] == 1 and r["data"]["items"][0]["config_value"] == "v2", r["data"])
    st, _ = call(f"/api/v1/system/configs/{cid}", "DELETE")
    check("delete config", st == 200)
    st, _ = call(f"/api/v1/system/configs/{cid}", "DELETE")
    check("delete missing config 404", st == 404)

    print("== 操作日志记录按钮校验后的写入 ==")
    st, r = call("/api/v1/system/oper-logs?keyword=configs&page=1&pageSize=5")
    check("oper logs include config writes", st == 200 and r["data"]["total"] >= 2 and any("/configs" in (x.get("oper_url") or "") for x in r["data"]["items"]), r["data"].get("total"))
    st, r = call("/api/v1/system/login-logs?keyword=lockuser&page=1&pageSize=10")
    check("login logs include lockuser failures", st == 200 and r["data"]["total"] >= 7, r["data"].get("total"))

    # 清理临时用户/角色
    for u in call("/api/v1/system/users?page=1&pageSize=100")[1]["data"]["items"]:
        if u["user_name"] in ("puro", "lockuser"):
            call(f"/api/v1/system/users/{u['user_id']}", "DELETE")
    for r in call("/api/v1/system/roles?page=1&pageSize=100")[1]["data"]["items"]:
        if r["role_key"] == "pu_ro":
            call(f"/api/v1/system/roles/{r['role_id']}", "DELETE")

    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
