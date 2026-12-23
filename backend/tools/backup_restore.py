#!/usr/bin/env python3
"""hede_ERP 数据库备份 / 恢复 / 清理脚本（PostgreSQL，pg_dump / psql）。

用法：
    python3 backend/tools/backup_restore.py backup [--dir DIR] [--label LABEL]
    python3 backend/tools/backup_restore.py list [--dir DIR]
    python3 backend/tools/backup_restore.py prune --keep N [--dir DIR]
    python3 backend/tools/backup_restore.py restore FILE [--yes]

说明：
  - 连接串默认取环境变量 DATABASE_URL，未设置时使用本地开发库
    postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP；
  - backup 生成 `hede_ERP_<时间戳>[_label].sql.gz`（pg_dump 纯文本 + gzip）；
  - restore 目标应为空库（或确认覆盖），会清空目标库 public schema 后导入；
  - 默认备份目录：环境变量 HEDE_ERP_BACKUP_DIR，否则 backend/backups。
"""
import argparse
import gzip
import os
import pathlib
import shutil
import subprocess
import sys
import time
import urllib.parse

DEFAULT_URL = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"


def parse_db_url():
    raw = os.environ.get("DATABASE_URL", DEFAULT_URL)
    parsed = urllib.parse.urlparse(raw)
    return {
        "user": urllib.parse.unquote(parsed.username or "hede_ERP"),
        "password": urllib.parse.unquote(parsed.password or ""),
        "host": parsed.hostname or "127.0.0.1",
        "port": str(parsed.port or 5432),
        "db": (parsed.path or "/hede_ERP").lstrip("/"),
    }


def env_for(db):
    env = os.environ.copy()
    env["PGPASSWORD"] = db["password"]
    return env


def base_dir(arg_dir):
    if arg_dir:
        return pathlib.Path(arg_dir)
    default = os.environ.get("HEDE_ERP_BACKUP_DIR") or str(
        pathlib.Path(__file__).resolve().parent.parent / "backups"
    )
    return pathlib.Path(default)


def find_pg_bin(name):
    """优先 PATH，其次常见 Homebrew / 系统 PostgreSQL 安装目录。"""
    found = shutil.which(name)
    if found:
        return found
    for candidate in ("/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/opt/homebrew/opt/postgresql@16/bin", "/opt/homebrew/opt/postgresql@15/bin"):
        path = os.path.join(candidate, name)
        if os.path.exists(path):
            return path
    return None


def cmd_backup(args):
    pg_dump = find_pg_bin("pg_dump")
    if not pg_dump:
        print("ERROR: pg_dump not found in PATH", file=sys.stderr)
        return 2
    db = parse_db_url()
    out_dir = base_dir(args.dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime("%Y%m%d_%H%M%S")
    label = ("_" + "".join(ch for ch in args.label if ch.isalnum() or ch in "-_")) if args.label else ""
    target = out_dir / f"hede_ERP_{stamp}{label}.sql.gz"
    dump = subprocess.run(
        [pg_dump, "-h", db["host"], "-p", db["port"], "-U", db["user"], "-d", db["db"], "--no-owner", "--no-privileges"],
        env=env_for(db),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if dump.returncode != 0:
        print("ERROR: pg_dump failed:", dump.stderr.decode(errors="ignore")[:500], file=sys.stderr)
        return 1
    with gzip.open(target, "wb") as fh:
        fh.write(dump.stdout)
    size = target.stat().st_size
    print(f"backup ok: {target} ({size} bytes)")
    return 0


def cmd_list(args):
    out_dir = base_dir(args.dir)
    if not out_dir.exists():
        print("(no backups)")
        return 0
    files = sorted(out_dir.glob("hede_ERP_*.sql.gz"), key=lambda p: p.stat().st_mtime, reverse=True)
    if not files:
        print("(no backups)")
        return 0
    for path in files:
        stat = path.stat()
        print(f"{path.name}\t{stat.st_size}\t{time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(stat.st_mtime))}")
    return 0


def cmd_prune(args):
    out_dir = base_dir(args.dir)
    files = sorted(out_dir.glob("hede_ERP_*.sql.gz"), key=lambda p: p.stat().st_mtime, reverse=True)
    removed = 0
    for path in files[max(args.keep, 0):]:
        path.unlink()
        removed += 1
    print(f"pruned {removed} backup(s), kept {min(len(files), max(args.keep, 0))}")
    return 0


def cmd_restore(args):
    psql = find_pg_bin("psql")
    if not psql:
        print("ERROR: psql not found in PATH", file=sys.stderr)
        return 2
    path = pathlib.Path(args.file)
    if not path.exists():
        print(f"ERROR: backup file not found: {path}", file=sys.stderr)
        return 2
    if not args.yes:
        answer = input(f"Restore {path} into {parse_db_url()['db']} (public schema will be cleared)? [y/N] ")
        if answer.strip().lower() not in ("y", "yes"):
            print("aborted")
            return 1
    db = parse_db_url()
    drop = subprocess.run(
        [psql, "-h", db["host"], "-p", db["port"], "-U", db["user"], "-d", db["db"], "-v", "ON_ERROR_STOP=1",
         "-c", "DROP SCHEMA IF EXISTS public CASCADE; CREATE SCHEMA public;"],
        env=env_for(db),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if drop.returncode != 0:
        print("ERROR: reset schema failed:", drop.stderr.decode(errors="ignore")[:500], file=sys.stderr)
        return 1
    with gzip.open(path, "rb") as fh:
        restore = subprocess.run(
            [psql, "-h", db["host"], "-p", db["port"], "-U", db["user"], "-d", db["db"], "-v", "ON_ERROR_STOP=1"],
            env=env_for(db),
            stdin=fh,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
    if restore.returncode != 0:
        print("ERROR: restore failed:", restore.stderr.decode(errors="ignore")[:800], file=sys.stderr)
        return 1
    print(f"restore ok: {path} -> {db['db']}")
    return 0


def main():
    parser = argparse.ArgumentParser(description="hede_ERP PostgreSQL backup / restore / prune")
    sub = parser.add_subparsers(dest="command", required=True)
    p_backup = sub.add_parser("backup", help="pg_dump 压缩备份")
    p_backup.add_argument("--dir", help="备份目录（默认 backend/backups 或 HEDE_ERP_BACKUP_DIR）")
    p_backup.add_argument("--label", help="文件名标签")
    p_backup.set_defaults(func=cmd_backup)
    p_list = sub.add_parser("list", help="列出备份")
    p_list.add_argument("--dir")
    p_list.set_defaults(func=cmd_list)
    p_prune = sub.add_parser("prune", help="仅保留最新 N 份")
    p_prune.add_argument("--dir")
    p_prune.add_argument("--keep", type=int, default=7)
    p_prune.set_defaults(func=cmd_prune)
    p_restore = sub.add_parser("restore", help="从备份恢复（清空 public schema 后导入）")
    p_restore.add_argument("file")
    p_restore.add_argument("--yes", action="store_true", help="跳过确认")
    p_restore.set_defaults(func=cmd_restore)
    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
