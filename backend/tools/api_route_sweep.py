#!/usr/bin/env python3
"""遍历 OpenAPI 中全部 GET 路由做健康巡检（仅 GET，不修改数据）。

用法：python3 backend/tools/api_route_sweep.py [--base http://127.0.0.1:8082]
输出：2xx/4xx/5xx 数量及 5xx 路由列表。
"""
import argparse
import json
import re
import urllib.error
import urllib.request


def call(base, path, method="GET", body=None, token=None, timeout=15):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(base + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            raw = resp.read()
            try:
                return resp.status, json.loads(raw) if raw else {}
            except Exception:
                return resp.status, {}
    except urllib.error.HTTPError as exc:
        raw = exc.read()
        try:
            return exc.code, json.loads(raw) if raw else {}
        except Exception:
            return exc.code, {}
    except Exception as exc:
        return 0, {"error": str(exc)}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", default="http://127.0.0.1:8082")
    args = ap.parse_args()
    base = args.base.rstrip("/")
    st, code = call(base, "/auth/code")
    data = code.get("data") or {}
    st, login = call(base, "/auth/login", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": data.get("debugCode"), "uuid": data.get("uuid"),
    })
    token = (login.get("data") or {}).get("access_token")
    if not token:
        print("login failed:", st, str(login)[:200])
        return 2

    st, spec = call(base, "/openapi.json")
    paths = spec.get("paths") or {}
    targets = []
    for path, methods in sorted(paths.items()):
        if not isinstance(methods, dict) or "get" not in methods:
            continue
        url = re.sub(r"\{[^}]+\}", "1", path)
        targets.append(url)

    ok = []
    bad_request = []
    server_errors = []
    for url in targets:
        status, body = call(base, url, token=token)
        if 200 <= status < 300:
            ok.append((url, status))
        elif 400 <= status < 500:
            bad_request.append((url, status, str(body.get("msg") or body.get("error") or "")[:80]))
        else:
            server_errors.append((url, status, str(body.get("msg") or body.get("error") or body)[:120]))

    print(f"GET routes: {len(targets)}, 2xx: {len(ok)}, 4xx: {len(bad_request)}, 5xx/net: {len(server_errors)}")
    if server_errors:
        for url, status, detail in server_errors[:80]:
            print(f"  5XX {status} {url} -> {detail}")
    if bad_request:
        for url, status, detail in bad_request[:20]:
            print(f"  4XX {status} {url} -> {detail}")
    return 0 if not server_errors else 1


if __name__ == "__main__":
    raise SystemExit(main())