# hede_ERP 生产级依赖栈部署说明（Day 188）

本目录提供 `docker compose` 编排文件，用于启动 hede_ERP 的四个生产级外部依赖：

| 服务 | 镜像 | 默认端口 | hede_ERP 接入配置 |
|---|---|---|---|
| PostgreSQL 16 + pgvector | `pgvector/pgvector:pg16` | 5432 | `DATABASE_URL` |
| Redis 7 | `redis:7-alpine`（AOF 持久化 + 密码） | 6379 | `HEDE_ERP_REDIS_URL` |
| MinIO | `minio/minio:latest` | 9000 API / 9001 Console | `HEDE_ERP_OSS_STORAGE=minio`、`HEDE_ERP_MINIO_*` |
| Mosquitto 2 | `eclipse-mosquitto:2`（密码认证 + 持久会话） | 1883 | `MQTT_ENABLED=true`、`MQTT_BROKER_URL` 等 |

## 1. 准备环境变量

```bash
cp .env.example .env
# 修改 .env 中的数据库密码、Redis 密码、MinIO 密钥、JWT 密钥与支付密钥
```

## 2. 生成 Mosquitto 密码文件

`deploy/mosquitto/mosquitto.conf` 默认 `allow_anonymous false`，启动前必须先生成 `deploy/mosquitto/passwd`：

```bash
docker run --rm --entrypoint mosquitto_passwd \
  -v "$PWD/deploy/mosquitto:/out" eclipse-mosquitto:2 \
  -b -c /out/passwd bridge bridgepass
```

如需增加更多 MQTT 账号，可重复执行（去掉 `-c` 以免覆盖已有账号）：

```bash
docker run --rm --entrypoint mosquitto_passwd \
  -v "$PWD/deploy/mosquitto:/out" eclipse-mosquitto:2 \
  -b /out/passwd another_user another_password
```

## 3. 启动依赖服务

```bash
docker compose -f deploy/docker-compose.yml --env-file .env up -d
docker compose -f deploy/docker-compose.yml ps
```

说明：
- PostgreSQL 使用 `pgvector/pgvector:pg16` 镜像，自带 `vector` 扩展；后端迁移 `089_day188_pgvector.sql` 会自动尝试启用扩展，若数据库用户不是超级用户，需要先用超级用户执行一次 `CREATE EXTENSION IF NOT EXISTS vector;`。
- MinIO 客户端会在首次上传时自动创建 `HEDE_ERP_MINIO_BUCKET` 指定的桶。
- Mosquitto 配置了 `persistence true` 与后端 `MQTT_CLEAN_SESSION=false`，满足持久会话；生产多节点可替换为 EMQX 集群，只需改 `MQTT_BROKER_URL`/账号密码。

## 4. 启动 hede_ERP 后端

```bash
cd backend
set -a
source ../.env
set +a
cargo build -p hede_ERP_server
./target/debug/hede_ERP_server
```

后端启动时自动执行 `backend/migrations/001`～`091` 迁移。健康检查：

```bash
curl -s http://127.0.0.1:8082/health
```

## 5. 生产环境注意事项

- 设置 `HEDE_ERP_ENV=production` 后，启动会强制校验：至少 32 位随机 `HEDE_ERP_JWT_SECRET`、非通配 `HEDE_ERP_CORS_ORIGINS` 白名单、`HEDE_ERP_REDIS_URL`、`HEDE_ERP_DISABLE_DEMO_ACCOUNTS=true`，并禁止 `HEDE_ERP_CAPTCHA_DEBUG=true` 与 `HEDE_ERP_WEBHOOK_ALLOW_PRIVATE=true`。
- 支付宝/微信支付需填入真实商户 APP_ID、商户号、证书序列号、商户私钥、平台公钥与 APIv3 密钥；本地 `phase188_test.py` 仅使用自签密钥和 mock 网关验证签名/解密链路，不代表真实商户交易验证。
- OPC-UA 客户端当前支持 `SecurityPolicy=None` + `SecurityMode=None`（匿名或用户名密码），覆盖内网采集/网关场景；生产加密端点（Basic256Sha256 等）需后续扩展证书配置。
- `backend/tools/phase188_test.py` 为本机联调脚本，默认使用本机已有的 `nexus-redis-local`、`hede-erp-s3`、`hede-erp-mqtt` 容器与端口（6379/19000/18884），缺失时会跳过对应可选项；使用本 compose 部署后可调整脚本中的容器名/端口或自行用对应环境变量启动后端验证。

## 6. 一键回归（本机开发环境）

```bash
python3 backend/tools/phase188_test.py
python3 backend/tools/run_all_phase_tests.py --to 188
```