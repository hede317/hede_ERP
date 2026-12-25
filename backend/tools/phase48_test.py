#!/usr/bin/env python3
"""hede_ERP Day 48 回归：支付模块动作层（pay_core）。
覆盖支付订单 CRUD/导出、支付链接、免登录支付/退款回调、查询、退款，以及发票 CRUD/导出。
用法：python3 backend/tools/phase48_test.py
"""
import hashlib
import hmac
import json
import os
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
P = 0
F = 0
SUF = str(int(time.time()) % 1000000)
PAY_SECRET = os.environ.get("HEDE_ERP_PAY_GATEWAY_SECRET", "hede_ERP-pay-callback-dev-secret")


def notify_url(channel, order_no, kind="pay"):
    sign = hmac.new(PAY_SECRET.encode(), f"notify|{channel}|{order_no}|{kind}".encode(), hashlib.sha256).hexdigest()
    return f"/api/v1/pay/{channel}/notify?orderNumber={urllib.parse.quote(str(order_no))}&type={kind}&sign={sign}"


def call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req) as r:
            text = r.read().decode()
            try:
                return r.status, json.loads(text or "{}")
            except Exception:
                return r.status, {"raw": text[:400]}
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        try:
            return e.code, json.loads(text)
        except Exception:
            return e.code, {"raw": text[:400]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:400])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": TENANT, "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def main():
    global P, F
    token = login()
    check("登录成功", bool(token))

    # ---------------- 订单 CRUD ----------------
    r = call("/api/v1/pay/order", "POST", {
        "orderContent": "测试订单48", "totalAmount": 100.5, "actualAmount": 100.5,
        "payType": "alipay", "bizType": "TEST", "bizId": 4801, "clientId": 4802, "orderMessage": "下单测试",
    }, token=token)
    check("支付订单创建", ok(r) and data(r).get("orderId") and data(r).get("orderNumber") and data(r).get("orderStatus") == "待支付", r)
    OID = data(r).get("orderId")
    ON = data(r).get("orderNumber")
    check("订单金额字段", ok(r) and abs(float(data(r).get("totalAmount") or 0) - 100.5) < 0.01 and data(r).get("payType") == "alipay", r)

    r = call("/api/v1/pay/order/list?keyword=" + urllib.parse.quote(ON), token=token)
    check("支付订单列表", ok(r) and data(r).get("total", 0) >= 1 and any(x.get("orderNumber") == ON for x in data(r).get("rows", [])), r)
    r = call("/api/v1/pay/order/export", "POST", {}, token=token)
    check("支付订单导出", ok(r) and data(r).get("exported") is True and data(r).get("total", 0) >= 1, r)
    r = call(f"/api/v1/pay/order/{OID}", token=token)
    check("支付订单详情", ok(r) and data(r).get("orderNumber") == ON and data(r).get("orderContent") == "测试订单48", r)
    r = call("/api/v1/pay/order", "PUT", {"orderId": OID, "orderContent": "订单48已修改", "totalAmount": 120.5, "actualAmount": 120.5}, token=token)
    check("支付订单更新", ok(r) and data(r).get("orderContent") == "订单48已修改" and abs(float(data(r).get("totalAmount") or 0) - 120.5) < 0.01, r)

    # ---------------- 支付链接 / 查询 / 回调 / 退款 ----------------
    r = call(f"/api/v1/pay/alipay/url/{ON}", token=token)
    check("获取支付链接", ok(r) and ON in str(r[1].get("data")), r)
    r = call(f"/api/v1/pay/query/{ON}", "POST", {}, token=token)
    check("支付状态查询（待支付）", ok(r) and data(r).get("orderStatus") == "待支付", r)
    r = call(f"/api/v1/pay/refund/{ON}", "POST", {}, token=token)
    check("未支付订单拒绝退款", r[0] == 400 or r[1].get("ok") is False, r)
    r = call(notify_url("alipay", ON, "pay"))
    check("支付回调免登录成功", r[0] == 200 and "success" in str(r[1]), r)
    r = call(f"/api/v1/pay/query/{ON}", "POST", {}, token=token)
    check("回调后订单已支付", ok(r) and data(r).get("orderStatus") == "已支付" and data(r).get("payTime"), r)
    r = call(f"/api/v1/pay/refund/{ON}", "POST", {}, token=token)
    check("已支付订单退款", ok(r) and data(r).get("orderStatus") == "已退款", r)
    r = call(f"/api/v1/pay/refund/{ON}", "POST", {}, token=token)
    check("重复退款拒绝", r[0] == 400 or r[1].get("ok") is False, r)
    r = call(f"/api/v1/pay/alipay/url/{ON}", token=token)
    check("已退款订单禁止再次支付", r[0] == 400 or r[1].get("ok") is False, r)
    r = call(notify_url("alipay", "NOTEXIST48", "pay"))
    check("未知订单回调返回 fail", r[0] == 200 and "fail" in str(r[1]), r)
    r = call("/api/v1/pay/alipay/url/NOTEXIST48", token=token)
    check("未知订单支付链接 404", r[0] == 404, r)

    # ---------------- 回调退款 / 删除 ----------------
    r = call("/api/v1/pay/order", "POST", {"orderContent": "退款回调订单48", "totalAmount": 88, "payType": "wechat"}, token=token)
    OID2, ON2 = data(r).get("orderId"), data(r).get("orderNumber")
    check("第二订单创建", ok(r) and OID2 and ON2, r)
    r = call(notify_url("wechat", ON2, "pay"))
    check("微信支付回调", r[0] == 200 and "success" in str(r[1]), r)
    r = call(f"/api/v1/pay/query/{ON2}", "POST", {}, token=token)
    check("微信回调后已支付", ok(r) and data(r).get("orderStatus") == "已支付", r)
    r = call(notify_url("wechat", ON2, "refund"))
    check("退款回调", r[0] == 200 and "success" in str(r[1]), r)
    r = call(f"/api/v1/pay/query/{ON2}", "POST", {}, token=token)
    check("退款回调后已退款", ok(r) and data(r).get("orderStatus") == "已退款", r)
    r = call(f"/api/v1/pay/order/{OID2}", "DELETE", token=token)
    check("按ID删除订单", ok(r) and data(r).get("affected") == 1, r)
    r = call(f"/api/v1/pay/query/{ON2}", "POST", {}, token=token)
    check("删除后订单不可查", r[0] == 404, r)

    r = call("/api/v1/pay/order", "POST", {"orderContent": "按单号删除48", "totalAmount": 66}, token=token)
    OID3, ON3 = data(r).get("orderId"), data(r).get("orderNumber")
    r = call(f"/api/v1/pay/order/orderNumber/{ON3}", "DELETE", token=token)
    check("按订单号删除", ok(r) and data(r).get("affected") == 1, r)
    r = call(f"/api/v1/pay/order/orderNumber/NOTEXIST48", "DELETE", token=token)
    check("删除不存在订单 404", r[0] == 404, r)

    # ---------------- 发票 ----------------
    r = call("/api/v1/pay/invoice", "POST", {
        "orderNumber": ON, "invoiceType": "COMPANY", "invoiceHeader": "测试公司48",
        "invoiceNumber": "INV48" + SUF, "invoicePhone": "13800000000", "invoiceEmail": "test48@example.com",
        "invoiceRemark": "开票测试",
    }, token=token)
    check("发票创建", ok(r) and data(r).get("invoiceId") and data(r).get("invoiceHeader") == "测试公司48", r)
    IID = data(r).get("invoiceId")
    r = call("/api/v1/pay/invoice/list?keyword=" + urllib.parse.quote("测试公司48"), token=token)
    check("发票列表", ok(r) and data(r).get("total", 0) >= 1 and any(x.get("invoiceId") == IID for x in data(r).get("rows", [])), r)
    r = call("/api/v1/pay/invoice/export", "POST", {}, token=token)
    check("发票导出", ok(r) and data(r).get("exported") is True and data(r).get("total", 0) >= 1, r)
    r = call(f"/api/v1/pay/invoice/{IID}", token=token)
    check("发票详情", ok(r) and data(r).get("orderNumber") == ON, r)
    r = call("/api/v1/pay/invoice", "PUT", {"invoiceId": IID, "invoiceHeader": "测试公司48改", "invoiceRemark": "已修改"}, token=token)
    check("发票更新", ok(r) and data(r).get("invoiceHeader") == "测试公司48改" and data(r).get("invoiceRemark") == "已修改", r)
    r = call(f"/api/v1/pay/invoice/{IID}", "DELETE", token=token)
    check("发票删除", ok(r) and data(r).get("affected") == 1, r)
    r = call(f"/api/v1/pay/invoice/{IID}", token=token)
    check("删除后发票不可查", r[0] == 404, r)

    # ---------------- cleanup ----------------
    for oid in [OID, OID2, OID3]:
        if oid:
            psql(f"DELETE FROM pay_order WHERE order_id={oid}")
    if ON:
        psql(f"DELETE FROM pay_order WHERE order_number='{ON}'")
    if ON2:
        psql(f"DELETE FROM pay_order WHERE order_number='{ON2}'")
    if ON3:
        psql(f"DELETE FROM pay_order WHERE order_number='{ON3}'")
    if IID:
        psql(f"DELETE FROM pay_invoice WHERE invoice_id={IID}")
    psql(f"DELETE FROM pay_invoice WHERE invoice_number='INV48{SUF}'")

    print(f"\nDay48 phase test: {P} passed, {F} failed")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()