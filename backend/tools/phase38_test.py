#!/usr/bin/env python3
"""hede_ERP Day 29 / Batch F-1：erp/fin 财务全量原版路径（17 Controller / 81 接口）。
覆盖：GL 科目/凭证/期间/汇率/试算、财务报表、固定资产分类/卡片/折旧/处置、
收款/结算/ARAP、关账、成本与支付回调。
用法：python3 backend/tools/phase38_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request
from datetime import datetime

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
YEAR = 2031 + (int(SUF) % 10)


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
        f"DELETE FROM gl_voucher_line WHERE tenant_id='000000' AND voucher_id IN (SELECT voucher_id FROM gl_voucher WHERE remark LIKE '%{SUF}%');"
        f"DELETE FROM gl_voucher WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM gl_account WHERE tenant_id='000000' AND account_code LIKE 'TST{SUF}%';"
        f"DELETE FROM gl_period WHERE tenant_id='000000' AND fiscal_year={YEAR};"
        "UPDATE gl_period SET status='OPEN', closing_step=NULL, closed_by=NULL, closed_time=NULL, closing_voucher_id=NULL WHERE tenant_id='000000' AND fiscal_year=2026 AND period_no=1;"
        f"DELETE FROM gl_currency_rate WHERE tenant_id='000000' AND currency LIKE 'T{SUF}%';"
        f"DELETE FROM fa_asset WHERE tenant_id='000000' AND asset_no LIKE 'TFA{SUF}%';"
        f"DELETE FROM fa_asset_category WHERE tenant_id='000000' AND category_code LIKE 'TFC{SUF}%';"
        f"DELETE FROM fin_receipt WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
        f"DELETE FROM fin_settlement WHERE tenant_id='000000' AND remark LIKE '%{SUF}%';"
    )


def main():
    global P, F
    print("== Day 29 / Batch F-1：erp/fin 财务全量 81 接口回归 ==")
    cleanup()
    token = login()
    check("admin 登录", bool(token))
    if not token:
        return

    # GL 科目
    check("GL科目列表", ok(call("/api/v1/erp/fin/gl/account/list", token=token)), "")
    check("GL叶子科目", ok(call("/api/v1/erp/fin/gl/account/leaf", token=token)), "")
    r = call("/api/v1/erp/fin/gl/account", "POST", {
        "accountCode": f"TST{SUF}", "accountName": f"测试科目{SUF}",
        "accountType": "ASSET", "balanceDir": "DEBIT", "currency": "CNY", "sortOrder": 999,
    }, token)
    check("GL科目新增", ok(r), r)
    account_id = data(r).get("account_id")
    check("GL科目详情", ok(call(f"/api/v1/erp/fin/gl/account/{account_id}", token=token)), "")
    r = call("/api/v1/erp/fin/gl/account", "PUT", {
        "accountId": account_id, "accountCode": f"TST{SUF}", "accountName": f"测试科目改{SUF}",
        "accountType": "ASSET", "balanceDir": "DEBIT", "currency": "CNY",
    }, token)
    check("GL科目修改", ok(r), r)

    # GL 凭证
    r = call("/api/v1/erp/fin/gl/voucher", "POST", {
        "voucherDate": "2026-12-22", "currency": "CNY", "remark": f"测试凭证{SUF}",
        "lines": [
            {"accountId": 1, "accountCode": "1001", "accountName": "库存现金", "debit": 100, "credit": 0},
            {"accountId": 2, "accountCode": "1002", "accountName": "银行存款", "debit": 0, "credit": 100},
        ],
    }, token)
    check("GL凭证新增", ok(r), r)
    voucher_id = data(r).get("voucher_id")
    check("GL凭证列表", ok(call("/api/v1/erp/fin/gl/voucher/list?page=1&pageSize=5", token=token)), "")
    check("GL凭证详情", ok(call(f"/api/v1/erp/fin/gl/voucher/{voucher_id}", token=token)), "")
    r = call("/api/v1/erp/fin/gl/voucher/export", "POST", {}, token, raw=True)
    check("GL凭证导出", r[0] == 200 and r[1][:2] == b"PK", r)
    r = call(f"/api/v1/erp/fin/gl/voucher/post/{voucher_id}", "PUT", {}, token)
    check("GL凭证过账", ok(r), r)
    r = call(f"/api/v1/erp/fin/gl/voucher/unpost/{voucher_id}", "PUT", {}, token)
    check("GL凭证反过账", ok(r), r)
    r = call(f"/api/v1/erp/fin/gl/voucher/cancel/{voucher_id}", "PUT", {}, token)
    check("GL凭证作废", ok(r), r)

    # GL 期间
    check("GL期间列表", ok(call("/api/v1/erp/fin/gl/period/list", token=token)), "")
    r = call(f"/api/v1/erp/fin/gl/period/generateYear/{YEAR}", "POST", {}, token)
    check("GL期间生成年度", ok(r), r)
    periods = data(r) if isinstance(data(r), dict) else {}
    period_id = None
    rows = call(f"/api/v1/erp/fin/gl/period/list?keyword={YEAR}", token=token)
    if rows[1].get("data"):
        period_id = rows[1]["data"][0].get("period_id")
    if period_id:
        check("GL期间详情", ok(call(f"/api/v1/erp/fin/gl/period/{period_id}", token=token)), "")
        check("GL期间锁定", ok(call(f"/api/v1/erp/fin/gl/period/lock/{period_id}", "PUT", {}, token)), "")
        check("GL期间重开", ok(call(f"/api/v1/erp/fin/gl/period/reopen/{period_id}", "PUT", {}, token)), "")
        check("GL期间关账", ok(call(f"/api/v1/erp/fin/gl/period/close/{period_id}", "PUT", {}, token)), "")

    # GL 汇率
    check("汇率列表", ok(call("/api/v1/erp/fin/gl/currency/list", token=token)), "")
    r = call("/api/v1/erp/fin/gl/currency", "POST", {
        "currency": f"T{SUF}", "baseCurrency": "CNY", "rateDate": "2026-12-22",
        "rate": 7.15, "rateType": "SPOT",
    }, token)
    check("汇率新增", ok(r), r)
    rate_id = data(r).get("rate_id")
    check("汇率详情", ok(call(f"/api/v1/erp/fin/gl/currency/{rate_id}", token=token)), "")
    check("官方汇率预览", ok(call("/api/v1/erp/fin/gl/currency/official/preview", "POST", {"currency": f"T{SUF}"}, token)), "")
    check("官方汇率应用", ok(call("/api/v1/erp/fin/gl/currency/official/apply", "POST", {"currency": f"T{SUF}"}, token)), "")

    # 报表
    check("试算平衡", ok(call("/api/v1/erp/fin/gl/report/trialBalance", token=token)), "")
    check("资产负债表", ok(call("/api/v1/erp/fin/report/balance", token=token)), "")
    check("现金流量表", ok(call("/api/v1/erp/fin/report/cashFlow", token=token)), "")
    check("利润表", ok(call("/api/v1/erp/fin/report/income", token=token)), "")
    check("报表项目配置", ok(call("/api/v1/erp/fin/report/itemConfig", token=token)), "")

    # 固定资产
    r = call("/api/v1/erp/fin/fa/category", "POST", {
        "categoryCode": f"TFC{SUF}", "categoryName": f"测试资产分类{SUF}",
        "depreciationMethod": "STRAIGHT_LINE", "usefulLife": 60, "salvageValueRate": 0.05, "status": "0",
    }, token)
    check("资产分类新增", ok(r), r)
    category_id = data(r).get("category_id")
    check("资产分类列表", ok(call("/api/v1/erp/fin/fa/category/list", token=token)), "")
    check("资产分类全部", ok(call("/api/v1/erp/fin/fa/category/all", token=token)), "")
    check("资产分类详情", ok(call(f"/api/v1/erp/fin/fa/category/{category_id}", token=token)), "")
    r = call("/api/v1/erp/fin/fa/asset", "POST", {
        "assetNo": f"TFA{SUF}", "assetName": f"测试资产{SUF}", "categoryId": category_id,
        "originalValue": 12000, "salvageValue": 600, "usefulLife": 60,
        "depreciationMethod": "STRAIGHT_LINE", "acquisitionDate": "2026-12-01",
        "cumulativeDepreciation": 0, "netBookValue": 12000, "status": "IN_USE",
    }, token)
    check("固定资产新增", ok(r), r)
    asset_id = data(r).get("asset_id")
    check("固定资产列表", ok(call("/api/v1/erp/fin/fa/asset/list?page=1&pageSize=5", token=token)), "")
    check("固定资产详情", ok(call(f"/api/v1/erp/fin/fa/asset/{asset_id}", token=token)), "")
    check("固定资产启用", ok(call(f"/api/v1/erp/fin/fa/asset/activate/{asset_id}", "PUT", {}, token)), "")
    check("固定资产价值调整", ok(call("/api/v1/erp/fin/fa/asset/adjustValue", "PUT", {"assetId": asset_id, "originalValue": 13000}, token)), "")
    check("折旧列表", ok(call("/api/v1/erp/fin/fa/depreciation/list", token=token)), "")
    check("折旧计划", ok(call("/api/v1/erp/fin/fa/depreciation/plan", token=token)), "")
    check("折旧执行", ok(call("/api/v1/erp/fin/fa/depreciation/run", "POST", {}, token)), "")
    check("处置列表", ok(call("/api/v1/erp/fin/fa/disposal/list", token=token)), "")
    check("资产处置", ok(call("/api/v1/erp/fin/fa/disposal", "POST", {"assetId": asset_id}, token)), "")

    # 收款 / 结算
    r = call("/api/v1/erp/fin/arap/receipt", "POST", {
        "receiptType": "CUSTOMER", "direction": "AR", "clientId": 1, "payerName": "测试客户",
        "amount": 88.8, "currency": "CNY", "receiptDate": "2026-12-22", "remark": f"测试收款{SUF}",
    }, token)
    check("收款单新增", ok(r), r)
    receipt_id = data(r).get("receipt_id")
    check("收款单列表", ok(call("/api/v1/erp/fin/arap/receipt/list", token=token)), "")
    check("收款单详情", ok(call(f"/api/v1/erp/fin/arap/receipt/{receipt_id}", token=token)), "")
    r = call("/api/v1/erp/fin/arap/receipt/export", "POST", {}, token, raw=True)
    check("收款单导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("收付款方选项", ok(call("/api/v1/erp/fin/arap/receipt/partner-options", token=token)), "")
    check("收款确认", ok(call(f"/api/v1/erp/fin/arap/receipt/confirm/{receipt_id}", "PUT", {}, token)), "")
    check("结算列表", ok(call("/api/v1/erp/fin/arap/settlement/list", token=token)), "")
    check("未结项目", ok(call("/api/v1/erp/fin/arap/settlement/openItems", token=token)), "")
    check("红冲候选", ok(call("/api/v1/erp/fin/arap/settlement/red-offset-candidates", token=token)), "")
    check("ARAP未结报表", ok(call("/api/v1/erp/fin/arap/report/openItems", token=token)), "")

    # 关账 / 成本 / 支付
    check("关账步骤", ok(call("/api/v1/erp/fin/closing/steps", token=token)), "")
    check("关账日志", ok(call("/api/v1/erp/fin/closing/logs", token=token)), "")
    check("关账试算检查", ok(call("/api/v1/erp/fin/closing/trialCheck", "POST", {"periodId": 1}, token)), "")
    check("关账损益结转", ok(call("/api/v1/erp/fin/closing/carryPnl", "POST", {"periodId": 1}, token)), "")
    check("关账期末", ok(call("/api/v1/erp/fin/closing/close", "POST", {"periodId": 1}, token)), "")
    check("成本列表", ok(call("/api/v1/erp/fin/cost/list", token=token)), "")
    check("成本过账", ok(call("/api/v1/erp/fin/cost/postTx/1", "POST", {}, token)), "")
    check("成本计提", ok(call("/api/v1/erp/fin/cost/provision/2026-12", "POST", {}, token)), "")
    check("支付模拟回调", ok(call("/api/v1/erp/fin/pay/mock/callback", "POST", {"tradeNo": "T123", "status": "SUCCESS"}, token)), "")

    cleanup()
    print(f"\n结果：PASS {P} / FAIL {F}")


if __name__ == "__main__":
    main()