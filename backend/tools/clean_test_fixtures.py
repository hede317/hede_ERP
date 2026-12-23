#!/usr/bin/env python3
"""清理 phase6~11、phase18 等旧回归脚本遗留的固定夹具数据。
仅清理以 T6/T7/T8/T9/T10/T11/T18 开头的测试标识行与关联信用占用，
避免重复执行旧回归时触发唯一约束冲突或固定行数断言失败。
用法：python3 backend/tools/clean_test_fixtures.py
"""
import subprocess

DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
PSQL = "/opt/homebrew/bin/psql"
PATTERNS = ["T6%", "T7%", "PL-T7%", "T8%", "T9%", "T10%", "T11%", "T12%", "T13%", "T18%"]


def psql(sql, quiet=True):
    p = subprocess.run([PSQL, DB, "-Atq", "-F", "|", "-c", sql],
                       capture_output=True, text=True, timeout=60)
    if p.returncode != 0 and not quiet:
        print("PSQL_ERR", p.stderr.strip()[:200])
    return p.returncode, p.stdout.strip()


def main():
    total = 0
    rc, cols_out = psql(
        "SELECT table_name,column_name FROM information_schema.columns "
        "WHERE table_schema='public' AND data_type IN ('character varying','text','character') "
        "ORDER BY table_name,ordinal_position;"
    )
    # 先清理 BPMN 子表，避免仅删实例后残留任务/令牌
    for sql in [
        "DELETE FROM wf_bpmn_task WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE business_key LIKE 'T18%') RETURNING 1;",
        "DELETE FROM wf_bpmn_token WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE business_key LIKE 'T18%') RETURNING 1;",
    ]:
        rc, out = psql(sql, quiet=False)
        n = len([x for x in out.splitlines() if x.strip()])
        if rc == 0 and n > 0:
            total += n
    cols = {}
    for line in cols_out.splitlines():
        if "|" not in line:
            continue
        t, c = line.split("|", 1)
        cols.setdefault(t, []).append(c)
    for table, clist in cols.items():
        if table in ("sys_oper_log", "sys_logininfor"):
            continue
        cond = " OR ".join(f"\"{c}\"::text LIKE '{pat}'" for c in clist for pat in PATTERNS)
        sql = f'DELETE FROM "{table}" WHERE {cond} RETURNING 1;'
        rc, out = psql(sql, quiet=True)
        n = len([x for x in out.splitlines() if x.strip()])
        if rc == 0 and n > 0:
            total += n
            print(f"cleaned {table}: {n}")
    # 信用占用：清理 phase7 固定 so_id=123 及无主 FROZEN 残留
    for sql in [
        "DELETE FROM gl_currency_rate WHERE currency = 'USD' AND base_currency = 'CNY' AND rate_date = '2026-12-18' RETURNING 1;",
        "DELETE FROM so_credit_usage WHERE client_id = 1 AND (so_id = 123 OR so_id IS NULL OR so_id = 0) RETURNING 1;",
        "DELETE FROM so_credit_usage WHERE client_id = 1 AND status = 'USED' AND amount = 6000 RETURNING 1;",
        "DELETE FROM fa_depreciation WHERE asset_id IN (SELECT asset_id FROM fa_asset WHERE asset_name LIKE 'T13%') OR asset_id NOT IN (SELECT asset_id FROM fa_asset) RETURNING 1;",
        "DELETE FROM fa_disposal WHERE asset_id IN (SELECT asset_id FROM fa_asset WHERE asset_name LIKE 'T13%') RETURNING 1;",
    ]:
        rc, out = psql(sql, quiet=False)
        n = len([x for x in out.splitlines() if x.strip()])
        if rc == 0 and n > 0:
            total += n
    print(f"clean_test_fixtures done, removed={total}")


if __name__ == "__main__":
    main()