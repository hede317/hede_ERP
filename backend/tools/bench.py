#!/usr/bin/env python3
"""hede_ERP 轻量接口基准脚本（延迟分布：min / avg / p95 / max）。

用法：
    python3 backend/tools/bench.py [--base http://127.0.0.1:8082] [--rounds 20]
用于性能回归与索引优化前后的快速对比；默认使用 admin 登录后压测常用列表接口。
"""
import argparse
import json
import statistics
import sys
import time
import urllib.error
import urllib.request

DEFAULT_ENDPOINTS = [
    "/health",
    "/api/v1/erp/bd/material/list?page=1&pageSize=10",
    "/api/v1/erp/so/orderheader/list?page=1&pageSize=10",
    "/api/v1/erp/wm/stock?page=1&pageSize=10",
    "/api/v1/erp/wm/stock/replenishment",
    "/api/v1/erp/prd/work-orders?page=1&pageSize=10",
    "/api/v1/system/oper-logs?page=1&pageSize=10",
]


def request_json(base, path, method="GET", body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        base + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=headers,
        method=method,
    )
    started = time.perf_counter()
    with urllib.request.urlopen(req, timeout=15) as resp:
        payload = resp.read()
    return (time.perf_counter() - started) * 1000.0, payload


def login(base):
    _, raw = request_json(base, "/auth/code")
    code = json.loads(raw.decode())["data"]
    _, raw = request_json(
        base,
        "/auth/login",
        "POST",
        {
            "tenantId": "000000",
            "username": "admin",
            "password": "admin123",
            "code": code["debugCode"],
            "uuid": code["uuid"],
        },
    )
    return json.loads(raw.decode())["data"]["access_token"]


def main():
    parser = argparse.ArgumentParser(description="hede_ERP API benchmark")
    parser.add_argument("--base", default="http://127.0.0.1:8082")
    parser.add_argument("--rounds", type=int, default=20)
    parser.add_argument("--endpoint", action="append", help="额外/指定接口路径（可重复）")
    args = parser.parse_args()
    base = args.base.rstrip("/")
    try:
        token = login(base)
    except urllib.error.HTTPError as exc:
        print(f"login failed: HTTP {exc.code}")
        return 2
    endpoints = args.endpoint or DEFAULT_ENDPOINTS
    print(f"{'endpoint':<58} {'min':>8} {'avg':>8} {'p95':>8} {'max':>8} {'status':>6}")
    for path in endpoints:
        samples = []
        status = "ok"
        for _ in range(max(args.rounds, 1)):
            try:
                cost, _ = request_json(base, path, token=token)
                samples.append(cost)
            except Exception as exc:  # noqa: BLE001
                status = f"ERR:{str(exc)[:20]}"
                break
        if not samples:
            print(f"{path:<58} {'-':>8} {'-':>8} {'-':>8} {'-':>8} {status:>6}")
            continue
        ordered = sorted(samples)
        p95 = ordered[min(len(ordered) - 1, int(len(ordered) * 0.95))]
        print(
            f"{path:<58} {min(samples):8.2f} {statistics.mean(samples):8.2f} {p95:8.2f} {max(samples):8.2f} {status:>6}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
