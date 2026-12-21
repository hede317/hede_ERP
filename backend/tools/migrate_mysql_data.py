#!/usr/bin/env python3
"""把原版 NexusERP 的 MySQL（ry-erp）演示业务数据迁移到 hede_ERP 的 PostgreSQL。

用法：
    python3 tools/migrate_mysql_data.py                      # 迁移默认核心表
    python3 tools/migrate_mysql_data.py gl_voucher bd_client # 只迁移指定表
    python3 tools/migrate_mysql_data.py --all                # 迁移 ry-erp 中所有两边同名的表

实现：通过 `mysql` / `psql` 命令行（MySQL 在本地 Docker 容器 nexus-mysql84-local），
逐表取两库列交集，用 JSON_OBJECT 逐行导出、拼成 INSERT ... ON CONFLICT DO NOTHING。
可重复执行（幂等）。
"""
import json
import os
import subprocess
import sys
import tempfile

MYSQL_CONTAINER = os.environ.get("HEDE_ERP_MYSQL_CONTAINER", "nexus-mysql84-local")
MYSQL_ARGS = ["mysql", "-uroot", "-proot", "--default-character-set=utf8mb4", "-N", "-B", "-r"]
MYSQL_SCHEMA = "ry-erp"
PG_ENV = {**os.environ, "PGPASSWORD": os.environ.get("PGPASSWORD", "hede_ERP_dev")}
PG_ARGS = ["psql", "-h", "127.0.0.1", "-U", "hede_ERP", "-d", "hede_ERP", "-v", "ON_ERROR_STOP=1", "-q"]
BATCH = 200

DEFAULT_TABLES = [
    "bd_material_category",
    "bd_unit_of_measure",
    "bd_material",
    "bd_client",
    "bd_vendor",
    "wm_warehouse",
    "wm_storage_area",
    "wm_storage_location",
    "gl_voucher",
    "gl_voucher_line",
    "gl_account_balance",
    "fin_receipt",
    "fin_settlement",
    "so_sales_order_header",
    "so_sales_order_line",
    "so_invoice",
    "so_invoice_line",
    "wm_sales_issue",
    "wm_sales_issue_line",
    "wm_material_stock",
    "wm_material_stock_tx",
    "pu_purchase_order",
    "pu_purchase_order_line",
    "prd_work_order",
    "bd_bom",
    "bd_bom_detail",
]

BINARY_TYPES = {"blob", "tinyblob", "mediumblob", "longblob", "binary", "varbinary", "geometry", "point", "linestring", "polygon"}


def run(cmd, **kwargs):
    return subprocess.run(cmd, capture_output=True, text=True, **kwargs)


def mysql_query(sql):
    res = run(["docker", "exec", "-i", MYSQL_CONTAINER, *MYSQL_ARGS, "-e", sql])
    if res.returncode != 0:
        raise RuntimeError(res.stderr.strip())
    return res.stdout


def pg_query(sql):
    res = run([*PG_ARGS, "-At", "-c", sql], env=PG_ENV)
    if res.returncode != 0:
        raise RuntimeError(res.stderr.strip())
    return res.stdout


def mysql_columns(table):
    sql = (
        "SELECT column_name, data_type FROM information_schema.columns "
        f"WHERE table_schema='{MYSQL_SCHEMA}' AND table_name='{table}' ORDER BY ordinal_position"
    )
    cols = []
    for line in mysql_query(sql).splitlines():
        if "\t" in line:
            name, dtype = line.split("\t", 1)
            cols.append((name.strip(), dtype.strip().lower()))
    return cols


def pg_columns(table):
    sql = (
        "SELECT column_name FROM information_schema.columns "
        f"WHERE table_schema='public' AND table_name='{table}' ORDER BY ordinal_position"
    )
    return [line.strip() for line in pg_query(sql).splitlines() if line.strip()]


def pg_has_table(table):
    sql = f"SELECT to_regclass('public.\"{table}\"') IS NOT NULL"
    return pg_query(sql).strip() == "t"


def sql_literal(value):
    if value is None:
        return "NULL"
    text = str(value)
    return "'" + text.replace("'", "''") + "'"


def migrate_table(table):
    if not pg_has_table(table):
        return (0, "skip: no PG table")
    pg_cols = set(pg_columns(table))
    my_cols = [(name, dtype) for name, dtype in mysql_columns(table) if name in pg_cols and dtype not in BINARY_TYPES]
    if not my_cols:
        return (0, "skip: no common columns")
    names = [name for name, _ in my_cols]
    json_pairs = ", ".join(f"'{name}', CAST(`{name}` AS CHAR)" for name in names)
    select_sql = f"SELECT JSON_OBJECT({json_pairs}) FROM `{MYSQL_SCHEMA}`.`{table}`"
    res = run(["docker", "exec", "-i", MYSQL_CONTAINER, *MYSQL_ARGS, "-e", select_sql])
    if res.returncode != 0:
        return (0, "mysql error: " + res.stderr.strip()[:200])
    rows = []
    for line in res.stdout.splitlines():
        line = line.strip()
        if not line:
            continue
        rows.append(json.loads(line))
    if not rows:
        return (0, "0 rows")
    col_list = ", ".join(f'"{name}"' for name in names)
    inserted = 0
    for start in range(0, len(rows), BATCH):
        chunk = rows[start:start + BATCH]
        values = []
        for row in chunk:
            values.append("(" + ", ".join(sql_literal(row.get(name)) for name in names) + ")")
        sql = (
            f'INSERT INTO "{table}" ({col_list}) VALUES\n'
            + ",\n".join(values)
            + "\nON CONFLICT DO NOTHING;"
        )
        with tempfile.NamedTemporaryFile("w", suffix=".sql", delete=False, encoding="utf-8") as handle:
            handle.write("SET standard_conforming_strings = on;\n" + sql)
            path = handle.name
        try:
            res = run([*PG_ARGS, "-f", path], env=PG_ENV)
        finally:
            os.unlink(path)
        if res.returncode != 0:
            return (inserted, "pg error: " + res.stderr.strip().splitlines()[-1][:300] if res.stderr.strip() else "pg error")
        inserted += len(chunk)
    return (inserted, "ok")


def main():
    args = [arg for arg in sys.argv[1:] if arg != "--all"]
    if "--all" in sys.argv:
        tables = [
            line.strip()
            for line in mysql_query(
                f"SELECT table_name FROM information_schema.tables WHERE table_schema='{MYSQL_SCHEMA}' ORDER BY table_name"
            ).splitlines()
            if line.strip()
        ]
    else:
        tables = args or DEFAULT_TABLES
    failures = 0
    for table in tables:
        try:
            count, status = migrate_table(table)
        except Exception as exc:  # noqa: BLE001
            count, status = 0, f"exception: {exc}"
        if status not in ("ok", "0 rows") and not status.startswith("skip"):
            failures += 1
        print(f"{table:32s} rows={count:<6d} {status}")
    print(f"\ndone: {len(tables)} tables, failures={failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
