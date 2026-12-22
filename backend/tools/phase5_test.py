#!/usr/bin/env python3
"""hede_ERP Wave 1-1 采购申请接口验证：草稿/提交/审批（逐行批准数量）/驳回/转采购订单/取消/删除与权限。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true）、迁移 001~010。
用法：python3 backend/tools/phase5_test.py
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


def login(username="admin", password="admin123", lang="zh"):
    _, c = call(f"/auth/code?lang={lang}", token="none")
    d = c["data"]
    _, r = call(
        "/auth/login",
        "POST",
        {"tenantId": "000000", "username": username, "password": password, "code": d["debugCode"], "uuid": d["uuid"]},
        token="none",
        lang=lang,
    )
    tok = (r.get("data") or {}).get("access_token") if r.get("code") == 200 else None
    return tok


def main():
    global ADMIN_TOKEN
    admin = login("admin")
    ADMIN_TOKEN = admin
    buyer = login("buyer")
    keeper = login("keeper")
    finance = login("finance")
    check("demo logins", all([admin, buyer, keeper, finance]))

    # 预清理：删除历史测试角色/用户（DDL 层软删后名称可复用）
    for u in call("/api/v1/system/users?page=1&pageSize=100")[1]["data"]["items"]:
        if u["user_name"] == "reqviewer":
            call(f"/api/v1/system/users/{u['user_id']}", "DELETE")
    for r in call("/api/v1/system/roles?page=1&pageSize=100")[1]["data"]["items"]:
        if r["role_key"] == "req_ro":
            call(f"/api/v1/system/roles/{r['role_id']}", "DELETE")

    options = call("/api/v1/erp/common/options")[1]["data"]
    m1, m2 = options["materials"][0], options["materials"][1]
    vendor = options["vendors"][0]

    print("== 角色权限 ==")
    req_body = {
        "requisitionName": "Phase5 测试申请",
        "applicantName": "采购员",
        "requisitionDate": "2026-12-18",
        "requiredDate": "2026-12-25",
        "remark": "phase5",
        "lines": [
            {"materialId": m1["material_id"], "quantity": "5", "requiredDate": "2026-12-24", "remark": "line1"},
            {"materialId": m2["material_id"], "quantity": "3"},
        ],
    }
    st, r = call("/api/v1/erp/pu/requisitions", "POST", req_body, token=keeper)
    check("keeper (no requisition perms) create 403", st == 403, (st, r))
    st, r = call("/api/v1/erp/pu/requisitions?lang=en", "POST", req_body, token=finance)
    check("finance (no po perms) create 403 localized", st == 403 and "permission" in (r.get("error") or "").lower(), (st, r))
    _, info_b = call("/system/user/getInfo", token=buyer)
    perms = info_b["data"]["permissions"]
    check("buyer has requisition button perms", "pu:requisition:list" in perms and "pu:requisition:add" in perms and "pu:requisition:approve" in perms and "pu:requisition:convert" in perms, perms)

    print("== 草稿：创建 / 修改 / 权限 ==")
    st, r = call("/api/v1/erp/pu/requisitions", "POST", req_body, token=buyer)
    check("buyer creates requisition draft", st == 200 and r["data"]["status"] == "DRAFT" and r["data"]["line_count"] == 2 and r["data"]["requisition_no"].startswith("CGSQ20261218"), r)
    req = r["data"]
    req_id = req["requisition_id"]
    check("draft lines populated (apply qty, approved 0, unit)", float(req["lines"][0]["apply_quantity"]) == 5.0 and float(req["lines"][0]["approved_quantity"]) == 0.0 and bool(req["lines"][0].get("unit")) and req["lines"][0]["material_code"] == m1["material_code"], req["lines"][:1])
    upd = dict(req_body)
    upd["requisitionName"] = "Phase5 测试申请-改"
    upd["lines"] = [{"materialId": m1["material_id"], "quantity": "6"}, {"materialId": m2["material_id"], "quantity": "2"}]
    st, r = call(f"/api/v1/erp/pu/requisitions/{req_id}", "PUT", upd, token=buyer)
    check("update draft", st == 200 and r["data"]["requisition_name"] == "Phase5 测试申请-改" and float(r["data"]["lines"][0]["apply_quantity"]) == 6.0, r)
    st, _ = call(f"/api/v1/erp/pu/requisitions/{req_id}", "PUT", upd, token=keeper)
    check("keeper update requisition 403", st == 403)
    st, r = call("/api/v1/erp/pu/requisitions", "POST", {"lines": []}, token=buyer)
    check("empty lines rejected", st == 400, r)

    print("== 提交 / 审批（逐行批准数量）/ 驳回 / 转换 ==")
    st, r = call(f"/api/v1/erp/pu/requisitions/{req_id}/submit", "POST", token=keeper)
    check("keeper submit 403 (no submit perm)", st == 403)
    st, r = call(f"/api/v1/erp/pu/requisitions/{req_id}/submit", "POST", token=buyer)
    check("submit -> SUBMITTED", st == 200 and r["data"]["status"] == "SUBMITTED", r)
    st, r = call(f"/api/v1/erp/pu/requisitions/{req_id}/approve", "POST", {"lines": []}, token=buyer)
    check("approve default keeps apply quantities", st == 200 and r["data"]["status"] == "APPROVED" and float(r["data"]["lines"][0]["approved_quantity"]) == 6.0 and float(r["data"]["lines"][1]["approved_quantity"]) == 2.0, r)
    check("po count unchanged before convert", call("/api/v1/erp/pu/orders?page=1&pageSize=1")[1]["data"]["total"] >= 43)

    # 第二条：创建 → 提交 → 逐行审批（部分批准）→ 转订单
    st, r = call("/api/v1/erp/pu/requisitions", "POST", {"requisitionName": "Phase5 部分批准", "applicantName": "buyer", "lines": [{"materialId": m1["material_id"], "quantity": "5"}, {"materialId": m2["material_id"], "quantity": "3"}]}, token=buyer)
    r2_id = r["data"]["requisition_id"]
    l1, l2 = r["data"]["lines"][0]["line_id"], r["data"]["lines"][1]["line_id"]
    call(f"/api/v1/erp/pu/requisitions/{r2_id}/submit", "POST", token=buyer)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r2_id}/approve?lang=zh", "POST", {"lines": [{"lineId": l1, "approvedQuantity": "4"}, {"lineId": l2, "approvedQuantity": "4"}]}, token=buyer)
    check("approve with over-quantity rejected (zh)", st == 400 and "批准数量" in (r.get("error") or ""), r)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r2_id}/approve", "POST", {"lines": [{"lineId": l1, "approvedQuantity": "0"}, {"lineId": l2, "approvedQuantity": "0"}]}, token=buyer)
    check("approve all zero rejected", st == 400, r)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r2_id}/approve", "POST", {"lines": [{"lineId": l1, "approvedQuantity": "4"}, {"lineId": l2, "approvedQuantity": "0"}]}, token=buyer)
    check("approve partial (4 / 0)", st == 200 and r["data"]["status"] == "APPROVED" and float(r["data"]["lines"][0]["approved_quantity"]) == 4.0 and float(r["data"]["lines"][1]["approved_quantity"]) == 0.0, r)

    before_po = call("/api/v1/erp/pu/orders?page=1&pageSize=1")[1]["data"]["total"]
    st, r = call(f"/api/v1/erp/pu/requisitions/{r2_id}/convert", "POST", {"vendorId": vendor["vendor_id"], "orderDate": "2026-12-18"}, token=buyer)
    check("convert -> purchase order created & CONVERTED", st == 200 and r["data"]["requisition"]["status"] == "CONVERTED" and r["data"]["order"]["status"] == "DRAFT" and r["data"]["order"]["order_no"].startswith("CGDD20261218"), r)
    conv = r["data"]
    order = conv["order"]
    check("converted PO has only approved lines (1 line, qty 4)", len(order["lines"]) == 1 and float(order["lines"][0]["order_quantity"]) == 4.0 and order["lines"][0]["material_code"] == m1["material_code"], order.get("lines"))
    ref_price = float(m1.get("reference_price") or 0)
    expect_total = round(4 * ref_price, 2)
    check("converted PO amount = 4 x reference_price", abs(float(order["total_amount"]) - expect_total) < 0.011, (order["total_amount"], expect_total))
    check("requisition stores converted order no", conv["requisition"]["converted_order_no"] == order["order_no"], conv["requisition"].get("converted_order_no"))
    after_po = call("/api/v1/erp/pu/orders?page=1&pageSize=1")[1]["data"]["total"]
    check("PO list total +1", after_po == before_po + 1, (before_po, after_po))
    st, r = call(f"/api/v1/erp/pu/requisitions/{r2_id}/convert", "POST", {"vendorId": vendor["vendor_id"]}, token=buyer)
    check("convert twice rejected", st == 400, r)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r2_id}/cancel", "POST", token=buyer)
    check("converted requisition cannot cancel", st == 400, r)
    # 清理生成的采购订单草稿（buyer 有 pu:order:delete）
    st, _ = call(f"/api/v1/erp/pu/orders/{order['order_id']}", "DELETE", token=buyer)
    check("cleanup converted draft PO", st == 200)

    # 第三条：创建 → 提交 → 驳回 → 取消
    st, r = call("/api/v1/erp/pu/requisitions", "POST", {"requisitionName": "Phase5 驳回流程", "lines": [{"materialId": m1["material_id"], "quantity": "1"}]}, token=buyer)
    r3 = r["data"]["requisition_id"]
    call(f"/api/v1/erp/pu/requisitions/{r3}/submit", "POST", token=buyer)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r3}/reject", "POST", token=buyer)
    check("reject -> REJECTED", st == 200 and r["data"]["status"] == "REJECTED", r)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r3}/approve", "POST", {}, token=buyer)
    check("rejected cannot approve", st == 400, r)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r3}/cancel", "POST", token=buyer)
    check("rejected cannot cancel (invalid status)", st == 400, r)

    # 第四条：创建 → 草稿取消；第五条：创建 → 草稿删除
    st, r = call("/api/v1/erp/pu/requisitions", "POST", {"lines": [{"materialId": m1["material_id"], "quantity": "2"}]}, token=buyer)
    r4 = r["data"]["requisition_id"]
    call(f"/api/v1/erp/pu/requisitions/{r4}/submit", "POST", token=buyer)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r4}/cancel", "POST", token=buyer)
    check("cancel SUBMITTED", st == 200 and r["data"]["status"] == "CANCELLED", r)
    st, r = call("/api/v1/erp/pu/requisitions", "POST", {"lines": [{"materialId": m1["material_id"], "quantity": "2"}]}, token=buyer)
    r5 = r["data"]["requisition_id"]
    st, r = call(f"/api/v1/erp/pu/requisitions/{r5}/submit", "POST", token=buyer)
    st, r = call(f"/api/v1/erp/pu/requisitions/{r5}", "PUT", {"lines": [{"materialId": m1["material_id"], "quantity": "9"}]}, token=buyer)
    check("submitted requisition locked for update", st == 400, r)
    st, r = call("/api/v1/erp/pu/requisitions", "POST", {"lines": [{"materialId": m1["material_id"], "quantity": "2"}]}, token=buyer)
    r6 = r["data"]["requisition_id"]
    st, _ = call(f"/api/v1/erp/pu/requisitions/{r6}", "DELETE", token=buyer)
    check("delete draft requisition", st == 200)
    st, _ = call(f"/api/v1/erp/pu/requisitions/{r6}", "DELETE", token=buyer)
    check("delete missing 404", st == 404)

    print("== 只读角色与统计 ==")
    role = call("/api/v1/system/roles", "POST", {"roleName": "采购申请只读", "roleKey": "req_ro", "roleSort": 23, "menuIds": [1, 500, 502]})[1]["data"]
    call("/api/v1/system/users", "POST", {"userName": "reqviewer", "nickName": "申请只读", "password": "view1234", "roleIds": [role["role_id"]]})
    rv = login("reqviewer", "view1234")
    st, r = call("/api/v1/erp/pu/requisitions?page=1&pageSize=5", token=rv)
    check("readonly role can list requisitions", st == 200 and r["data"]["total"] >= 3, (st, r.get("data", {}).get("total") if isinstance(r.get("data"), dict) else r))
    st, _ = call("/api/v1/erp/pu/requisitions", "POST", req_body, token=rv)
    check("readonly role create 403", st == 403)
    st, _ = call(f"/api/v1/erp/pu/requisitions/{req_id}/cancel", "POST", token=rv)
    check("readonly role cancel 403", st == 403)
    _, menus = call("/api/v1/system/menus")
    buttons = [m for m in menus["data"] if m["menu_type"] == "F"]
    check("462 menus / 343 buttons", len(menus["data"]) == 462 and len(buttons) == 343, (len(menus["data"]), len(buttons)))
    _, cov = call("/api/v1/system/i18n/coverage")
    d = cov["data"]
    ns = {x["namespace"]: x for x in d["namespaces"]}
    check("coverage 1016 keys / 6096 entries / menu 385 / no missing", d["keyCount"] == 1016 and d["entriesTotal"] == 6096 and ns["menu"]["keys"] == 385 and all(v == 0 for v in d["missing"].values()), (d["keyCount"], d["entriesTotal"], ns["menu"]["keys"], d["missing"]))
    _, entries = call("/api/v1/i18n/entries?namespace=status&locale=ur-PK")
    check("status dict has req.CONVERTED in ur", entries["data"]["entries"].get("req.CONVERTED") and entries["data"]["entries"].get("req.CONVERTED") != "req.CONVERTED")

    for u in call("/api/v1/system/users?page=1&pageSize=100")[1]["data"]["items"]:
        if u["user_name"] == "reqviewer":
            call(f"/api/v1/system/users/{u['user_id']}", "DELETE")
    for r in call("/api/v1/system/roles?page=1&pageSize=100")[1]["data"]["items"]:
        if r["role_key"] == "req_ro":
            call(f"/api/v1/system/roles/{r['role_id']}", "DELETE")

    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
