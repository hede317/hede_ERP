#!/usr/bin/env python3
"""hede_ERP Phase 2 后端接口验证：RBAC/系统管理、采购订单、库存/销售出库、生产工单、公共选项。

前置：干净的 hede_ERP 库（迁移 001~007 + migrate_mysql_data.py 导入真实数据）、后端运行在 127.0.0.1:8082
（HEDE_ERP_CAPTCHA_DEBUG=true）；脚本会创建并清理测试数据，断言初始种子数量（43 采购订单 / 23 出库单 / 107 有效工单等）。
用法：python3 backend/tools/phase2_test.py
"""
import json, sys, urllib.error, urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
ADMIN_TOKEN = None


def call(path, method="GET", body=None, headers=None, token=None):
    h = {"Content-Type": "application/json"}
    if token == "none":
        pass
    elif token:
        h["Authorization"] = "Bearer " + token
    elif ADMIN_TOKEN and not (headers or {}).get("Authorization"):
        h["Authorization"] = "Bearer " + ADMIN_TOKEN
    if headers:
        h.update(headers)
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
        print("  FAIL ", name, str(detail)[:260])


def login(username="admin", lang="zh", password="admin123"):
    _, c = call(f"/auth/code?lang={lang}")
    d = c["data"]
    _, r = call(f"/auth/login?lang={lang}", "POST", {"tenantId": "000000", "username": username, "password": password, "code": d["debugCode"], "uuid": d["uuid"]})
    return r["data"]["access_token"]


def page_count(routers):
    return sum(len(r.get("children", [])) if r.get("children") else 1 for r in routers)


def main():
    print("== health / migrations ==")
    _, h = call("/health")
    check("health ok", h.get("service") == "hede_ERP")
    global ADMIN_TOKEN
    admin = login()
    ADMIN_TOKEN = admin
    buyer = login("buyer")
    keeper = login("keeper")
    finance = login("finance")
    check("demo users can login", all([admin, buyer, keeper, finance]))

    print("== RBAC: getInfo / getRouters ==")
    _, info = call("/system/user/getInfo", token=admin)
    check("admin roles", info["data"]["roles"] == ["admin"] and info["data"]["permissions"] == ["*:*:*"], info["data"])
    _, info_b = call("/system/user/getInfo", token=buyer)
    check("buyer roles & perms", info_b["data"]["roles"] == ["buyer"] and "pu:order:list" in info_b["data"]["permissions"] and "fin:voucher:list" not in info_b["data"]["permissions"], info_b["data"])
    _, ra = call("/getRouters?lang=zh", token=admin)
    groups = [r["path"] for r in ra["data"]]
    check("admin routers 20 top / 349 pages", len(ra["data"]) == 20 and page_count(ra["data"]) == 349, (groups, page_count(ra["data"])))
    check("admin routers have pu/prd/system-users", "/pu" in groups and "/prd" in groups and any(c["path"] == "/system/users" for r in ra["data"] for c in r.get("children", [])), groups)
    _, rb = call("/getRouters?lang=en", token=buyer)
    b_groups = [r["path"] for r in rb["data"]]
    b_pages = [c["path"] for r in rb["data"] for c in r.get("children", [])]
    check("buyer routers filtered", b_groups == ["/index", "/bd", "/pu"] and "/pu/order" in b_pages and "/fin/vouchers" not in b_pages and "/system/users" not in b_pages, (b_groups, b_pages))
    _, rb_zh = call("/getRouters?lang=zh", token=buyer)
    check("buyer menu localized", rb_zh["data"][1]["meta"]["title"] == "基础数据" and len(rb_zh["data"][1]["children"]) == 3, rb_zh["data"][1]["meta"])
    _, rk = call("/getRouters?lang=zh", token=keeper)
    k_pages = [c["path"] for r in rk["data"] for c in r.get("children", [])]
    check("keeper routers include wm/prd", "/wm/sales_issue" in k_pages and "/prd/work-order" in k_pages and "/fin/accounts" not in k_pages and "/system/users" not in k_pages, k_pages)

    print("== RBAC: system endpoint permissions ==")
    st, r = call("/api/v1/system/users", token=buyer)
    check("buyer forbidden system/users", st == 403 and r.get("ok") is False, (st, r))
    st, r = call("/api/v1/system/users?lang=en", token=buyer)
    check("forbidden localized en", st == 403 and "permission" in (r.get("error") or "").lower(), r)
    st, r = call("/api/v1/system/users?lang=fr", token=kids_guard(buyer))
    check("forbidden localized fr", st == 403 and "permission" in (r.get("error") or "").lower(), r)
    st, r = call("/api/v1/system/users", token="none")
    check("system/users without token 401", st == 401, (st, r))

    print("== System: users CRUD ==")
    _, r = call("/api/v1/system/users?page=1&pageSize=20", token=admin)
    check("users list 5 seed users", r["data"]["total"] == 5 and len(r["data"]["items"]) == 5, r["data"].get("total"))
    admin_row = [u for u in r["data"]["items"] if u["user_id"] == 1][0]
    check("admin has admin role", admin_row["roles"] and admin_row["roles"][0]["roleKey"] == "admin" and admin_row["role_ids"] == [1], admin_row["roles"])
    st, r = call("/api/v1/system/users?lang=zh", "POST", {"userName": "tester1", "nickName": "测试员", "password": "test123", "email": "t@hede_ERP.local", "phonenumber": "13900000001", "roleIds": [4]}, token=admin)
    check("create user", st == 200 and r["data"]["user_name"] == "tester1" and r["data"]["role_ids"] == [4], r)
    tester_id = r["data"]["user_id"] if st == 200 else 0
    st, r = call("/api/v1/system/users", "POST", {"userName": "tester1", "nickName": "dup", "password": "test123"}, token=admin)
    check("duplicate user rejected", st == 400 and r.get("ok") is False, r)
    st, r = call("/api/v1/system/users", "POST", {"userName": "tester2", "nickName": "x", "password": "123"}, token=admin)
    check("short password rejected", st == 400, r)
    st, r = call(f"/api/v1/system/users/{tester_id}", "PUT", {"nickName": "测试员改", "roleIds": [2, 4], "password": "test456"}, token=admin)
    check("update user", st == 200 and r["data"]["nick_name"] == "测试员改" and sorted(r["data"]["role_ids"]) == [2, 4], r)
    tester_tok = login("tester1", password="test456")
    check("updated user can login with new password", bool(tester_tok))
    st, r = call(f"/api/v1/system/users/{tester_id}", "DELETE", token=admin)
    check("delete user", st == 200 and r["data"]["deleted"] == 1, r)
    st, r = call("/api/v1/system/users/1", "DELETE", token=admin)
    check("admin user protected", st == 400, r)
    st, r = call("/api/v1/system/users/1", "PUT", {"status": "1"}, token=admin)
    check("admin cannot be disabled", st == 400, r)

    print("== System: roles CRUD ==")
    _, r = call("/api/v1/system/roles?page=1&pageSize=20", token=admin)
    check("roles list 5", r["data"]["total"] == 5, r["data"].get("total"))
    st, r = call("/api/v1/system/roles", "POST", {"roleName": "临时角色", "roleKey": "temp_role", "roleSort": 9, "menuIds": [1, 100, 107]}, token=admin)
    check("create role", st == 200 and r["data"]["role_key"] == "temp_role" and sorted(r["data"]["menu_ids"]) == [1, 100, 107], r)
    temp_role = r["data"]["role_id"] if st == 200 else 0
    st, r = call("/api/v1/system/roles", "POST", {"roleName": "dup", "roleKey": "temp_role"}, token=admin)
    check("duplicate role key rejected", st == 400, r)
    st, r = call(f"/api/v1/system/roles/{temp_role}", "PUT", {"roleName": "临时角色改", "menuIds": [1, 100, 107, 201]}, token=admin)
    check("update role", st == 200 and r["data"]["role_name"] == "临时角色改" and 201 in r["data"]["menu_ids"], r)
    st, r = call(f"/api/v1/system/roles/{temp_role}", "DELETE", token=admin)
    check("delete role", st == 200, r)
    st, r = call("/api/v1/system/roles/1", "DELETE", token=admin)
    check("admin role protected", st == 400, r)
    st, r = call("/api/v1/system/roles/2", "DELETE", token=admin)
    check("role in use rejected", st == 400 and "已分配" in (r.get("error") or ""), r)

    print("== System: menus CRUD ==")
    _, r = call("/api/v1/system/menus?lang=en", token=admin)
    check("menus list 494 localized (pages + buttons)", len(r["data"]) >= 494 and any(m["menu_id"] == 501 and m["title"] == "Purchase Orders" for m in r["data"]) and any(m["menu_id"] == 511 and m["perms"] == "pu:order:add" for m in r["data"]), len(r["data"]))
    st, r = call("/api/v1/system/menus?lang=zh", "POST", {"menuName": "测试页面", "parentId": 400, "orderNum": 9, "path": "/system/test", "component": "system/test", "menuType": "C", "icon": "system", "perms": "system:test:list"}, token=admin)
    check("create menu", st == 200 and r["data"]["menu_name"] == "测试页面", r)
    test_menu = r["data"]["menu_id"] if st == 200 else 0
    check("new menu id assigned", test_menu >= 600, test_menu)
    _, ra2 = call("/getRouters?lang=zh", token=admin)
    check("new menu appears in routers", any(c["path"] == "/system/test" for r in ra2["data"] for c in r.get("children", [])))
    st, r = call(f"/api/v1/system/menus/{test_menu}", "PUT", {"menuName": "测试页面改", "perms": "system:test:edit"}, token=admin)
    check("update menu", st == 200 and r["data"]["menu_name"] == "测试页面改" and r["data"]["perms"] == "system:test:edit", r)
    st, r = call(f"/api/v1/system/menus/{test_menu}", "DELETE", token=admin)
    check("delete menu", st == 200, r)
    st, r = call("/api/v1/system/menus/400", "DELETE", token=admin)
    check("menu with children rejected", st == 400, r)
    st, r = call("/api/v1/system/menus/1", "DELETE", token=admin)
    check("core menu protected", st == 400, r)

    print("== options ==")
    _, r = call("/api/v1/erp/common/options", token=admin)
    o = r["data"]
    check("options counts", len(o["vendors"]) >= 14 and len(o["clients"]) >= 9 and len(o["warehouses"]) >= 9 and len(o["boms"]) >= 147 and len(o["materials"]) >= 321 and len(o["stockTxTypes"]) >= 25 and len(o["workshops"]) >= 5, {k: len(v) for k, v in o.items()})
    material = o["materials"][0]
    vendor = o["vendors"][0]
    client = o["clients"][0]
    warehouse = [w for w in o["warehouses"]][0]

    print("== purchase orders ==")
    _, r = call("/api/v1/erp/pu/orders?page=1&pageSize=5&lang=zh", token=admin)
    base_po_total = r["data"]["total"]
    check("purchase orders seeded (>=43)", base_po_total >= 43 and len(r["data"]["items"]) == 5, base_po_total)
    _, r_en = call("/api/v1/erp/pu/orders?page=1&pageSize=1&status=RECEIVED", token=admin)
    check("purchase filter status", r_en["data"]["total"] == 37 and r_en["data"]["items"][0]["status"] == "RECEIVED", r_en["data"].get("total"))
    m2 = o["materials"][1]
    st, r = call("/api/v1/erp/pu/orders?lang=zh", "POST", {"vendorId": vendor["vendor_id"], "orderDate": "2026-12-17", "expectedArrivalDate": "2026-12-25", "remark": "Phase2 采购测试", "lines": [{"materialId": material["material_id"], "quantity": "10", "unitPrice": "12.50"}, {"materialId": m2["material_id"], "quantity": "2", "unitPrice": "3.33"}]}, token=admin)
    check("create PO", st == 200 and r["data"]["status"] == "DRAFT" and r["data"]["total_amount"] == 131.66 and len(r["data"]["lines"]) == 2, r)
    po = r["data"]
    po_id = po["order_id"]
    check("PO number format", po["order_no"].startswith("CGDD20261217") and len(po["order_no"]) == 16, po["order_no"])
    check("PO line amount rounded", float(po["lines"][0]["line_amount"]) == 125.0 and float(po["lines"][1]["line_amount"]) == 6.66, [l["line_amount"] for l in po["lines"]])
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}", "PUT", {"vendorId": vendor["vendor_id"], "orderDate": "2026-12-17", "remark": "Phase2 采购测试-改", "lines": [{"materialId": material["material_id"], "quantity": "8", "unitPrice": "12.50"}, {"materialId": m2["material_id"], "quantity": "2", "unitPrice": "3.33"}]}, token=admin)
    check("update PO draft", st == 200 and r["data"]["total_amount"] == 106.66 and float(r["data"]["lines"][0]["order_quantity"]) == 8.0, r["data"].get("total_amount"))
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}/confirm", "POST", token=admin)
    check("confirm PO", st == 200 and r["data"]["status"] == "CONFIRMED", r)
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}", "PUT", {"vendorId": vendor["vendor_id"], "lines": [{"materialId": material["material_id"], "quantity": "1", "unitPrice": "1"}]}, token=admin)
    check("confirmed PO locked", st == 400, r)
    lines = call(f"/api/v1/erp/pu/orders/{po_id}", token=admin)[1]["data"]["lines"]
    l1, l2 = lines[0]["line_id"], lines[1]["line_id"]
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}/receive?lang=en", "POST", {"warehouseId": warehouse["warehouse_id"], "lines": [{"lineId": l1, "quantity": "3"}]}, token=admin)
    check("partial receive", st == 200 and r["data"]["status"] == "PARTIALLY_RECEIVED" and r["data"]["lines"][0]["receive_status"] == "PARTIAL_RECEIVED" and float(r["data"]["lines"][0]["received_quantity"]) == 3.0, r)
    # 库存与流水核对
    _, tx = call(f"/api/v1/erp/wm/stock-tx?keyword={po['order_no']}&txType=RECEIVE_IN&page=1&pageSize=10", token=admin)
    check("receive wrote stock tx", tx["data"]["total"] == 1 and tx["data"]["items"][0]["tx_type"] == "RECEIVE_IN" and float(tx["data"]["items"][0]["tx_quantity"]) == 3.0, tx["data"])
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}/receive?lang=zh", "POST", {"warehouseId": warehouse["warehouse_id"], "lines": [{"lineId": l1, "quantity": "6"}]}, token=admin)
    check("over-receive rejected (zh)", st == 400 and "超过" in (r.get("error") or ""), r)
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}/receive?lang=bn", "POST", {"warehouseId": warehouse["warehouse_id"], "lines": [{"lineId": l1, "quantity": "6"}]}, token=admin)
    check("over-receive localized (bn)", st == 400 and any(0x0980 <= ord(c) <= 0x09FF for c in (r.get("error") or "")), r)
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}/receive", "POST", {"warehouseId": warehouse["warehouse_id"], "lines": [{"lineId": l1, "quantity": "5"}, {"lineId": l2, "quantity": "2"}]}, token=admin)
    check("full receive -> RECEIVED", st == 200 and r["data"]["status"] == "RECEIVED" and all(l["receive_status"] == "FULL_RECEIVED" for l in r["data"]["lines"]), r)
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}/close", "POST", token=admin)
    check("close PO", st == 200 and r["data"]["status"] == "CLOSED", r)
    st, r = call(f"/api/v1/erp/pu/orders/{po_id}/cancel", "POST", token=admin)
    check("closed PO cannot cancel", st == 400, r)
    # 草稿取消/删除
    st, r = call("/api/v1/erp/pu/orders", "POST", {"vendorId": vendor["vendor_id"], "lines": [{"materialId": material["material_id"], "quantity": "1", "unitPrice": "1"}]}, token=admin)
    po2 = r["data"]["order_id"]
    st, r = call(f"/api/v1/erp/pu/orders/{po2}/cancel", "POST", token=admin)
    check("cancel draft PO", st == 200 and r["data"]["status"] == "CANCELLED", r)
    st, r = call("/api/v1/erp/pu/orders", "POST", {"vendorId": vendor["vendor_id"], "lines": [{"materialId": material["material_id"], "quantity": "1", "unitPrice": "1"}]}, token=admin)
    po3 = r["data"]["order_id"]
    st, r = call(f"/api/v1/erp/pu/orders/{po3}", "DELETE", token=admin)
    check("delete draft PO", st == 200, r)
    st, r = call("/api/v1/erp/pu/orders?lang=zh", "POST", {"vendorId": vendor["vendor_id"], "lines": []}, token=admin)
    check("empty lines rejected", st == 400 and "至少" in (r.get("error") or ""), r)

    print("== warehouse: stock & sales issue ==")
    _, r = call("/api/v1/erp/wm/stock?page=1&pageSize=5&inStock=1", token=admin)
    check("stock list", r["data"]["total"] > 0 and len(r["data"]["items"]) == 5 and float(r["data"]["items"][0]["stock_quantity"]) > 0, r["data"].get("total"))
    stock_item = r["data"]["items"][0]
    _, r = call("/api/v1/erp/wm/stock-tx?page=1&pageSize=5", token=admin)
    check("stock tx list", r["data"]["total"] > 500, r["data"].get("total"))
    _, r = call("/api/v1/erp/wm/sales-issues?page=1&pageSize=5", token=admin)
    issue_base = r["data"]["total"]
    check("sales issues seeded (>=23)", issue_base >= 23, issue_base)
    sm = stock_item["material_id"]
    sw = stock_item["warehouse_id"]
    st, r = call("/api/v1/erp/wm/sales-issues", "POST", {"clientId": client["client_id"], "warehouseId": sw, "issueDate": "2026-12-17", "remark": "Phase2 出库测试", "lines": [{"materialId": sm, "quantity": "1", "unitPrice": "9.90"}]}, token=admin)
    check("create sales issue", st == 200 and r["data"]["status"] == "DRAFT" and r["data"]["issue_code"].startswith("XSCK20261217"), r)
    issue_id = r["data"]["issue_id"]
    check("issue amount", float(r["data"]["total_amount"]) == 9.9, r["data"].get("total_amount"))
    # 确认前库存
    before = None
    _, s1 = call(f"/api/v1/erp/wm/stock?keyword={stock_item['material_code']}&warehouseId={sw}&page=1&pageSize=50", token=admin)
    before_total = sum(float(x["stock_quantity"]) for x in s1["data"]["items"] if x["material_id"] == sm)
    st, r = call(f"/api/v1/erp/wm/sales-issues/{issue_id}/confirm", "POST", token=admin)
    check("confirm sales issue", st == 200 and r["data"]["status"] == "CONFIRMED", r)
    _, s2 = call(f"/api/v1/erp/wm/stock?keyword={stock_item['material_code']}&warehouseId={sw}&page=1&pageSize=50", token=admin)
    after_total = sum(float(x["stock_quantity"]) for x in s2["data"]["items"] if x["material_id"] == sm)
    check("stock deducted by 1", abs((before_total - after_total) - 1.0) < 0.0001, (before_total, after_total))
    _, tx = call(f"/api/v1/erp/wm/stock-tx?keyword={r['data']['issue_code']}&txType=SALES_OUT", token=admin)
    check("sales tx written", tx["data"]["total"] == 1 and tx["data"]["items"][0]["tx_flag"] == -1, tx["data"])
    st, r = call(f"/api/v1/erp/wm/sales-issues/{issue_id}/complete", "POST", token=admin)
    check("complete sales issue", st == 200 and r["data"]["status"] == "COMPLETED", r)
    # 库存不足
    st, r = call("/api/v1/erp/wm/sales-issues", "POST", {"clientId": client["client_id"], "warehouseId": sw, "lines": [{"materialId": sm, "quantity": "999999", "unitPrice": "1"}]}, token=admin)
    big_issue = r["data"]["issue_id"]
    st, r = call(f"/api/v1/erp/wm/sales-issues/{big_issue}/confirm?lang=en", "POST", token=admin)
    check("insufficient stock rejected", st == 400 and "Insufficient" in (r.get("error") or ""), r)
    st, r = call(f"/api/v1/erp/wm/sales-issues/{big_issue}", "DELETE", token=admin)
    check("delete draft issue", st == 200, r)
    st, r = call("/api/v1/erp/wm/sales-issues", "POST", {"clientId": client["client_id"], "warehouseId": sw, "lines": [{"materialId": sm, "quantity": "1", "unitPrice": "2"}]}, token=admin)
    iss2 = r["data"]["issue_id"]
    st, r = call(f"/api/v1/erp/wm/sales-issues/{iss2}/cancel", "POST", token=admin)
    check("cancel draft issue", st == 200 and r["data"]["status"] == "CANCELLED", r)

    print("== production: work orders ==")
    _, r = call("/api/v1/erp/prd/work-orders?page=1&pageSize=5", token=admin)
    check("work orders seeded (>=107 active)", r["data"]["total"] >= 107, r["data"].get("total"))
    st, r = call("/api/v1/erp/prd/work-orders", "POST", {"materialId": material["material_id"], "plannedQty": "10", "planStartDate": "2026-12-17", "planEndDate": "2026-12-31", "workshopName": "装配车间", "remark": "Phase2 工单测试"}, token=admin)
    check("create WO", st == 200 and r["data"]["wo_status"] == "CREATED" and r["data"]["wo_no"].startswith("SCGD20261217") and float(r["data"]["planned_qty"]) == 10.0, r)
    wo_id = r["data"]["wo_id"]
    check("WO detail has bom_lines", "bom_lines" in r["data"] and "bom_id" in r["data"], list(r["data"].keys())[:8])
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo_id}", "PUT", {"materialId": material["material_id"], "plannedQty": "12", "planStartDate": "2026-12-17", "planEndDate": "2026-12-31", "workshopName": "装配车间", "remark": "Phase2 工单测试-改"}, token=admin)
    check("update WO", st == 200 and float(r["data"]["planned_qty"]) == 12.0, r)
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo_id}/release", "POST", token=admin)
    check("release WO", st == 200 and r["data"]["wo_status"] == "RELEASED", r)
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo_id}/start", "POST", token=admin)
    check("start WO", st == 200 and r["data"]["wo_status"] == "IN_PROGRESS" and r["data"]["actual_start_date"], r)
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo_id}/complete", "POST", {"completedQty": "13", "scrapQty": "0"}, token=admin)
    check("complete exceeds planned rejected", st == 400, r)
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo_id}/complete", "POST", {"completedQty": "10", "scrapQty": "1"}, token=admin)
    check("complete WO", st == 200 and r["data"]["wo_status"] == "COMPLETED" and float(r["data"]["completed_qty"]) == 10.0 and float(r["data"]["scrap_qty"]) == 1.0, r)
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo_id}/close", "POST", token=admin)
    check("close WO", st == 200 and r["data"]["wo_status"] == "CLOSED", r)
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo_id}", "DELETE", token=admin)
    check("closed WO cannot delete", st == 400, r)
    st, r = call("/api/v1/erp/prd/work-orders", "POST", {"materialId": material["material_id"], "plannedQty": "5"}, token=admin)
    wo2 = r["data"]["wo_id"]
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo2}/cancel", "POST", token=admin)
    check("cancel WO draft", st == 200 and r["data"]["wo_status"] == "CANCELLED", r)
    st, r = call("/api/v1/erp/prd/work-orders", "POST", {"materialId": material["material_id"], "plannedQty": "5"}, token=admin)
    wo3 = r["data"]["wo_id"]
    st, r = call(f"/api/v1/erp/prd/work-orders/{wo3}", "DELETE", token=admin)
    check("delete WO draft", st == 200, r)
    st, r = call("/api/v1/erp/prd/work-orders?lang=zh", "POST", {"materialId": material["material_id"], "plannedQty": "0"}, token=admin)
    check("zero qty WO rejected", st == 400, r)

    print("== i18n seed check ==")
    _, r = call("/api/v1/i18n/entries?namespace=status&locale=ur-PK")
    entries = r["data"]["entries"]
    check("status dict has new keys", all(k in entries for k in ["purchase.PARTIALLY_RECEIVED", "wo.IN_PROGRESS", "issue.COMPLETED", "invoice.VERIFIED"]), len(entries))
    _, r = call("/api/v1/meta/tables/pu_purchase_order?lang=fr")
    check("meta table localized fr", r["data"]["label"] == "Commandes d'achat", r["data"]["label"])

    print(f"\nRESULT: {P} passed, {F} failed")
    return 0 if F == 0 else 1


def kids_guard(token):
    return token


if __name__ == "__main__":
    sys.exit(main())
