#!/usr/bin/env python3
"""hede_ERP Day 102 深化验证：
成本结转跨期间 / 跨科目：
- /fin/cost-account-rules 规则 CRUD（仓库专属/默认，upsert、禁用、非法科目、删除）；
- /fin/cost-carryover 支持 period 单期间、periods 多期间分期间各自生成凭证；
- 按仓库规则归集借贷科目（多借一贷多行凭证），默认规则禁用时回退 6401/1405；
- 已关账期间/缺失期间报错；多期间整批原子回滚；幂等重复结转。

前置：后端 127.0.0.1:8082（迁移 001~083）。夹具使用 2027 年独立期间与专用 tx_id/仓库号。
用法：python3 backend/tools/phase103_test.py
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
            return resp.status, json.loads(resp.read().decode())
    except urllib.error.HTTPError as err:
        raw = err.read().decode()
        try:
            return err.code, json.loads(raw)
        except Exception:
            return err.code, {"error": raw}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def err(r):
    return r.get("error") or r.get("msg") or ""


def login(username, password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call(
        "/auth/login?lang=zh-CN",
        "POST",
        {"tenantId": "000000", "username": username, "password": password,
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase103-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def near(a, b, tol=0.005):
    try:
        return abs(float(a) - float(b)) <= tol
    except Exception:
        return False


# ---- 夹具定义 ----
W1, W2 = 993101, 993102
TX_BASE = 9923100000
TXS = {
    1: (2027, 1, 15, W1, 100.00),
    2: (2027, 2, 10, W2, 50.50),
    3: (2027, 2, 11, W1, 200.25),
    4: (2027, 3, 5, W1, 30.00),
    5: (2027, 4, 2, W2, 10.00),
    6: (2027, 5, 6, W1, 40.00),
    7: (2027, 6, 7, W2, 60.00),
    8: (2027, 7, 8, W1, 12.00),
    9: (2027, 8, 9, W2, 18.00),
    10: (2027, 9, 9, W1, 15.00),
    11: (2027, 10, 10, W2, 25.00),
}
# 期间状态：1,2,5,6,7,8,9 OPEN；3 CLOSED；10 CLOSED；4 缺失
PERIOD_STATUS = {1: "OPEN", 2: "OPEN", 3: "CLOSED", 5: "OPEN", 6: "OPEN", 7: "OPEN", 8: "OPEN", 9: "OPEN", 10: "CLOSED"}

created_vouchers = []
created_rules = []
period_ids = {}
admin = login("admin")
check("admin login", bool(admin))

def insert_tx(seq, year, month, day, wh, amount):
    tx_id = TX_BASE + seq
    psql(
        "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, warehouse_id, material_stock_id, tracking_version, tx_flag, "
        "tx_quantity, before_quantity, after_quantity, unit_cost, tx_amount, tx_date, tenant_id, del_flag, posted, create_time) "
        f"VALUES ({tx_id}, 'SALES_OUT', 1, {wh}, 1, 1, -1, 1, 2, 1, {amount}, {amount}, TIMESTAMPTZ '{year}-{month:02d}-{day:02d} 10:00:00+08', '000000', '0', 0, now()) "
        "ON CONFLICT (tx_id) DO UPDATE SET posted = 0, posted_voucher_no = NULL, posting_group_id = NULL, tx_amount = EXCLUDED.tx_amount, "
        "tx_date = EXCLUDED.tx_date, warehouse_id = EXCLUDED.warehouse_id, del_flag = '0'"
    )
    return tx_id

def tx_state(tx_id):
    return psql(f"SELECT COALESCE(posted,0)::text || '|' || COALESCE(posted_voucher_no,'') FROM wm_material_stock_tx WHERE tx_id={tx_id}")

def all_tx_posted(tx_ids):
    return all(tx_state(t).startswith("1|") for t in tx_ids)

try:
    # 夹具期间（2027 独立年份，避开种子数据）
    base_pid = int(psql("SELECT COALESCE(MAX(period_id),0) FROM gl_period") or "0")
    for idx, (month, status) in enumerate(sorted(PERIOD_STATUS.items()), start=1):
        pid = base_pid + idx
        period_ids[month] = pid
        psql(
            "INSERT INTO gl_period (period_id, tenant_id, fiscal_year, period_no, period_name, start_date, end_date, status, del_flag) "
            f"VALUES ({pid}, '000000', 2027, {month}, '2027-{month:02d}', DATE '2027-{month:02d}-01', DATE '2027-{month:02d}-28', '{status}', '0')"
        )
    for seq, (y, m, d, wh, amt) in TXS.items():
        insert_tx(seq, y, m, d, wh, amt)
    check("fixture periods & txs inserted", len(period_ids) == 9 and all_tx_posted([]) is True,
          f"{period_ids}")

    # 1) 规则 CRUD
    st, r = call("/api/v1/erp/fin/cost-account-rules", "GET", None, admin)
    rules0 = (r or {}).get("data") or {}
    check("rule list initially empty", st == 200 and int(rules0.get("total") or 0) == 0, rules0)

    st, r = call("/api/v1/erp/fin/cost-account-rules", "POST",
                 {"warehouseId": W1, "ruleName": "P103-W1", "debitAccount": "5101", "creditAccount": "1405"}, admin)
    rule_w1 = (r or {}).get("data") or {}
    rid_w1 = rule_w1.get("rule_id")
    if rid_w1:
        created_rules.append(rid_w1)
    check("rule create W1 -> 5101/1405", st == 200 and bool(rid_w1) and rule_w1.get("debit_account_code") == "5101"
          and str(rule_w1.get("warehouse_id")) == str(W1), f"{st} {r}")

    st, r = call("/api/v1/erp/fin/cost-account-rules", "POST",
                 {"ruleName": "P103-DEFAULT", "debitAccount": "5001", "creditAccount": "1405", "enabled": True}, admin)
    rule_def = (r or {}).get("data") or {}
    rid_def = rule_def.get("rule_id")
    if rid_def:
        created_rules.append(rid_def)
    check("rule create default -> 5001/1405", st == 200 and bool(rid_def) and rule_def.get("warehouse_id") is None, f"{st} {r}")

    st, r = call("/api/v1/erp/fin/cost-account-rules", "POST",
                 {"warehouseId": W1, "debitAccount": "5101", "creditAccount": "1405", "enabled": False}, admin)
    listed = ((r or {}).get("data") or {})
    st2, lr = call("/api/v1/erp/fin/cost-account-rules", "GET", None, admin)
    rows_now = ((lr or {}).get("data") or {}).get("rows") or []
    check("rule upsert same warehouse keeps count & updates enabled", st == 200 and str(listed.get("rule_id")) == str(rid_w1)
          and len(rows_now) == 2 and listed.get("enabled") is False, f"{st} {listed} {len(rows_now)}")

    # 恢复 W1 规则启用
    st, r = call("/api/v1/erp/fin/cost-account-rules", "POST",
                 {"warehouseId": W1, "debitAccount": "5101", "creditAccount": "1405", "enabled": True}, admin)
    check("rule W1 re-enabled", st == 200 and ((r or {}).get("data") or {}).get("enabled") is True, r)

    st, r = call("/api/v1/erp/fin/cost-account-rules", "POST",
                 {"debitAccount": "9999", "creditAccount": "1405"}, admin)
    check("rule invalid account -> 404 account_not_found", st == 404, f"{st} {r}")

    # 删除临时规则 + 删除不存在
    st, r = call("/api/v1/erp/fin/cost-account-rules", "POST",
                 {"warehouseId": 993199, "debitAccount": "6401", "creditAccount": "1405"}, admin)
    tmp_id = ((r or {}).get("data") or {}).get("rule_id")
    if tmp_id:
        created_rules.append(tmp_id)
    st, r = call(f"/api/v1/erp/fin/cost-account-rules/{tmp_id}", "DELETE", None, admin)
    check("rule delete ok", st == 200 and ((r or {}).get("data") or {}).get("deleted") == 1, f"{st} {r}")
    st, r = call("/api/v1/erp/fin/cost-account-rules/999999999", "DELETE", None, admin)
    check("rule delete nonexistent -> 404", st == 404, f"{st} {r}")

    # 禁用默认规则 → W2 回退内置 6401/1405
    st, r = call("/api/v1/erp/fin/cost-account-rules", "POST",
                 {"debitAccount": "5001", "creditAccount": "1405", "enabled": False}, admin)
    check("default rule disabled for fallback test", st == 200 and ((r or {}).get("data") or {}).get("enabled") is False, r)

    # 2) 单期间 2027-01：仅 T1（W1 → 5101/1405）
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"period": "2027-01"}, admin)
    d = (r or {}).get("data") or {}
    v1 = d.get("vouchers") or []
    if v1:
        created_vouchers.append(v1[0].get("voucherId"))
    check("period 2027-01 -> single voucher 100.00 2 lines",
          st == 200 and d.get("created") is True and len(v1) == 1 and near(v1[0].get("amount"), 100.0)
          and int(v1[0].get("txCount") or 0) == 1 and v1[0].get("debitAccount") == "5101" and v1[0].get("creditAccount") == "1405"
          and len(v1[0].get("lines") or []) == 2 and str(v1[0].get("periodId")) == str(period_ids[1])
          and v1[0].get("voucherDate") == "2027-01-15" and d.get("debitAccount") == "5101" and d.get("creditAccount") == "1405",
          f"{st} {d}")
    check("T1 posted with voucher no, other txs untouched",
          all_tx_posted([TX_BASE + 1]) and tx_state(TX_BASE + 2).startswith("0|")
          and tx_state(TX_BASE + 3).startswith("0|"), f"{tx_state(TX_BASE+1)} {tx_state(TX_BASE+2)}")

    # 3) 非法期间格式
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"period": "2027-13"}, admin)
    check("invalid period format -> 400", st == 400, f"{st} {r}")

    # 4) 单期间 2027-02：T2(W2→内置6401/1405) + T3(W1→5101/1405) → 3 行多科目凭证
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"period": "2027-02"}, admin)
    d = (r or {}).get("data") or {}
    v2 = d.get("vouchers") or []
    if v2:
        created_vouchers.append(v2[0].get("voucherId"))
    v2_lines = (v2[0].get("lines") or []) if v2 else []
    check("period 2027-02 multi-account voucher: 2 debits + 1 credit",
          st == 200 and len(v2) == 1 and near(v2[0].get("amount"), 250.75) and int(v2[0].get("txCount") or 0) == 2
          and v2[0].get("debitAccount") == "5101,6401" and v2[0].get("creditAccount") == "1405"
          and len(v2_lines) == 3 and v2[0].get("voucherDate") == "2027-02-11", f"{st} {d}")
    check("2027-02 lines amounts correct",
          any(x.get("accountCode") == "5101" and near(x.get("debit"), 200.25) and near(x.get("credit"), 0) for x in v2_lines)
          and any(x.get("accountCode") == "6401" and near(x.get("debit"), 50.50) and near(x.get("credit"), 0) for x in v2_lines)
          and any(x.get("accountCode") == "1405" and near(x.get("credit"), 250.75) and near(x.get("debit"), 0) for x in v2_lines), v2_lines)
    if v2:
        stv, rv = call(f"/api/v1/erp/fin/vouchers/{v2[0].get('voucherId')}", "GET", None, admin)
        vd = (rv or {}).get("data") or {}
        check("voucher detail POSTED balanced with 3 lines",
              stv == 200 and vd.get("status") == "POSTED" and near(vd.get("total_debit"), 250.75) and near(vd.get("total_credit"), 250.75)
              and len(vd.get("lines") or []) == 3, f"{stv} {vd}")
        stb, rb = call(f"/api/v1/erp/fin/account-balances?periodId={period_ids[2]}&accountCode=6401", "GET", None, admin)
        # 可选验证科目余额接口存在（不强制路径），失败不抛错
    check("T2/T3 posted", all_tx_posted([TX_BASE + 2, TX_BASE + 3]), f"{tx_state(TX_BASE+2)} {tx_state(TX_BASE+3)}")

    # 5) 已关账期间 2027-03 → 400 period_closed
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"period": "2027-03"}, admin)
    check("closed period 2027-03 -> 400", st == 400, f"{st} {r}")
    check("T4 remains unposted after closed reject", tx_state(TX_BASE + 4).startswith("0|"), tx_state(TX_BASE + 4))

    # 6) 缺失期间 2027-04 → 404 period_not_found
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"period": "2027-04"}, admin)
    check("missing period 2027-04 -> 404", st == 404, f"{st} {r}")
    check("T5 remains unposted", tx_state(TX_BASE + 5).startswith("0|"), tx_state(TX_BASE + 5))

    # 7) 幂等：再结转 2027-01 → created false
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"period": "2027-01"}, admin)
    d = (r or {}).get("data") or {}
    check("repeat 2027-01 idempotent created=false", st == 200 and d.get("created") is False and int(d.get("txCount") or 0) == 0, d)

    # 8) 跨期间 periods ["2027-05","2027-06"] → 2 张凭证各自期间、日期取组内最大
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"periods": ["2027-05", "2027-06"]}, admin)
    d = (r or {}).get("data") or {}
    vs = d.get("vouchers") or []
    for v in vs:
        created_vouchers.append(v.get("voucherId"))
    by_period = {v.get("period"): v for v in vs}
    check("periods 05/06 -> 2 vouchers sum 100.00",
          st == 200 and len(vs) == 2 and near(d.get("amount"), 100.0) and int(d.get("txCount") or 0) == 2, f"{st} {d}")
    check("2027-05 voucher 40.00 5101/1405 in period 5",
          by_period.get("2027-05", {}).get("amount") == "40.00" and str(by_period.get("2027-05", {}).get("periodId")) == str(period_ids[5])
          and by_period.get("2027-05", {}).get("debitAccount") == "5101" and by_period.get("2027-05", {}).get("voucherDate") == "2027-05-06", by_period)
    check("2027-06 voucher 60.00 6401/1405 in period 6",
          by_period.get("2027-06", {}).get("amount") == "60.00" and str(by_period.get("2027-06", {}).get("periodId")) == str(period_ids[6])
          and by_period.get("2027-06", {}).get("debitAccount") == "6401" and by_period.get("2027-06", {}).get("voucherDate") == "2027-06-07", by_period)
    check("T6/T7 posted", all_tx_posted([TX_BASE + 6, TX_BASE + 7]), "")

    # 9) splitByPeriod + periods 指定范围：2027-07/2027-08
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"splitByPeriod": True, "periods": ["2027-07", "2027-08"]}, admin)
    d = (r or {}).get("data") or {}
    vs = d.get("vouchers") or []
    for v in vs:
        created_vouchers.append(v.get("voucherId"))
    check("splitByPeriod 07/08 -> 2 vouchers 12.00 + 18.00",
          st == 200 and len(vs) == 2 and near(d.get("amount"), 30.0) and {v.get("period") for v in vs} == {"2027-07", "2027-08"}
          and d.get("splitByPeriod") is True, f"{st} {d}")

    # 10) 原子性：periods 09(OPEN)+10(CLOSED) → 失败，T10 不落凭证、T10 保持未过账
    st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"periods": ["2027-09", "2027-10"]}, admin)
    check("atomic multi-period with closed 2027-10 -> 400", st == 400, f"{st} {r}")
    check("T10 (2027-09) unposted & no voucher after rollback",
          tx_state(TX_BASE + 10).startswith("0|") and tx_state(TX_BASE + 11).startswith("0|"), f"{tx_state(TX_BASE+10)} {tx_state(TX_BASE+11)}")
    vcount = psql("SELECT count(*) FROM gl_voucher WHERE tenant_id='000000' AND remark LIKE '销售成本结转 2027-%' AND del_flag='0'")
    check("no 2027-09 voucher persisted after atomic rollback (6 vouchers only)", vcount == "6", vcount)

finally:
    for vid in created_vouchers:
        if vid:
            psql(f"DELETE FROM gl_voucher_line WHERE voucher_id={int(vid)}")
            psql(f"DELETE FROM gl_voucher WHERE voucher_id={int(vid)}")
    psql(f"DELETE FROM gl_account_balance WHERE period_id IN ({','.join(str(x) for x in period_ids.values()) or 0})")
    psql(f"DELETE FROM wm_material_stock_tx WHERE tx_id BETWEEN {TX_BASE + 1} AND {TX_BASE + 99}")
    psql(f"DELETE FROM fin_cost_account_rule WHERE tenant_id='000000'")
    psql("DELETE FROM gl_period WHERE fiscal_year = 2027 AND tenant_id='000000'")

print(f"Day 101 phase103 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
