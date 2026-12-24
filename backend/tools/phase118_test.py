#!/usr/bin/env python3
"""hede_ERP Day 117 按钮权限后端强制补漏验证（phase118）：
- 销售单数路径（/so/quotation、/so/contract、/so/return、/so/invoice）与原版按钮权限对齐；
- 采购单数路径（/pu/contract、/pu/invoice、/pu/return）与原版按钮权限对齐；
- 财务实际路径（/fin/gl/account、/fin/gl/voucher、/fin/arap/receipt）与原版按钮权限对齐；
- 只读角色（仅列表权限）读/导出可用，全部写操作与动作返回 403 本地化无权限；
- 临时授予对应按钮权限后写接口可进入业务校验（不再是权限 403）。
前置：后端 127.0.0.1:8082 + PostgreSQL。用法：python3 backend/tools/phase118_test.py
"""
import json
import os
import shutil
import subprocess
import sys
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
ROLE_BUYER = 2

LIST_MENUS = [212, 213, 216, 217, 301, 302, 303, 503, 504, 505]
BUTTON_MENUS = [
    541, 542, 543, 544, 545, 546, 547, 548, 549,
    574, 575, 576, 577, 578, 579, 580, 581, 582, 583, 584, 585, 586, 587, 588, 589, 590, 591,
    626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639,
    650, 651, 652, 653, 654, 655, 656, 657, 658, 659, 660,
]
TOUCHED = LIST_MENUS + BUTTON_MENUS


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
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase118-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


buyer = login("buyer")
check("buyer login", bool(buyer))
preexisting = {m: psql(f"SELECT 1 FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={m}") == "1" for m in TOUCHED}

try:
    # 只保留列表权限：移除全部按钮授权，补足列表菜单
    psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id IN ({','.join(str(x) for x in BUTTON_MENUS)})")
    for m in LIST_MENUS:
        psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {m}) ON CONFLICT DO NOTHING;")

    # 只读列表 200
    for name, url in [
        ("销售报价列表", "/api/v1/erp/so/quotation/list?page=1&pageSize=1"),
        ("销售合同列表", "/api/v1/erp/so/contract/list?page=1&pageSize=1"),
        ("销售退货列表", "/api/v1/erp/so/return/list?page=1&pageSize=1"),
        ("销售发票列表", "/api/v1/erp/so/invoice/list?page=1&pageSize=1"),
        ("采购合同列表", "/api/v1/erp/pu/contract/list?page=1&pageSize=1"),
        ("采购发票列表", "/api/v1/erp/pu/invoice/list?page=1&pageSize=1"),
        ("采购退货列表", "/api/v1/erp/pu/return/list?page=1&pageSize=1"),
        ("会计科目列表", "/api/v1/erp/fin/gl/account/list"),
        ("记账凭证列表", "/api/v1/erp/fin/gl/voucher/list?page=1&pageSize=1"),
        ("收款单列表", "/api/v1/erp/fin/arap/receipt/list?page=1&pageSize=1"),
    ]:
        st, r = call(url, token=buyer)
        check(f"只读角色读取 {name} 200", st == 200 and r.get("ok") is True, f"{st} {str(r)[:140]}")

    # 列表权限可导出（POST 导出走 list 权限）
    for name, url in [
        ("销售报价导出", "/api/v1/erp/so/quotation/export"),
        ("采购合同导出", "/api/v1/erp/pu/contract/export"),
        ("记账凭证导出", "/api/v1/erp/fin/gl/voucher/export"),
        ("收款单导出", "/api/v1/erp/fin/arap/receipt/export"),
    ]:
        st, raw = raw_call(url, "POST", None, buyer)
        check(f"只读角色导出 {name} 200", st == 200 and len(raw) > 500, f"{st} len={len(raw)}")

    # 只读角色写操作/动作全部 403
    denied = [
        # 销售报价
        ("POST", "/api/v1/erp/so/quotation", {}),
        ("PUT", "/api/v1/erp/so/quotation", {}),
        ("DELETE", "/api/v1/erp/so/quotation/999999999", None),
        ("PUT", "/api/v1/erp/so/quotation/confirm/999999999", None),
        ("POST", "/api/v1/erp/so/quotation/convertToOrder/999999999", {}),
        # 销售合同
        ("POST", "/api/v1/erp/so/contract", {}),
        ("PUT", "/api/v1/erp/so/contract", {}),
        ("DELETE", "/api/v1/erp/so/contract/999999999", None),
        ("POST", "/api/v1/erp/so/contract/submit", {}),
        ("POST", "/api/v1/erp/so/contract/terminate", {}),
        # 销售退货
        ("POST", "/api/v1/erp/so/return", {}),
        ("PUT", "/api/v1/erp/so/return", {}),
        ("DELETE", "/api/v1/erp/so/return/999999999", None),
        ("PUT", "/api/v1/erp/so/return/confirm/999999999", None),
        ("PUT", "/api/v1/erp/so/return/execute/999999999", None),
        ("POST", "/api/v1/erp/so/return/999999999/submit", {}),
        # 销售发票
        ("POST", "/api/v1/erp/so/invoice", {}),
        ("PUT", "/api/v1/erp/so/invoice", {}),
        ("DELETE", "/api/v1/erp/so/invoice/999999999", None),
        ("PUT", "/api/v1/erp/so/invoice/verify/999999999", None),
        ("PUT", "/api/v1/erp/so/invoice/cancel/999999999", None),
        ("PUT", "/api/v1/erp/so/invoice/redFlush/999999999", None),
        ("POST", "/api/v1/erp/so/invoice/draft-from-order/999999999", {}),
        ("POST", "/api/v1/erp/so/invoice/999999999/submit", {}),
        # 采购合同
        ("POST", "/api/v1/erp/pu/contract", {}),
        ("PUT", "/api/v1/erp/pu/contract", {}),
        ("DELETE", "/api/v1/erp/pu/contract/999999999", None),
        ("POST", "/api/v1/erp/pu/contract/submit", {}),
        ("POST", "/api/v1/erp/pu/contract/createOrder/999999999", {}),
        # 采购发票
        ("POST", "/api/v1/erp/pu/invoice", {}),
        ("PUT", "/api/v1/erp/pu/invoice", {}),
        ("DELETE", "/api/v1/erp/pu/invoice/999999999", None),
        ("PUT", "/api/v1/erp/pu/invoice/verify/999999999", None),
        ("PUT", "/api/v1/erp/pu/invoice/cancel/999999999", None),
        ("PUT", "/api/v1/erp/pu/invoice/certify/999999999", None),
        ("POST", "/api/v1/erp/pu/invoice/generateFromPo/999999999", {}),
        # 采购退货
        ("POST", "/api/v1/erp/pu/return", {}),
        ("PUT", "/api/v1/erp/pu/return", {}),
        ("DELETE", "/api/v1/erp/pu/return/999999999", None),
        ("PUT", "/api/v1/erp/pu/return/confirm/999999999", None),
        ("PUT", "/api/v1/erp/pu/return/execute/999999999", None),
        ("POST", "/api/v1/erp/pu/return/999999999/submit", {}),
        # 财务科目
        ("POST", "/api/v1/erp/fin/gl/account", {}),
        ("PUT", "/api/v1/erp/fin/gl/account", {}),
        ("DELETE", "/api/v1/erp/fin/gl/account/999999999", None),
        # 财务凭证
        ("POST", "/api/v1/erp/fin/gl/voucher", {}),
        ("PUT", "/api/v1/erp/fin/gl/voucher", {}),
        ("DELETE", "/api/v1/erp/fin/gl/voucher/999999999", None),
        ("PUT", "/api/v1/erp/fin/gl/voucher/post/999999999", None),
        ("PUT", "/api/v1/erp/fin/gl/voucher/unpost/999999999", None),
        ("PUT", "/api/v1/erp/fin/gl/voucher/cancel/999999999", None),
        # 财务收款单
        ("POST", "/api/v1/erp/fin/arap/receipt", {}),
        ("PUT", "/api/v1/erp/fin/arap/receipt", {}),
        ("DELETE", "/api/v1/erp/fin/arap/receipt/999999999", None),
        ("PUT", "/api/v1/erp/fin/arap/receipt/confirm/999999999", None),
        ("PUT", "/api/v1/erp/fin/arap/receipt/cancel/999999999", None),
    ]
    for method, url, body in denied:
        st, r = call(url, method, body, buyer)
        err = str((r or {}).get("error", "")) if isinstance(r, dict) else ""
        check(f"只读角色拒绝 {method} {url}", st == 403 and "权限" in err, f"{st} {str(r)[:140]}")

    # 临时授予按钮权限后进入业务校验（不是权限 403）
    grants = [
        (626, "POST", "/api/v1/erp/so/quotation", {}, {400}),
        (653, "PUT", "/api/v1/erp/so/return/confirm/999999999", None, {200, 400, 404}),
        (574, "POST", "/api/v1/erp/pu/contract", {}, {400}),
        (581, "POST", "/api/v1/erp/pu/invoice", {}, {400}),
        (541, "POST", "/api/v1/erp/fin/gl/voucher", {}, {400}),
        (544, "PUT", "/api/v1/erp/fin/gl/voucher/post/999999999", None, {404}),
        (546, "POST", "/api/v1/erp/fin/arap/receipt", {}, {400}),
        (549, "DELETE", "/api/v1/erp/fin/gl/account/999999999", None, {200, 400, 404}),
        (626, "POST", "/api/v1/erp/so/quotations", {}, {400}),
    ]
    for menu, method, url, body, expected in grants:
        psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {menu}) ON CONFLICT DO NOTHING;")
        st, r = call(url, method, body, buyer)
        check(f"授予菜单 {menu} 后 {method} {url} 通过权限层", st in expected, f"{st} expected={expected} {str(r)[:160]}")
        if not preexisting.get(menu):
            psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id={menu}")

finally:
    psql(f"DELETE FROM sys_role_menu WHERE role_id={ROLE_BUYER} AND menu_id IN ({','.join(str(x) for x in TOUCHED)})")
    for m in TOUCHED:
        if preexisting.get(m):
            psql(f"INSERT INTO sys_role_menu (role_id, menu_id) VALUES ({ROLE_BUYER}, {m}) ON CONFLICT DO NOTHING;")

print(f"Day 117 phase118 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
