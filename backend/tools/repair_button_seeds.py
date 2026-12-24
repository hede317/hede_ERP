#!/usr/bin/env python3
"""扫描所有 frontend_menu_seed 迁移中的 F 按钮定义，找出因 menu_id 冲突被覆盖的按钮，
生成并应用补丁迁移 075_repair_button_collisions.sql（新 menu_id 从 900001 起）。

用法：python3 backend/tools/repair_button_seeds.py [--apply]
"""
import argparse
import glob
import os
import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[2]
MIG = ROOT / "backend" / "migrations"
OUT = MIG / "075_repair_button_collisions.sql"
PSQL = "/opt/homebrew/bin/psql"
ENV = {**os.environ, "PGPASSWORD": "hede_ERP_dev"}

ROW_RE = re.compile(
    r"^\s*\((\d+),\s*'([^']*)',\s*(\d+),\s*(\d+),\s*(NULL|'[^']*'),\s*(NULL|'[^']*'),\s*(NULL|'[^']*'),\s*(\d+),\s*(\d+),\s*'F',\s*'0',\s*'0',\s*'([^']*)',\s*'([^']*)',\s*(\d+),\s*(\d+),\s*now\(\)(?:,\s*'([^']*)')?\)"
)


def psql(sql):
    return subprocess.check_output(
        [PSQL, "-h", "127.0.0.1", "-U", "hede_ERP", "-d", "hede_ERP", "-At", "-F", "|", "-c", sql],
        env=ENV, text=True,
    )


def seed_rows():
    rows = []
    for path in sorted(MIG.glob("*frontend_menu_seed.sql")):
        for line in path.read_text(encoding="utf-8").splitlines():
            m = ROW_RE.match(line)
            if not m:
                continue
            g = m.groups()
            rows.append({
                "source_id": int(g[0]), "menu_name": g[1], "parent_id": int(g[2]),
                "order_num": int(g[3]), "perms": g[9], "icon": g[10],
                "create_dept": int(g[11]), "create_by": int(g[12]), "remark": g[13] or "button",
                "file": path.name,
            })
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--apply", action="store_true")
    args = ap.parse_args()

    existing_raw = psql("SELECT parent_id, perms, menu_name FROM sys_menu WHERE menu_type='F'")
    existing = set()
    for line in existing_raw.strip().splitlines():
        if line.count("|") >= 2:
            parent, perms, name = line.split("|", 2)
            existing.add((int(parent), perms, name))

    missing = []
    seen = set()
    for row in seed_rows():
        key = (row["parent_id"], row["perms"], row["menu_name"])
        if key in existing or key in seen:
            continue
        seen.add(key)
        missing.append(row)

    print(f"missing buttons: {len(missing)}")
    by_file = {}
    for r in missing:
        by_file[r["file"]] = by_file.get(r["file"], 0) + 1
    for f, n in sorted(by_file.items()):
        print(f"  {f}: {n}")

    start_id = max(900001, int(psql("SELECT COALESCE(MAX(menu_id),0)+1 FROM sys_menu").strip()))
    lines = [
        "-- 075: 修复历史 frontend_menu_seed 中 menu_id 冲突被覆盖的按钮权限（自动生成，可重复执行）",
        "BEGIN;",
    ]
    values = []
    role_values = []
    for i, r in enumerate(missing):
        new_id = start_id + i
        name = r["menu_name"].replace("'", "''")
        perms = r["perms"].replace("'", "''")
        remark = r["remark"].replace("'", "''")
        icon = r["icon"].replace("'", "''")
        values.append(
            f"  ({new_id}, '{name}', {r['parent_id']}, {r['order_num']}, '', NULL, NULL, 1, 0, 'F', '0', '0', "
            f"'{perms}', '{icon}', {r['create_dept']}, {r['create_by']}, now(), '{remark}')"
        )
        role_values.append(f"  (1, {new_id}), (6, {new_id})")
    if values:
        lines.append("INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) VALUES")
        lines.append(",\n".join(values))
        lines.append("ON CONFLICT (menu_id) DO NOTHING;")
        lines.append("INSERT INTO sys_role_menu (role_id, menu_id) VALUES")
        lines.append(",\n".join(role_values))
        lines.append("ON CONFLICT (role_id, menu_id) DO NOTHING;")
    lines.append("COMMIT;")
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("wrote", OUT)

    if args.apply:
        subprocess.check_call([PSQL, "-h", "127.0.0.1", "-U", "hede_ERP", "-d", "hede_ERP", "-v", "ON_ERROR_STOP=1", "-f", str(OUT)], env=ENV)
        print("applied", OUT)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())