# hede-ERP

`hede-ERP` 是对 Gitee 开源项目 [NexusERP/nexus-erp](https://gitee.com/NexusERP/nexus-erp) 的 **Rust + PostgreSQL 迁移 / 复刻 POC**。本仓库用于对外审计：包含已完成的后端代码、全库表结构转换脚本、登录页重建 POC、对比材料与 REA 取证摘要。

> **状态声明：这不是全量复刻完成版，也不是能工作的完整 ERP。** 目前完成的是全库 639 张表的 PostgreSQL 结构、物料/销售订单两条真实业务链路、登录认证与工作台占位页、对接层。636 张表只有结构、没有业务逻辑；原项目 3,062 个接口中仅实现约 37 个（约 1.2%），679 个 Vue 页面中仅手写 2 个静态页，1,344 条菜单中仅 4 条；财务、仓储、采购、生产、排程、MES、IoT、工作流、报表均未迁移。**完整差距核对见 [docs/GAP-ANALYSIS.md](docs/GAP-ANALYSIS.md)**，POC 对比见 [docs/COMPARISON.md](docs/COMPARISON.md)。

## 仓库结构

```
hede-ERP/
├── backend/                     # Rust workspace（Axum + sqlx + PostgreSQL）
│   ├── crates/common            # 统一响应、错误、分页
│   ├── crates/domain            # 领域模型、销售金额计算（移植自 Java SoCommercialAmounts）
│   ├── crates/infra             # PostgreSQL 仓库、迁移、对接数据访问
│   ├── crates/api               # /api/v1/erp、/api/v1/integration、/erp 兼容层、OpenAPI
│   ├── apps/server              # 服务入口、Webhook worker、MQTT worker
│   ├── migrations/              # 001~005：骨架、真实业务表、全库 636 表、对接表、认证演示种子
│   └── tools/mysql_to_pg.py     # MySQL DDL -> PostgreSQL DDL 转换脚本
├── poc/
│   ├── login-app/               # hede-ERP 登录页 + 工作台静态重建（HTML/CSS/JS，已接 Rust 认证接口）
│   ├── original-capture/        # Craft Anything 对原 Vue 登录页的抓取证据（截图/设计令牌）
│   ├── rebuilt-screenshot-1440/768/390.png
│   ├── e2e-login-success.png    # 端到端登录成功截图
│   ├── e2e-workspace*.png       # 工作台 / 物料列表 / 390 响应式截图
│   └── rea-source-summary.json  # REA import-reference-source 取证摘要
├── docs/COMPARISON.md           # 登录页 POC 对比与复刻验收报告（含认证接口对照、P0/P1/P2 清单）
├── docs/GAP-ANALYSIS.md         # 原版 vs hede-ERP 全模块差距核对（接口/页面/表/菜单数量对照）
├── LICENSE / NOTICE             # 原项目 MIT 许可与声明
└── README.md
```

## 已实现（可审计）

### 1. 全库表结构

- 原 SQL 去重后共 **639 张表**；3 张（`bd_material`、`so_sales_order_header`、`so_sales_order_line`）手写迁移并带真实逻辑，其余 **636 张**由 `tools/mysql_to_pg.py` 自动转换到 `migrations/003_full_schema.sql`。
- 在独立 PostgreSQL 16 库验证：636 张表 + 2115 个索引，建表 0 报错；主库迁移 001~004 全部 `success=t`。
- 转换限制：66 个外键未迁移；15 个生成列表达式退化为普通列；`ON UPDATE CURRENT_TIMESTAMP` 未迁移；1 个全文索引跳过；原库 INSERT 业务数据未导入。

### 2. 真实业务链路（物料 + 销售订单）

- 物料：分页/详情/新增/修改/软删除；编码自动生成、唯一约束、`tracking_version` 乐观锁。
- 销售订单：草稿创建、行明细差量更新、服务端金额重算、确认/取消/关闭状态守卫、行删除下游守卫。
- 金额计算：`crates/domain/src/amounts.rs` 移植原 Java `SoCommercialAmounts`，使用 `rust_decimal` 复现 HALF_UP；原 Java 两条单测已移植并通过（`cargo test` 2 passed）。
- 未移植：信用额度冻结、库存预留、发货履行、审批流、订单删除；确认时只写 `CHECKED_OK` 状态字段。

### 3. 对接层

| 能力 | 接口 |
| --- | --- |
| 登录认证 | `GET /auth/tenant/list`、`GET /auth/code`、`POST /auth/login`、`POST /auth/logout`、`GET /system/user/getInfo`、`GET /getRouters`（RuoYi 风格，JWT HS256，演示账号 `admin/admin123`） |
| OpenAPI | `GET /openapi.json`（23 条路径） |
| 原 Vue 兼容 | `/erp/bd/material/*`、`/erp/so/orderheader/*`（RuoYi `code/msg/rows/total` 风格） |
| Webhook | `GET/POST /api/v1/integration/webhooks`、`GET /webhooks/deliveries`（后台 worker 每 3 秒投递） |
| IoT HTTP | `GET/POST /api/v1/integration/iot/telemetry` |
| MQTT | `GET /api/v1/integration/iot/bridge`；后台 `rumqttc` 订阅，默认 `hede/iot/#` |
| 知识库 | `GET/POST /api/v1/integration/ai/knowledge/documents`、`GET /ai/knowledge/search` |
| AI 对话 | `POST /api/v1/integration/ai/chat`（OpenAI 兼容，注入知识库上下文；未配置 LLM 时返回 503） |
| MCP | `GET/POST /api/v1/integration/mcp/tools`、`POST /mcp/rpc`（`initialize` / `tools/list` / `tools/call`） |
| API Key | 可选：设置 `HEDE_API_KEY` 后 `/api/v1/integration/*` 需 `x-api-key`；为空时不鉴权（仅本地开发） |

对接层已实测：MQTT 发布到 `tcp://127.0.0.1:18883` 后入库；Webhook 两事件 `DELIVERED`；MCP `tools/call` 回调内部接口；API Key 401/200；AI 对话用本地 mock OpenAI 服务验证知识库上下文注入。

### 4. 登录页 POC（hede-ERP 品牌）

- `poc/login-app/` 为无依赖静态页：登录页（`index.html` 8,152B + `styles.css` 11,946B + `app.js` 11,610B，合并 gzip 8,738B）支持 1440/768/390 三档响应式、Canvas 网络背景、租户/用户名/密码/验证码/记住我、验证码刷新、密码显隐。
- 已接入 Rust 认证接口：页面加载拉取 `/auth/tenant/list` 与 `/auth/code`（后端生成 GIF 图形验证码），提交调用 `/auth/login`，成功存 token 并拉取 `/system/user/getInfo`；“记住我”只保存租户与用户名，不存密码。
- 登录成功自动跳转 `workspace.html` 工作台：按 `GET /getRouters` 渲染侧栏菜单（工作台 / 物料管理 / 销售订单 / 系统管理），展示真实物料与销售订单只读列表，支持退出登录；未登录访问工作台会被拦回登录页。
- 品牌图形为自绘六边形 **H 标**（临时 Logo），品牌名 `hede-ERP`。
- 过程、三档对比、接口对照表与 P0/P1/P2 验收清单见 [docs/COMPARISON.md](docs/COMPARISON.md)。

## 运行方式

### 后端

```bash
cd backend
cp .env.example .env
# 本地 PostgreSQL 需有库 nexus_rust_skeleton、角色 nexus / nexus_dev（默认开发配置）
cargo run -p hede-server
# 健康检查
curl http://127.0.0.1:8080/health
```

迁移在启动时自动执行；LLM 相关环境变量在 `.env` 中配置。

### 登录页 POC

```bash
# 先启动后端（见上），再启动登录页静态服务
cd poc/login-app
node build.mjs
python3 -m http.server 8099 --dir dist
# 打开 http://127.0.0.1:8099/
# 登录页默认请求 http://127.0.0.1:8080，可用 window.HEDE_API_BASE 覆盖
# 演示账号：租户 000000 / admin / admin123（来自 migrations/005_seed_auth_demo.sql）
```

> 仅自动化测试时可在后端设置 `HEDE_CAPTCHA_DEBUG=true` 让 `/auth/code` 返回 `debugCode`，生产必须关闭。

## 已知缺口（请审计重点看）

1. **不是全量业务复刻**：636 张表只有结构；MES / IoT / AI / Flow / 报表 / Station / IM / 支付等模块业务逻辑未迁移。
2. **数据未迁移**：原库 INSERT 业务数据未导入；仅结构与少量演示数据。
3. **前端未全量迁移**：原 Vue 1456 个 TS/Vue 文件未复制；仅对已实现的物料/订单接口做了 `/erp/*` 兼容。
4. **安全未收口**：登录认证已实现兼容接口（JWT HS256 + 内存验证码 + bcrypt 校验），但仍是 POC 级：无 RBAC 权限校验与租户数据隔离、验证码未存 Redis、演示账号 `admin/admin123` 未替换、无登录失败锁定；API Key 默认为空即不鉴权；CORS 为 permissive；Webhook 目标地址未做 SSRF 白名单；MCP `tools/call` 可回调已注册 endpoint，生产需管理员权限与白名单。
5. **外部依赖未等价**：Flowable、LangChain4j、RocketMQ、MinIO、JimuReport、内置 MQTT Broker 均未迁移；当前对接层是简化替代。
6. **许可与归属**：原项目 MIT；本仓库保留原 `LICENSE` / `NOTICE`；`hede-ERP` 为复刻 POC 名称，与原作者无关。
