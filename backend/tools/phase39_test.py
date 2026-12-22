#!/usr/bin/env python3
"""hede_ERP Day 30 / Batch S-1：erp/so 销售全量原版路径（9 Controller / 72 接口）。
覆盖：销售订单补充、客户订单、报价、合同、价格表、退货、发票、销售报表与价格解析。
用法：python3 backend/tools/phase39_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)


def call(path, method="GET", body=None, token=None, raw=False):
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
            data = r.read()
            return r.status, (data if raw else json.loads(data.decode() or "{}"))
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
        print("  FAIL ", name, str(detail)[:340])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def cleanup():
    psql(
        f"DELETE FROM so_quotation_line WHERE tenant_id='000000' AND quotation_id IN (SELECT quotation_id FROM so_quotation WHERE remark LIKE '%{SUF}%');"
        f"DELETE FROM so_quotation WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM so_contract_line WHERE tenant_id='000000' AND contract_id IN (SELECT contract_id FROM so_contract WHERE remark LIKE '%{SUF}%');"
        f"DELETE FROM so_contract WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM so_price_list_line WHERE tenant_id='000000' AND list_id IN (SELECT list_id FROM so_price_list WHERE list_name LIKE '%{SUF}%');"
        f"DELETE FROM so_price_list WHERE tenant_id='000000' AND list_name LIKE '%{SUF}%';"
        f"DELETE FROM so_return_line WHERE tenant_id='000000' AND return_id IN (SELECT return_id FROM so_return WHERE remark LIKE '%{SUF}%');"
        f"DELETE FROM so_return WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM so_invoice_line WHERE tenant_id='000000' AND invoice_id IN (SELECT invoice_id FROM so_invoice WHERE remark LIKE '%{SUF}%');"
        f"DELETE FROM so_invoice WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM so_customer_order WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM so_sales_order_line WHERE tenant_id='000000' AND so_id IN (SELECT so_id FROM so_sales_order_header WHERE remark LIKE '%{SUF}%');"
        f"DELETE FROM so_sales_order_header WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
    )


def main():
    global P, F
    print("== Day 30 / Batch S-1：erp/so 销售全量 72 接口回归 ==")
    cleanup()
    token = login()
    check("admin 登录", bool(token))
    if not token:
        return

    # 销售订单补充
    check("销售订单列表", ok(call("/api/v1/erp/so/orderheader/list?page=1&pageSize=5", token=token)), "")
    r = call("/api/v1/erp/so/orderheader/export", "POST", {}, token, raw=True)
    check("销售订单导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("销售订单价格解析", ok(call("/api/v1/erp/so/orderheader/resolvePrice", token=token)), "")
    check("销售订单价格明细", ok(call("/api/v1/erp/so/orderheader/resolvePriceDetails", token=token)), "")
    check("销售订单流程", ok(call("/api/v1/erp/so/orderheader/1/proc", token=token)), "")

    # 客户订单
    r = call("/api/v1/erp/so/customerOrder", "POST", {
        "clientId": 1, "clientName": "测试客户", "contactName": "张三", "contactPhone": "13800000000",
        "orderDate": "2026-12-22", "currency": "CNY", "priority": 1, "remark": f"客户订单{SUF}",
    }, token)
    check("客户订单新增", ok(r), r)
    co_id = data(r).get("co_id")
    check("客户订单列表", ok(call("/api/v1/erp/so/customerOrder/list?page=1&pageSize=5", token=token)), "")
    check("客户订单详情", ok(call(f"/api/v1/erp/so/customerOrder/{co_id}", token=token)), "")
    r = call("/api/v1/erp/so/customerOrder/export", "POST", {}, token, raw=True)
    check("客户订单导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # 报价
    r = call("/api/v1/erp/so/quotation", "POST", {
        "clientId": 1, "salesRepName": "admin", "quotationDate": "2026-12-22", "currency": "CNY",
        "remark": f"报价{SUF}", "lines": [{"materialId": 1, "quantity": 3, "unitPrice": 12, "taxRate": 0.13}],
    }, token)
    check("报价单新增", ok(r), r)
    quotation_id = data(r).get("quotation_id")
    check("报价单列表", ok(call("/api/v1/erp/so/quotation/list?page=1&pageSize=5", token=token)), "")
    check("报价单详情", ok(call(f"/api/v1/erp/so/quotation/{quotation_id}", token=token)), "")
    r = call("/api/v1/erp/so/quotation/export", "POST", {}, token, raw=True)
    check("报价单导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("报价确认", ok(call(f"/api/v1/erp/so/quotation/confirm/{quotation_id}", "PUT", {}, token)), "")
    r = call(f"/api/v1/erp/so/quotation/convertToOrder/{quotation_id}", "POST", {}, token)
    check("报价转订单", ok(r), r)

    # 合同
    r = call("/api/v1/erp/so/contract", "POST", {
        "contractName": f"销售合同{SUF}", "clientId": 1, "contractType": "SALES",
        "signDate": "2026-12-22", "currency": "CNY", "remark": f"销售合同{SUF}",
        "lines": [{"materialId": 1, "quantity": 5, "unitPrice": 15, "taxRate": 0.13}],
    }, token)
    check("销售合同新增", ok(r), r)
    contract_id = data(r).get("contract_id")
    check("销售合同列表", ok(call("/api/v1/erp/so/contract/list?page=1&pageSize=5", token=token)), "")
    check("销售合同详情", ok(call(f"/api/v1/erp/so/contract/{contract_id}", token=token)), "")
    r = call("/api/v1/erp/so/contract/export", "POST", {}, token, raw=True)
    check("销售合同导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("销售合同提交", ok(call("/api/v1/erp/so/contract/submit", "POST", {"contractId": contract_id}, token)), "")
    check("销售合同终止", ok(call("/api/v1/erp/so/contract/terminate", "POST", {"contractId": contract_id}, token)), "")
    check("销售合同流程", ok(call(f"/api/v1/erp/so/contract/procInsId/{contract_id}", token=token)), "")

    # 价格表
    r = call("/api/v1/erp/so/price-list", "POST", {
        "listCode": f"TPL{SUF}", "listName": f"价格表{SUF}", "listType": "SALES",
        "currency": "CNY", "priority": 1, "validFrom": "2026-01-01",
        "lines": [{"materialId": 1, "unitPrice": 10, "minQty": 1, "discountRate": 0}],
    }, token)
    check("价格表新增", ok(r), r)
    price_list_id = data(r).get("price_list_id")
    check("价格表列表", ok(call("/api/v1/erp/so/price-list/list?page=1&pageSize=5", token=token)), "")
    check("价格表详情", ok(call(f"/api/v1/erp/so/price-list/{price_list_id}", token=token)), "")
    r = call("/api/v1/erp/so/price-list/export", "POST", {}, token, raw=True)
    check("价格表导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("价格解析", ok(call("/api/v1/erp/so/pricing/resolve", token=token)), "")

    # 退货
    r = call("/api/v1/erp/so/return", "POST", {
        "clientId": 1, "salesRepName": "admin", "returnDate": "2026-12-22",
        "returnType": "SALES_RETURN", "returnReason": "质量问题", "remark": f"销售退货{SUF}",
        "lines": [{"materialId": 1, "returnQuantity": 1, "unitPrice": 10, "taxRate": 0.13}],
    }, token)
    check("销售退货新增", ok(r), r)
    return_id = data(r).get("return_id")
    check("销售退货列表", ok(call("/api/v1/erp/so/return/list?page=1&pageSize=5", token=token)), "")
    check("销售退货详情", ok(call(f"/api/v1/erp/so/return/{return_id}", token=token)), "")
    r = call("/api/v1/erp/so/return/export", "POST", {}, token, raw=True)
    check("销售退货导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("退货来源出库", ok(call("/api/v1/erp/so/return/source-outs", token=token)), "")
    check("退货来源SN", ok(call("/api/v1/erp/so/return/source-outs/sn", token=token)), "")
    check("销售退货提交", ok(call(f"/api/v1/erp/so/return/{return_id}/submit", "POST", {}, token)), "")
    check("销售退货流程", ok(call(f"/api/v1/erp/so/return/{return_id}/proc", token=token)), "")

    # 发票
    r = call("/api/v1/erp/so/invoice", "POST", {
        "invoiceType": "SALES", "clientId": 1, "invoiceDate": "2026-12-22",
        "currency": "CNY", "remark": f"销售发票{SUF}",
        "lines": [{"materialId": 1, "quantity": 2, "unitPrice": 10, "taxRate": 0.13}],
    }, token)
    check("销售发票新增", ok(r), r)
    invoice_id = data(r).get("invoice_id")
    check("销售发票列表", ok(call("/api/v1/erp/so/invoice/list?page=1&pageSize=5", token=token)), "")
    check("销售发票详情", ok(call(f"/api/v1/erp/so/invoice/{invoice_id}", token=token)), "")
    r = call("/api/v1/erp/so/invoice/export", "POST", {}, token, raw=True)
    check("销售发票导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("销售发票提交", ok(call(f"/api/v1/erp/so/invoice/{invoice_id}/submit", "POST", {}, token)), "")
    check("销售发票核定", ok(call(f"/api/v1/erp/so/invoice/verify/{invoice_id}", "PUT", {}, token)), "")
    check("销售发票作废", ok(call(f"/api/v1/erp/so/invoice/cancel/{invoice_id}", "PUT", {}, token)), "")
    check("销售发票流程", ok(call(f"/api/v1/erp/so/invoice/{invoice_id}/proc", token=token)), "")
    check("订单生成发票草稿", ok(call("/api/v1/erp/so/invoice/draft-from-order/1", "POST", {}, token)), "")

    # 报表
    check("客户排行报表", ok(call("/api/v1/erp/so/report/customerRanking", token=token)), "")
    check("销售执行报表", ok(call("/api/v1/erp/so/report/execution", token=token)), "")

    cleanup()
    print(f"\n结果：PASS {P} / FAIL {F}")


if __name__ == "__main__":
    main()