#!/usr/bin/env python3
"""hede_ERP Day 188 回归：生产级深水项全链路验证。

覆盖：
1. pgvector：扩展/列/HNSW 索引；本地哈希 32 维写入返回 vectorStore=pgvector 且检索命中；
   重启后以 1536 维 mock Embedding 网关验证 HNSW 1536 维候选召回。
2. Modbus TCP：启动 modbus_sim.py，配置 6 点位，验证 6 类值（S16/F32/U32/U16/Input/Coil）落库。
3. OPC-UA：启动 opcua_sim.py（需要 Python asyncua），配置 5 节点，验证缩放/布尔/字符串值落库与 BAD 配置拒绝。
4. Redis pubsub：后端带 Redis 重启，SSE 连 8082，消息经 8083 第二实例发送，验证 1 秒内跨实例送达。
5. MinIO/S3 兼容存储：使用本机 RustFS 容器，验证自动建桶、上传、下载字节一致、删除后 404。
6. 外部 MQTT：专用 Mosquitto 代理（用户名密码+持久会话），publish 后验证桥接到 IoT 核心遥测表。
7. 支付真实渠道适配：自签 RSA 密钥验证支付宝电脑网站支付链接签名/异步通知验签；mock 微信 APIv3
   下单签名校验、回调验签 + AES-256-GCM 解密与错误分支。

依赖：本机 Docker 容器 nexus-redis-local / hede-erp-s3 / hede-erp-mqtt、mosquitto_pub、node、openssl、
Python asyncua（缺失时 OPC-UA 段标记 SKIP，不影响其余用例）。脚本结束后清理测试数据并恢复后端默认环境。
用法：python3 backend/tools/phase188_test.py
"""
import base64
import http.server
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

BASE = "http://127.0.0.1:8082"
BASE2 = "http://127.0.0.1:8083"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
TENANT = "000000"
P = 0
F = 0
SKIPPED = []
SUF = str(int(time.time()) % 1000000) + str(os.getpid() % 1000)
TOOLS = Path(__file__).resolve().parent
BACKEND_BIN = TOOLS.parent / "target" / "debug" / "hede_ERP_server"
BR_SH = "/tmp/hede_ERP/br.sh"
DOCKER = Path("/Users/hedeyou/.docker/bin/docker")
BACKEND_LOG = Path("/tmp/hede_ERP/backend.log")
KEY_DIR = Path("/tmp/hede_ERP/phase188")
DAY188_ENV_KEYS = [
    "HEDE_ERP_REDIS_URL", "HEDE_ERP_OSS_STORAGE",
    "HEDE_ERP_MINIO_ENDPOINT", "HEDE_ERP_MINIO_ACCESS_KEY", "HEDE_ERP_MINIO_SECRET_KEY",
    "HEDE_ERP_MINIO_BUCKET", "HEDE_ERP_MINIO_REGION",
    "MQTT_ENABLED", "MQTT_BROKER_URL", "MQTT_TOPIC", "MQTT_CLIENT_ID",
    "MQTT_USERNAME", "MQTT_PASSWORD", "MQTT_CLEAN_SESSION",
    "HEDE_ERP_EMBEDDING_URL", "HEDE_ERP_EMBEDDING_API_KEY", "HEDE_ERP_EMBEDDING_MODEL",
]
DAY188_ENV_PREFIXES = ("HEDE_ERP_ALIPAY_", "HEDE_ERP_WECHAT_")


def call(path, method="GET", body=None, token=None, base=BASE, timeout=60):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        base + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            text = r.read().decode()
            try:
                return r.status, json.loads(text or "{}")
            except Exception:
                return r.status, {"raw": text[:500]}
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        try:
            return e.code, json.loads(text)
        except Exception:
            return e.code, {"raw": text[:500]}


def call_raw(path, method="GET", data=b"", token=None, headers=None, base=BASE, timeout=40):
    h = dict(headers or {})
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(base + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:600])


def skip(name, reason):
    SKIPPED.append(name)
    print("  SKIP ", name, "-", reason)


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def psql(sql):
    proc = subprocess.run(["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def next_id(table, col):
    return int(psql(f"SELECT COALESCE(MAX({col}),0)+1 FROM {table}") or 1)


def login(base=BASE):
    _, c = call("/auth/code", base=base)
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": TENANT, "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    }, base=base)
    return (r.get("data") or {}).get("access_token", "")


def restart_backend(extra_env=None):
    env = {}
    for k, v in os.environ.items():
        if k in DAY188_ENV_KEYS or any(k.startswith(p) for p in DAY188_ENV_PREFIXES):
            continue
        env[k] = v
    if extra_env:
        env.update(extra_env)
    with open("/tmp/hede_ERP/br_phase188.log", "w") as logf:
        proc = subprocess.run(["/bin/bash", BR_SH], env=env, stdout=logf, stderr=subprocess.STDOUT, timeout=600)
    if proc.returncode != 0:
        print("  BR_SH_FAIL", Path("/tmp/hede_ERP/br_phase188.log").read_text()[-800:])
    return proc.returncode == 0


def log_since(offset):
    try:
        with open(BACKEND_LOG, "rb") as f:
            f.seek(offset)
            return f.read().decode("utf-8", "replace")
    except Exception:
        return ""


def log_size():
    try:
        return BACKEND_LOG.stat().st_size
    except Exception:
        return 0


def port_open(port, host="127.0.0.1"):
    try:
        with socket.create_connection((host, port), timeout=0.5):
            return True
    except OSError:
        return False


def wait_port(port, timeout=8.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if port_open(port):
            return True
        time.sleep(0.2)
    return False


def wait_health(base=BASE, timeout=25.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(base + "/health", timeout=1.5) as r:
                if r.status == 200:
                    return True
        except Exception:
            time.sleep(0.3)
    return False


def docker_start(name):
    if not DOCKER.exists():
        return False
    try:
        out = subprocess.run([str(DOCKER), "start", name], capture_output=True, text=True, timeout=40)
    except Exception as exc:  # noqa: BLE001
        print(f"  docker start {name} error: {exc}")
        return False
    if out.returncode != 0:
        print(f"  docker start {name} failed: {(out.stderr or out.stdout).strip()[:200]}")
        return False
    return True


def rsa_sign_b64(priv_pem, message):
    p = subprocess.run(["/usr/bin/openssl", "dgst", "-sha256", "-sign", str(priv_pem)],
                       input=message.encode() if isinstance(message, str) else message,
                       capture_output=True, check=True)
    return base64.b64encode(p.stdout).decode()


def rsa_verify(pub_pem, message, signature_bytes):
    WITH_SIG = KEY_DIR / f"verify_{os.getpid()}.sig"
    WITH_MSG = KEY_DIR / f"verify_{os.getpid()}.msg"
    WITH_SIG.write_bytes(signature_bytes)
    WITH_MSG.write_bytes(message.encode() if isinstance(message, str) else message)
    p = subprocess.run(["/usr/bin/openssl", "dgst", "-sha256", "-verify", str(pub_pem),
                        "-signature", str(WITH_SIG), str(WITH_MSG)],
                       capture_output=True, text=True)
    return p.returncode == 0


def gen_keypair(priv_path, pub_path):
    subprocess.run(["/usr/bin/openssl", "genrsa", "-out", str(priv_path), "2048"],
                   capture_output=True, check=True)
    subprocess.run(["/usr/bin/openssl", "rsa", "-in", str(priv_path), "-pubout", "-out", str(pub_path)],
                   capture_output=True, check=True)


def wechat_gcm_encrypt(key: str, nonce: str, aad: str, plaintext: str) -> str:
    pb64 = base64.b64encode(plaintext.encode()).decode()
    kb64 = base64.b64encode(key.encode()).decode()
    nb64 = base64.b64encode(nonce.encode()).decode()
    ab64 = base64.b64encode(aad.encode()).decode()
    js = (
        "const c=require('crypto'),b=s=>Buffer.from(s,'base64');"
        f"const x=c.createCipheriv('aes-256-gcm',b('{kb64}'),b('{nb64}'));"
        f"x.setAAD(b('{ab64}'));"
        f"process.stdout.write(Buffer.concat([x.update(b('{pb64}')),x.final(),x.getAuthTag()]).toString('base64'));"
    )
    node = shutil.which("node") or "node"
    return subprocess.run([node, "-e", js], capture_output=True, text=True, check=True).stdout


# ---------------- Mock servers ----------------
class MockEmbedding(http.server.BaseHTTPRequestHandler):
    records = []

    def log_message(self, *args):
        pass

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        raw = self.rfile.read(length)
        try:
            body = json.loads(raw.decode())
        except Exception:
            body = {}
        self.__class__.records.append({"path": self.path, "auth": self.headers.get("Authorization", ""), "body": body})
        if self.path.rstrip("/") != "/v1/embeddings":
            self.send_response(404)
            self.end_headers()
            return
        inp = body.get("input")
        texts = inp if isinstance(inp, list) else [inp or ""]
        vecs = []
        for i, text in enumerate(texts):
            # mock 网关统一返回同一 1536 维单位向量，模拟语义相关的查询/文档向量，便于验证 HNSW 候选召回。
            vec = [0.0] * 1536
            vec[0] = 1.0
            vecs.append({"object": "embedding", "index": i, "embedding": vec})
        resp = json.dumps({"object": "list", "data": vecs, "model": body.get("model", "mock-1536"), "usage": {"prompt_tokens": 1, "total_tokens": 1}}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(resp)))
        self.end_headers()
        self.wfile.write(resp)


class MockWechat(http.server.BaseHTTPRequestHandler):
    records = []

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
            "authorization": self.headers.get("Authorization", ""),
            "body": body,
            "raw": raw.decode("utf-8", "replace"),
        })
        if self.path.rstrip("/") == "/v3/pay/transactions/native":
            resp = json.dumps({"code_url": "weixin://wxpay/bizpayurl?pr=PHASE188"}).encode()
            self.send_response(200)
        else:
            resp = b"{}"
            self.send_response(404)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(resp)))
        self.end_headers()
        self.wfile.write(resp)


def main():
    global P, F
    KEY_DIR.mkdir(parents=True, exist_ok=True)
    token = login()
    check("admin login", bool(token))
    BACKEND_LOG.parent.mkdir(parents=True, exist_ok=True)

    # 启动本地 OPC-UA / Modbus 模拟器与支付临时密钥
    modbus_proc = None
    opcua_proc = None
    wechat_srv = None
    embed_srv = None
    second_proc = None
    restarted = False
    doc32 = 9200000 + int(SUF[-5:])
    doc1536 = doc32 + 1

    prod_id = dev_id = 0
    dev_code = "D188" + SUF[-10:]
    created_order_numbers = []
    second_log_file = None
    try:
        if not port_open(15020):
            modbus_proc = subprocess.Popen(
                [sys.executable, str(TOOLS / "modbus_sim.py"), "--port", "15020", "--quiet"],
                stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT,
            )
            wait_port(15020, 6)
        check("Modbus 模拟器端口 15020 就绪", port_open(15020))

        opcua_ready = True
        try:
            import asyncua  # noqa: F401
        except Exception as exc:  # noqa: BLE001
            opcua_ready = False
            print("  asyncua 未安装:", exc)
        if opcua_ready and not port_open(14841):
            opcua_proc = subprocess.Popen(
                [sys.executable, str(TOOLS / "opcua_sim.py"), "--port", "14841"],
                stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT,
            )
            wait_port(14841, 8)
        if opcua_ready:
            check("OPC-UA 模拟器端口 14841 就绪", port_open(14841))

        print("== 基础迁移与 pgvector 32 维检查 ==")
        check("迁移 091 OPC-UA 表存在", psql("SELECT to_regclass('iot_opcua_device'), to_regclass('iot_opcua_point')") == "iot_opcua_device|iot_opcua_point")
        extver = psql("SELECT extversion FROM pg_extension WHERE extname='vector'")
        check("pgvector 扩展已启用", bool(extver), extver)
        vcols = psql("SELECT column_name FROM information_schema.columns WHERE table_name='ext_ai_chunk' AND column_name IN ('embedding_vec','embedding_vec_1536','embedding_dim') ORDER BY column_name")
        check("ext_ai_chunk 向量列齐全", vcols == "embedding_dim\nembedding_vec\nembedding_vec_1536", vcols)
        idxdef = psql("SELECT indexdef FROM pg_indexes WHERE indexname='idx_ext_ai_chunk_embedding_vec_1536_hnsw'")
        check("1536 维 HNSW 余弦索引存在", "hnsw" in idxdef.lower() and "embedding_vec_1536" in idxdef, idxdef)

        # ---------------- 创建 IoT 测试设备 ----------------
        prod_id = next_id("iot_product", "product_id")
        psql(f"INSERT INTO iot_product (product_id, tenant_id, product_code, product_name, product_type, protocol_type, status, create_time, update_time) "
             f"VALUES ({prod_id}, '{TENANT}', 'P188{SUF}', 'Day188测试产品', 'WORK', 'MQTT', '0', NOW(), NOW())")
        dev_id = next_id("iot_device", "device_id")
        psql(f"INSERT INTO iot_device (device_id, tenant_id, device_code, device_name, product_id, product_name, protocol_type, connection_status, "
             f"device_secret, firmware_version, status, create_time, update_time, del_flag, mes_binding_version) "
             f"VALUES ({dev_id}, '{TENANT}', '{dev_code}', 'Day188测试设备', {prod_id}, 'Day188测试产品', 'MQTT', 'OFFLINE', 'day188-secret', 'v1.0.0', '0', NOW(), NOW(), '0', 0)")
        check("创建 Day188 IoT 测试设备", dev_id > 0, dev_id)

        print("== pgvector 32 维（本地哈希回退）==")
        phrase32 = f"pgvector向量存储校验甲{SUF} 设备点检润滑记录"
        r = call(f"/api/v1/erp/ai/knowledge-docs/{doc32}/chunks", "POST", {"content": phrase32 * 4}, token)
        d = data(r)
        check("32 维分块写入成功", ok(r) and d.get("chunkCount", 0) >= 2, r)
        check("写入响应 vectorStore=pgvector", d.get("vectorStore") == "pgvector", d.get("vectorStore"))
        r = call("/api/v1/erp/ai/vector-search?q=" + urllib.parse.quote("pgvector向量存储校验甲"), token=token)
        d = data(r)
        items = d.get("items") or []
        check("32 维检索返回 vectorStore=pgvector", ok(r) and d.get("vectorStore") == "pgvector", d.get("vectorStore"))
        check("32 维 pgvector 候选数与命中文档", d.get("vectorCandidates", 0) >= 1 and any(str(i.get("doc_id")) == str(doc32) for i in items), d)

        print("== Modbus TCP 6 点位真实采集 ==")
        mb_cfg = {
            "host": "127.0.0.1", "port": 15020, "unitId": 1, "timeoutMs": 2000,
            "points": [
                {"propertyCode": "mb_temp", "propertyName": "温度", "functionCode": 3, "address": 0, "quantity": 1, "dataType": "S16", "scale": 0.1, "unit": "C"},
                {"propertyCode": "mb_pressure", "propertyName": "压力", "functionCode": 3, "address": 1, "quantity": 2, "dataType": "F32", "unit": "MPa"},
                {"propertyCode": "mb_total", "propertyName": "累计", "functionCode": 3, "address": 3, "quantity": 2, "dataType": "U32"},
                {"propertyCode": "mb_count", "propertyName": "计数", "functionCode": 3, "address": 5, "quantity": 1, "dataType": "U16"},
                {"propertyCode": "mb_input", "propertyName": "输入", "functionCode": 4, "address": 0, "quantity": 1, "dataType": "U16"},
                {"propertyCode": "mb_coil", "propertyName": "线圈", "functionCode": 1, "address": 0, "quantity": 1, "dataType": "BOOL"},
            ],
        }
        r = call(f"/api/v1/iot/device/{dev_id}/modbus/config", "PUT", mb_cfg, token)
        check("Modbus 配置保存 200", ok(r) and len(data(r).get("points") or []) == 6, r)
        r = call(f"/api/v1/iot/device/{dev_id}/modbus/poll", "POST", {}, token)
        d = data(r)
        by = {i.get("propertyCode"): i for i in (d.get("items") or [])}
        check("Modbus 轮询 accepted=6/sourceProtocol", ok(r) and d.get("accepted") == 6 and d.get("sourceProtocol") == "MODBUS_TCP", d)
        check("Modbus S16×0.1=21.5", by.get("mb_temp", {}).get("value") == 21.5, by.get("mb_temp"))
        check("Modbus F32=3.0", by.get("mb_pressure", {}).get("value") == 3.0, by.get("mb_pressure"))
        check("Modbus U32=100000", by.get("mb_total", {}).get("value") == 100000, by.get("mb_total"))
        check("Modbus U16=12345", by.get("mb_count", {}).get("value") == 12345, by.get("mb_count"))
        check("Modbus 输入寄存器=5678", by.get("mb_input", {}).get("value") == 5678, by.get("mb_input"))
        check("Modbus 线圈=true", by.get("mb_coil", {}).get("value") is True, by.get("mb_coil"))
        check("Modbus 收据已落库 MODBUS_TCP", psql(f"SELECT count(*) FROM iot_ingress_receipt WHERE device_id={dev_id} AND source_protocol='MODBUS_TCP'") >= "1")

        if opcua_ready:
            print("== OPC-UA 真实客户端采集 ==")
            bad = call(f"/api/v1/iot/device/{dev_id}/opcua/config", "PUT", {"endpointUrl": "http://127.0.0.1:14841/hede-erp", "points": [{"propertyCode": "x", "nodeId": "ns=2;s=Temperature"}]}, token)
            check("OPC-UA 非 opc.tcp:// 地址被拒绝 400", bad[0] == 400, bad)
            bad = call(f"/api/v1/iot/device/{dev_id}/opcua/config", "PUT", {"endpointUrl": "opc.tcp://127.0.0.1:14841/hede-erp", "securityPolicy": "Basic256Sha256", "points": [{"propertyCode": "x", "nodeId": "ns=2;s=Temperature"}]}, token)
            check("OPC-UA 非 None 安全策略被拒绝 400", bad[0] == 400, bad)
            ua_cfg = {
                "endpointUrl": "opc.tcp://127.0.0.1:14841/hede-erp", "timeoutMs": 8000,
                "points": [
                    {"propertyCode": "ua_temp", "propertyName": "温度", "nodeId": "ns=2;s=Temperature", "dataType": "DOUBLE", "scale": 0.1, "unit": "C"},
                    {"propertyCode": "ua_pressure", "propertyName": "压力", "nodeId": "ns=2;s=Pressure", "dataType": "DOUBLE", "unit": "MPa"},
                    {"propertyCode": "ua_count", "propertyName": "计数", "nodeId": "ns=2;s=Count", "dataType": "DOUBLE"},
                    {"propertyCode": "ua_running", "propertyName": "运行", "nodeId": "ns=2;s=Running", "dataType": "AUTO"},
                    {"propertyCode": "ua_label", "propertyName": "标签", "nodeId": "ns=2;s=Label", "dataType": "STRING"},
                ],
            }
            r = call(f"/api/v1/iot/device/{dev_id}/opcua/config", "PUT", ua_cfg, token)
            check("OPC-UA 配置保存 200", ok(r) and len(data(r).get("points") or []) == 5, r)
            r = call(f"/api/v1/iot/device/{dev_id}/opcua/config", token=token)
            check("OPC-UA 配置读取不回显密码", ok(r) and data(r).get("configured") is True and "password" not in data(r), data(r))
            r = call(f"/api/v1/iot/device/{dev_id}/opcua/poll", "POST", {}, token)
            d = data(r)
            by = {i.get("propertyCode"): i for i in (d.get("items") or [])}
            check("OPC-UA 轮询 accepted=5/sourceProtocol", ok(r) and d.get("accepted") == 5 and d.get("sourceProtocol") == "OPC_UA", d)
            check("OPC-UA 全部 quality=GOOD", all(i.get("quality") == "GOOD" for i in (d.get("items") or [])), d.get("items"))
            check("OPC-UA Float×0.1=2.35", by.get("ua_temp", {}).get("value") == 2.35, by.get("ua_temp"))
            check("OPC-UA Double=1.25", by.get("ua_pressure", {}).get("value") == 1.25, by.get("ua_pressure"))
            check("OPC-UA Int32=4321", by.get("ua_count", {}).get("value") == 4321, by.get("ua_count"))
            check("OPC-UA Boolean=true", by.get("ua_running", {}).get("value") is True, by.get("ua_running"))
            check("OPC-UA String=LINE-A", by.get("ua_label", {}).get("value") == "LINE-A", by.get("ua_label"))
            check("OPC-UA 收据/遥测表落库", psql(f"SELECT count(*) FROM iot_ingress_receipt WHERE device_id={dev_id} AND source_protocol='OPC_UA'") >= "1"
                  and psql(f"SELECT count(*) FROM iot_telemetry_latest WHERE device_id={dev_id} AND source_protocol='OPC_UA' AND quality='GOOD'") == "5")
        else:
            skip("OPC-UA 实机联调", "asyncua 未安装")

        # ---------------- 可选的 Docker 依赖服务 ----------------
        redis_ok = docker_start("nexus-redis-local") and wait_port(6379, 8)
        s3_ok = docker_start("hede-erp-s3") and wait_port(19000, 12)
        mqtt_ok = docker_start("hede-erp-mqtt") and wait_port(18884, 10)
        print(f"== 依赖服务: redis={redis_ok} s3={s3_ok} mqtt={mqtt_ok} ==")

        # Mock Embedding + Mock 微信服务
        embed_srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), MockEmbedding)
        embed_port = embed_srv.server_address[1]
        threading.Thread(target=embed_srv.serve_forever, daemon=True).start()
        wechat_srv = http.server.ThreadingHTTPServer(("127.0.0.1", 18899), MockWechat)
        threading.Thread(target=wechat_srv.serve_forever, daemon=True).start()

        alipay_priv, alipay_pub = KEY_DIR / "alipay_priv.pem", KEY_DIR / "alipay_pub.pem"
        wechat_priv, wechat_pub = KEY_DIR / "wechat_priv.pem", KEY_DIR / "wechat_pub.pem"
        gen_keypair(alipay_priv, alipay_pub)
        gen_keypair(wechat_priv, wechat_pub)

        extra_env = {
            "HEDE_ERP_EMBEDDING_URL": f"http://127.0.0.1:{embed_port}",
            "HEDE_ERP_EMBEDDING_API_KEY": "embed-key-188",
            "HEDE_ERP_EMBEDDING_MODEL": "mock-embed-1536",
            "HEDE_ERP_ALIPAY_APP_ID": "phase188app",
            "HEDE_ERP_ALIPAY_PRIVATE_KEY_FILE": str(alipay_priv),
            "HEDE_ERP_ALIPAY_PUBLIC_KEY_FILE": str(alipay_pub),
            "HEDE_ERP_ALIPAY_GATEWAY_URL": "http://127.0.0.1:18899/alipay-gateway",
            "HEDE_ERP_ALIPAY_NOTIFY_URL": f"{BASE}/api/v1/pay/alipay/notify",
            "HEDE_ERP_ALIPAY_RETURN_URL": "http://127.0.0.1:8100/pay/return",
            "HEDE_ERP_WECHAT_APP_ID": "wx188app",
            "HEDE_ERP_WECHAT_MCH_ID": "1900000188",
            "HEDE_ERP_WECHAT_SERIAL_NO": "PHASE188SERIAL",
            "HEDE_ERP_WECHAT_PRIVATE_KEY_FILE": str(wechat_priv),
            "HEDE_ERP_WECHAT_PLATFORM_PUBLIC_KEY_FILE": str(wechat_pub),
            "HEDE_ERP_WECHAT_API_V3_KEY": "0123456789abcdef0123456789abcdef",
            "HEDE_ERP_WECHAT_NOTIFY_URL": f"{BASE}/api/v1/pay/wechat/notify",
            "HEDE_ERP_WECHAT_API_BASE": "http://127.0.0.1:18899",
        }
        if redis_ok:
            extra_env["HEDE_ERP_REDIS_URL"] = "redis://:ruoyi123@127.0.0.1:6379/0"
        if s3_ok:
            extra_env.update({
                "HEDE_ERP_OSS_STORAGE": "minio",
                "HEDE_ERP_MINIO_ENDPOINT": "http://127.0.0.1:19000",
                "HEDE_ERP_MINIO_ACCESS_KEY": "minioadmin",
                "HEDE_ERP_MINIO_SECRET_KEY": "minioadmin",
                "HEDE_ERP_MINIO_BUCKET": f"hede-erp-p188-{SUF[-8:]}",
                "HEDE_ERP_MINIO_REGION": "us-east-1",
            })
        if mqtt_ok:
            extra_env.update({
                "MQTT_ENABLED": "true",
                "MQTT_BROKER_URL": "tcp://127.0.0.1:18884",
                "MQTT_TOPIC": "hede_ERP/iot/#",
                "MQTT_CLIENT_ID": f"hede-erp-p188-{SUF[-8:]}",
                "MQTT_USERNAME": "bridge",
                "MQTT_PASSWORD": "bridgepass",
                "MQTT_CLEAN_SESSION": "false",
            })

        print("== 以 Day188 全套环境变量重启后端 ==")
        log_off = log_size()
        restarted = restart_backend(extra_env)
        check("后端带 Redis/S3/MQTT/Embedding/支付配置重启成功", restarted and wait_health())
        token = login()
        check("重启后登录成功", bool(token))
        newlog = log_since(log_off)

        print("== pgvector 1536 维 + HNSW 检索 ==")
        phrase1536 = f"汽轮机转子动平衡高维向量检索校验乙{SUF} 振动规范"
        MockEmbedding.records.clear()
        r = call(f"/api/v1/erp/ai/knowledge-docs/{doc1536}/chunks", "POST", {"content": phrase1536 * 4}, token)
        d = data(r)
        check("1536 维分块写入成功", ok(r) and d.get("chunkCount", 0) >= 2, r)
        check("写入 embeddingDimensions=1536 / vectorStore=pgvector", d.get("embeddingDimensions") == 1536 and d.get("vectorStore") == "pgvector", d)
        r = call("/api/v1/erp/ai/vector-search?q=" + urllib.parse.quote(f"汽轮机转子动平衡高维向量检索校验乙{SUF}"), token=token)
        d = data(r)
        items = d.get("items") or []
        check("1536 维检索走 pgvector 且候选数>=1", ok(r) and d.get("vectorStore") == "pgvector" and d.get("vectorCandidates", 0) >= 1, d)
        check("1536 维检索命中目标文档", any(str(i.get("doc_id")) == str(doc1536) for i in items), items[:3])
        check("pgvector 1536 维列已落库", psql(f"SELECT count(*) FROM ext_ai_chunk WHERE doc_id={doc1536} AND embedding_dim=1536 AND embedding_vec_1536 IS NOT NULL") >= "1")

        # ---------------- Redis pubsub 跨实例 SSE ----------------
        if redis_ok:
            print("== Redis pubsub 跨实例 IM SSE ==")
            env2 = {
                "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
                "HOME": os.environ.get("HOME", "/tmp"),
                "DATABASE_URL": DB,
                "BIND_ADDR": "127.0.0.1:8083",
                "HEDE_ERP_CAPTCHA_DEBUG": "true",
                "HEDE_ERP_PAY_GATEWAY_SECRET": "hede_ERP-pay-callback-dev-secret",
                "HEDE_ERP_REDIS_URL": "redis://:ruoyi123@127.0.0.1:6379/0",
                "MQTT_ENABLED": "false",
            }
            second_log_file = open("/tmp/hede_ERP/phase188_8083.log", "w")
            second_proc = subprocess.Popen([str(BACKEND_BIN)], env=env2, stdout=second_log_file, stderr=subprocess.STDOUT)
            check("第二实例 8083 健康检查", wait_health(BASE2, 20))
            token2 = login(BASE2)
            check("第二实例登录成功", bool(token2))
            _, grp = call("/api/v1/erp/im/chat/groups", "POST", {"groupName": "P188-SSE-" + SUF}, token=token)
            group = grp.get("data") or {}
            gid = group.get("group_id") or group.get("groupId")
            check("创建跨实例测试群组", gid is not None, grp)
            state = {"connected": False, "arrivals": [], "error": None}
            stop = threading.Event()

            def sse_reader():
                req = urllib.request.Request(
                    f"{BASE}/api/v1/erp/im/chat/stream?groupId={gid}",
                    headers={"Authorization": "Bearer " + token, "Accept": "text/event-stream"},
                    method="GET",
                )
                try:
                    with urllib.request.urlopen(req, timeout=30) as resp:
                        event = ""
                        while not stop.is_set():
                            raw = resp.readline()
                            if not raw:
                                break
                            line = raw.decode("utf-8", "replace").strip()
                            if line.startswith("event:"):
                                event = line[6:].strip()
                                if event == "connected":
                                    state["connected"] = True
                            elif line.startswith("data:") and event == "message":
                                state["arrivals"].append((time.time(), line[5:].strip()))
                except Exception as exc:  # noqa: BLE001
                    state["error"] = str(exc)

            threading.Thread(target=sse_reader, daemon=True).start()
            deadline = time.time() + 4
            while time.time() < deadline and not state["connected"] and not state["error"]:
                time.sleep(0.05)
            check("SSE 8082 已连接", state["connected"], state)
            marker = "p188-cross-" + SUF
            sent_at = time.time()
            st, sent = call(f"/api/v1/erp/im/chat/groups/{gid}/messages", "POST",
                            {"content": marker, "msg_type": "TEXT"}, token=token2, base=BASE2)
            check("经 8083 第二实例发送群消息成功", st == 200 and (sent.get("ok") is True), sent)
            latency = None
            deadline = time.time() + 3
            while time.time() < deadline:
                hit = next((ts for ts, payload in state["arrivals"] if marker in payload), None)
                if hit is not None:
                    latency = hit - sent_at
                    break
                time.sleep(0.02)
            check("8082 SSE 在 1 秒内经 Redis pubsub 收到跨实例消息", latency is not None and latency < 1.0, f"latency={latency}, arrivals={state['arrivals'][:2]}")
            newlog = log_since(log_off)
            check("后端日志出现 Redis pubsub 订阅", "IM redis pubsub subscribed" in newlog, newlog[-300:])
            stop.set()
            psql(f"DELETE FROM ext_chat_message WHERE group_id = {int(gid)}")
            psql(f"DELETE FROM ext_chat_member WHERE group_id = {int(gid)}")
            psql(f"DELETE FROM ext_chat_group WHERE group_id = {int(gid)}")
        else:
            skip("Redis pubsub 跨实例 SSE", "nexus-redis-local 不可用")

        # ---------------- MinIO / RustFS ----------------
        if s3_ok:
            print("== MinIO/S3 兼容存储上传下载删除 ==")
            payload = ("hede_ERP Day188 S3 payload " + SUF).encode()
            path = ("/api/v1/system/oss-files/upload?fileName=" + urllib.parse.quote("p188-" + SUF + ".txt")
                    + "&originalName=" + urllib.parse.quote("Day188 S3 测试" + SUF + ".txt"))
            st, _, raw = call_raw(path, "POST", payload, token=token)
            try:
                up = json.loads(raw.decode())
            except Exception:
                up = {}
            oss = up.get("data") or {}
            check("OSS 上传走 MinIO 客户端且成功", st == 200 and oss.get("service") == "minio" and oss.get("file_size") == len(payload) and oss.get("oss_id") is not None, oss or up)
            st, _, body = call_raw(oss.get("url", "/none"), "GET", b"", token=token)
            check("OSS 下载字节与上传一致", st == 200 and body == payload, (st, body[:60]))
            st, r = call(f"/api/v1/system/oss-files/{oss.get('oss_id')}", "DELETE", token=token)
            check("OSS 删除成功", st == 200 and ok((st, r)), r)
            st, _, _ = call_raw(oss.get("url", "/none"), "GET", b"", token=token)
            check("OSS 删除后下载 404", st == 404, st)
        else:
            skip("MinIO/S3 实机联调", "hede-erp-s3 容器或端口 19000 不可用")

        # ---------------- 外部 MQTT ----------------
        if mqtt_ok:
            print("== 外部 MQTT（认证+持久会话）桥接 IoT 核心 ==")
            deadline = time.time() + 10
            while time.time() < deadline and "MQTT connected" not in newlog:
                time.sleep(0.3)
                newlog = log_since(log_off)
            check("MQTT worker 已连接外部 broker", "MQTT connected" in newlog)
            mosq_pub = shutil.which("mosquitto_pub") or "/opt/homebrew/bin/mosquitto_pub"
            topic = f"hede_ERP/iot/{dev_code}"
            msg = '{"metric":"humidity","value":48.5}'
            pub = subprocess.run([mosq_pub, "-h", "127.0.0.1", "-p", "18884", "-u", "bridge", "-P", "bridgepass",
                                  "-t", topic, "-m", msg, "-q", "1"], capture_output=True, text=True, timeout=15)
            check("mosquitto_pub 发布成功", pub.returncode == 0, pub.stderr)
            deadline = time.time() + 8
            got = False
            while time.time() < deadline:
                v = psql(f"SELECT numeric_value::text FROM iot_telemetry_latest WHERE device_id={dev_id} AND property_code='humidity' AND source_protocol='MQTT'")
                if v and abs(float(v) - 48.5) < 1e-6:
                    got = True
                    break
                time.sleep(0.25)
            check("MQTT 消息桥接到 iot_telemetry_latest（humidity=48.5, source_protocol=MQTT）", got)
            r = call(f"/api/v1/iot/device/{dev_id}/latest", token=token)
            check("IoT /latest 可查到 MQTT humidity=48.5", ok(r) and any(i.get("propertyCode") == "humidity" and abs(float(i.get("numericValue") or 0) - 48.5) < 1e-6 for i in (data(r).get("items") or [])), data(r).get("items"))
            deadline = time.time() + 5
            while time.time() < deadline and "MQTT telemetry bridged into IoT core" not in newlog:
                time.sleep(0.2)
                newlog = log_since(log_off)
            check("日志确认 MQTT 桥接 IoT 核心", "MQTT telemetry bridged into IoT core" in newlog)
        else:
            skip("外部 MQTT 桥接", "hede-erp-mqtt 容器或端口 18884 不可用")

        # ---------------- 支付宝 ----------------
        print("== 支付宝 RSA2 下链与回调验签 ==")
        def create_order(tag, pay_type):
            r = call("/api/v1/pay/order", "POST", {"orderContent": f"P188{tag}{SUF}", "totalAmount": 66, "payType": pay_type}, token)
            no = data(r).get("orderNumber")
            if no:
                created_order_numbers.append(no)
            return r, no

        def order_status(no):
            return psql(f"SELECT order_status FROM pay_order WHERE order_number='{no}'")

        r, ali_order = create_order("支付宝", "alipay")
        check("创建支付宝测试订单", ok(r) and bool(ali_order), r)
        r = call(f"/api/v1/pay/alipay/url/{ali_order}", token=token)
        url = r[1].get("data") if isinstance(r[1].get("data"), str) else ""
        parsed = urllib.parse.urlparse(url) if url else None
        params = {k: v[0] for k, v in urllib.parse.parse_qs(parsed.query).items()} if parsed else {}
        sign_content = "&".join(f"{k}={params[k]}" for k in sorted(params) if k not in ("sign", "sign_type") and params[k] != "")
        sign_ok = bool(params.get("sign")) and rsa_verify(alipay_pub, sign_content, base64.b64decode(params["sign"]))
        check("支付宝电脑网站支付链接生成并符合 RSA2 签名", bool(url) and url.startswith("http://127.0.0.1:18899/alipay-gateway?") and params.get("method") == "alipay.trade.page.pay" and params.get("sign_type") == "RSA2" and ali_order in params.get("biz_content", "") and sign_ok, (url[:160], params, sign_ok))

        # 正确异步通知
        notify_params = {"out_trade_no": ali_order, "trade_status": "TRADE_SUCCESS", "total_amount": "66.00", "gmt_payment": "2026-12-25 10:00:00", "app_id": "phase188app"}
        notify_content = "&".join(f"{k}={notify_params[k]}" for k in sorted(notify_params))
        form = dict(notify_params, sign=rsa_sign_b64(alipay_priv, notify_content), sign_type="RSA2")
        st, _, raw = call_raw("/api/v1/pay/alipay/notify", "POST", urllib.parse.urlencode(form).encode(),
                              headers={"Content-Type": "application/x-www-form-urlencoded"})
        body_json = json.loads(raw.decode() or "{}")
        check("支付宝异步通知 POST 验签成功", body_json.get("code") == "SUCCESS", (st, body_json))
        check("支付宝验签通过后订单变为已支付", order_status(ali_order) == "已支付", order_status(ali_order))
        # 篡改金额，签名失效
        r, ali_bad = create_order("支付宝坏签", "alipay")
        tampered = dict(notify_params, out_trade_no=ali_bad, total_amount="0.01")
        form_bad = dict(tampered, sign=rsa_sign_b64(alipay_priv, notify_content), sign_type="RSA2")
        st, _, raw = call_raw("/api/v1/pay/alipay/notify", "POST", urllib.parse.urlencode(form_bad).encode(),
                              headers={"Content-Type": "application/x-www-form-urlencoded"})
        body_json = json.loads(raw.decode() or "{}")
        check("支付宝篡改通知被验签拒绝且不改订单状态", body_json.get("code") == "FAIL" and order_status(ali_bad) == "待支付", (body_json, order_status(ali_bad)))

        # ---------------- 微信 APIv3 ----------------
        print("== 微信支付 APIv3 下单签名与回调解密 ==")
        r, wx_order = create_order("微信", "wechat")
        check("创建微信测试订单", ok(r) and bool(wx_order), r)
        MockWechat.records.clear()
        r = call(f"/api/v1/pay/wechat/url/{wx_order}", token=token)
        code_url = r[1].get("data") if isinstance(r[1].get("data"), str) else ""
        rec = next((x for x in MockWechat.records if x["path"].rstrip("/") == "/v3/pay/transactions/native"), None)
        wx_sig_ok = False
        if rec:
            m = re.match(r"WECHATPAY2-SHA256-RSA2048\s+(.*)", rec.get("authorization", ""))
            attrs = dict(re.findall(r'(\w+)="([^"]*)"', m.group(1))) if m else {}
            message = f"POST\n/v3/pay/transactions/native\n{attrs.get('timestamp','')}\n{attrs.get('nonce_str','')}\n{rec.get('raw','')}\n"
            try:
                wx_sig_ok = bool(attrs.get("signature")) and rsa_verify(wechat_pub, message, base64.b64decode(attrs["signature"]))
            except Exception:
                wx_sig_ok = False
            check("微信下单请求金额=分（6600）", (rec.get("body") or {}).get("amount", {}).get("total") == 6600, rec.get("body"))
            check("微信下单 Authorization WECHATPAY2-SHA256-RSA2048 签名可验", wx_sig_ok, attrs)
        else:
            check("微信 Native 下单请求到达 mock 网关", False, MockWechat.records)
        check("微信 Native 下单返回 code_url", code_url == "weixin://wxpay/bizpayurl?pr=PHASE188", code_url)

        api_key = "0123456789abcdef0123456789abcdef"
        nonce_gcm = "0123456789ab"
        aad = "transaction"
        plain = json.dumps({"out_trade_no": wx_order, "transaction_id": "42000018820261225", "trade_state": "SUCCESS",
                            "amount": {"total": 6600, "payer_total": 6600, "currency": "CNY"},
                            "mchid": "1900000188", "appid": "wx188app"}, ensure_ascii=False)
        cipher = wechat_gcm_encrypt(api_key, nonce_gcm, aad, plain)
        wx_body = json.dumps({"id": "evt188", "event_type": "TRANSACTION.SUCCESS", "resource": {
            "algorithm": "AEAD_AES_256_GCM", "ciphertext": cipher, "associated_data": aad, "nonce": nonce_gcm, "original_type": "transaction"}}, ensure_ascii=False)
        ts = str(int(time.time()))
        wx_nonce_hdr = "wxnonce188"
        sig = rsa_sign_b64(wechat_priv, f"{ts}\n{wx_nonce_hdr}\n{wx_body}\n")
        wx_headers = {"Content-Type": "application/json", "Wechatpay-Timestamp": ts, "Wechatpay-Nonce": wx_nonce_hdr,
                      "Wechatpay-Signature": sig, "Wechatpay-Serial": "PHASE188SERIAL"}
        st, _, raw = call_raw("/api/v1/pay/wechat/notify", "POST", wx_body.encode(), headers=wx_headers)
        j = json.loads(raw.decode() or "{}")
        check("微信回调验签+AES-256-GCM 解密成功", j.get("code") == "SUCCESS", (st, j))
        check("微信验签通过后订单变为已支付", order_status(wx_order) == "已支付", order_status(wx_order))
        # 篡改 body
        st, _, raw = call_raw("/api/v1/pay/wechat/notify", "POST", wx_body.replace("TRANSACTION.SUCCESS", "TRANSACTION.SUCCESS ").encode(), headers=wx_headers)
        j = json.loads(raw.decode() or "{}")
        check("微信回调篡改 body 被验签拒绝", j.get("code") == "FAIL", j)
        # 错误 APIv3 key
        r, wx_bad = create_order("微信错密钥", "wechat")
        bad_plain = json.dumps({"out_trade_no": wx_bad, "transaction_id": "42000018820261226", "trade_state": "SUCCESS", "amount": {"total": 6600}}, ensure_ascii=False)
        bad_cipher = wechat_gcm_encrypt("f" * 32, nonce_gcm, aad, bad_plain)
        bad_body = json.dumps({"id": "evt188b", "resource": {"ciphertext": bad_cipher, "associated_data": aad, "nonce": nonce_gcm}}, ensure_ascii=False)
        bad_sig = rsa_sign_b64(wechat_priv, f"{ts}\n{wx_nonce_hdr}\n{bad_body}\n")
        st, _, raw = call_raw("/api/v1/pay/wechat/notify", "POST", bad_body.encode(),
                              headers={"Content-Type": "application/json", "Wechatpay-Timestamp": ts, "Wechatpay-Nonce": wx_nonce_hdr,
                                       "Wechatpay-Signature": bad_sig, "Wechatpay-Serial": "PHASE188SERIAL"})
        j = json.loads(raw.decode() or "{}")
        check("微信回调解密失败被拒绝且不改订单状态", j.get("code") == "FAIL" and order_status(wx_bad) == "待支付", (j, order_status(wx_bad)))

    finally:
        print("== 清理测试数据并恢复默认后端环境 ==")
        try:
            if second_proc is not None:
                second_proc.terminate()
                try:
                    second_proc.wait(timeout=5)
                except Exception:
                    second_proc.kill()
            if second_log_file is not None:
                second_log_file.close()
        except Exception:
            pass
        for proc in (modbus_proc, opcua_proc):
            try:
                if proc is not None:
                    proc.terminate()
                    proc.wait(timeout=5)
            except Exception:
                try:
                    proc.kill()
                except Exception:
                    pass
        for srv in (embed_srv, wechat_srv):
            try:
                if srv is not None:
                    srv.shutdown()
                    srv.server_close()
            except Exception:
                pass
        for doc in (doc32, doc1536):
            psql(f"DELETE FROM ext_ai_chunk WHERE tenant_id='{TENANT}' AND doc_id={doc}")
        for no in created_order_numbers:
            psql(f"DELETE FROM pay_order WHERE order_number='{no}'")
        if dev_id:
            for table in ("iot_opcua_point", "iot_opcua_device", "iot_modbus_point", "iot_modbus_device",
                          "iot_telemetry_latest", "iot_telemetry_sample", "iot_device_data", "iot_device_activity",
                          "iot_ingress_receipt"):
                try:
                    psql(f"DELETE FROM {table} WHERE tenant_id='{TENANT}' AND device_id={dev_id}")
                except Exception:
                    pass
            psql(f"DELETE FROM iot_device WHERE tenant_id='{TENANT}' AND device_id={dev_id}")
        if prod_id:
            psql(f"DELETE FROM iot_product WHERE tenant_id='{TENANT}' AND product_id={prod_id}")
        if restarted:
            restored = restart_backend(None)
            print("  baseline restart:", "OK" if restored else "FAILED")

    print(f"\nPHASE188 TOTAL: {P} passed, {F} failed" + (f", {len(SKIPPED)} skipped" if SKIPPED else ""))
    raise SystemExit(0 if F == 0 else 1)


if __name__ == "__main__":
    main()