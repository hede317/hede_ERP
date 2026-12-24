# AGENTS.md — hede_ERP 开发指南（给编码 Agent）

本仓库是 Gitee 开源项目 NexusERP（Java/Vue）的 **Rust + PostgreSQL 复刻工程**（国际版 POC）。原版源码在同级目录 `../nexus-erp` 只读对照，**不要修改它**。项目采用"按天推进"的节奏（最新到 Day 91），每天一个批次：改代码 → 新 phase 测试 → 更新文档 → 提交。

## 目录速览

- `backend/` — Rust workspace（Axum + sqlx + PostgreSQL）
  - `backend/apps/server/` — 入口 `main.rs`、后台 worker `workers.rs`
  - `backend/crates/api/src/erp/*.rs` — 各业务模块（`warehouse_day8.rs`、`sales_order.rs`、`bpmn.rs`、`report.rs` …）；`src/erp/mod.rs` 是路由集中注册处
  - `backend/crates/infra/src/repositories/` — 仓储层（`sales_order.rs` 等）
  - `backend/crates/common/src/i18n.rs` — 六语言静态词条（zh-CN/en-US/pt-BR/fr-FR/ur-PK/bn-BD）
  - `backend/migrations/NNN_name.sql` — 迁移，编译期嵌入（`sqlx::migrate!`），**新增从 `077_` 开始**；服务启动时自动执行未应用的迁移
  - `backend/tools/` — Python 回归脚本（`phase2_test.py` … `phase92_test.py`、`smoke_test.py`、`run_all_phase_tests.py`）
- `docs/` — `GAP-ANALYSIS.md`（顶部按天追加）、`COVERAGE-MATRIX.md`、`ROADMAP.md`
- `poc/login-app/` — 静态六语言前端（改完需同步 `dist/`，本次任务一般不需要动）

## 本机运行环境

- 后端已在 `127.0.0.1:8082` 运行（日志 `/tmp/hede_ERP/backend.log`，pid 文件 `/tmp/hede_ERP/backend.pid`）；前端在 `127.0.0.1:8100`（**不要动前端进程**）。
- 数据库：`postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP`；`psql` 在 `/opt/homebrew/bin/psql`（脚本已自动探测）。
- Redis：`redis://:ruoyi123@127.0.0.1:6379/0`。

## 常用命令（在仓库根目录执行）

```bash
# 1) 编译后端（新增迁移/改代码后必须重编）
cd backend && cargo build -p hede_ERP_server

# 2) 重启后端（让新代码/新迁移生效），等 /health 返回 200
kill "$(cat /tmp/hede_ERP/backend.pid 2>/dev/null)" 2>/dev/null || true; sleep 1
ps -p "$(cat /tmp/hede_ERP/backend.pid 2>/dev/null)" >/dev/null 2>&1 && kill -9 "$(cat /tmp/hede_ERP/backend.pid)" || true
lsof -nP -iTCP:8082 -sTCP:LISTEN >/dev/null 2>&1 && echo "8082 仍被占用，先处理" && exit 1
cd backend && \
  env -u LLM_MODEL -u LLM_API_KEY -u LLM_BASE_URL \
  DATABASE_URL='postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP' \
  BIND_ADDR='127.0.0.1:8082' \
  HEDE_ERP_CAPTCHA_DEBUG=true \
  HEDE_ERP_REDIS_URL='redis://:ruoyi123@127.0.0.1:6379/0' \
  HEDE_ERP_PAY_GATEWAY_SECRET='hede_ERP-pay-callback-dev-secret' \
  nohup ./target/debug/hede_ERP_server >> /tmp/hede_ERP/backend.log 2>&1 &
echo $! > /tmp/hede_ERP/backend.pid
for i in $(seq 1 40); do curl -sf http://127.0.0.1:8082/health >/dev/null && break; sleep 1; done
curl -s http://127.0.0.1:8082/health

# 3) 单元测试
cd backend && cargo test -p hede_ERP_api

# 4) 冒烟 + 单个 phase 回归（在仓库根目录）
python3 backend/tools/smoke_test.py http://127.0.0.1:8082
python3 backend/tools/phase92_test.py
python3 backend/tools/run_all_phase_tests.py --from 90 --to 93 --fail-fast
```

## 开发约定

- **测试脚本风格**：仿照 `backend/tools/phase92_test.py`（直连 psql 造夹具 + HTTP 调接口 + `check(name, cond, info)` 计数，末尾输出 `Day N phaseXX result: PASS n / FAIL m`，退出码失败非 0）。新脚本编号接着 `phase93_test.py`，并把 `run_all_phase_tests.py` 的默认 `--to` 改为 93。
- **用户可见错误文案**：用 `t(locale, "key")`；新 key 必须到 `backend/crates/common/src/i18n.rs` 补齐 **六语言**，没有现成 key 才新增。
- **权限/租户**：接口走 `Extension(auth): Extension<AuthContext>`，SQL 必须带 `tenant_id = $n`；写操作按钮权限由路由层 RBAC 校验。
- **金额/数量精度**：数量按 6 位小数（`util::parse_scaled / format_scaled`，单位微），金额 `Decimal`。
- **并发安全**：涉及扣减/预留的写操作用事务 + `SELECT ... FOR UPDATE` 或原子 `UPDATE ... WHERE ... RETURNING`，保证幂等。
- **文档同步（必做）**：
  - `README.md`：在最新 `## Day NN ...` 小节之前插入新的 `## Day NN ...` 小节；顶部"尚未完成"长段里对应描述更新。
  - `docs/GAP-ANALYSIS.md`：在文件最顶部（最新 Day 引用块之前）插入新 Day 的 `>` 引用块，写清条目与"仍待深化"。
- **新增迁移的编译坑**：`sqlx::migrate!` 在 `backend/crates/infra` 里编译期嵌入迁移文件。如果本次只改了 api crate（没动 infra 源码），新迁移不会进二进制，需先 `touch backend/crates/infra/src/database.rs` 再 `cargo build -p hede_ERP_server`，否则启动后 `_sqlx_migrations` 里看不到新版本。
- **不要执行 `git commit` / `git push` / `git reset` / `git checkout`**，改动留在工作区由人工审核提交。
- 不要改 `backend/target/`、不要动 `../nexus-erp`、不要 kill 前端或其它进程；只允许重启 8082 后端。
- 测试夹具用带时间戳的独立 ID/编号并在 `finally` 中清理，避免污染既有回归数据。