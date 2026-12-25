#!/usr/bin/env python3
"""全量 phase 回归执行器：顺序运行 phase2 ~ phase188，汇总 PASS/FAIL。

用法：python3 backend/tools/run_all_phase_tests.py [--from 2] [--to 93] [--fail-fast]
每个脚本独立子进程执行，兼容各脚本不同的前置数据与输出格式。
"""
import argparse
import glob
import os
import re
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOOLS = os.path.join(ROOT, "tools")
RESULT_RE = re.compile(r"(?:RESULT:\s*)?(\d+)\s+passed,\s*(\d+)\s+failed")
TAIL_RE = re.compile(r"(?:PASS\s+(\d+)\s*/\s*FAIL\s+(\d+))|(?:result:\s*PASS\s+(\d+)\s*/\s*FAIL\s+(\d+))", re.I)


def parse_counts(text):
    found = RESULT_RE.findall(text)
    if found:
        p, f = found[-1]
        return int(p), int(f)
    found = TAIL_RE.findall(text)
    if found:
        a, b, c, d = found[-1]
        if a:
            return int(a), int(b)
        if c:
            return int(c), int(d)
    return None, None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--from", dest="start", type=int, default=2)
    ap.add_argument("--to", dest="end", type=int, default=188)
    ap.add_argument("--fail-fast", action="store_true")
    ap.add_argument("--timeout", type=int, default=120)
    args = ap.parse_args()

    scripts = []
    for path in glob.glob(os.path.join(TOOLS, "phase*_test.py")):
        m = re.search(r"phase(\d+)_test\.py$", path)
        if not m:
            continue
        n = int(m.group(1))
        if args.start <= n <= args.end:
            scripts.append((n, path))
    scripts.sort()

    started = time.time()
    results = []
    failed = []
    for n, path in scripts:
        t0 = time.time()
        print(f"== phase{n} ==", flush=True)
        try:
            proc = subprocess.run(
                [sys.executable, "-u", path],
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                timeout=max(args.timeout, 260) if n == 188 else args.timeout,
                cwd=ROOT,
                env={**os.environ, "PATH": "/opt/homebrew/bin:" + os.environ.get("PATH", "")},
            )
            code = proc.returncode
            out = proc.stdout or ""
        except subprocess.TimeoutExpired as exc:
            code = 124
            out = (exc.stdout or "") if isinstance(exc.stdout, str) else ""
            out += "\nTIMEOUT"
        p, f = parse_counts(out)
        duration = time.time() - t0
        ok = code == 0 and (f is None or f == 0)
        if p is None:
            # 无标准统计输出的脚本按退出码判定，并从日志尾部提取最后一行说明
            tail = next((line.strip() for line in reversed(out.splitlines()) if line.strip()), "")
            p, f = (1, 0) if ok else (0, 1)
            note = tail[:120]
        else:
            note = f"{p} passed, {f} failed"
        results.append((n, ok, p, f, duration))
        print(f"   {'OK' if ok else 'FAIL'}  {note}  ({duration:.1f}s)", flush=True)
        if not ok:
            lines = out.splitlines()
            bad = [line for line in lines if "FAIL" in line][:8]
            print("\n".join(bad or lines[-15:]), flush=True)
            failed.append(n)
            if args.fail_fast:
                break

    total_p = sum(r[2] for r in results)
    total_f = sum(r[3] for r in results)
    print(f"\nTOTAL: {len(results)} suites, {total_p} passed, {total_f} failed, {len(failed)} suite(s) failed, {time.time() - started:.1f}s")
    if failed:
        print("FAILED SUITES: " + ", ".join(f"phase{n}" for n in failed))
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())