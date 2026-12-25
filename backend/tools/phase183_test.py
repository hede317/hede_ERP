#!/usr/bin/env python3
"""hede_ERP Day 182 生产部署安全加固验证（phase183）：
启动时 fail-closed 校验：生产模式必须提供强 JWT 密钥、CORS 白名单、Redis、禁用演示账号，
且禁止验证码调试与 Webhook 私网放开；非生产环境不拦截。
前置：已构建 backend/target/debug/hede_ERP_server。用法：python3 backend/tools/phase183_test.py
"""
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.path.join(ROOT, "target", "debug", "hede_ERP_server")
P = 0
F = 0

STRONG_JWT = "Zx9Qp2Lm7Vt4Rk8Ns3Hd6Yw1Bc5Fj0GaEuTiOrPlMnSq"
BASE_PRODUCTION = {
    "HEDE_ERP_ENV": "production",
    "HEDE_ERP_JWT_SECRET": STRONG_JWT,
    "HEDE_ERP_CORS_ORIGINS": "https://erp.example.com,https://admin.example.com",
    "HEDE_ERP_DISABLE_DEMO_ACCOUNTS": "true",
    "HEDE_ERP_REDIS_URL": "redis://127.0.0.1:6379/0",
    # 快速失败，不依赖真实数据库
    "DATABASE_URL": "postgres://nobody:nobody@127.0.0.1:1/none",
    "BIND_ADDR": "127.0.0.1:0",
}
CLEAR_KEYS = [
    "HEDE_ERP_ENV", "APP_ENV", "HEDE_ERP_PROFILE", "HEDE_ERP_JWT_SECRET",
    "HEDE_ERP_CORS_ORIGINS", "HEDE_ERP_CAPTCHA_DEBUG", "HEDE_ERP_WEBHOOK_ALLOW_PRIVATE",
    "HEDE_ERP_DISABLE_DEMO_ACCOUNTS", "HEDE_ERP_REDIS_URL", "DATABASE_URL", "BIND_ADDR",
]


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def run(env_overrides):
    env = {k: v for k, v in os.environ.items() if k not in CLEAR_KEYS}
    env.update(env_overrides)
    try:
        proc = subprocess.run([BIN], env=env, cwd="/tmp", stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, text=True, timeout=15)
        return proc.returncode, proc.stdout or ""
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout if isinstance(exc.stdout, str) else ""
        return 124, out or "TIMEOUT"


check("测试二进制存在", os.path.exists(BIN), BIN)

# 1) 生产环境缺少全部安全变量：必须拒绝启动并列出关键项
code, out = run({"HEDE_ERP_ENV": "production"})
check("生产缺配置拒绝启动", code != 0 and "production security configuration invalid" in out, f"code={code} out={out[-300:]}")
for token in ["HEDE_ERP_JWT_SECRET", "HEDE_ERP_CORS_ORIGINS", "HEDE_ERP_DISABLE_DEMO_ACCOUNTS", "HEDE_ERP_REDIS_URL"]:
    check(f"拒绝原因包含 {token}", token in out, out[-400:])

# 2) 默认 JWT 密钥必须拒绝
env = dict(BASE_PRODUCTION); env["HEDE_ERP_JWT_SECRET"] = "hede_ERP-dev-secret-change-me"
code, out = run(env)
check("默认 JWT 密钥被拒绝", code != 0 and "HEDE_ERP_JWT_SECRET" in out and "production security configuration invalid" in out, out[-300:])

# 3) 通配 CORS 必须拒绝
env = dict(BASE_PRODUCTION); env["HEDE_ERP_CORS_ORIGINS"] = "*"
code, out = run(env)
check("通配 CORS 被拒绝", code != 0 and "CORS" in out, out[-300:])

# 4) 验证码调试必须拒绝
env = dict(BASE_PRODUCTION); env["HEDE_ERP_CAPTCHA_DEBUG"] = "true"
code, out = run(env)
check("生产验证码调试被拒绝", code != 0 and "HEDE_ERP_CAPTCHA_DEBUG" in out, out[-300:])

# 5) Webhook 私网放开必须拒绝
env = dict(BASE_PRODUCTION); env["HEDE_ERP_WEBHOOK_ALLOW_PRIVATE"] = "true"
code, out = run(env)
check("生产 Webhook 私网放开被拒绝", code != 0 and "HEDE_ERP_WEBHOOK_ALLOW_PRIVATE" in out, out[-300:])

# 6) 演示账号未禁用必须拒绝
env = dict(BASE_PRODUCTION); env.pop("HEDE_ERP_DISABLE_DEMO_ACCOUNTS")
code, out = run(env)
check("生产未禁用演示账号被拒绝", code != 0 and "HEDE_ERP_DISABLE_DEMO_ACCOUNTS" in out, out[-300:])

# 7) Redis 缺失必须拒绝
env = dict(BASE_PRODUCTION); env.pop("HEDE_ERP_REDIS_URL")
code, out = run(env)
check("生产缺少 Redis 被拒绝", code != 0 and "HEDE_ERP_REDIS_URL" in out, out[-300:])

# 8) 全部生产配置合法：通过安全校验，随后因测试数据库不可达而失败
code, out = run(BASE_PRODUCTION)
check("合法生产配置通过安全校验", "production security configuration validated" in out and "production security configuration invalid" not in out, out[-350:])

# 9) 非生产环境不被生产校验拦截（同样用不可达 DB 快速失败）
env = {"HEDE_ERP_ENV": "development", "DATABASE_URL": "postgres://nobody:nobody@127.0.0.1:1/none", "BIND_ADDR": "127.0.0.1:0"}
code, out = run(env)
check("开发模式不触发生产校验", "production security configuration invalid" not in out and "production security configuration validated" not in out, out[-350:])

print(f"\nDay182 phase test: {P} passed, {F} failed")
sys.exit(1 if F else 0)
