# hede_ERP

`hede_ERP` 是对 Gitee 开源项目 [NexusERP/nexus-erp](https://gitee.com/NexusERP/nexus-erp) 的 **Rust + PostgreSQL 复刻工程（国际版 POC）**，仓库地址：<https://github.com/hede317/hede_ERP>。

> **状态声明：这是国际版 POC，不是全量等价复刻，也不是可直接投产的完整 ERP。**
> 目前已完成：六语言国际化底座（zh-CN / en-US / pt-BR / fr-FR / ur-PK（RTL）/ bn-BD）、财务总账闭环（会计科目、记账凭证、收付款单、试算平衡、资产负债表、利润表）、元数据驱动的全库通用数据访问（646 张表）、原版 25 张业务表的真实数据迁移、六语言静态前端（登录页 + 工作台 + 财务页面 + 数据表浏览器，含 RTL）。
> 尚未完成：采购 / 库存单据 / 生产 / 排程 / MES / IoT 平台 / AI 平台 / 工作流 / 报表设计器 / IM / 支付等模块的业务逻辑与页面，以及 RBAC 权限校验与租户数据隔离。完整差距核对见 [docs/GAP-ANALYSIS.md](docs/GAP-ANALYSIS.md)。

## 命名规范（统一标识 `hede_ERP`）

复刻产物的全部自有标识统一以 **`hede_ERP`** 命名，避免与原版或历史命名混淆：

| 类别 | 标识 |
| --- | --- |
| 产品 / 品牌 / 文档标题 | `hede_ERP` |
| GitHub 仓库 | `hede317/hede_ERP`（旧名 `hede-ERP` 由 GitHub 自动重定向） |
| Rust workspace crates | `hede_ERP_common`、`hede_ERP_domain`、`hede_ERP_infra`、`hede_ERP_api`、`hede_ERP_server` |
| 可执行文件 | `hede_ERP_server`（`cargo run -p hede_ERP_server`，产物 `target/debug/hede_ERP_server`） |
| PostgreSQL 数据库 / 角色 | 库 `hede_ERP`、角色 `hede_ERP`（本地开发密码 `hede_ERP_dev`） |
| 环境变量前缀 | `HEDE_ERP_`：`HEDE_ERP_API_KEY`、`HEDE_ERP_JWT_SECRET`、`HEDE_ERP_CAPTCHA_DEBUG`、`HEDE_ERP_SELF_BASE_URL`、`HEDE_ERP_MYSQL_CONTAINER` |
| 前端全局配置 / 命名空间 | `window.HEDE_ERP_API_BASE`、`window.hede_ERP.i18n`、`window.__hede_ERP_captchaDebug` |
| 前端存储键 | `hede_ERP_access_token`、`hede_ERP_tenantId`、`hede_ERP_username`、`hede_ERP_rememberMe`、`hede_ERP_locale` |
| 前端 npm 包 | `hede_ERP-login-app`（`poc/login-app/package.json`） |
| 默认端口 | 后端 `127.0.0.1:8082`（本机 8080 被原版 NexusERP 占用）、前端静态服务 `127.0.0.1:8100` |
| MQTT 主题 / 客户端 ID / Webhook 事件头 | `hede_ERP/iot/#`、`hede_ERP-bridge`、`X-Hede-ERP-Event` |
| 开发默认 JWT 密钥 / 登录 clientId | `hede_ERP-dev-secret-change-me`、`hede_ERP-poc` |

> 只有**上游归属与溯源**处保留原版名称：`LICENSE`、`NOTICE`、本 README 与原版仓库链接、`docs/COMPARISON.md` / `docs/GAP-ANALYSIS.md` 的“原版”对照、`migrations/003_full_schema.sql` 的 `-- source: ry-vue.sql` 溯源注释、`006` 种子注释中的“原版 ry-erp”、`poc/original-capture/` 与 `poc/rea-source-summary.json`（原版取证材料），以及数据迁移脚本默认连接的原版 MySQL 容器名 `nexus-mysql84-local`（可用 `HEDE_ERP_MYSQL_CONTAINER` 覆盖）。这些不是本仓库的自有标识。

## 仓库结构

```
hede_ERP/
├── backend/                          # Rust workspace（Axum + sqlx + PostgreSQL）
│   ├── crates/common                 # hede_ERP_common：统一响应、错误、分页、六语言静态目录 i18n.rs
│   ├── crates/domain                 # hede_ERP_domain：领域模型、销售金额计算（移植自原 Java SoCommercialAmounts）
│   ├── crates/infra                  # hede_ERP_infra：PostgreSQL 连接/迁移/仓库
│   ├── crates/api                    # hede_ERP_api：认证、财务、通用 CRUD、i18n、对接层、OpenAPI
│   │   ├── src/erp/finance.rs        # 财务闭环接口
│   │   ├── src/generic.rs            # 元数据 + 通用 CRUD + i18n 词条接口
│   │   └── src/locale.rs             # 请求语言解析（?lang > X-Locale > Accept-Language > zh）
│   ├── apps/server                   # hede_ERP_server：服务入口、Webhook worker、MQTT worker
│   ├── migrations/                   # 001~006：骨架、真实业务表、全库 636 表 DDL、对接表、认证种子、i18n+财务种子
│   └── tools/
│       ├── mysql_to_pg.py            # 原版 MySQL DDL -> PostgreSQL DDL 转换
│       ├── migrate_mysql_data.py     # 原版 MySQL 真实业务数据 -> hede_ERP PostgreSQL（25 张表，幂等）
│       └── smoke_test.py             # 后端六语言 + 财务 + 通用 CRUD 冒烟测试
├── poc/
│   ├── login-app/                    # 六语言静态前端（登录页 + 工作台 + 财务 + 数据表浏览器）
│   │   ├── index.html / app.js / styles.css
│   │   ├── i18n.js                   # 六语言词典 + window.hede_ERP.i18n
│   │   ├── workspace.html / workspace.js / workspace.css  # 外壳、动态菜单、基础页面、弹窗组件
│   │   ├── finance.js                # 科目 / 凭证 / 收付款单 / 三大报表
│   │   ├── tables.js                 # 数据表浏览器 + generic/<table> 页面
│   │   └── build.mjs                 # 复制到 dist/
│   ├── e2e_intl.py                   # 前端端到端验收脚本（Playwright + 无头 Chrome）
│   ├── intl-shots/                   # 六语言 / RTL / 移动端验收截图
│   ├── original-capture/             # 原版登录页取证（原版截图与设计令牌，历史证据）
│   ├── rebuilt-screenshot-*.png / e2e-*.png  # 首版登录页与工作台截图
│   └── rea-source-summary.json       # 原版源码 REA 取证摘要
├── docs/
│   ├── I18N.md                       # 国际化与命名说明
│   ├── GAP-ANALYSIS.md               # 原版 vs hede_ERP 差距核对
│   └── COMPARISON.md                 # 登录页 POC 对比与复刻验收报告
├── LICENSE / NOTICE                  # 原项目 MIT 许可与上游归属声明
└── README.md
```

## 国际版能力

### 1. 六语言 i18n 底座

- 支持语言：`zh-CN`、`en-US`、`pt-BR`、`fr-FR`、`ur-PK`（RTL）、`bn-BD`；接口 `/health` 与 `/api/v1/i18n/locales` 返回语言清单及 RTL 标记。
- 语言解析顺序：`?lang=`（`zh`/`en`/`pt`/`fr`/`ur`/`bn` 或完整 tag）> 请求头 `X-Locale` > `Accept-Language` > 默认 `zh`。
- 领域数据翻译存表 `sys_i18n_entry(namespace, entity_key, locale, text)`：`menu`（20 条菜单 × 6 语言）、`account`（32 个总账科目名称 × 6 语言）、`table`（24 张业务表）、`column`（28 个常用列）、`module`（21 个表前缀模块）、`status`（34 个状态/枚举：`voucher.DRAFT`、`order.CONFIRMED`、`accountType.ASSET`、`dir.DEBIT`、`direction.AR`、`receiptType.BANK`、`source.RECEIPT` 等），共 954 条词条。
- 静态接口文案（登录/校验/财务错误）在 `crates/common/src/i18n.rs` 中按六语言提供；认证、财务、通用 CRUD、`/getRouters` 全部按请求语言返回。
- 详见 [docs/I18N.md](docs/I18N.md)。

### 2. 财务闭环（总账）

| 能力 | 接口（前缀 `/api/v1/erp`） | 说明 |
| --- | --- | --- |
| 会计科目 | `GET/POST /fin/accounts`、`PUT/DELETE /fin/accounts/{id}` | 32 个种子科目（六语言名称），新增/改名同步写入 `sys_i18n_entry`；有分录或下级科目时拒绝删除；删除为物理删除以释放编码唯一约束 |
| 会计期间 | `GET /fin/periods?fiscalYear=` | 2026 年 12 个期间（OPEN/CLOSED） |
| 记账凭证 | `GET/POST /fin/vouchers`、`GET/PUT/DELETE /fin/vouchers/{id}` | 分页/搜索（凭证号、备注、来源单号）/状态筛选；草稿可改，过账后锁定；借贷必须平衡、金额按“分”整数校验 |
| 过账 / 反过账 | `POST /fin/vouchers/{id}/post`、`POST /fin/vouchers/{id}/unpost` | 过账更新 `gl_account_balance`（按期间重算）；反过账恢复为草稿 |
| 收付款单 | `GET/POST /fin/receipts` | 保存时自动生成并过账凭证：应收 `借 1001/1002 贷 1122`；应付 `借 2202 贷 1001/1002`；单号 `RC+日期+序号`，凭证号 `R-/P-日期-序号` |
| 试算平衡 | `GET /fin/trial-balance?fiscalYear=&periodNo=` | 期初/本期/期末借贷六列 + 合计 + 是否平衡 |
| 资产负债表 | `GET /fin/balance-sheet?fiscalYear=&periodNo=` | 资产 / 负债 / 所有者权益（含本期利润）/ 负债和所有者权益总计 + 平衡校验 |
| 利润表 | `GET /fin/income-statement?fiscalYear=&periodNo=` | 收入、费用、净利润 |

金额计算全部在 PostgreSQL `NUMERIC` 上完成，Rust 侧仅用“分”整数做构造校验；报表返回两位小数字符串。2026-11 期间真实数据下：试算平衡、资产总计 1,058.53 = 负债 166.03 + 所有者权益 892.50（含本期利润）、利润表净利润 892.50。

### 3. 元数据驱动通用 CRUD（覆盖 646 张表）

| 接口 | 说明 |
| --- | --- |
| `GET /api/v1/meta/tables` | 列出 `public` 下全部业务表（646 张业务表，已排除 `_sqlx_migrations`；= 636 自动转换 + 3 手写业务表 + `core_module` + 5 张 `int_*` 对接表 + `sys_i18n_entry`），含模块前缀、语言化表名与约计行数 |
| `GET /api/v1/meta/tables/{table}` | 单表元数据：可读列、语言化列名、类型、是否主键/可空/有默认/可写 |
| `GET /api/v1/generic/{table}` | 分页列表（`page`/`pageSize`/`keyword`/`orderBy`/`orderDir`），动态 SQL + `row_to_json` |
| `POST /api/v1/generic/{table}` | 新增记录；单列整型主键自动 `MAX+1` |
| `GET/PUT/DELETE /api/v1/generic/{table}/{id}` | 详情 / 修改 / 删除（表含 `del_flag` 时软删除） |
| `GET /api/v1/i18n/entries?namespace=&locale=`、`GET /api/v1/i18n/locales` | 词条与语言元数据 |

这是**数据访问层**，不包含各模块的业务规则（审批、库存扣减、成本核算等）；表名与列名均经 `information_schema` 校验后动态引用，值统一经参数绑定 + `CAST` 写入。

### 4. 原版真实数据迁移

`backend/tools/migrate_mysql_data.py` 通过本机 Docker 中的原版 MySQL（`nexus-mysql84-local`，库 `ry-erp`）导出 25 张业务表数据并以 `ON CONFLICT DO NOTHING` 幂等写入 `hede_ERP` 库：

| 表 | 行数 | 表 | 行数 |
| --- | --- | --- | --- |
| `bd_material_category` | 152 | `so_sales_order_header` | 49 |
| `bd_unit_of_measure` | 73 | `so_sales_order_line` | 52 |
| `bd_material` | 349 | `so_invoice` / `so_invoice_line` | 11 / 11 |
| `bd_client` | 9 | `wm_sales_issue` / `wm_sales_issue_line` | 23 / 25 |
| `bd_vendor` | 16 | `wm_material_stock` / `wm_material_stock_tx` | 364 / 607 |
| `wm_warehouse` | 10 | `pu_purchase_order` / `pu_purchase_order_line` | 43 / 47 |
| `wm_storage_location` | 182 | `prd_work_order` | 137 |
| `gl_voucher` / `gl_voucher_line` | 31 / 71 | `bd_bom` / `bd_bom_detail` | 152 / 1,486 |
| `gl_account_balance` | 18 | `fin_receipt` / `fin_settlement` | 7 / 17 |

### 5. 六语言前端（`poc/login-app/`，零依赖静态页面）

- **登录页**：品牌 `hede_ERP`，右上方语言下拉（六语言 native 名称）；租户/用户名/密码/图形验证码/记住我/密码显隐；全部静态文案与校验提示走 `window.hede_ERP.i18n`，请求带 `?lang=` 与 `X-Locale`；`ur` 时 `document.documentElement.dir="rtl"`。
- **工作台外壳**：`workspace.js` 负责登录态、`GET /getRouters` 动态分组菜单（5 组 / 16 个页面）、hash 路由、语言切换（切换后重新拉取本地化菜单与状态字典并重渲染当前页）、通用弹窗 / 确认框 / Toast、`window.hede_ERP.registerPage` 页面注册机制。
- **页面**：
  - 仪表盘（物料、销售订单、记账凭证、收付款单统计与快捷入口）、物料管理、销售订单、系统管理（系统信息）；
  - 财务中心：会计科目（增改删）、记账凭证（新增/编辑草稿、分录编辑、自动合计与借贷平衡提示、详情、过账、反过账、删除）、收付款单（新建时按方向选择客户/供应商并自动生成凭证、方向筛选）、试算平衡、资产负债表、利润表（期间切换）；
  - 系统工具 → 数据表浏览器：646 张表搜索与模块筛选 → 单表分页/搜索/新增/编辑/删除（按元数据生成表单，软删表对应软删除）；基础数据 / 销售管理下的通用菜单页（客户、供应商、仓库、销售出库、库存台账）复用同一页面。
- **RTL 与响应式**：`[dir="rtl"]` 下侧栏位于右侧、文字右对齐、逻辑属性（`border-inline-end`、`padding-inline`、`margin-inline-start`）自动翻转；390px 移动端无横向溢出。
- **大整数主键**：财务与通用表的主键为 19 位雪花 ID（超过 JS 安全整数），`workspace.js` 的 `api()` 在 `JSON.parse` 前把字符串外的长整数转为字符串，避免编辑/过账/删除时 ID 被舍入；凭证分录与收付款单以字符串回传 ID。
- **构建**：`node build.mjs` 把 9 个文件复制到 `dist/`。

验收截图见 `poc/intl-shots/`（zh / en / fr / ur RTL / 移动端）；自动化验收脚本见 `poc/e2e_intl.py`（87 项断言：六语言登录页与工作台、RTL、财务全生命周期、收付款单、三大报表、数据表浏览器 CRUD、移动端、控制台零报错）。

## 运行方式

### 1. PostgreSQL 准备（本地开发）

```sql
CREATE ROLE "hede_ERP" LOGIN PASSWORD 'hede_ERP_dev';
CREATE DATABASE "hede_ERP" OWNER "hede_ERP" ENCODING 'UTF8' TEMPLATE template0;
```

> PostgreSQL 未加引号标识符会折叠为小写，因此角色/库名需加双引号创建；连接串与 `psql -U hede_ERP -d hede_ERP` 直接写 `hede_ERP` 即可。

### 2. 后端

```bash
cd backend
cp .env.example .env        # 默认 DATABASE_URL=postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP，BIND_ADDR=127.0.0.1:8082
cargo run -p hede_ERP_server
# 迁移 001~006 在启动时自动执行
curl http://127.0.0.1:8082/health
# {"locales":["zh-CN","en-US","pt-BR","fr-FR","ur-PK","bn-BD"],"service":"hede_ERP","status":"ok"}
```

导入原版真实业务数据（可选，幂等；需要本机原版 MySQL 容器在运行）：

```bash
python3 tools/migrate_mysql_data.py
# done: 25 tables, failures=0
```

仅自动化测试时可在后端设置 `HEDE_ERP_CAPTCHA_DEBUG=true` 让 `/auth/code` 返回 `debugCode`，生产必须关闭。

### 3. 前端

```bash
cd poc/login-app
node build.mjs
python3 -m http.server 8100 --bind 127.0.0.1 --dir dist
# 打开 http://127.0.0.1:8100/
# 演示账号：租户 000000 / admin / admin123（migrations/005_seed_auth_demo.sql）
# 后端地址默认 http://127.0.0.1:8082，可用 window.HEDE_ERP_API_BASE 覆盖
```

### 4. 自动化验收

```bash
# 后端冒烟（50 项：六语言登录/菜单、科目、凭证生命周期、收付款自动凭证、三大报表、通用 CRUD、本地化错误）
python3 backend/tools/smoke_test.py http://127.0.0.1:8082

# 前端端到端（87 项，Playwright + 本机 Chrome；需后端 HEDE_ERP_CAPTCHA_DEBUG=true、前端静态服务已启动）
python3 poc/e2e_intl.py http://127.0.0.1:8100 poc/intl-shots

# Rust 单元测试（销售金额 HALF_UP 计算 2 项）
cd backend && cargo test
```

## 主要 API 速览

| 类别 | 接口 |
| --- | --- |
| 健康检查 / OpenAPI / 模块 | `GET /health`、`GET /openapi.json`、`GET /api/v1/modules` |
| 认证与菜单 | `GET /auth/tenant/list`、`GET /auth/code`、`POST /auth/login`、`POST /auth/logout`、`GET /system/user/getInfo`（别名 `/getInfo`）、`GET /getRouters` |
| 国际化 | `GET /api/v1/i18n/locales`、`GET /api/v1/i18n/entries` |
| 元数据 / 通用 CRUD | `GET /api/v1/meta/tables`、`GET /api/v1/meta/tables/{table}`、`GET/POST /api/v1/generic/{table}`、`GET/PUT/DELETE /api/v1/generic/{table}/{id}` |
| 财务 | `/api/v1/erp/fin/accounts`、`/periods`、`/vouchers`、`/vouchers/{id}/post`、`/vouchers/{id}/unpost`、`/receipts`、`/trial-balance`、`/balance-sheet`、`/income-statement` |
| 原 Vue 兼容层 | `/erp/bd/material/*`、`/erp/so/orderheader/*`（RuoYi `code/msg/rows/total` 风格） |
| 对接层 | `/api/v1/integration/webhooks`、`/webhooks/deliveries`、`/iot/telemetry`、`/iot/bridge`、`/ai/knowledge/*`、`/ai/chat`、`/mcp/tools`、`/mcp/rpc`（`HEDE_ERP_API_KEY` 非空时需 `x-api-key`） |

## 已知缺口

1. **不是全量业务复刻**：采购、库存单据（入库/出库/调拨/盘点）、生产、排程、MES、IoT 平台、AI 平台、工作流、报表设计器、IM、支付、成本、固定资产、关账等模块只有表结构与通用数据访问，没有业务规则与专用页面。
2. **权限与租户隔离未收口**：`/getRouters` 返回全部启用菜单不做角色裁剪；无 RBAC 鉴权、无租户数据隔离；`/api/v1/generic/*` 与财务接口不做角色校验。
3. **外部依赖为简化替代**：Flowable、LangChain4j、RocketMQ、MinIO、JimuReport、内置 MQTT Broker 均未迁移；验证码存单实例内存；JWT 登出仅清前端 token。
4. **演示账号与默认密钥**：`admin/admin123` 与 `hede_ERP-dev-secret-change-me` 仅用于本地演示，生产必须替换；生产必须关闭 `HEDE_ERP_CAPTCHA_DEBUG`。
5. **前端覆盖范围**：只覆盖已实现的登录、工作台、财务与数据表浏览器；原版 679 个 Vue 页面未逐一迁移（以六语言静态页面 + 元数据驱动浏览器替代）。
6. **许可与归属**：原项目 MIT；本仓库保留原 `LICENSE` / `NOTICE`；`hede_ERP` 为独立复刻工程名称，与原作者无关。
