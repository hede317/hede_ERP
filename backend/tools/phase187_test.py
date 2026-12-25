#!/usr/bin/env python3
"""hede_ERP Day 186/187 回归：六语言词典完整性、真实 Embedding 网关、支付 RSA2 回调验签。

覆盖：
1. 后端 i18n.rs 全量词条六语言非空审计 + 前端 report_designer.js RD_TEXTS 六语言审计；
2. 通过 mock OpenAI 兼容 /v1/embeddings 网关验证批量输入、Bearer、index 排序、
   embeddingProvider/embeddingDimensions、向量检索命中、网关失败回退 local-hash、历史 32 维向量兼容；
3. 通过临时 RSA 密钥验证支付回调 RSA2（PKCS#1 v1.5 + SHA-256）验签、错误签名拒绝、URL-safe 签名、HMAC 兼容。

脚本会临时以测试环境变量重启后端，结束后恢复默认环境。
用法：python3 backend/tools/phase187_test.py
"""
import base64
import hashlib
import hmac
import http.server
import json
import os
import re
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
PAY_SECRET = "hede_ERP-pay-callback-dev-secret"
ROOT = Path(__file__).resolve().parents[2]
BR_SH = "/tmp/hede_ERP/br.sh"
P = 0
F = 0
SUF = str(int(time.time()) % 1000000)


def call(path, method="GET", body=None, token=None, raw=False):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req, timeout=40) as r:
            text = r.read().decode()
            if raw:
                return r.status, text, dict(r.headers)
            try:
                return r.status, json.loads(text or "{}")
            except Exception:
                return r.status, {"raw": text[:400]}
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        if raw:
            return e.code, text, dict(e.headers)
        try:
            return e.code, json.loads(text)
        except Exception:
            return e.code, {"raw": text[:400]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": TENANT, "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def restart_backend(extra_env=None):
    env = os.environ.copy()
    for key in ("HEDE_ERP_EMBEDDING_URL", "HEDE_ERP_EMBEDDING_API_KEY", "HEDE_ERP_EMBEDDING_MODEL",
                "HEDE_ERP_PAY_RSA_PUBLIC_KEY", "HEDE_ERP_PAY_RSA_PUBLIC_KEY_FILE"):
        env.pop(key, None)
    if extra_env:
        env.update(extra_env)
    with open("/tmp/hede_ERP/br_phase187.log", "w") as logf:
        proc = subprocess.run(["bash", BR_SH], env=env, stdout=logf, stderr=subprocess.STDOUT, timeout=600)
    if proc.returncode != 0:
        print("  BR_SH_FAIL", Path("/tmp/hede_ERP/br_phase187.log").read_text()[-800:])
    return proc.returncode == 0


class MockEmbedding(http.server.BaseHTTPRequestHandler):
    records = []
    fail = False

    def log_message(self, *args):
        pass

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length)
        try:
            body = json.loads(raw.decode())
        except Exception:
            body = {}
        self.__class__.records.append({
            "path": self.path,
            "auth": self.headers.get("Authorization", ""),
            "body": body,
        })
        if self.path.rstrip("/") != "/v1/embeddings":
            self.send_response(404)
            self.end_headers()
            return
        if self.__class__.fail:
            self.send_response(500)
            self.end_headers()
            return
        inputs = body.get("input")
        if isinstance(inputs, str):
            inputs = [inputs]
        if not isinstance(inputs, list):
            inputs = []
        data_out = []
        for idx, text in enumerate(inputs):
            s = str(text)
            if len(inputs) > 1:
                vec = [2.0, 0.0, 0.0, 0.0] if idx == 0 else [0.0, 2.0, 0.0, 0.0]
            elif "甲" in s:
                vec = [2.0, 0.0, 0.0, 0.0]
            elif "乙" in s:
                vec = [0.0, 2.0, 0.0, 0.0]
            else:
                vec = [0.0, 0.0, 1.0, 0.0]
            data_out.append({"object": "embedding", "index": idx, "embedding": vec})
        # 故意倒序返回并携带 index，验证后端按 index 排序还原输入顺序。
        data_out.reverse()
        payload = {
            "object": "list",
            "data": data_out,
            "model": body.get("model", "mock-embed-1"),
            "usage": {"prompt_tokens": 4, "total_tokens": 4},
        }
        out = json.dumps(payload, ensure_ascii=False).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)


def audit_i18n():
    print("== 六语言词典完整性审计 ==")
    i18n_path = ROOT / "backend/crates/common/src/i18n.rs"
    src = i18n_path.read_text()
    entries = re.findall(r'"([a-zA-Z0-9_.]+)"\s*=>\s*\[(.*?)\],', src, re.S)
    incomplete = []
    for key, arr in entries:
        vals = re.findall(r'"((?:[^"\\]|\\.)*)"', arr)
        vals = [v.replace('\\"', '"').replace('\\\\', '\\') for v in vals]
        if len(vals) != 6 or any(not v.strip() for v in vals):
            incomplete.append((key, len(vals)))
    check("i18n.rs 词条规模 >= 800", len(entries) >= 800, len(entries))
    check("i18n.rs 全部词条六语言非空", len(incomplete) == 0, incomplete[:10])
    prd_entries = [e for e in entries if e[0].startswith("prd.")]
    check("prd.* 词条六语言已补齐", len(prd_entries) >= 158 and all(
        len([v for v in re.findall(r'"((?:[^"\\]|\\.)*)"', a) if v.strip()]) == 6 for _, a in prd_entries
    ), len(prd_entries))

    js_path = ROOT / "poc/login-app/report_designer.js"
    js = js_path.read_text()
    m = re.search(r"var RD_TEXTS = \{(.*?)\n  \};", js, re.S)
    check("report_designer.js 存在 RD_TEXTS 词典", bool(m))
    bad_rd = []
    count_rd = 0
    if m:
        for line in m.group(1).splitlines():
            mm = re.match(r'\s*([A-Za-z0-9_]+)\s*:\s*\[(.*)\],?\s*$', line)
            if not mm:
                continue
            count_rd += 1
            vals = re.findall(r'"((?:[^"\\]|\\.)*)"', mm.group(2))
            if len(vals) != 6 or any(not v.strip() for v in vals):
                bad_rd.append((mm.group(1), len(vals)))
    check("RD_TEXTS 词条数 >= 40", count_rd >= 40, count_rd)
    check("RD_TEXTS 全部词条六语言非空", len(bad_rd) == 0, bad_rd[:10])

    # 数据库 sys_i18n_entry 命名空间六语言覆盖
    missing = psql("SELECT COUNT(*) FROM (SELECT namespace FROM sys_i18n_entry GROUP BY namespace HAVING COUNT(DISTINCT locale) < 6) t")
    check("sys_i18n_entry 各命名空间均覆盖 6 语言", missing in ("0", ""), missing)
    r = call("/api/v1/i18n/locales")
    locs = (r[1].get("data") or {}).get("locales") or r[1].get("locales") or []
    codes = [x.get("code") for x in locs if isinstance(x, dict)]
    check("i18n/locales 返回六语言", len(locs) == 6 and set(codes) == {"zh-CN", "en-US", "pt-BR", "fr-FR", "ur-PK", "bn-BD"}, codes)


def main():
    global P, F
    print("== 前置：i18n 静态审计（无需改后端环境） ==")
    audit_i18n()

    tmpdir = tempfile.mkdtemp(prefix="hede187_")
    priv = os.path.join(tmpdir, "rsa_priv.pem")
    pub = os.path.join(tmpdir, "rsa_pub.pem")
    subprocess.run(["/usr/bin/openssl", "genrsa", "-out", priv, "2048"], check=True, capture_output=True)
    subprocess.run(["/usr/bin/openssl", "rsa", "-in", priv, "-pubout", "-out", pub], check=True, capture_output=True)

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), MockEmbedding)
    port = server.server_address[1]
    threading.Thread(target=server.serve_forever, daemon=True).start()
    mock_cfg = {
        "HEDE_ERP_EMBEDDING_URL": f"http://127.0.0.1:{port}",
        "HEDE_ERP_EMBEDDING_API_KEY": "emb-key-187",
        "HEDE_ERP_EMBEDDING_MODEL": "mock-embed-1",
        "HEDE_ERP_PAY_RSA_PUBLIC_KEY_FILE": pub,
    }
    restarted = False
    doc_a = 910000 + int(SUF[-4:]) * 2
    doc_b = doc_a + 1
    try:
        print("== 以 mock Embedding 与 RSA 公钥配置重启后端 ==")
        ok_restart = restart_backend(mock_cfg)
        restarted = ok_restart
        check("后端带测试网关/RSA 配置重启成功", ok_restart)
        token = login()
        check("登录成功", bool(token))

        # ================= Embedding 网关 =================
        print("== Embedding 真实网关 ==")
        content_a = ("网关向量甲设备巡检规范要求每班次检查润滑与温度并记录停机时长。" * 4)
        MockEmbedding.records.clear()
        r = call(f"/api/v1/erp/ai/knowledge-docs/{doc_a}/chunks", "POST", {"content": content_a}, token)
        d = data(r)
        check("网关分块写入成功", ok(r) and d.get("chunkCount", 0) >= 2, r)
        check("返回 embeddingProvider=openai-compatible", d.get("embeddingProvider") == "openai-compatible", d.get("embeddingProvider"))
        check("返回 embeddingDimensions=4", d.get("embeddingDimensions") == 4, d.get("embeddingDimensions"))
        items = d.get("items") or []
        check("分块 item 携带 embeddingDimensions=4", bool(items) and all(i.get("embeddingDimensions") == 4 for i in items), items[:1])
        if MockEmbedding.records:
            req = MockEmbedding.records[0]
            body = req.get("body") or {}
            check("网关路径为 /v1/embeddings", req.get("path") == "/v1/embeddings", req.get("path"))
            check("网关携带 Bearer API Key", req.get("auth") == "Bearer emb-key-187", req.get("auth"))
            check("网关请求携带指定模型", body.get("model") == "mock-embed-1", body.get("model"))
            check("网关批量输入与分块数一致", isinstance(body.get("input"), list) and len(body.get("input")) == d.get("chunkCount"), body.get("input"))
        else:
            check("网关收到请求", False, "no request")

        raw0 = psql(f"SELECT embedding FROM ext_ai_chunk WHERE tenant_id='{TENANT}' AND doc_id={doc_a} AND chunk_no=0")
        raw1 = psql(f"SELECT embedding FROM ext_ai_chunk WHERE tenant_id='{TENANT}' AND doc_id={doc_a} AND chunk_no=1")
        try:
            v0 = json.loads(raw0)
            v1 = json.loads(raw1)
        except Exception:
            v0, v1 = [], []
        check("网关向量按 index 排序落库 chunk0=[2,0,0,0]", v0 == [2.0, 0.0, 0.0, 0.0], raw0)
        check("网关向量按 index 排序落库 chunk1=[0,2,0,0]", v1 == [0.0, 2.0, 0.0, 0.0], raw1)

        r = call("/api/v1/erp/ai/vector-search?q=" + urllib.parse.quote("网关向量甲 设备巡检规范"), token=token)
        vec = data(r)
        vit = vec.get("items") or []
        check("向量检索返回 openai-compatible 提供方", ok(r) and vec.get("embeddingProvider") == "openai-compatible", vec.get("embeddingProvider"))
        check("向量检索命中网关文档 chunk0 且排第一", bool(vit) and str(vit[0].get("doc_id")) == str(doc_a) and vit[0].get("chunk_no") == 0 and float(vit[0].get("score") or 0) > 0.5, vit[:1])

        # 网关失败回退 local-hash
        print("== Embedding 网关失败回退与历史兼容 ==")
        MockEmbedding.fail = True
        content_b = ("本地回退词丁用于校验网关不可用时继续写入本地哈希向量。" * 4)
        r = call(f"/api/v1/erp/ai/knowledge-docs/{doc_b}/chunks", "POST", {"content": content_b}, token)
        d = data(r)
        check("网关 500 时仍成功写入分块", ok(r) and d.get("chunkCount", 0) >= 1, r)
        check("网关失败回退 embeddingProvider=local-hash", d.get("embeddingProvider") == "local-hash", d.get("embeddingProvider"))
        check("网关失败回退 embeddingDimensions=32", d.get("embeddingDimensions") == 32, d.get("embeddingDimensions"))
        rawb = psql(f"SELECT embedding FROM ext_ai_chunk WHERE tenant_id='{TENANT}' AND doc_id={doc_b} AND chunk_no=0")
        try:
            vb = json.loads(rawb)
        except Exception:
            vb = []
        check("回退向量为 32 维本地哈希", len(vb) == 32, len(vb))

        MockEmbedding.fail = False
        r = call("/api/v1/erp/ai/vector-search?q=" + urllib.parse.quote("本地回退词丁校验"), token=token)
        vec = data(r)
        vit = vec.get("items") or []
        check("网关恢复后查询可兼容历史 32 维向量文档", ok(r) and vec.get("embeddingProvider") == "openai-compatible" and any(str(i.get("doc_id")) == str(doc_b) for i in vit), vit[:2])

        # ================= 支付 RSA2 验签 =================
        print("== 支付回调 RSA2 验签 ==")
        def sign_rsa(message):
            sig = subprocess.run(["/usr/bin/openssl", "dgst", "-sha256", "-sign", priv], input=message.encode(), capture_output=True, check=True).stdout
            return base64.b64encode(sig).decode()

        def new_order(tag):
            r = call("/api/v1/pay/order", "POST", {"orderContent": f"Day187{tag}{SUF}", "totalAmount": 66, "payType": "alipay"}, token)
            d = data(r)
            return d.get("orderNumber"), d

        def order_status(no):
            return psql(f"SELECT order_status FROM pay_order WHERE order_number='{no}'")

        order_bad, od = new_order("RSA坏签")
        check("创建 RSA 测试订单1", bool(order_bad), od)
        msg = f"notify|alipay|{order_bad}|pay"
        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_bad))}&type=pay&sign=deadbeef")
        check("RSA 模式下错误签名被拒绝", r[0] == 200 and "fail" in str(r[1]), r)
        check("RSA 验签失败不改订单状态", order_status(order_bad) == "待支付", order_status(order_bad))

        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_bad))}&type=pay&sign={urllib.parse.quote(sign_rsa(msg))}")
        check("RSA2 正确签名回调成功", r[0] == 200 and "success" in str(r[1]), r)
        check("RSA2 验签通过后订单已支付", order_status(order_bad) == "已支付", order_status(order_bad))

        # URL-safe base64 无填充签名
        order_url, od = new_order("RSAURL")
        check("创建 RSA 测试订单2", bool(order_url), od)
        msg2 = f"notify|alipay|{order_url}|pay"
        sig_url = sign_rsa(msg2).replace("+", "-").replace("/", "_").rstrip("=")
        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_url))}&type=pay&sign={urllib.parse.quote(sig_url)}")
        check("RSA2 接受 URL-safe 无填充签名", r[0] == 200 and "success" in str(r[1]), r)
        check("URL-safe RSA 验签后订单已支付", order_status(order_url) == "已支付", order_status(order_url))

        # 错误消息（退款签名用于支付）应拒绝
        order_wrong, od = new_order("RSA错消息")
        check("创建 RSA 测试订单3", bool(order_wrong), od)
        wrong_sig = sign_rsa(f"notify|alipay|{order_wrong}|refund")
        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_wrong))}&type=pay&sign={urllib.parse.quote(wrong_sig)}")
        check("RSA2 拒绝消息不匹配的签名", r[0] == 200 and "fail" in str(r[1]), r)
        check("消息不匹配时不改订单状态", order_status(order_wrong) == "待支付", order_status(order_wrong))

        # HMAC 兼容仍可用
        order_hmac, od = new_order("HMAC兼容")
        check("创建 HMAC 测试订单", bool(order_hmac), od)
        hsign = hmac.new(PAY_SECRET.encode(), f"notify|alipay|{order_hmac}|pay".encode(), hashlib.sha256).hexdigest()
        r = call(f"/api/v1/pay/alipay/notify?orderNumber={urllib.parse.quote(str(order_hmac))}&type=pay&sign={hsign}")
        check("同时配置 RSA 公钥时 HMAC 模式仍兼容", r[0] == 200 and "success" in str(r[1]), r)
        check("HMAC 兼容验签后订单已支付", order_status(order_hmac) == "已支付", order_status(order_hmac))

    finally:
        try:
            server.shutdown()
            server.server_close()
        except Exception:
            pass
        print("== 清理测试数据并恢复默认后端环境 ==")
        for did in (doc_a, doc_b):
            psql(f"DELETE FROM ext_ai_chunk WHERE tenant_id='{TENANT}' AND doc_id={did}")
        if restarted:
            restored = restart_backend(None)
            print("  baseline restart:", "OK" if restored else "FAILED")

    print(f"\nPHASE187 TOTAL: {P} passed, {F} failed")
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()