#!/usr/bin/env python3
"""hede_ERP 干净库重建 + 全量后端回归（本地开发用一键脚本）。

做四件事：
  1. 备份当前 hede_ERP 库（pg_dump，默认开启，可用 --no-backup 关闭）；
  2. 清空 public schema 并重启本机 hede_ERP_server，由 sqlx 迁移 001~034 重建 671 张表与种子数据；
     启动环境默认带 HEDE_ERP_CAPTCHA_DEBUG=true、HEDE_ERP_REDIS_URL、HEDE_ERP_PAY_GATEWAY_SECRET，
     使 phase14（Redis 会话）与 phase17（支付回调验签）可直接通过；
  3. 执行 migrate_mysql_data.py 导入 26 张表原版业务数据；
  4. 顺序执行 smoke_test.py 与 phase2~40_test.py，汇总 PASS/FAIL 并返回退出码。

用法：
    python3 backend/tools/clean_regress.py                # 备份 + 重建 + 导入 + 全量后端回归
    python3 backend/tools/clean_regress.py --reset-only   # 只重建干净库，不跑测试
    python3 backend/tools/clean_regress.py --run-only     # 不清库，直接跑 smoke + phase2~40
    python3 backend/tools/clean_regress.py --no-backup --no-import

说明：
  - 本地 PostgreSQL / Redis 均已在运行；psql/pg_dump 位于 /opt/homebrew/bin，脚本会自动补 PATH；
  - 迁移 001~034 由后端启动时自动执行；业务数据导入需要本机 Docker 容器 nexus-mysql84-local；
  - 前端 e2e 依赖 Playwright（pip install playwright + 本机 Chrome），不在本脚本内，按 README 命令单独执行。
"""
import argparse
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent  # hede_ERP/
BACKEND = ROOT / "backend"
TOOLS = BACKEND / "tools"
BACKUP_DIR = BACKEND / "backups"
LOG_PATH = BACKUP_DIR / "backend_clean_run.log"

DATABASE_URL = os.environ.get(
    "DATABASE_URL", "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
)
BASE = os.environ.get("HEDE_ERP_BASE", "http://127.0.0.1:8082")
DEFAULT_ENV = {
    "HEDE_ERP_CAPTCHA_DEBUG": "true",
    "HEDE_ERP_REDIS_URL": os.environ.get("HEDE_ERP_REDIS_URL", "redis://:ruoyi123@127.0.0.1:6379/0"),
    "HEDE_ERP_PAY_GATEWAY_SECRET": os.environ.get(
        "HEDE_ERP_PAY_GATEWAY_SECRET", "hede_ERP-pay-callback-dev-secret"
    ),
    "RUST_LOG": "info",
}


def ensure_path():
    """测试脚本内部会直接调用 psql；把 Homebrew bin 补进 PATH。"""
    extra = ["/opt/homebrew/bin", "/usr/local/bin"]
    cur = os.environ.get("PATH", "")
    for p in reversed(extra):
        if p not in cur.split(os.pathsep) and pathlib.Path(p).exists():
            cur = p + os.pathsep + cur
    os.environ["PATH"] = cur


def psql(sql, db_url=None, quiet=False):
    db = db_url or DATABASE_URL
    env = os.environ.copy()
    env["PATH"] = "/opt/homebrew/bin:" + env.get("PATH", "")
    res = subprocess.run(
        ["psql", db, "-v", "ON_ERROR_STOP=1", "-q"] + (["-c", sql] if sql else []),
        env=env,
        capture_output=True,
        text=True,
    )
    if not quiet and res.returncode != 0:
        print("psql error:", res.stderr.strip()[:400], file=sys.stderr)
    return res


def backup():
    script = TOOLS / "backup_restore.py"
    res = subprocess.run(
        [sys.executable, str(script), "backup", "--label", "pre-clean"],
        env=os.environ,
        capture_output=True,
        text=True,
    )
    ok = res.returncode == 0 and "backup ok" in res.stdout
    print(("backup: " + res.stdout.strip()) if ok else ("backup skipped/failed: " + res.stderr.strip()[:200]))
    return ok


def stop_server():
    res = subprocess.run(["pgrep", "-f", "target/debug/hede_ERP_server"], capture_output=True, text=True)
    pids = [int(x) for x in res.stdout.split() if x.strip().isdigit()]
    for pid in pids:
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
    for _ in range(15):
        time.sleep(0.4)
        alive = subprocess.run(["pgrep", "-f", "target/debug/hede_ERP_server"], capture_output=True, text=True).stdout.split()
        if not alive:
            break
    # 兜底：还在就强制结束
    res = subprocess.run(["pgrep", "-f", "target/debug/hede_ERP_server"], capture_output=True, text=True)
    for x in res.stdout.split():
        if x.strip().isdigit():
            try:
                os.kill(int(x), signal.SIGKILL)
            except ProcessLookupError:
                pass
    if pids:
        print(f"backend stopped: {pids}")


def start_server():
    binary = BACKEND / "target/debug/hede_ERP_server"
    if not binary.exists():
        print("ERROR: backend binary not found, run `cargo build -p hede_ERP_server` first", file=sys.stderr)
        return False
    BACKUP_DIR.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env.update(DEFAULT_ENV)
    env["DATABASE_URL"] = DATABASE_URL
    env["BIND_ADDR"] = BASE.replace("http://", "")
    log = open(LOG_PATH, "w", encoding="utf-8")
    subprocess.Popen(
        [str(binary)],
        cwd=str(BACKEND),
        env=env,
        stdout=log,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    for _ in range(45):
        time.sleep(1)
        try:
            with urllib.request.urlopen(BASE + "/health", timeout=2) as r:
                if r.status == 200:
                    print(f"backend healthy: {BASE}/health")
                    return True
        except Exception:
            pass
    print("ERROR: backend did not become healthy; see", LOG_PATH, file=sys.stderr)
    return False


def reset_db(skip_backup=False):
    if not skip_backup:
        backup()
    print("resetting public schema ...")
    res = psql("DROP SCHEMA IF EXISTS public CASCADE; CREATE SCHEMA public;")
    if res.returncode != 0:
        return False
    print("schema reset ok")
    stop_server()
    if not start_server():
        return False
    return True


def import_data():
    script = TOOLS / "migrate_mysql_data.py"
    res = subprocess.run(
        [sys.executable, str(script)], cwd=str(BACKEND), env=os.environ, capture_output=True, text=True
    )
    print((res.stdout.strip().splitlines() or ["(no output)"])[-1])
    if res.returncode != 0:
        print(res.stderr.strip()[-400:], file=sys.stderr)
    return res.returncode == 0


def parse_counts(text):
    m = re.search(r"(\d+)\s+passed,\s*(\d+)\s+failed", text)
    if m:
        return int(m.group(1)), int(m.group(2))
    m = re.search(r"PASS\s*(\d+)\s*/\s*FAIL\s*(\d+)", text)
    if m:
        return int(m.group(1)), int(m.group(2))
    m = re.search(r"PASS=(\d+)\s+FAIL=(\d+)", text)
    if m:
        return int(m.group(1)), int(m.group(2))
    m = re.search(r"(\d+)\s+passed,\s*(\d+)\s+failed", text)
    return (int(m.group(1)), int(m.group(2))) if m else (None, None)


def run_suite(name, cmd):
    t0 = time.time()
    try:
        res = subprocess.run(cmd, cwd=str(ROOT), env=os.environ, capture_output=True, text=True, timeout=300)
        out = res.stdout + res.stderr
        code = res.returncode
    except subprocess.TimeoutExpired as exc:
        out = (exc.stdout or "") + (exc.stderr or "")
        code = 124
    p, f = parse_counts(out)
    ok = code == 0 and (f in (0, None))
    tail = (out.strip().splitlines() or [""])[-1][:120]
    print(f"  {'OK  ' if ok else 'FAIL'} {name:8s} {p if p is not None else '?'} passed / {f if f is not None else '?'} failed  ({time.time()-t0:.1f}s) {'' if ok else '| ' + tail}")
    return ok, p or 0, f or 0


def run_regression():
    total_p = total_f = 0
    failed = []
    suites = [("smoke", [sys.executable, "backend/tools/smoke_test.py", BASE])] + [
        (f"phase{i}", [sys.executable, f"backend/tools/phase{i}_test.py"]) for i in range(2, 41)
    ]
    print(f"running {len(suites)} backend suites ...")
    for name, cmd in suites:
        ok, p, f = run_suite(name, cmd)
        total_p += p
        total_f += f
        if not ok:
            failed.append(name)
    print(f"\nbackend regression: {len(suites)-len(failed)}/{len(suites)} suites green, {total_p} passed, {total_f} failed")
    if failed:
        print("failed suites:", ", ".join(failed))
    return not failed


def main():
    parser = argparse.ArgumentParser(description="hede_ERP clean DB reset + backend regression")
    parser.add_argument("--reset-only", action="store_true", help="只重建干净库，不跑测试")
    parser.add_argument("--run-only", action="store_true", help="不清库，直接跑 smoke + phase2~40")
    parser.add_argument("--no-backup", action="store_true", help="重建前不备份（默认备份）")
    parser.add_argument("--no-import", action="store_true", help="重建后不导入原版业务数据")
    args = parser.parse_args()

    ensure_path()
    if not args.run_only:
        if not reset_db(skip_backup=args.no_backup):
            return 1
        if not args.no_import and not import_data():
            print("WARN: migrate_mysql_data failed; tests may fail")
    if args.reset_only:
        print("reset done.")
        return 0
    return 0 if run_regression() else 1


if __name__ == "__main__":
    sys.exit(main())