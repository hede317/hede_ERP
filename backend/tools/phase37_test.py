#!/usr/bin/env python3
"""hede_ERP Day 28 / Batch P-5：erp/pu 采购全量原版路径（15 Controller / 114 接口）。
覆盖：订单/申请/合同/发票/退货/供应商评价 基础 CRUD + 导出 + 业务动作；采购报表；
认证采购与销售采购联动轻量闭环。
用法：python3 backend/tools/phase37_test.py
"""
import json
import os
import shutil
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
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def items(r):
    v = r[1].get("data")
    if isinstance(v, dict):
        return v.get("items") or []
    return v if isinstance(v, list) else []


def cleanup():
    psql(
        f"DELETE FROM pu_purchase_order_line WHERE tenant_id='000000' AND order_id IN (SELECT order_id FROM pu_purchase_order WHERE remark LIKE '%{SUF}%' OR order_no LIKE '%{SUF}%');"
        f"DELETE FROM pu_purchase_order WHERE tenant_id='000000' AND (remark LIKE '%{SUF}%' OR order_no LIKE '%{SUF}%');"
        f"DELETE FROM pu_purchase_requisition_line WHERE tenant_id='000000' AND requisition_id IN (SELECT requisition_id FROM pu_purchase_requisition WHERE remark LIKE '%{SUF}%' OR requisition_name LIKE '%{SUF}%');"
        f"DELETE FROM pu_purchase_requisition WHERE tenant_id='000000' AND (remark LIKE '%{SUF}%' OR requisition_name LIKE '%{SUF}%');"
        f"DELETE FROM pu_contract_line WHERE tenant_id='000000' AND contract_id IN (SELECT contract_id FROM pu_contract WHERE remark LIKE '%{SUF}%' OR contract_name LIKE '%{SUF}%');"
        f"DELETE FROM pu_contract WHERE tenant_id='000000' AND (remark LIKE '%{SUF}%' OR contract_name LIKE '%{SUF}%');"
        f"DELETE FROM pu_invoice_line WHERE tenant_id='000000' AND invoice_id IN (SELECT invoice_id FROM pu_invoice WHERE remark LIKE '%{SUF}%' OR supplier_invoice_no LIKE '%{SUF}%');"
        f"DELETE FROM pu_invoice WHERE tenant_id='000000' AND (remark LIKE '%{SUF}%' OR supplier_invoice_no LIKE '%{SUF}%');"
        f"DELETE FROM pu_purchase_return_line WHERE tenant_id='000000' AND return_id IN (SELECT return_id FROM pu_purchase_return WHERE remark LIKE '%{SUF}%');"
        f"DELETE FROM pu_purchase_return WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM pu_vendor_evaluation WHERE tenant_id='000000' AND eval_period = to_char(now(),'YYYY-MM') AND vendor_id=1;"
    )


def main():
    global P, F
    print("== Day 28 / Batch P-5：erp/pu 采购全量 114 接口回归 ==")
    cleanup()
    token = login()
    check("admin 登录", bool(token))
    if not token:
        return

    # 采购订单
    r = call("/api/v1/erp/pu/order", "POST", {
        "vendorId": 1, "orderDate": "2026-12-22", "expectedArrivalDate": "2026-12-31",
        "remark": f"PU订单{SUF}",
        "lines": [{"materialId": 1, "quantity": 5, "unitPrice": 10, "remark": "test"}],
    }, token)
    check("采购订单新增", ok(r), r)
    order_id = data(r).get("order_id")
    check("采购订单列表", ok(call("/api/v1/erp/pu/order/list?page=1&pageSize=5", token=token)), "")
    check("采购订单详情", ok(call(f"/api/v1/erp/pu/order/{order_id}", token=token)), "")
    check("采购订单行", ok(call(f"/api/v1/erp/pu/order/{order_id}/lines", token=token)), "")
    check("订单流程实例", ok(call(f"/api/v1/erp/pu/order/{order_id}/proc", token=token)), "")
    r = call("/api/v1/erp/pu/order/export", "POST", {}, token, raw=True)
    check("采购订单导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("采购订单差异报表", ok(call("/api/v1/erp/pu/order/diff-report", token=token)), "")
    r = call(f"/api/v1/erp/pu/order/{order_id}/submit", "POST", {}, token)
    check("采购订单提交", ok(r), r)
    r = call(f"/api/v1/erp/pu/order/cancel/{order_id}", "PUT", {}, token)
    check("采购订单取消", ok(r), r)
    call(f"/api/v1/erp/pu/order/{order_id}", "DELETE", None, token)

    # 采购申请
    r = call("/api/v1/erp/pu/requisition", "POST", {
        "applicantName": "admin", "remark": f"PU申请{SUF}",
        "lines": [{"materialId": 1, "quantity": 8, "remark": "test"}],
    }, token)
    check("采购申请新增", ok(r), r)
    req_id = data(r).get("requisition_id")
    check("采购申请列表", ok(call("/api/v1/erp/pu/requisition/list?page=1&pageSize=5", token=token)), "")
    check("采购申请详情", ok(call(f"/api/v1/erp/pu/requisition/{req_id}", token=token)), "")
    check("采购申请流程", ok(call(f"/api/v1/erp/pu/requisition/{req_id}/proc", token=token)), "")
    r = call("/api/v1/erp/pu/requisition/export", "POST", {}, token, raw=True)
    check("采购申请导出", r[0] == 200 and r[1][:2] == b"PK", r)
    r = call(f"/api/v1/erp/pu/requisition/{req_id}/submit", "POST", {}, token)
    check("采购申请提交", ok(r), r)
    r = call(f"/api/v1/erp/pu/requisition/certified/{req_id}/approve", "POST", {}, token)
    check("采购申请审批", ok(r), r)
    r = call(f"/api/v1/erp/pu/requisition/convert/{req_id}", "PUT", {"vendorId": 1}, token)
    check("采购申请转订单", ok(r), r)
    call(f"/api/v1/erp/pu/requisition/{req_id}", "DELETE", None, token)
    r = call("/api/v1/erp/pu/requisition/generate-from-low-stock", "POST", {}, token)
    check("低库存自动请购", ok(r), r)

    # 采购合同
    r = call("/api/v1/erp/pu/contract", "POST", {
        "contractName": f"PU合同{SUF}", "vendorId": 1, "remark": f"PU合同{SUF}",
        "signDate": "2026-12-22", "currency": "CNY",
        "lines": [{"materialId": 1, "quantity": 10, "unitPrice": 9.5}],
    }, token)
    check("采购合同新增", ok(r), r)
    contract_id = data(r).get("contract_id")
    check("采购合同列表", ok(call("/api/v1/erp/pu/contract/list?page=1&pageSize=5", token=token)), "")
    check("采购合同详情", ok(call(f"/api/v1/erp/pu/contract/{contract_id}", token=token)), "")
    r = call("/api/v1/erp/pu/contract/export", "POST", {}, token, raw=True)
    check("采购合同导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("合同审批模板", ok(call("/api/v1/erp/pu/contract/approval-templates", token=token)), "")
    r = call("/api/v1/erp/pu/contract/submit", "POST", {"contractId": contract_id}, token)
    check("采购合同提交", ok(r), r)
    check("合同流程实例", ok(call(f"/api/v1/erp/pu/contract/procInsId/{contract_id}", token=token)), "")
    r = call(f"/api/v1/erp/pu/contract/createOrder/{contract_id}", "POST", {}, token)
    check("采购合同转订单", ok(r), r)
    call(f"/api/v1/erp/pu/contract/{contract_id}", "DELETE", None, token)

    # 采购发票
    r = call("/api/v1/erp/pu/invoice", "POST", {
        "supplierInvoiceNo": f"PUI{SUF}", "invoiceType": "VAT", "vendorId": 1,
        "invoiceDate": "2026-12-22", "currency": "CNY", "remark": f"PU发票{SUF}",
        "lines": [{"materialId": 1, "quantity": 2, "unitPrice": 10, "taxRate": 0.13}],
    }, token)
    check("采购发票新增", ok(r), r)
    invoice_id = data(r).get("invoice_id")
    check("采购发票列表", ok(call("/api/v1/erp/pu/invoice/list?page=1&pageSize=5", token=token)), "")
    check("采购发票详情", ok(call(f"/api/v1/erp/pu/invoice/{invoice_id}", token=token)), "")
    r = call("/api/v1/erp/pu/invoice/export", "POST", {}, token, raw=True)
    check("采购发票导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("发票匹配", ok(call(f"/api/v1/erp/pu/invoice/match/{invoice_id}", token=token)), "")
    r = call(f"/api/v1/erp/pu/invoice/quantity-reconciliation/{invoice_id}", "POST", {}, token)
    check("发票数量对账", ok(r), r)
    check("发票候选收货", ok(call("/api/v1/erp/pu/invoice/receipt-candidates", token=token)), "")
    check("供应商开票汇总", ok(call("/api/v1/erp/pu/invoice/vendor-billing/1", token=token)), "")
    r = call(f"/api/v1/erp/pu/invoice/verify/{invoice_id}", "PUT", {}, token)
    check("发票核定", ok(r), r)
    r = call(f"/api/v1/erp/pu/invoice/receipt-source-backfill/{invoice_id}", "POST", {"orderId": 1}, token)
    check("发票来源回填", ok(r), r)
    call(f"/api/v1/erp/pu/invoice/{invoice_id}", "DELETE", None, token)

    # 采购退货
    r = call("/api/v1/erp/pu/return", "POST", {
        "vendorId": 1, "returnDate": "2026-12-22", "returnReason": "质量", "remark": f"PU退货{SUF}",
        "lines": [{"materialId": 1, "returnQuantity": 1, "unitPrice": 10, "taxRate": 0.13}],
    }, token)
    check("采购退货新增", ok(r), r)
    return_id = data(r).get("return_id")
    check("采购退货列表", ok(call("/api/v1/erp/pu/return/list?page=1&pageSize=5", token=token)), "")
    check("采购退货详情", ok(call(f"/api/v1/erp/pu/return/{return_id}", token=token)), "")
    r = call("/api/v1/erp/pu/return/export", "POST", {}, token, raw=True)
    check("采购退货导出", r[0] == 200 and r[1][:2] == b"PK", r)
    r = call("/api/v1/erp/pu/return/sources", token=token)
    check("退货来源订单", ok(r), "")
    raw_sources = r[1].get("data") if ok(r) else []
    if isinstance(raw_sources, dict):
        sources = raw_sources.get("items") or raw_sources.get("rows") or []
    else:
        sources = raw_sources if isinstance(raw_sources, list) else []
    source_id = (sources[0].get("order_id") if sources else None)
    check("退货来源明细", bool(source_id) and ok(call(f"/api/v1/erp/pu/return/sources/{source_id}", token=token)), source_id)
    check("退货单收货记录", ok(call(f"/api/v1/erp/pu/return/{return_id}/receipts", token=token)), "")
    r = call(f"/api/v1/erp/pu/return/{return_id}/submit", "POST", {}, token)
    check("采购退货提交", ok(r), r)
    r = call(f"/api/v1/erp/pu/return/confirm/{return_id}", "PUT", {}, token)
    check("采购退货确认", ok(r), r)
    call(f"/api/v1/erp/pu/return/{return_id}", "DELETE", None, token)

    # 供应商评价 / 报表
    r = call("/api/v1/erp/pu/vendor-evaluation/calculate/1", "POST", {}, token)
    check("供应商评价计算", ok(r), r)
    r = call("/api/v1/erp/pu/vendor-evaluation/calculate-all", "POST", {}, token)
    check("供应商评价全量计算", ok(r), r)
    check("供应商评价列表", ok(call("/api/v1/erp/pu/vendor-evaluation/list?page=1&pageSize=5", token=token)), "")
    check("供应商评价分布", ok(call("/api/v1/erp/pu/vendor-evaluation/distribution", token=token)), "")
    check("供应商评价趋势", ok(call("/api/v1/erp/pu/vendor-evaluation/trend/1", token=token)), "")
    r = call("/api/v1/erp/pu/vendor-evaluation/export", "POST", {}, token, raw=True)
    check("供应商评价导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("采购交付率报表", ok(call("/api/v1/erp/pu/report/deliveryRate", token=token)), "")
    r = call("/api/v1/erp/pu/report/deliveryRate/export", "POST", {}, token, raw=True)
    check("采购交付率导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("采购执行报表", ok(call("/api/v1/erp/pu/report/execution", token=token)), "")

    # 认证采购 / 销售采购联动
    check("认证采购上下文", ok(call("/api/v1/erp/pu/requisition/certified/context", token=token)), "")
    check("认证采购流程上下文", ok(call("/api/v1/erp/pu/requisition/certified/workflow-context", token=token)), "")
    check("认证订单流程上下文", ok(call("/api/v1/erp/pu/order/certified/workflow-context", token=token)), "")
    check("销售采购分配", ok(call("/api/v1/erp/pu/order/certified/sales/1/allocations", token=token)), "")
    check("销售采购请购分配", ok(call("/api/v1/erp/pu/requisition/certified/sales/1/allocations", token=token)), "")
    check("销售订单采购视图", ok(call("/api/v1/erp/so/orderheader/1/procurement", token=token)), "")
    r = call("/api/v1/erp/so/orderheader/1/procurement/replenish", "POST", {}, token)
    check("销售订单补货建议", ok(r), r)

    cleanup()
    print(f"\n结果：PASS {P} / FAIL {F}")


if __name__ == "__main__":
    main()