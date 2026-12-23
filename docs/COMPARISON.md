# hede_ERP 登录页 POC 对比与复刻验收报告

> **文档范围**：本报告只覆盖两块内容，二者边界如下。
> - **A. 前端登录页 POC**（第 1–4 节）：原 Vue 登录页 → `poc/login-app/` 静态重建，含 1440 / 768 / 390 三档截图、设计令牌、体积与登录链路联调结果。
> - **B. 后端 / 全库迁移审计入口**（第 5–6 节）：登录认证接口对照表、后端代码审计入口与推荐阅读顺序。
>
> **系统整体完成度**：原版 3,062 个接口 / 679 个 Vue 页面 / 1,344 条菜单 vs 当前 3,057 个接口方法 / 113 个六语言静态路由页面 / 510 条动态菜单（六语言），完整差距见 [GAP-ANALYSIS.md](GAP-ANALYSIS.md)。登录页首版验收内容保留在第 1–7 节；国际版迭代（六语言、RTL、财务中心、数据表浏览器）见第 8 节。
>
> 工作台、销售订单、物料管理等后续模块**不在本文范围**。后续模块按“一模块一份验收报告”组织（如 `docs/COMPARISON-<module>.md`），本文只保留登录页与后端审计索引，避免多模块合并后口径混乱。

## 1. POC 做了什么

| 步骤 | 工具 | 结果 |
| --- | --- | --- |
| 启动原 Vue 前端 | `nexus-erp/plus-ui` + Vite | 本地 `http://127.0.0.1:5173` 可访问，登录页正常渲染 |
| 抓取原登录页证据 | Craft Anything 0.3.0 `rebuild` 的 Study 阶段 | 完成 1440 / 768 / 390 三档截图、`page.html`、`capture.json`、设计令牌、表单/标题/布局测量 |
| 尝试自动 Build | Craft Anything + Claude Code | 失败：`claude auth status` 为未登录 |
| 切换构建后端 | Craft Anything + OpenCode | OpenCode 可用，但默认免费模型 `agnes-2.5-flash` 每步约 1–1.5 分钟，25 分钟仍未产出 `app/` 文件，手动终止 |
| 干净重建 | 按 Craft Anything 抓取证据手写静态页 | 产出 `poc/login-app/`（HTML/CSS/JS，零外部依赖） |
| 后端认证兼容接口 | `backend/crates/api/src/auth.rs` | 补齐 `/auth/tenant/list`、`/auth/code`、`/auth/login`、`/auth/logout`、`/system/user/getInfo`，RuoYi 风格响应 |
| 登录页接入真实接口 | 无头 Chrome CDP 端到端 | 页面加载拉取租户与验证码，提交调用 `/auth/login`，成功跳转提示并拉取用户信息；记住我只存租户/用户名 |
| 登录后工作台 | `poc/login-app/workspace.*` + `GET /getRouters` | 登录成功自动跳转工作台；未登录访问工作台被拦回登录页；工作台按 `/getRouters` 菜单渲染，展示真实物料/销售订单列表与退出登录 |
| 截图对比 | 无头 Chrome CDP 截图 + 原抓取截图 | 三档断点布局测量与设计令牌对齐，详见第 3 节 |
| 源码取证 | REA 6.7.0 `import-reference-source` | 成功：12,587 条目 / 9,873 文件 / 4,565 关系 / 0 解析失败；仅作 `historical-reference` |

> 说明：Craft Anything 的 Study 证据被完整使用；Build 阶段因编码 Agent 登录/模型速度未完成，最终页面是**基于其抓取证据的干净重建**，不是 Craft Anything 自动生成。Craft Anything 的浏览器启动需要 `--no-sandbox`，本次通过包装脚本修复；REA `doctor` 不健康（缺 Hopper/Ghidra/IDA/jadx 等引擎），所以 REA 只用于源码清单取证，没有做二进制反编译。

## 2. 视觉对比（1440 / 768 / 390）

**1440×1012**

原 Vue 登录页（本地运行，后端未接，顶部有两条 404 错误提示）：

![原登录页 1440](../poc/original-capture/screenshot-1440.png)

hede_ERP 重建登录页（干净重建，已接 Rust 认证接口，H 标）：

![hede_ERP 重建登录页 1440](../poc/rebuilt-screenshot-1440.png)

**768×949**

| 原版 | hede_ERP 重建 |
| --- | --- |
| ![原登录页 768](../poc/original-capture/screenshot-768.png) | ![hede_ERP 重建登录页 768](../poc/rebuilt-screenshot-768.png) |

**390×949**

| 原版 | hede_ERP 重建 |
| --- | --- |
| ![原登录页 390](../poc/original-capture/screenshot-390.png) | ![hede_ERP 重建登录页 390](../poc/rebuilt-screenshot-390.png) |

**端到端登录成功态（1440）**

![hede_ERP 登录成功](../poc/e2e-login-success.png)

## 3. 量化对比

### 3.1 体积口径（修正原报告的不公平对比）

原报告把“Vue 运行时渲染后的 745KB DOM”与“纯静态 HTML 8KB”直接相减得出 `-98.9%`，口径不一致。现拆成三项分别列出：

| 体积口径 | 原版 | hede_ERP 重建 | 说明 |
| --- | --- | --- | --- |
| 首屏 HTML **源码**体积 | 5,642 B（`plus-ui/index.html`，Vite 模板） | 8,152 B（`poc/login-app/index.html`，含内联 SVG 图标，CSS/JS 外链） | 源码层重建反而略大，因为把图标内联进了 HTML |
| 首屏 **运行时 DOM** 序列化体积 | 744,967 B（Vue 运行时 + Element Plus 内联样式 + 动态节点） | 8,152 B（无运行时框架，DOM 即源码） | 同口径对比：-98.9%，这是“无框架静态页 vs Vue 应用”的真实差异，不代表业务代码量 |
| 首屏**总传输资源** | 开发态 250 个请求 / 9,568,169 B（约 9.57 MB，Vite 未压缩模块，**仅作上限参考**；生产构建本次未生成） | 登录页 3 个文件：31,708 B 原始 / **8,738 B gzip**（HTML 2,518 + CSS 2,943 + JS 3,605）；工作台 3 个文件：29,849 B 原始 / 8,661 B gzip；两页合计 61,557 B 原始 / **15,066 B gzip** | 原版生产包未构建，故生产级 gzip 对比列为 P2 待补；重建版零外部依赖、零字体文件 |

> 结论：可对外引用的数字只有“重建版登录页 gzip 8,738 B、登录 + 工作台合计 15,066 B、零外部依赖”和“运行时 DOM -98.9%（口径已注明）”。原版生产构建体积待补测后再做最终对比。

### 3.2 视觉与结构对齐

| 维度 | 原版 | hede_ERP 重建 | 结论 |
| --- | --- | --- | --- |
| 页面标题 | NexusERP多租户管理系统 | hede_ERP多租户管理系统 | 按新品牌改名 |
| 主标题 / 副标题 | NexusERP / 欢迎登录 | hede_ERP / 欢迎登录 | 一致（品牌改名） |
| 内容宽度 | 440px | 440px | 一致 |
| 主色 / 文字色 | `#409eff`、`#e8eef7`、`#8b98ad`、`#5b6678`、`#f56c6c` | 全部使用 | 一致 |
| 深色表面/标签色 | `#0f172a8c`、`#409eff1a`、`#22d3ee1a`、`#8b5cf61a`、`#34d3991a`、`#ffffff0a` | 全部使用（等值 rgba） | 一致 |
| 圆角 | 10 / 14 / 6 / 999px / 50% | 10 / 14 / 6 / 999px / 50% | 一致 |
| 字体栈 | MiSans / HarmonyOS Sans SC / PingFang SC / … | 同栈；原项目未内置字体文件，重建也不引入外部字体 | 一致 |
| 表单字段 | 租户、用户名、密码、验证码、记住我、登录按钮 | 6/6 全部实现 | 一致 |
| 标题层级 | h1 + h2 | h1 + h2 | 一致 |
| 品牌图形 | 62×62 六边形徽标（内含 N 字） | 62×62 六边形 H 标（hede_ERP 自绘） | 位置一致；图形已从原 N 标替换为 H 标 |
| 品牌名称 | NexusERP | hede_ERP | 已改名 |
| 关键纵向位置（1440，CSS px） | 标题 y=139、功能标签 y≈858、页脚 y≈975 | 标题 y=139、功能标签 y=855、页脚 y=967 | 误差 ≤8px |
| 登录接口请求 | 2 个 404（`/auth/tenant/list`、`/auth/code`） | 3 个 200（`/auth/tenant/list`、`/auth/code`、登录后 `/system/user/getInfo`） | 已接真实 Rust 认证接口 |
| 响应式断点 | 原项目 16 个媒体查询（420–1920） | 820 / 640 / 400 三档 | 仅覆盖登录页所需三档，见差异 |

### 3.3 768px / 390px 响应式检查

用无头 Chrome 在 768×949、390×949 视口下实测（`document.documentElement.scrollWidth` 与 `innerWidth` 对比，并读取关键元素包围盒）：

| 检查项 | 768×949 | 390×949 |
| --- | --- | --- |
| 横向溢出（scrollWidth > innerWidth） | 无（scrollWidth=768） | 无（scrollWidth=390） |
| 纵向滚动 | 950px ≈ 视口 949px（仅 1px） | 949px = 视口，无滚动 |
| 品牌标题 y / 卡片 y | 102 / 183（卡片 440×585） | 94 / 170（卡片 366×553） |
| 登录按钮 y | 607 | 570 |
| 功能标签 y / 页脚 y | 798 / 910 | 753 / 865 |
| 验证码图片 | 160×60 正常渲染 | 160×60 正常渲染 |
| 租户下拉 | 由 `/auth/tenant/list` 填充（`000000 · hede_ERP 演示租户`） | 同左 |
| 与原版差异（原版数值为截图估算） | 卡片顶约 188，基本一致；页脚原约 920，重建 910 | 重建版卡片比原版更紧凑（原卡片约 188 起、约 585 高；重建 170 起、553 高），页脚 865 vs 原约 918；无遮挡、无截断 |

结论：三档断点均**无横向滚动条、无元素遮挡、无文字截断**；390px 为紧凑版式，不是逐像素还原，差异已列入第 4 节。

### 3.4 登录后工作台（POC 新增，原版工作台未迁移）

原版登录后会进入 Vue 工作台（本次未迁移）；POC 新增一个轻量工作台占位页，用于验证“登录 → 进入系统 → 退出”的完整闭环：

| 验证项 | 实测结果 |
| --- | --- |
| 未登录访问 `workspace.html` | 被拦回 `index.html`（`location.pathname` 实测 `/index.html`） |
| 登录成功跳转 | 提交后自动进入 `workspace.html`，顶栏显示“系统管理员 / 租户 000000 · admin” |
| 菜单来源 | `GET /getRouters` 返回 4 项：工作台、物料管理、销售订单、系统管理（无 token 返回 `{code:401}`） |
| 工作台数据 | 物料总数 2、销售订单总数 2，来自 `/erp/bd/material/list`、`/erp/so/orderheader/list` 真实查询 |
| 物料列表 | 2 行：`MAT-000003` Webhook测试物料、`MAT-000001` 测试成品-改名（编码/名称/规格/状态/参考价/创建时间） |
| 销售订单列表 | 2 行：`SO-000002` 已取消 ¥50.00、`SO-000001` 已关闭 ¥1,995.30（单号/客户/状态/币种/金额/下单时间） |
| 系统管理 | POC 占位页，明确标注 RBAC/租户隔离未迁移 |
| 390px 响应式 | scrollWidth=390、无横向溢出，侧栏折叠为顶部导航 |
| 退出登录 | 调用 `/auth/logout`、清除 `sessionStorage` token 并回到 `index.html`（实测 token 长度 0） |

截图：`poc/e2e-workspace.png`（工作台 1440）、`poc/e2e-workspace-material.png`（物料列表）、`poc/e2e-workspace-390.png`（工作台 390）。

## 4. 保留的差异（有意或未完成）

1. **顶部 404 错误提示未复刻**：原 1440 截图中的 `系统接口404异常` 是本地未启动 Java 后端导致的临时错误；重建版按干净页面处理。现已接入 Rust 认证接口，正常不再出现该提示。
2. **验证码**：原页因接口 404 显示破图；重建版从 `/auth/code` 获取后端生成的 160×60 GIF 图形验证码（内存存储、5 分钟过期、校验后即失效），支持点击刷新。**注意**：`HEDE_ERP_CAPTCHA_DEBUG=true` 时接口会额外返回 `debugCode`，仅用于自动化测试，生产必须关闭。
3. **社交登录图标**：原页 5 个图标使用原项目图标库；重建版用简化 SVG 近似，未复制原素材。
4. **品牌图形**：原版为六边形 N 标（NexusERP 首字母）；重建版**已替换为六边形 H 标**（hede_ERP 自绘临时 Logo）。后续如设计正式品牌 Logo，只需替换 `index.html` 中 `.brand-mark` 的 SVG 路径与 `styles.css` 尺寸，不影响其它结构。
5. **响应式断点**：原项目有 420/480/600/640/767/768/879/992/1024/1199/1200/1280/1536/1920 等断点；重建版只做了 820/640/400 三档，覆盖 1440/768/390 三档验收宽度，但非逐像素一致。
6. **Canvas 网络背景**：重建版为自写节点连线动画，位置/亮度与原版接近但非逐像素一致；原抓取的 `noise-1440.png` 也表明该区域是动态噪声。
7. **工作台为 POC 占位**：原版 Vue 工作台（含真实菜单、权限、业务首页）未迁移；`workspace.html` 只做登录后落地页与物料/订单只读列表，菜单来自静态 `/getRouters`，样式按登录页深色令牌新写，不对应原版工作台像素。
8. **登录能力边界**：认证是 POC 级实现——验证码存单实例内存、无 Redis；JWT 为 HS256 无状态令牌，登出只清前端 token；无 RBAC 权限校验、无租户数据隔离、无刷新 token；演示账号 `admin / admin123` 来自原项目默认种子（`migrations/005_seed_auth_demo.sql`），生产必须替换。

## 5. 登录认证链路对照（原接口 ↔ Rust 后端）

原前端调用位置：`nexus-erp/plus-ui/src/api/login.ts`、`src/views/login.vue`；Rust 实现位置：`backend/crates/api/src/auth.rs`、`routes.rs`。

| 原前端接口 | 方法 | Rust 路由 | 当前状态 | 实测结果 |
| --- | --- | --- | --- | --- |
| `/auth/tenant/list` | GET | `GET /auth/tenant/list` | **已实现** | 200，查 `sys_tenant` 返回 `{tenantEnabled, voList:[{tenantId, companyName, domain}]}` |
| `/auth/code` | GET | `GET /auth/code` | **已实现** | 200，返回 `{captchaEnabled, uuid, img}`，`img` 为 160×60 GIF 的 base64；uuid 5 分钟有效、校验一次即删 |
| `/auth/login` | POST | `POST /auth/login` | **已实现** | 校验租户 + 验证码 + bcrypt 密码；成功返回 `{access_token, expire_in: 86400}`（HS256 JWT，密钥 `HEDE_ERP_JWT_SECRET`） |
| `/auth/logout` | POST | `POST /auth/logout` | **已实现** | 200 `退出成功`（无状态，仅前端清 token） |
| `/system/user/getInfo` | GET | `GET /system/user/getInfo`、`GET /getInfo` | **已实现** | 带 `Authorization: Bearer` 返回用户与角色；无 token 返回 `{code:401, msg:"未登录"}` |
| `/getRouters` | GET | `GET /getRouters` | **已实现（动态菜单，六语言）** | 需 Bearer token；查 `sys_menu` + `sys_i18n_entry` 返回 5 组 / 16 个页面（标题按 `?lang=`/`X-Locale` 本地化）；按角色裁剪尚未实现 |
| `/auth/register`、`/auth/social/*`、短信/邮箱登录 | POST/GET | — | **未实现** | 原登录页社交图标仅为展示，无后端链路 |
| 图形验证码开关/Redis 存储 | — | — | **未实现** | 当前验证码开关恒为 true，内存存储，仅单实例可用 |
| 菜单/权限/动态路由 | GET | — | **未实现** | 登录后未做权限裁剪，前端 POC 也未跳转工作台 |

错误路径实测（均为 HTTP 200 + RuoYi 风格 `code`）：

| 场景 | 返回 |
| --- | --- |
| 验证码错误 | `{"code":500,"msg":"验证码错误"}` |
| 密码错误 | `{"code":500,"msg":"密码错误"}` |
| 未带 token 访问 getInfo | `{"code":401,"msg":"未登录"}` |
| 登录成功 | `{"code":200,"msg":"操作成功","data":{"access_token":"…","expire_in":86400}}` |

登录页（`poc/login-app/app.js`）对接行为：

- 页面加载：`GET /auth/tenant/list` 动态填充租户下拉（失败时回退到静态默认项）；`GET /auth/code` 渲染验证码图片；点击验证码或刷新按钮重新获取。
- 表单提交：`POST /auth/login`，携带 `{tenantId, username, password, code, uuid}`；成功后将 token 存入 `sessionStorage`，提示“登录成功，欢迎你，<昵称>”，再请求 `/system/user/getInfo`；失败按后端 `msg` 提示。
- 记住我：勾选时只把 `tenantId`、`username`、`rememberMe` 写入 `localStorage`，**不存密码**；下次打开自动回填租户与用户名。

## 6. 审计建议入口（推荐阅读顺序）

| 顺序 | 入口 | 核心职责 | 对照原版模块 |
| --- | --- | --- | --- |
| 1 | `backend/crates/api/src/auth.rs` | 登录认证兼容接口：租户、验证码、登录、登出、用户信息 | `ruoyi-admin/.../AuthController.java`、`CaptchaController.java`、`PasswordAuthStrategy.java` |
| 2 | `backend/crates/api/src/routes.rs` | 路由挂载、`AppState`（连接池 + 验证码存储）、CORS | 原 Spring Security 路由与拦截配置（未迁移） |
| 3 | `backend/crates/api/src/legacy.rs` | 原 Vue 兼容层：物料、销售订单 CRUD 与状态流转，RuoYi 响应封装 | 原物料/销售订单 Controller |
| 4 | `backend/crates/domain/src/amounts.rs` | 销售金额计算移植，`rust_decimal` 复现 HALF_UP，重点关注精度与舍入 | 原 Java `SoCommercialAmounts` |
| 5 | `backend/crates/infra/src/repositories/material.rs`、`sales_order.rs` | 真实业务链路的 PostgreSQL 读写、乐观锁、行明细差量更新 | 原 MyBatis Mapper / Service |
| 6 | `backend/migrations/001~005`、`backend/tools/mysql_to_pg.py` | 骨架表、真实业务表、636 张全库 DDL、对接表、认证演示种子 | 原 `script/sql/ry-vue.sql` |
| 7 | `backend/crates/api/src/integration.rs`、`apps/server/src/workers.rs` | 对接层：Webhook、IoT、MQTT 桥、知识库、AI 对话、MCP、API Key | 原项目未等价迁移的集成能力（简化替代） |
| 8 | `poc/login-app/index.html`、`styles.css`、`app.js` | 登录页重建与真实接口对接 | `plus-ui/src/views/login.vue` |
| 9 | `poc/original-capture/README.md`、`capture.json` | 原页抓取证据：截图、设计令牌、断点、资源请求 | — |
| 10 | `poc/rea-source-summary.json` | REA 源码清单取证摘要（仅 `historical-reference`） | 原仓库源码清单 |

## 7. 后续补齐与验收清单

### P0（联调可用前必须完成）

- [ ] **验证码改为 Redis 存储并支持多实例**：当前 `CaptchaStore` 为进程内 `HashMap`，重启即失效、多副本不共享；需替换为 Redis，并加验证码开关配置。
- [ ] **关闭调试验证码钩子**：生产环境移除或强制禁用 `HEDE_ERP_CAPTCHA_DEBUG`，确保 `/auth/code` 永不返回 `debugCode`。
- [ ] **替换演示账号与 JWT 密钥**：删除/改密 `005_seed_auth_demo.sql` 的 `admin/admin123`；`HEDE_ERP_JWT_SECRET` 必须从密钥管理注入。
- [ ] **前端接口基址配置化**：`app.js` 目前默认 `http://127.0.0.1:8082`（可由 `window.HEDE_ERP_API_BASE` 覆盖），生产需与部署域名/反向代理一致，并收紧 CORS（当前 `CorsLayer::permissive()`）。
- [ ] **补全登录失败防护**：登录失败次数限制/锁定、验证码错误次数限制、密码错误统一提示策略（当前会区分“验证码错误”与“密码错误”）。

### P1（复刻完整度与验收对齐）

- [ ] **补齐 768px / 390px 原版逐元素量化对比**：当前原版 768/390 卡片/页脚数值为截图估算，需在原 Vue 页面用 DOM 测量脚本补齐精确坐标。
- [ ] **补充原版生产构建体积**：在 `plus-ui` 执行 `npm run build:prod`，统计首屏 JS/CSS gzip 体积，与重建版 8,705 B gzip 做生产级对比。
- [x] **登录后跳转与权限骨架**：已实现 `GET /getRouters` 静态菜单 + `workspace.html` 工作台占位页（真实物料/订单列表、退出登录、未登录拦截）；菜单改为按角色查 `sys_menu` 裁剪列入 P0。
- [ ] **替换社交图标为项目自有素材**：当前 5 个社交图标为简化 SVG 近似，需确认是否保留以及是否接入真实 OAuth。
- [ ] **替换临时 H 标为正式品牌 Logo**（如已设计）：仅需替换 `.brand-mark` SVG。

### P2（体验与工程化）

- [ ] **响应式断点补齐**：按原项目 640/768/1024 等关键断点逐档核对，输出断点差异表。
- [ ] **Canvas 背景动效对齐**：对比原版节点数量、连线密度、运动速度，必要时录屏比对。
- [ ] **接入真实登录的自动化回归**：把本次 CDP 端到端脚本（租户/验证码/登录/记住我/三档截图）固化为可重复执行的验收脚本，纳入 CI。
- [ ] **文档拆分**：后续模块（工作台、销售订单、物料等）各自新增 `docs/COMPARISON-<module>.md`，本文只保留登录页与后端总索引。

## 8. 国际版迭代（2026-12-17 晚）

首版 POC 之后，hede_ERP 按“国际版”目标完成了一轮迭代，本文档中“占位页 / 4 条静态菜单 / 默认 8080”等表述已被下述实现取代：

| 项目 | 国际版迭代后的状态 |
| --- | --- |
| 命名 | 全部自有标识统一为 `hede_ERP`（品牌、crate `hede_ERP_*`、二进制 `hede_ERP_server`、数据库/角色 `hede_ERP`、环境变量 `HEDE_ERP_*`、前端 `window.hede_ERP` / `hede_ERP_*` 存储键），详见 README“命名规范” |
| 语言 | 六语言：zh-CN / en-US / pt-BR / fr-FR / ur-PK（RTL）/ bn-BD；登录页与工作台右上角可切换；`?lang=` > `X-Locale` > `Accept-Language` > `zh`；后端 954 条 `sys_i18n_entry` 词条（菜单/科目/表/列/模块/状态）+ `crates/common/src/i18n.rs` 静态文案；前端 255 键 × 6 语言词典 |
| RTL | `ur` 时 `<html dir="rtl">`，侧栏位于右侧、文字右对齐，使用逻辑属性 + `[dir="rtl"]` 覆盖 |
| 菜单 | `/getRouters` 改为查 `sys_menu` + `sys_i18n_entry`，返回 5 组 / 16 页：工作台；基础数据（物料、客户、供应商、仓库）；销售管理（销售订单、销售出库、库存台账）；财务中心（会计科目、记账凭证、收款单、试算平衡、资产负债表、利润表）；系统工具（数据表浏览器、系统管理） |
| 财务闭环 | 后端 17 个接口方法 + 前端 6 个页面：科目 CRUD、凭证草稿/过账/反过账/删除/详情/搜索、收付款单自动生成并过账凭证、试算平衡/资产负债表/利润表（按期间）；金额以“分”整数校验、PostgreSQL `NUMERIC` 计算 |
| 通用数据访问 | 元数据接口 `/api/v1/meta/tables`、`/meta/tables/{table}` 与通用 CRUD `/api/v1/generic/{table}[/{id}]` 覆盖 646 张业务表；数据表浏览器支持搜索、模块筛选、分页、按元数据生成表单的新增/编辑与删除（`del_flag` 表软删除） |
| 真实数据 | `backend/tools/migrate_mysql_data.py` 从原版 MySQL 迁移 25 张业务表真实数据（物料 349、销售订单 49/52、凭证 31/71、收款单 7、库存流水 607 等），幂等可重跑 |
| 前端默认地址 | 后端 `127.0.0.1:8082`（避开本机原版 8080），前端静态服务 `127.0.0.1:8100`；`window.HEDE_ERP_API_BASE` 可覆盖 |
| 大整数主键 | `workspace.js` 的 `api()` 保留长整数精度（雪花 ID 以字符串往返），修复编辑/过账/删除时 19 位 ID 被舍入的问题 |
| 验收 | 后端冒烟 `smoke_test.py` 50/50；前端端到端 `poc/e2e_intl.py` 87/87（六语言登录/工作台、RTL、财务全生命周期、收付款单、三大报表、数据表浏览器 CRUD、390px 移动端、控制台与网络零报错）；`cargo test` 2 passed；截图归档 `poc/intl-shots/` |
| 仍未完成 | 采购/库存单据/生产/排程/MES/IoT/AI/工作流/报表设计器/IM/支付等业务逻辑与页面；RBAC 与租户隔离；原 679 个 Vue 页面未逐一迁移 —— 详见 [GAP-ANALYSIS.md](GAP-ANALYSIS.md) |

## 9. Phase 2 迭代（2026-12-17 深夜）

在国际版迭代之后，hede_ERP 继续补齐了系统管理与核心业务闭环：

| 项目 | Phase 2 后的状态 |
| --- | --- |
| 系统管理与 RBAC | 新增角色 `admin`（全部菜单）、`buyer`（采购专员）、`keeper`（仓管员）、`finance`（财务专员）与演示账号 `buyer`/`keeper`/`finance`（密码 `admin123`）；`/getInfo` 返回真实角色、角色名与权限集合；`/getRouters` 按角色授权菜单裁剪并自动补父目录；`/api/v1/system/users|roles|menus` 仅 admin 可访问（其余角色 403 本地化提示）；前端新增用户管理、角色管理（菜单权限树）、菜单管理页面 |
| 采购订单 | `/api/v1/erp/pu/orders`：分页/详情/草稿增改删/确认/取消/关闭/收货入库；单号 `CGDD+日期+序号`；收货按行登记并增加 `wm_material_stock`、写入 `RECEIVE_IN` 库存流水；前端采购订单页（明细行编辑、自动金额、收货弹窗、详情） |
| 仓储与库存 | `/api/v1/erp/wm/stock`（库存台账：库存/预留/可用）、`/wm/stock-tx`（库存流水 25 种业务类型）、`/wm/sales-issues`（销售出库：草稿增改删、确认出库校验可用库存并扣减、写 `SALES_OUT` 流水、完成、取消）；前端销售出库、库存台账、库存流水页 |
| 生产工单 | `/api/v1/erp/prd/work-orders`：分页/详情（含 BOM 明细）/草稿增改删/下达/开工/完工（登记完工与报废数量并校验 ≤ 计划数量）/关闭/取消；单号 `SCGD+日期+序号`；前端生产工单页（含完工弹窗、BOM 明细详情），物料清单/销售发票/库存流水为菜单页 |
| 菜单与词条 | 迁移 007：菜单 20 → 30 条（6 目录 + 24 页面，7 组），`sys_i18n_entry` 954 → 1,368 条（新增采购/仓储/生产/系统管理表名、列名、状态与菜单六语言词条）；前端词典 255 → 423 键 × 6 语言 |
| 验收 | 后端：`smoke_test.py` 50/50、`phase2_test.py` 84/84、`cargo test` 2 passed；前端：`e2e_intl.py` 87/87、`e2e_phase2.py` 42/42（采购全流程、收货、出库扣减库存、工单全流程、用户/角色/菜单 CRUD、英文与乌尔都语 RTL、采购员 RBAC 菜单裁剪、390px 无横向溢出、控制台零报错）；截图归档 `poc/intl-shots/`（46 张） |
| 仍未完成 | 排程、MES、IoT/AI 平台、工作流、报表设计器、IM、支付、成本、固定资产、关账等模块；业务/数据接口尚未统一强制 token 与细粒度 RBAC；租户数据隔离；原 679 个 Vue 页面未逐一迁移 —— 详见 [GAP-ANALYSIS.md](GAP-ANALYSIS.md) |

## 10. Wave 0 迭代（2026-12-18）：安全权限收口与多语言特色

| 项目 | Wave 0 后的状态 |
| --- | --- |
| 全局鉴权 | 新增 `rbac.rs` 中间件：除 `/health`、`/openapi.json`、`/auth/*`、`i18n` 公共词条/语言清单外，`/api/v1/*` 与 `/erp/*` 全部强制 JWT；401/403 提示按请求语言本地化 |
| 模块级 RBAC | 按路径映射权限前缀（fin/pu/prd/erp:issue/erp:stock/erp:material/erp:client/erp:vendor/erp:warehouse/erp:so/erp:invoice/prd:bom/system/translation）；通用 CRUD 按目标表映射；未登记表仅 admin |
| 按钮级权限 | 迁移 008 新增 39 个按钮权限点 + 翻译工作台（406）/日志审计（407）菜单 + 多语言管理员角色 `translator` 与演示账号；`getInfo.permissions` 返回权限集合；前端 `hede_ERP.can()` 控制采购订单/销售出库/生产工单的按钮显隐（只读角色仅见「详情」） |
| 翻译工作台（多语言特色） | `GET /api/v1/system/i18n/coverage`、`GET/PUT/DELETE /api/v1/system/i18n/entries`：六语言覆盖率与缺失检测、按命名空间分页矩阵、单元格在线编辑、新增/删除译文；页面 `system/translations` |
| 用户语言偏好（多语言特色） | `sys_user.lang` + `PUT /api/v1/system/profile/language`；切换语言自动保存，重新登录自动恢复（登录页与工作台均生效，含乌尔都语 RTL） |
| 日志审计 | 所有写操作自动写入 `sys_oper_log`；登录成功/失败写入 `sys_logininfor`；`GET /api/v1/system/oper-logs`、`/login-logs` 与前端「日志审计」页（admin） |
| 验收 | 后端：`smoke_test.py` 50/50、`phase2_test.py` 84/84、`phase3_test.py` 68/68；前端：`e2e_intl.py` 87/87、`e2e_phase2.py` 42/42、`e2e_phase3.py` 27/27；截图归档 `poc/intl-shots/` |
| 尚未完成 | 按钮权限的后端强制校验、字段级/数据级权限与租户数据隔离、登录失败限流/验证码 Redis、字典/参数/部门/岗位/公告/OSS 专用页面；业务模块深化与外围模块（见 ROADMAP Wave 1~4） |

## 11. Wave 0 收尾（2026-12-18 续）：按钮权限后端强制、登录锁定、字典与参数管理

| 项目 | 状态 |
| --- | --- |
| 按钮权限后端强制 | `rbac.rs::write_perm`：采购/出库/工单/凭证/收付款单/科目/字典/参数的写操作按 `add/edit/delete/confirm/cancel/close/receive/complete/release/start/post/unpost` 等按钮权限点校验（仅对写方法生效，读操作仍走模块/列表权限）；只读角色写操作 403 本地化 |
| 登录失败锁定 | `auth.rs::LoginGuard`：同租户+用户名 10 分钟窗口内 5 次失败后锁定 5 分钟，返回六语言 `auth.too_many_attempts`；登录成功清零；其他账号不受影响 |
| 字典管理 | `/api/v1/system/dicts/types`、`/dicts/data` 增删改查 + 任意登录用户 `GET /api/v1/dict/{dictType}`；重命名类型级联字典数据、有数据禁止删除；页面 `system/dicts`；种子 3 组类型 6 条数据；读 `system:dict:` 前缀、写按钮权限点 |
| 参数管理 | `/api/v1/system/configs` 增删改查、键唯一校验；页面 `system/configs`；种子 3 条参数；读 `system:config:` 前缀、写按钮权限点 |
| 词条与词典 | 迁移 009 新增菜单/表/列六语言词条 108 条（总计 1,722 条，287 键 × 6）；前端 `DICT5` 46 键（总计 502 键 × 6 语言） |
| 验收 | 后端 `phase4_test.py` 53/53；前端 `e2e_phase4.py` 18/18；连同前序套件全部通过（共 429 项）；截图归档 `poc/intl-shots/`（含 zh_dicts、zh_configs、zh_dict_modal、dict_viewer_readonly 等） |
| Wave 0 剩余 | 部门/岗位/公告/OSS 专用页面；字段级/数据级权限与租户隔离；验证码 Redis 化；CORS/Webhook SSRF/MCP 收紧；关闭调试开关与替换演示密钥。下一步 Wave 1 业务模块完整版（见 ROADMAP） |

## 12. Wave 1-1 采购完整版（一）：采购申请（2026-12-18 续）

| 项目 | 状态 |
| --- | --- |
| 接口 | `GET/POST /api/v1/erp/pu/requisitions`、`GET/PUT/DELETE /requisitions/{req_id}`、`POST /{id}/submit`、`/{id}/approve`、`/{id}/reject`、`/{id}/cancel`、`/{id}/convert`（10 个方法，合计 135） |
| 状态机 | `DRAFT → SUBMITTED → APPROVED / REJECTED`，`DRAFT/SUBMITTED/APPROVED → CANCELLED`，`REJECTED` 重新保存回 `DRAFT`；`APPROVED` 转订单后 `CONVERTED` 并回写订单；仅 `DRAFT` 可修改/删除 |
| 审批 | 逐行批准数量 `0 ~ 申请数量`、至少一行 `> 0`；非法数量返回六语言本地化错误；提单/审批/驳回/取消/转单均有对应按钮权限点 |
| 转订单联动 | 按批准数量大于 0 的行生成采购订单草稿（复用 `purchase::create_order_in_conn`），单价取物料参考价，备注附来源申请单号；返回新订单详情 |
| 权限 | `pu:requisition:add/edit/delete/submit/approve/convert/cancel`（7 个按钮权限点，`admin` 通配、`buyer` 角色全部授予；只读角色写接口 403） |
| 六语言 | 迁移 010：菜单 502 + 按钮 567~573、菜单/表/列/状态词条 23 键 × 6 = 138 条（`sys_i18n_entry` 合计 1,860 条、310 键零缺失）；`i18n.rs` +7 键；前端 `DICT6` 42 键（合计 544 键 × 6 语言） |
| 前端页面 | 路由 `erp/requisition/index`（菜单「采购管理 → 采购申请」）：列表筛选/分页、新建/编辑（明细行）、详情、提交、审批（逐行调整批准数量）、驳回、取消、删除、转采购订单弹窗；操作按钮按 `can(perm)` 显隐 |
| 验收 | 后端 `phase5_test.py` 37/37；前端 `e2e_phase5.py` 12/12；干净库全量 10 套 478 项全绿（smoke 50、phase2 84、phase3 68、phase4 53、phase5 37、e2e_intl 87、e2e_phase2 42、e2e_phase3 27、e2e_phase4 18、e2e_phase5 12）；截图含 zh_requisition_list/editor/approve、zh_purchase_from_requisition、en_requisition、ur_requisition_rtl |
| 下一步 | Wave 1-1 采购完整版其余子模块：采购合同、采购发票、采购退货、供应商评价（与入库/应付联动） |

## 13. Wave 1 采购完整版 + 仓储完整版主体（2026-12-18 Day 1 批次）

| 项目 | 状态 |
| --- | --- |
| 通用单据引擎 | `backend/crates/api/src/erp/bill.rs`：`BillSpec` 配置驱动抬头+明细 CRUD、金额/税额 half-up 计算与汇总、主数据回填、状态动作 `POST /{id}/actions/{action}`、库存过账（In/Out/Transfer）；`rbac.rs::generic_write_perm` 统一映射按钮权限点；前端 `registerDoc` 按 JS 规格生成列表/编辑/详情/动作页 |
| 采购完整版（5 子模块） | 采购申请（上批）+ **采购合同**（`PUC…`，DRAFT→ACTIVE→COMPLETED/TERMINATED/CANCELLED，数量×单价汇总）、**采购发票**（`PIV…`，不含税/税额/价税合计，DRAFT→VERIFIED/CANCELLED）、**采购退货**（`PRT…`，DRAFT→CONFIRMED→COMPLETED/CANCELLED）、**供应商评价**（评分/等级/统计 CRUD）；共 24 个新接口方法 |
| 仓储完整版主体 | **其他入库**（`MR…`，确认建/增库存并写 OTHER_IN）、**其他出库**（`MI…`，确认校验可用量并 FIFO 扣减写 OTHER_OUT）、**库存调拨**（`TR…`，执行源仓扣目标仓加，写 TRANSFER_OUT/IN 并记执行日期）、**库存盘点**（`ST…`，载入库存→保存实盘→差异过账写 STOCK_ADJUST）、**库存预警**（带当前库存、处理标记）、**批次管理**；共 39 个新接口方法；预留/释放、序列号待补 |
| 权限与菜单 | 迁移 011：新增 10 页面菜单（503~506、206~211）+ 49 按钮权限（574~599、623~625）；管理员全量、采购专员采购单据、仓管员仓储单据；字典/参数/日志等既有权限不变 |
| 六语言 | 迁移 011 新增 936 条词条（菜单 59、表 17、列 54、状态 26 键 × 6）；`sys_i18n_entry` 合计 2,796 条 / 466 键 × 6 零缺失；`i18n.rs` +7（120）；前端 `DICT7` 122 键（合计 666 键 × 6 语言） |
| 验收 | 后端 `phase6_test.py` 95/95；前端 `e2e_phase6.py` 20/20；干净库 12 套全绿共 593 项（smoke 50、phase2 84、phase3 68、phase4 53、phase5 37、phase6 95、e2e_intl 87、e2e_phase2 42、e2e_phase3 27、e2e_phase4 18、e2e_phase5 12、e2e_phase6 20） |
| 下一步 | Wave 1-3 销售完整版（报价/合同/价格表/信用额度/发货计划/退货/发票核销），复用通用单据引擎 |

## 14. Wave 1-3 销售完整版（2026-12-18 Day 2 批次）

| 项目 | 状态 |
| --- | --- |
| 接口 | 销售报价单 / 销售合同 / 价格表 / 销售退货 / 销售发票核销（`/api/v1/erp/so/quotations|contracts|price-lists|returns|invoices`，通用单据引擎）+ 信用额度 `/so/credits`（CRUD + `use`/`release`），共 35 个新方法（合计 233） |
| 引擎扩展 | `LineAmount::QtyPriceTaxPair`（只存不含税金额与税额，不存价税合计）；前端 `docOptions` 增加客户下拉与详情 `client_name` 展示 |
| 状态机 | 报价 `DRAFT→SENT→ACCEPTED/REJECTED→CANCELLED`；合同 `DRAFT→ACTIVE→COMPLETED/TERMINATED/CANCELLED`；价格表 `DRAFT→ACTIVE/CANCELLED`；信用额度 `FROZEN→USED/RELEASED`（仅 FROZEN 可改/删）；退货 `DRAFT→CONFIRMED→COMPLETED/CANCELLED`；销售发票 `DRAFT→VERIFIED/CANCELLED` |
| 权限与菜单 | 迁移 012：6 页面菜单（212~217，销售管理下）+ 35 按钮（626~660）；管理员与财务专员全量、仓管员获销售退货；读按 `so:` 前缀，写由 `generic_write_perm` 映射按钮点 |
| 六语言 | 迁移 012 新增 558 条词条（菜单 41、表 10、列 19、状态 23 键 × 6）；`sys_i18n_entry` 合计 3,354 条 / 559 键 × 6 零缺失；前端 `DICT8` 56 键（合计 722 键 × 6 语言） |
| 验收 | 后端 `phase7_test.py` 71/71；前端 `e2e_phase7.py` 18/18；干净库 14 套全绿共 682 项（smoke 50、phase2 84、phase3 68、phase4 53、phase5 37、phase6 95、phase7 71、e2e_intl 87、e2e_phase2 42、e2e_phase3 27、e2e_phase4 18、e2e_phase5 12、e2e_phase6 20、e2e_phase7 18） |
| 已知限制 | 价格表 `list_code` 与信用额度 `(so_id, status)` 的唯一冲突返回数据库原始错误（500）；信用额度未关联订单写 `so_id=0`；销售退货确认不自动回写库存（留待后续联动） |
| 下一步 | Day 3：生产完整版（生产计划/MRP/报工/领料退料/委外/BOM）+ Wave 0 余项（部门/岗位/公告/OSS 页面） |

## 15. Wave 1-4 生产完整版 + Wave 0 余项（2026-12-18 Day 3 批次）

| 项目 | 状态 |
| --- | --- |
| 生产单据（7 页） | 生产计划（PP，确认/下达/关闭/取消）、物料需求（MRP，明细需求/库存/缺口 + 汇总）、生产报工（WR，`report_status`，审核/取消）、生产领料（PI，确认 FIFO 扣库存 + `PRD_ISSUE`）、生产退料（RT，专用模块，确认回库存 + `PRD_RETURN`）、委外加工（SUB，下达/开工/完工/取消）、BOM 管理（主物料 + 子件明细，默认 SELF，`(parent, version)` 唯一） |
| 系统补充（5 页） | 部门（sys_dept）、租户（sys_tenant，引擎支持自带 tenant_id 字段）、岗位（sys_post）、通知公告（sys_notice，bytea 以 UTF-8 存取）、文件存储（sys_oss 元数据登记/删除） |
| 引擎修复 | 物料冗余列映射此前从未生效（`code/name/spec` 未映射到 `material_code/material_name/material_spec`）已修复并作用于全部引擎单据；insert_header 在 spec 含 tenant_id 字段时不再写默认租户；通用单据页支持 `statusCol` 非 status 列名 |
| 权限与迁移 | 迁移 013：12 页面（生产 701~707、系统 410~414）+ 52 按钮（661~698、713~726）+ 词条 876 条（菜单 64、表 14、列 44、状态 24）× 6 → `sys_i18n_entry` 4,230 条 / 705 键零缺失；菜单 251（6 目录 + 57 页 + 188 按钮） |
| 验收 | 后端 `phase8_test.py` 61/61；前端 `e2e_phase8.py` 22/22；干净库 16 套全绿共 765 项（后端 519 + 前端 246） |
| 已知限制 | 生产退料页面仅单行快捷新建；BOM 未做多版本生效切换/替代料；无自动 MRP 展开；OSS 无二进制上传；公告/岗位/OSS 无软删；`prd_work_order` 既有页面未与报工/领料联动回写 |
| 下一步（Day 4，待您回来继续） | Wave 1-5 财务深化（应收应付核销与账龄、汇率、成本、固定资产、关账、现金流量表）+ Wave 1-6 收尾（文件上传、在线用户、缓存监控）；再往后 Day 5：Wave 2 排程/MES/工作流/报表 + Wave 3 外围 + Wave 4 收尾 |

## 16. Wave 1-5 财务深化（2026-12-18 Day 4 批次）

| 项目 | 状态 |
| --- | --- |
| 汇率管理 | `gl_currency_rate` 引擎 CRUD（`/api/v1/erp/fin/currency-rates`，`fin:rate:add/edit/delete`），`(currency, rate_date, rate_type)` 唯一 |
| 固定资产 | `fa_asset` 引擎 CRUD（`/fin/assets`）+ `dispose` 动作（`IN_USE → DISPOSED`）；`fin:asset:*` 按钮权限；不含自动折旧计提 |
| 期间关账 | `GET /fin/period-closes`（12 期间、已过账/草稿凭证数）、`POST /fin/periods/{id}/actions/close|open`：存在草稿凭证禁止关账（`fin.period_has_draft` 六语言），关账/反关账写 `gl_period` 并记 `fin_close_log`；`fin:period:close/open` |
| 账龄分析 | `GET /fin/aging?type=ar|ap&asOf=`：销售发票（应收）/采购发票（应付）按天数分 0-30/31-60/61-90/90+ 并汇总；页面带分档卡片与明细表 |
| 现金流量表 | `GET /fin/cash-flow`：1001/1002 为现金，已过账凭证按对方科目归为经营/投资/筹资，输出流入/流出/净额/凭证数与合计 |
| 权限与迁移 | 迁移 014：5 页面（740~744）+ 9 按钮（727~735）+ 词条 246 条（菜单 14、表 3、列 19、状态 2）× 6 → `sys_i18n_entry` 4,458 条 / 743 键零缺失；菜单 265（6 目录 + 62 页 + 197 按钮）；管理员与财务专员授予 |
| 验收 | 后端 `phase9_test.py` 39/39；前端 `e2e_phase9.py` 12/12；干净库 18 套全绿共 816 项（后端 558 + 前端 258） |
| 已知限制 | 现金流量表为全量已过账凭证简化分类（未按期间筛选、未区分经营/投资/筹资的细项）；固定资产无自动折旧与处置损益凭证；账龄按发票全额计算（未考虑部分核销/收款）；成本核算、报表配置、OSS 上传、在线用户、缓存监控未实现 |
| 下一步（Day 5，待继续） | Wave 2 扩展：排程、MES 核心、轻量 BPMN 工作流、报表；Wave 3 外围：IoT/AI/IM/支付；Wave 4 收尾：性能、部署脚本、最终回归与文档定稿 |

## 17. Day 5 收尾：排程计划 / MES 派工 / 性能索引 / 部署脚本（2026-12-18）

| 项目 | 状态 |
| --- | --- |
| 排程计划（Wave 2 轻量） | `prd_schedule_plan` 引擎 CRUD（`/api/v1/erp/prd/schedule-plans`，`SP…`，确认/下达/取消）；简化排程，无自动求解与任务行维护 |
| MES 派工（Wave 2 轻量） | `pro_dispatch` 引擎 CRUD（`/api/v1/erp/mes/dispatches`，`PD…`，`PENDING → IN_PROGRESS → COMPLETED`/`PENDING → CANCELLED`，记录实际起止时间）；`mes:` 读前缀 + `mes:dispatch:*` 按钮权限 |
| 工作流 / 报表（Wave 2 说明） | 轻量工作流 = 各单据状态机 + 按钮权限 + 操作日志（无通用 BPMN 引擎）；报表 = 财务 6 报表 + 账龄 + 现金流量表（无报表设计器） |
| 外围集成（Wave 3） | 沿用既有 `/api/v1/integration/*`：Webhook 投递、IoT 遥测/桥接、AI 知识库与对话、MCP 工具与 RPC；IM/支付未单独实现 |
| 性能（Wave 4） | 迁移 015 末尾 9 个幂等索引（库存流水来源/类型、库存(物料,仓库)、凭证分录、凭证(期间,状态)、i18n、发票往来方） |
| 部署（Wave 4） | `scripts/deploy.sh`：`build / start / stop`（release 构建、dist 构建、nohup 启动、健康检查、PID 文件） |
| 迁移与词条 | 迁移 015：2 页面（750/751）+ 12 按钮（760~771）+ 词条 204 条（菜单 14、表 2、列 14、状态 8）× 6 → `sys_i18n_entry` 4,662 条 / 777 键零缺失；菜单 279（6 目录 + 64 页 + 209 按钮） |
| 验收 | 后端 `phase10_test.py` 31/31；前端 `e2e_phase10.py` 7/7；干净库 20 套全绿共 854 项（后端 589 + 前端 265） |
| 五批累计 | Day 1 采购完整版 + 仓储主体 → Day 2 销售完整版 → Day 3 生产完整版 + 部门/岗位/公告/OSS/租户 → Day 4 财务深化 → Day 5 排程/MES/索引/部署；326 接口方法 / 64 页面 / 279 菜单（209 按钮）/ 4,662 词条（777 键 × 6）/ 913 词典键 × 6 / 迁移 001~015 / 20 套 854 项测试 |
| 仍为简化或未做的边界 | 自动排程求解、通用 BPMN 工作流、报表设计器、IM/支付、成本核算、固定资产自动折旧、现金流量表按期间筛选、账龄部分核销、OSS 二进制上传、在线用户/缓存监控、仓储预留/释放与序列号、自动 MRP 展开、采购/销售退货库存自动回写、租户数据隔离与字段级权限、验证码 Redis 化、CORS/SSRF 收紧、替换演示密钥；

## 18. Day 6：安全收口 + 单据联动 + 报表中心（2026-12-18）

| 块 | 状态 |
| --- | --- |
| ① 安全收口 | 通用单据引擎 create/update 唯一约束冲突 → 400 `bill.duplicate`（六语言）；Webhook 目标地址校验拒绝回环/私网/链路本地/非 http(s)（`integration.url_blocked`，`HEDE_ERP_WEBHOOK_ALLOW_PRIVATE=true` 可放开）；CORS 支持 `HEDE_ERP_CORS_ORIGINS` 白名单（未设置时开发态宽松）；验证码 Redis 化、关闭调试开关、替换演示账号/密钥仍属部署侧事项 |
| ② 单据联动 | 销售退货 `confirm`：指定仓库存增加 + `SALES_RETURN` 流水；采购退货 `confirm`：跨仓 FIFO 扣减 + `PURCHASE_RETURN` 流水（引擎新增 `Effect::InQty/OutQty` 与跨仓出库）；采购/销售发票 `verify`：自动生成并过账凭证（采购 借 1403+2221.02 / 贷 2202；销售 借 1122 / 贷 6001+2221.01），回写 `verified_amount` 并重算科目余额，期间未找到/已关账则跳过凭证；触发器：报工审核回写工单 `completed_qty/scrap_qty`、领料确认回写 `issued_qty`（工单列表/详情新增 `issued_qty`） |
| ③ 报表中心 | `rpt_definition`（补 `del_flag`）+ `/api/v1/erp/rpt/definitions` CRUD + `/{id}/run`（仅单条 SELECT/WITH、拒绝写关键字/多语句、500 行上限）+ `?format=csv`；页面 415 报表中心（新建/编辑/运行/导出 CSV/删除），`rpt:def:add/edit/delete` 授予管理员与财务专员 |
| 迁移与词条 | 迁移 016：菜单 415 + 按钮 772~774 + 词条 52 条 + 2 个触发器 → `sys_i18n_entry` 4,716 条 / 786 键零缺失；菜单 283（6 目录 + 65 页 + 212 按钮）；`i18n.rs` 124 个静态词条；前端 `DICT12` 12 键（925 键 × 6） |
| 验收 | 后端 `phase11_test.py` 44/44；前端 `e2e_phase11.py` 6/6；干净库 22 套全绿共 904 项（后端 633 + 前端 271） |
| 安全修复记录 | CORS 白名单初版将空环境变量解析为空 `HeaderValue` 导致退化为拒绝所有来源，已通过过滤空字符串修复（未设置时回退 permissive） |
| 仍未做 | 通用 BPMN 工作流引擎、MES 质量/设备/SPC、成本核算、固定资产自动折旧、现金流量表按期间筛选、账龄部分核销、自动 MRP、仓储预留释放/序列号、OSS 上传、在线用户/缓存监控、验证码 Redis 化、租户隔离/字段级权限、IM/支付 |

## 19. Day 7：未做模块补齐（工作流 / MES 质量与设备 / 成本核算 / 排程求解 / IoT / AI / IM / 支付）（2026-12-19）

| 块 | 状态 |
| --- | --- |
| 工作流中心 | `wf_flow_config` 流程定义 CRUD + `wf_my_business` 审批任务（列表/状态筛选、发起、`approve`/`reject`、删除，仅 `PENDING` 可操作）；页面 416 工作流中心；`wf:flow:*` / `wf:task:*` 按钮权限 |
| MES 质量检验 / 设备台账 | IQC `qc_iqc`（`IQC…`，`PENDING → PASS / FAIL`，判定后锁定，物料/供应商下拉回填编码名称，页面 752，`qc:iqc:*`）；设备台账 `eq_equipment`（在用/闲置，新建后只读，页面 753，`eq:equipment:*`） |
| 成本核算 | `GET /api/v1/erp/cost/summary`：按物料汇总库存数量 / 金额（Σ 数量 × 单位成本）/ 加权平均成本 + 已确认生产领料成本；页面 745 成本核算（财务中心） |
| 排程求解 | 排程计划新增 `solve` 动作（`DRAFT → CONFIRMED`）：贪心串行排产 20 张以内的 `CREATED/RELEASED/IN_PROGRESS` 工单写入 `prd_schedule_task`（1 件 = 1 小时、每日 8 小时、08:00 起），回写 `wo_count/task_count/total_hours/makespan_date`；`GET /{id}/tasks`；按钮 804 `prd:schedule:solve` 授予管理员与仓管员 |
| IoT / AI / IM / 支付 | IoT 设备 `iot_device`（页面 417）、AI 知识库文档 `ai_knowledge_document`（页面 418，主键 id）、站内消息 `im_message`（页面 419）、模拟支付订单 `pay_order`（`PAY…`，`UNPAID → PAID` 记 `pay_time` / `CANCELLED`，页面 420，授予管理员与财务专员） |
| 权限与词条 | `rbac.rs` 新增 8 个通用单据资源（wf:flow、wf:task、qc:iqc、eq:equipment、iot:device、ai:doc、im:message、pay:order）与 8 个读前缀（wf:、qc:、eq:、iot:、ai:、im:、pay:、cost:）；迁移 017：8 页面（416~420、745、752、753）+ 30 按钮（775~804）+ 660 条词条（净新增 105 键）→ `sys_i18n_entry` 5,346 条 / 891 键零缺失；菜单 321（6 目录 + 73 页 + 242 按钮）；`DICT13` 95 键（1,020 键 × 6） |
| 验收 | 后端 `phase12_test.py` 85/85；前端 `e2e_phase12.py` 28/28；干净库 24 套全绿共 1,017 项（后端 12 套 718 + 前端 12 套 299） |
| 踩坑记录 | ① 迁移 017 初版把多语言按钮标签数组写进 `sys_menu.perms`（varchar(100) 溢出）且生成器把按钮词条拆成单字 → 重写为权限字符串 + 规范六语言词条；② 按钮菜单 i18n 重建时误删 8 行页面 `VALUES` 与丢失 1 个逗号 → psql 单事务执行定位修复；③ 引擎 spec 同时把 `status` 放进 fields 与 status_col 会重复列插入（equipment/ai_doc）→ 移除 fields 中的 status；IQC 的 material_code/material_name/vendor_name 与 lookup 冗余列重复 → 从 fields 移除；④ `ai_knowledge_document.status` 为 char(1)（启用标记）不是处理状态 → 不作为状态机列；⑤ 前端支付订单 spec 需 `statusCol: "order_status"` 才能渲染状态标签与动作按钮；⑥ `iot_device.protocol_type`、`prd_schedule_plan.strategy` 为 NOT NULL → 更新/创建需带值；⑦ 引擎删除受 `ensure_editable` 约束（判定/支付/取消后不可删）；⑧ e2e 点击靠下的侧栏菜单会把窗口滚走导致截图空白 → 跳转后 `window.scrollTo(0,0)` |
| 仍未做 | 通用 BPMN 工作流引擎、MES IPQC/OQC / 点检 / OEE / SPC、标准成本/差异、APS 高级排程、IoT 告警规则、AI 文档解析/向量检索、IM 会话推送、支付对账/退款、报表设计器、OSS 文件上传、在线用户/缓存监控、验证码 Redis 化、租户隔离/字段级权限 |

## 20. Day 8：业务深化（自动折旧 / 现金流量表按期间 / MRP 展开 / 仓储预留与序列号 / 账龄未核销与核销明细）（2026-12-19）

| 块 | 状态 |
| --- | --- |
| 自动折旧 | `fa_depreciation`：`GET /api/v1/erp/fin/depreciations`（期间/状态过滤 + 汇总）、`POST /fin/depreciations/run`（直线法按月 half-up，幂等生成 `PLANNED`，跳过已存在/已提足资产，最后一期不超剩余应计）、`POST /fin/depreciations/post`（汇总凭证 借 6602 / 贷 1602，来源 `FA_DEPRECIATION`，回写 `status=POSTED/posted_voucher_no`、`fa_asset.cumulative_depreciation/net_book_value`、重算科目余额）；页面 746 资产折旧；按钮 `fin:depreciation:run/post` |
| 现金流量表按期间 | `GET /fin/cash-flow?periodId=` 按 `gl_period` 过滤并返回 `period` 元数据，非法期间 404 本地化；页面 744 增加期间下拉（全部期间 / 12 期），12 期间合计与全量一致 |
| MRP BOM 多级展开 | `POST /api/v1/erp/prd/mrps/explode`：当前有效 BOM（`is_current` 优先、生效日期最新）、多级展开至叶子/环/5 层上限、损耗率 `1+loss_rate`、按物料汇总库存与缺口，生成 `DRAFT` `MRP…` 单 + 明细（`source_type=BOM_EXPLODE`）；页面 702 新增「BOM 展开」按钮/弹窗；按钮 `prd:mrp:explode` |
| 仓储预留 | 新表 `wm_stock_reservation`：`/api/v1/erp/wm/reservations` 列表/创建/详情/删除 + `actions/release|consume`；创建校验可用量按 FIFO 锁定 `wm_material_stock.reserved_quantity`，`consume` 扣减库存并写 `RESERVE_OUT` 流水，`DELETE` 自动释放后软删；页面 218；权限 `wm:reservation:*` |
| 序列号 | `bd_serial_number_rule` 规则 CRUD（`/wm/sn-rules`，种子 `SN_DEFAULT`/`MATERIAL_SN`）、`wm_sn` 台账（`/wm/sns`，`REGISTERED → ISSUED/SCRAPPED`）、`POST /wm/sns/generate`（前缀 + 日期格式 + 定长流水，续号取同前缀最大流水 +1，单批 ≤ 500）；页面 219/220；权限 `wm:sn:*` / `wm:snrule:*` |
| 账龄未核销 + 往来核销 | `GET /fin/aging` 金额 = 发票价税合计 - `fin_settlement` 按方向汇总已核销（新增 `invoice_id/original_amount/settled_amount`，排除结清）；`/fin/settlements` 列表/新增/删除：校验发票未核销余额、收付款单可核销余额与方向一致，回写 `fin_receipt.settled_amount/status`，删除回退；页面 747 往来核销，账龄页新增原金额/已核销/未核销余额列；按钮 `fin:settlement:add/delete` |
| 权限与词条 | `rbac.rs` 新增 6 个按钮权限映射与 3 个通用资源（wm:reservation、wm:snrule、wm:sn）；迁移 018：新建 `wm_stock_reservation` 表、2 条序列号规则种子、5 页面（746/747/218/219/220）+ 16 按钮（805~820）+ 288 条词条（48 键 × 6）→ `sys_i18n_entry` 5,634 条 / 939 键零缺失；菜单 342（6 目录 + 78 页 + 258 按钮）；`i18n.rs` 131 键；`DICT14` 54 键（1,074 键 × 6） |
| 验收 | 后端 `phase13_test.py` 103/103；前端 `e2e_phase13.py` 27/27；干净库 26 套全绿共 1,147 项（后端 13 套 821 + 前端 13 套 326）；截图 110 张；647 张表 / 5,634 条词条 / 342 菜单 |
| 踩坑记录 | ① MRP 明细列 `numeric(18,4)` 需先把 6 位微单位换算为 4 位小数单位再格式化，否则数值放大 100 倍；② `wm_sn` 无 `rule_version` 列（在规则表上），生成插入移除该列；③ 序列号续号必须按 `base` 前缀截取子串，不能直接取末尾数字（日期数字全为数字会并入流水）；④ `bd_serial_number_rule.rule_type` NOT NULL 无默认绕过 → 引擎字段设必填；⑤ 账龄改用 `fin_settlement` 后，原版迁移的 17 条历史核销会抵减对应发票余额，测试需按返回的动态余额断言；⑥ 现金流量表按期间测试按 12 期逐期求和更稳健（其他测试会在非 11/12 期产生凭证） |
| 仍未做 | 通用 BPMN 引擎、MES IPQC/OQC / 点检 / OEE / SPC、标准成本与差异、APS 高级排程、IoT 告警规则、AI 文档解析与向量检索、IM 会话推送、支付对账/退款、报表设计器、OSS 文件上传、在线用户/缓存监控、验证码 Redis 化、租户隔离/字段级权限 |

## 21. Day 9：系统与安全收尾（验证码/会话 Redis、租户隔离、字段级权限、OSS 上传、在线用户/缓存监控）（2026-12-19）

| 块 | 状态 |
| --- | --- |
| Redis 缓存与会话 | `cache.rs` 零新增依赖 RESP 客户端；`HEDE_ERP_REDIS_URL` 探测失败/未配置回退内存；验证码 `hederp:captcha:*`（300s、一次性）、登录限流 `hederp:loginguard:*`（10 分钟 5 次锁 5 分钟）、JWT 新增 `jti` 与在线会话 `hederp:session:*`、吊销黑名单 `hederp:revoked:*`；中间件刷新 `last_seen` 并校验吊销；`/auth/logout` 吊销当前令牌；`GET /system/cache` 统计、`POST /system/cache/clear?scope=captcha|guard|revoked|all` 清理；页面 423 缓存监控 |
| 在线用户 | `GET /api/v1/system/online-users`（租户过滤/关键字/分页/返回存储后端）、`DELETE /{jti}` 强制下线（吊销至过期，后续请求 401）；页面 422，按钮 `system:online:force` |
| 租户隔离 | 迁移 019 种子第二租户 `100001`（`t2admin/admin123`，role_id 6）；`bill.rs` 全部单据引擎（列表/详情/增改删/动作/明细/库存过账）按租户过滤与写入（`sys_tenant` 平台级除外）；`generic.rs` 自动租户过滤、创建强制当前租户、忽略伪造 `tenant_id`、跨租户 404；系统用户与角色 CRUD 按租户隔离；`options.rs` 公共下拉按租户（租户二初始为空）；OSS 列表/下载/删除按租户 |
| 字段级权限 | `sys_field_perm`（唯一 `tenant_id, role_key, table_name, field_name`）；`GET/POST /system/field-perms`、`PUT/DELETE /{perm_id}`（校验表/列存在与唯一）；`generic.rs` 对非 admin 按角色应用 `HIDDEN`（响应移除 + 写入忽略）与 `READONLY`（响应可见 + 写入忽略）；页面 421，按钮 `system:field:add/edit/delete` |
| OSS 上传 | `POST /system/oss-files/upload?fileName=&originalName=`（原始字节 ≤20MB，`sys.upload_too_large`）、`GET /system/oss-files/download/{id}`（租户校验 + `Content-Disposition: attachment`）、删除同步清理本地文件；`HEDE_ERP_OSS_DIR`（默认 `data/oss`）；页面 413 增加文件选择/上传/下载 |
| 权限与词条 | `i18n.rs` 131→133（`sys.field_invalid`、`sys.upload_too_large`）；迁移 019：`sys_field_perm` 表、第 2 租户、3 页面（421/422/423）+ 5 按钮（821~825）+ 78 条词条（菜单 8/表 1/列 4 键 × 6）→ `sys_i18n_entry` 5,712 条 / 952 键零缺失；菜单 350（6 目录 + 81 页 + 263 按钮）；`DICT15` 35 键（1,109 键 × 6） |
| 验收 | 后端 `phase14_test.py` 83/83（需 Redis 模式）；前端 `e2e_phase14.py` 20/20；干净库 28 套全绿共 1,250 项（后端 14 套 904 + 前端 14 套 346）；647+1=648 张表 / 5,712 词条 / 350 菜单 / 2 租户 / 6 角色 / 6 用户；截图 115 张 |
| 踩坑记录 | ① Axum 处理函数中 `Extension`（FromRequestParts）必须位于 `Json` 等 body 提取器之前，`bill_api!` 宏的 create/update 顺序放错导致全量 Handler 不满足；② 通用数据接口写入需显式跳过伪造 `tenant_id` 并用当前租户覆盖，跨租户 update/delete 需 SQL 层带 tenant 条件而不能只查后改；③ 角色列表/创建/改删也需按租户过滤，否则旧测试「5 个角色」与隔离口径不一致；④ 测试 raw Redis GET 解析不要用响应中不存在的 `AUTH` 字符串定位；⑤ e2e_phase4 参数更新等待选择器 `:has-text("2")` 会命中日期 `2026/12/19` 导致读到旧行，改为等待「是」；⑥ `wm_batch` 唯一键含 `tenant_id`，同编码跨租户可共存，正好用于验证租户唯一性 |
| 仍未做 | 通用 BPMN 引擎、MES IPQC/OQC / 点检 / OEE / SPC、标准成本与差异、APS 高级排程、IoT 告警规则、AI 文档解析与向量检索、IM 会话推送、支付对账/退款、报表设计器、MinIO 对象存储、字段级权限覆盖全部专用业务接口、在线用户分页大数据量、验证码图形混淆增强；生产部署仍需关闭 `HEDE_ERP_CAPTCHA_DEBUG`、替换演示账号/密钥、配置 `HEDE_ERP_CORS_ORIGINS`、仅可信内网开启 `HEDE_ERP_WEBHOOK_ALLOW_PRIVATE` |

## 22. Day 10：多语言收尾 + 剩余业务项补齐（BOM 多版本/替代料、报表 Excel、支付退款与对账、物料字段权限与租户隔离延伸）（2026-12-20）

| 块 | 状态 |
| --- | --- |
| 多语言收尾 | `material.*` 10 个错误键（六语言，物料专用接口按 `?lang=`/头返回）；`auth::get_info` 成功文案本地化；`DICT16` 20 键（补齐 `colPlanType/colPlanDate/colReportDate` 等 3 个历史规格标签 + BOM 替代料/当前版本 + 支付退款/对账 + Excel 导出）；静态词典 6 语言唯一键 1,113 对齐、`t()` 与规格键 0 缺失、en 无中文残留；DB `sys_i18n_entry` 5,742 条 / 957 键零缺失（menu 353、status 163、table 95、column 293、account 32、module 21） |
| BOM 多版本 + 替代料 | BOM `select` 增加 `is_current`；`POST /api/v1/erp/prd/boms/{id}/activate`（同父件仅当前版本 `is_current=1`，租户内）；`GET/POST /prd/boms/{id}/alternatives`、`DELETE /prd/bom-alternatives/{id}`（校验 BOM/明细/物料归属租户，回填 alt 物料编码名称）；MRP 展开自动选当前版本；页面 BOM 管理新增「当前版本」列、行内「设为当前版本」「替代料」弹窗（新增/删除）；按钮 826/827，权限 `prd:bom:activate`、`prd:bom:alternate` 授予管理员与仓管员 |
| 报表 Excel | `GET /rpt/definitions/{id}/run?format=excel` 返回 `format=excel` + SpreadsheetML 2003 XML（`<Workbook>`，数字/字符串单元格，xml_escape）；页面报表运行弹窗新增「导出 Excel」下载 `.xls`；CSV 保留 |
| 支付退款 + 对账 | `pay_order` 新增 `refund` 动作 `PAID → REFUNDED`（按钮 828 `pay:order:refund` 授予管理员与财务，状态词条 `pay.REFUNDED` 六语言）；`GET /api/v1/erp/pay/orders/summary` 按状态聚合笔数/应付/实付 + 合计（租户隔离）；支付页新增「对账汇总」弹窗、退款动作、状态标签/筛选已退款 |
| 物料字段权限/租户延伸 | 字段级权限（HIDDEN/READONLY）作用于物料专用 API 列表/详情/新增/修改（响应 camelCase 与规则 snake_case 双向映射，写请求剔除受限字段）；物料仓储层 list/get/create/update/soft_delete 加 `tenant_id` 条件；库存列表按租户过滤；修复 `bd_material` 创建主键冲突（迁移雪花 ID 后 `setval` 对齐序列再 `nextval`） |
| 词条与迁移 | 迁移 `020_day10_bom_pay_i18n_seed.sql`：按钮 826/827/828 + 授权 + 30 条词条（菜单 3、状态 1、表 1 键 × 6）；`i18n.rs` 133→143；菜单 353（6 目录 + 81 页 + 266 按钮）；表 648 不变 |
| 验收 | 后端 `phase15_test.py` 49/49；前端 `e2e_phase15.py` 11/11；干净库 30 套全绿共 1,310 项（后端 15 套 953 + 前端 15 套 357）；截图 118 张；静态词典 1,113 键 × 6 对齐 |
| 踩坑记录 | ① 物料响应为 camelCase 而字段权限按数据库列名配置，需同时剥离 snake_case 与 camelCase 键；② `bd_material` 迁移数据主键为雪花 ID，创建前需 `setval(pg_get_serial_sequence(...), MAX(material_id))` 否则 nextval=1 直接主键冲突（被误判成编码重复）；③ 物料 handler 仅从 Header 解析语言会忽略 `?lang=`，需补 `Query<ListQuery>`；④ `renderDocPage` 行内动作需新增 `rowActions` 回调并确保在 try/catch 内；⑤ e2e 支付行定位不能用 `order_content`（列表列未展示），应使用 `order_number`；⑥ e2e 创建字段权限规则前要清理历史残留，避免唯一约束 400 |
| 仍未做 | 通用 BPMN 引擎、MES IPQC/OQC/点检/OEE/SPC/安灯/追溯、标准成本与差异、APS 高级排程（甘特/能力日历）、IoT 物模型/告警规则/固件/视频、AI 文档解析/分段/向量检索、IM 会话群聊与推送、支付多渠道网关/对账深化、Station/Campus、报表设计器/打印模板、BOM 替代料自动带入 MRP/领料、字段级权限覆盖全部其余专用接口、MinIO 对象存储、生产部署开关（关闭验证码 DEBUG、替换演示账号/JWT 密钥、CORS 白名单、Webhook 私网开关） |

## 23. Day 11：剩余审计清单逐项补齐（轻量可运行闭环）（2026-12-20）

| 审计项 | 落地内容 |
| --- | --- |
| 通用 BPMN 引擎 | `wf_bpmn_definition/instance/task` 三表 + 9 个接口 + 页面 424：start/userTask/exclusiveGateway/parallelGateway/end，顺序多节点、条件分支表达式、会签（全部完成才流转）、驳回终止并取消待办、挂起/激活、实例终止 |
| MES 扩展 | 复用 `qc_ipqc/qc_oqc` + 新增 `ext_eq_inspection`/`ext_mes_andon`：IPQC/OQC 检验单（通过/不通过）、设备点检完成、安灯上报/关闭、OEE 车间汇总、SPC（均值/σ/UCL/LCL/Cp/Cpk）、追溯（序列号/批次/物料→库存流水/报工）；页面 754~758 |
| 标准成本与差异 | `/cost/standard-variance`：标准成本 vs 采购发票行均价 → 单位差异/差异率/汇总；成本页弹窗 |
| APS 排程 | `/prd/schedule-plans/{id}/gantt` 泳道分组 + `/capacity?days=7` 能力日历；排程页行内弹窗 |
| IoT 平台 | 物模型/告警规则/告警记录/固件（发布）/视频通道 CRUD + 规则评估写告警记录；IoT 页 5 个管理弹窗 |
| AI 平台 | 文档 120 字/20 重叠分段 + 32 维词袋向量余弦检索 + Agent CRUD/轻量运行；AI 页分段与 Agent 弹窗 |
| IM 群聊与实时推送 | 群组/成员/消息/未读数 + `poll` 长轮询实时推送 + 页面 425（建群、发消息、自动刷新） |
| 支付渠道/退款/对账 | 渠道列表、网关模拟支付、部分/全额退款（超额校验、累计满额置 REFUNDED）、退款记录、渠道/状态对账聚合；支付页部分退款/退款记录/渠道对账 |
| Station/Campus | `ext_campus`/`ext_station` CRUD + 页面 426 |
| 报表设计器/打印模板 | `ext_rpt_template` CRUD、渲染可打印 HTML（表格+条形图）、设计器预览；报表页打印模板弹窗/iframe 预览 |
| 外部中间件等价 | Flowable→BPMN；RocketMQ→`ext_event_message` 发布/消费/ack/retry/stats；MinIO→`minio.rs` 手写 SigV4（PUT/GET/DELETE，单测向量）；MQTT Broker→`mqtt_broker.rs` 内嵌 Broker（CONNECT/SUBSCRIBE 通配/PUBLISH QoS0/PING，单测） |
| 部署开关 | `/system/security/posture` 6 项自检+评分；`HEDE_ERP_ENV=production` 自动关闭验证码调试码；`/system/oss-files/storage` 返回存储模式 |
| 业务深化残留 | MRP 展开按替代料优先级/有效期/可用库存冲减缺口并落替代字段+备注；触发器：报工审核 RELEASED→IN_PROGRESS→COMPLETED、领料确认 RELEASED→IN_PROGRESS；生产退料多行录入；字段级权限全局中间件对全部 JSON 响应脱敏/写请求剔除受限字段 |
| 验收 | phase16 99/99、e2e_phase16 25/25；干净库 32 套全绿 1,434 项（后端 16 套 1,052 + 前端 16 套 382）；`cargo test` 4+2 通过；最终干净库 668 表 / 361 菜单（6 目录+89 页+266 按钮）/ 5,952 词条 992 键零缺失 / 2 租户 6 角色 6 用户；截图 125 张；词典 1,246 键 × 6 对齐 |
| 踩坑记录 | ① 单据引擎会写 create_by/update_by/create_dept，新建 ext_* 表必须带审计列；② `prd_schedule_plan` 无 `plan_date/end_date` 列，查询需按真实列；③ Axum `to_bytes` 读请求体后需移除 Content-Length 再重建 Request；④ 修改已应用的迁移会触发 sqlx checksum 校验失败，开发期改迁移需重建库；⑤ BPMN 会签驳回必须在 pending 判断前处理，否则会卡在等待其它会签；⑥ 物料/合同等中文关键词 URL 需 urllib.parse.quote；⑦ 单据引擎删除受 editable 状态约束，测试清理需保持草稿或接受残留（最终重建库清空）；⑧ MQTT 测试 SUBSCRIBE 报文 Remaining Length 需精确计算（含 QoS 字节） |
| 仍为轻量/未达商业级 | BPMN 未实现并行多令牌分支、定时边界事件、动态审批人表达式；MES 未接设备采集（OPC-UA/Modbus）、无 IPQC 抽样标准与 AQL、OEE 以工单/停机近似；AI 为哈希词袋向量与伪 Agent 输出，未接真实 LLM/向量库；IM 为长轮询（非 WebSocket 集群/离线推送）；支付为模拟网关（未接支付宝/微信真实签名与回调验签）；报表为模板 HTML（非拖拽设计器）；MinIO/MQTT Broker 未进行真实集群联调；字段权限全局按下发键名匹配（跨表同名字段会同时生效）；销售/集成/legacy 错误文案仍有少量中文 |

## 24. Day 12：全量复核与完善 + 现实约束/可继续项清单（2026-12-20）

### 24.1 复核与修复结果

| 项 | 结果 |
| --- | --- |
| 后端硬编码中文复核 | 首轮清单 106 行中：`openapi.rs` 33 行为文档元数据、`finance_extra/finance_day8` 凭证摘要（记-/计提折旧）为会计业务数据约定、`day7_extra`（审批/默认车间/排产）与 `requisition` 为业务数据默认值、`auth` 租户名来自数据；用户可感知错误文案已全部本地化：`sales_order` 仓储 10 处、`AmountError` 4 处、`integration` 仓储 6 处、API 集成层 chat/LLM/MCP 6 处、`pay_channels` 5 个渠道名、`security_posture` 6 项检查+3 条部署提示（新增 45 个六语言键，静态词条 144→189）；`legacy.rs` 旧 Vue 兼容接口成功文案保留中文（兼容约定） |
| 前端硬编码复核 | `business/finance/system/workspace/tables/app.js` 非注释中文字面量 **0**（HTML 仅保留 `data-i18n` 回退文案，运行时全部替换） |
| DB/词典复核 | `sys_i18n_entry` 5,952 条 / 992 键 × 6 语言零缺失；菜单 361 全部 6 语言；`i18n.js` 1,246 唯一键 × 6 完全对齐、`t()`/规格键 0 缺失、en 无中文残留 |
| 新增强化 | 支付网关回调 HMAC-SHA256 验签（公开白名单、金额校验、幂等、FAIL 忽略，`HEDE_ERP_PAY_GATEWAY_SECRET`）；IoT 遥测上报规则引擎（批量指标匹配规则并写告警记录）；IM SSE 实时推送（`/im/chat/stream`，事件 connected/message，按租户+groupId 过滤）；AI Agent 可选真实 LLM（复用 `llm_complete`，无配置回退 lightweight）；MinIO `put_with_config/get_with_config/delete_with_config` + mock S3 异步测试（PUT/GET/DELETE/404 全链路校验 SigV4 头） |
| 工程卫生 | `cargo build` 0 warning（`cache.rs` Resp 死代码告警已清理）；`cargo test` 7 项通过；`e2e_phase13.py` 首行刷新竞态修复 |
| 验收 | `phase17_test.py` 44/44；干净库 33 套 1,478 项全绿（后端 17 套 1,096 + 前端 16 套 382）；最终干净库 668 表 / 361 菜单（6+89+266）/ 5,952 词条 992 键 / 日志与业务新表清零 / Redis 清空 |

### 24.2 现实约束（需要外部资源、资质或原始资料，非代码层可单独完成）

1. **真实支付渠道**：支付宝/微信/银联/银行的商户号、证书、密钥、沙箱与公网可达回调地址；当前已完成 HMAC 验签回调框架与模拟网关，真实渠道签名/证书轮换/对账文件下载需真实商户凭据。
2. **真实大模型与向量库**：需 LLM API Key/额度与向量数据库（如 pgvector/Milvus/Qdrant）及 Embedding 模型；当前已做 OpenAI 兼容 `llm_complete` 可选接入与本地哈希词袋向量检索，未配置自动回退轻量模式。
3. **真实中间件集群联调**：MinIO/S3、RocketMQ、EMQX/MQTT Broker、Flowable 集群需要服务器/Docker 资源与网络；当前已完成 SigV4 客户端（含 mock S3 测试）、事件队列、内嵌 MQTT Broker（含单测）、BPMN 引擎的本地可运行实现，尚未做集群高可用/压测/故障演练。
4. **MES/物联网硬件**：OPC-UA/Modbus/PLC 采集网关、扫码枪、电子秤、摄像头（RTSP/GB28181 信令）、传感器等需要硬件与现场网络；当前以工单/报工/检验/安灯/遥测上报模拟数据闭环。
5. **原版界面与业务规则 1:1 复刻**：原版 679 个 Vue 页面与 404 个 Controller 的页面交互/字段校验/打印样式需原始前端源码或业务方逐页验收；当前以 113 个六语言静态路由页面 + 通用数据表浏览器 + 773 个接口方法提供等价能力，并按 Batch B 逐模块 1:1 复刻（Day 16~20 已交付 `erp/wm` 五批共 35 Controller / 211 接口 / 21 页）。
6. **生产部署加固与凭据**：必须替换演示账号、JWT 密钥、支付回调密钥，设置 `HEDE_ERP_ENV=production`、关闭验证码调试、配置 CORS 白名单/HTTPS/域名/备份与监控；这些依赖上线环境而非仓库代码，`/system/security/posture` 可逐项自检评分。
7. **资质与外部系统直连**：银行银企直连、电子发票/税务接口、短信/邮件通道、统一身份认证（SSO/OAuth/LDAP）需要第三方授权与合规资质。
8. **全量历史数据迁移**：仅迁移 25 张基础业务表；其余 600+ 表结构可通用访问，但真实历史数据清洗与专用业务规则需业务方提供数据字典与样本。

### 24.3 可继续排期的纯开发增强（无外部强依赖）

> **Day 13（2026-12-20）已完成其中**：① BPMN 并行网关 fork/join 多令牌；② 字段权限表级作用域精确匹配；④ 报表原生 XLSX 导出；⑥ 批次效期预警、设备保养自动生成、销售确认信用占用冻结/释放（含信用额度配置/汇总）、安全库存补货建议。详见 §25。
>
> **Day 14（2026-12-20）继续完成**：① BPMN 定时边界（扫描触发）、表单必填校验、变量动态审批人、销售订单审批联动（submit-approval + 完成/终止回写）；② 字段 `MASK` 脱敏 + 行级数据作用域（`sys_data_scope`，SELF/ALL 首批销售订单）；③ MQTT QoS1/2 与遗嘱消息、事件队列延迟与死信列表/重放、OpenAPI 双语、操作日志详情与 XLSX 导出、请求防重放/可选限流、备份恢复与基准脚本、热点索引；④ 报表图表数据接口（bar/line/pie）；⑤ 全局搜索（物料/客户/销售订单/工单/菜单）；⑥ AQL 抽样计划 CRUD+匹配、销售订单自动预留、销售成本结转凭证（6401/1405）。详见 §26。

1. BPMN：并行多令牌分支、定时边界事件、动态审批人/表达式、表单校验、与销售/采购/费用单据审批联动（当前单据仍用状态机，BPMN 为独立引擎）。
2. 权限：字段级权限由“全局字段键名匹配”升级为按表作用域精确匹配；补充行级数据权限/部门数据范围/数据脱敏规则。
3. 消息与集成：MQTT QoS1/2 与持久会话/遗嘱消息；事件队列延迟消息、消费组工作线程与死信管理页；WebSocket 集群与移动端离线推送。
4. 报表：拖拽式报表设计器、xlsx 原生导出（当前 Excel 兼容 XML）、PDF 分页/打印模板变量、图表组件库。
5. 体验：移动端响应式、无障碍（a11y）、全局搜索、批量导入导出模板、错误页与加载骨架。
6. 业务深化：委外加工、AQL 抽样标准与检验计划、设备保养自动排程、批次效期预警、成本结转凭证、销售确认信用占用冻结（代码注释已标明未迁移 bd_client_credit）、库存预留策略与安全库存补货建议。
7. 运维：操作日志详情/导出、定时备份恢复脚本、接口限流与防重放、性能压测与索引优化、OpenAPI 文档双语。

## 25. Day 13：未复刻剩余项收尾（2026-12-20）

### 25.1 完成项

| 项 | 结果 |
| --- | --- |
| BPMN 并行网关多令牌 | 迁移 `022_day13_bpmn_tokens_credit_seed.sql` 新增 `wf_bpmn_token`（实例活跃令牌）+ `wf_bpmn_task.token_id`；`erp/bpmn.rs` 改为令牌驱动：`parallelGateway` 出边 > 1 为 fork（当前令牌结束，为每条出边创建新令牌并行推进）、入边 > 1 为 join（等待全部入边令牌到达后合并为单令牌继续）；`userTask` 任务按令牌创建、会签同令牌多任务、完成移动令牌、驳回沿驳回边移动或终止并清理令牌；实例详情返回 `tokens` 活跃令牌；顺序/条件/会签/驳回既有行为保持（phase16 99 项通过） |
| 字段级权限表级作用域 | `rbac.rs` 全局字段权限中间件改为按请求路径解析表级作用域：`table_matches_path` 将 `sys_field_perm.table_name` 映射到对应业务接口前缀（bd_material/bd_client/bd_vendor/bd_bom、wm_* 仓储表、so_*/pu_* 单据表、prd_*、eq_*/ext_eq_inspection、qc_*、gl_*/fin_* 等），`/api/v1/generic/{table}` 天然按表匹配；未登记表规则不再作用到无关接口 |
| 报表原生 XLSX 导出 | 新增零依赖 `backend/crates/api/src/xlsx.rs`（stored ZIP + CRC32 + `[Content_Types].xml`/`_rels/.rels`/`xl/workbook.xml`/`xl/_rels/workbook.xml.rels`/`xl/worksheets/sheet1.xml`，内联字符串与数值单元格，3 项单测）；`report_extra.rs` 抽取数据集加载函数并新增 `GET /api/v1/erp/rpt/definitions/{id}/export`（`application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` + `Content-Disposition: attachment; filename="report-{id}.xlsx"`）；前端报表运行弹窗新增 `#rpt-export-xlsx`（Bearer fetch blob 下载 + 六语言提示 `rptExportXlsx`/`rptExportedXlsx`），保留 CSV 与 Excel XML 导出 |
| 批次效期预警 | 新增 `GET /api/v1/erp/wm/batches/expiry-alert?days=30&keyword=`：过滤有剩余数量且未作废批次，返回未来 N 天内到期（含已过期）批次，附 `days_to_expiry`、`alert_level`（EXPIRED / CRITICAL ≤7 天 / WARNING）与 expired/critical/warning/totalQuantity 汇总，按到期日升序 |
| 安全库存补货建议 | 新增 `GET /api/v1/erp/wm/stock/replenishment?keyword=&warehouseId=`：按物料汇总 `wm_material_stock`（扣除预留，可按仓库过滤），对 `bd_material.safety_stock > 0` 且可用量不足的物料返回 `on_hand_qty`/`available_qty`/`shortage_qty`/`shortage_level`（OUT_OF_STOCK / LOW_STOCK）与总缺口汇总 |
| 设备保养自动生成 | 新增 `POST /api/v1/erp/eq/inspections/auto-generate`：周期取请求 `cycleDays` > 设备 `inspection_items` 中 cycleDays/intervalDays > 默认 30 天；到期日取上次 DONE 点检 `plan_date` + 周期（无历史则当天）；在 `horizonDays`（默认 7）内到期且无 PLANNED 记录的设备自动生成 PLANNED 点检单（`EQI+yyyyMMdd+4 位序号`，`remark=AUTO`，幂等） |
| 销售信用占用冻结/释放 | `repositories/sales_order.rs`：`confirm_order` 当客户在 `bd_client_credit` 配置有效额度时校验 `额度 - (FROZEN+USED)` ≥ 订单折算人民币金额（非 CNY 按 exchange_rate 折算），不足返回六语言 `so.credit_limit_exceeded`；通过后写入/刷新 `so_credit_usage` FROZEN；`cancel_order`/`close_order` 将 FROZEN 置 RELEASED（`credit_status` 置 RELEASED）。`sales_extra.rs` 新增 `/so/credit-limits` 列表/新增/修改/删除（复用软删记录满足唯一约束）与 `/so/credit-summary?clientId=`（额度/冻结/已用/可用/占用笔数/状态 NO_LIMIT|OK|EXCEEDED） |
| 测试与验收 | 新增 `phase18_test.py`（62 项：BPMN fork/join/令牌/驳回边、批次效期、补货建议、设备保养自动生成幂等与周期推算、信用额度校验/冻结/释放/汇总、字段权限表级作用域、XLSX 合法 ZIP 与内容校验、词条复核）；`e2e_phase16.py` 25→26 项（新增报表 XLSX 按钮下载 `.xlsx` + PK 魔数校验）；`cargo test` 7→10 项（新增 XLSX 3 项）；干净库 34 套 1,541 项全绿（后端 18 套 1,158 + 前端 16 套 383）；最终干净库 669 表 / 361 菜单（6+89+266）/ 5,952 词条 992 键 / 2 租户 6 角色 6 用户 / 新表与日志清零 / Redis 清空；接口方法 525→534（+9）、Rust 62 文件 / 27,005 行、前端 JS 18,261 行、静态词条 190×6、静态词典 1,248×6 |

### 25.2 本轮未做 / 仍为轻量（需外部资源或后续排期）

1. BPMN：定时边界事件、动态审批人/表达式、表单校验、与销售/采购/费用单据审批联动（当前单据仍用状态机，BPMN 为独立令牌引擎）。
2. 权限：行级/部门数据权限、数据脱敏规则。
3. 消息与集成：MQTT QoS1/2 与持久会话/遗嘱消息、事件队列延迟消息与死信管理页、WebSocket 集群与移动端离线推送。
4. 报表：拖拽式报表设计器、PDF 分页/打印模板变量、图表组件库。
5. 体验：移动端响应式打磨、无障碍 a11y、全局搜索、批量导入导出模板、错误页与加载骨架。
6. 业务深化：委外加工深化、AQL 抽样标准与检验计划、成本结转凭证、库存预留策略深化。
7. 运维：操作日志详情/导出、定时备份恢复脚本、接口限流与防重放、性能压测与索引优化、OpenAPI 文档双语。
8. 现实约束同 §24.2：真实支付渠道证书/回调、真实 LLM 与向量库、MinIO/RocketMQ/EMQX 集群联调、MES 硬件采集、原版 679 Vue 页面像素级复刻、生产密钥/HTTPS/监控、银行/发票/税务/SSO 资质、600+ 表历史数据清洗。

## 26. Day 14：未完成项继续完善（2026-12-20）

### 26.1 完成项

| 项 | 结果 |
| --- | --- |
| BPMN 深化 | 迁移 `023_day14_bpmn_data_scope_ops_seed.sql`：`wf_bpmn_task.due_time` + 索引；`create_user_task` 支持 `timerSeconds` 定时、`assigneeVar`/`assigneeRoleVar`/`assigneeRolesVar` 变量动态审批人、`requiredVars` 表单必填校验（缺失返回 `wf.form_required`，驳回豁免）；`POST /api/v1/erp/wf/bpmn/timers/run` 扫描 `due_time <= now` 待办，存在 `event:"timer"` 出边时取消该节点全部待办（decision=TIMEOUT）并移动令牌到定时分支，否则列入 `overdue`；实例任务与任务列表返回 `due_time/overdue/assignee_id` |
| 销售订单审批联动 | `POST /api/v1/erp/so/orderheader/{so_id}/submit-approval`（body `defKey`/`variables`）：仅 DRAFT 且未占用 `select_flow_id` 的订单可发起，创建 `business_key=SO:{so_id}` 实例并写入 `select_flow_id`；`sync_business_document` 在实例 COMPLETED/TERMINATED 时把 DRAFT 订单回写为 APPROVED/REJECTED 并清空 `select_flow_id`；审批中确认订单返回 `so.approval_pending` |
| 字段脱敏与行级作用域 | `sys_field_perm` 新增 `MASK`（`system_day9` 校验允许 HIDDEN/READONLY/MASK；全局中间件与 `generic.rs` 响应脱敏：字符串保留首尾各 2 字符、≤4 字符保留首字符、其余 `****`；写请求剔除 MASK 字段）；迁移 023 新建 `sys_data_scope`（scope_id/tenant_id/role_key/resource/scope_type/remark，唯一 tenant+role+resource）；`/api/v1/system/data-scopes` CRUD（仅 admin）；`rbac::resolve_data_scope` 解析 ALL/SELF（多角色 ALL 优先，默认 ALL）；销售订单列表按资源 `so_sales_order` 的 SELF 过滤 `sales_rep_id = 当前用户`，`sales_order::list` 增加 sales_rep_id 参数；前端字段权限表单新增 MASK 选项与 `permMask` 六语言键 |
| 请求防重放与限流 | `rbac.rs` 写请求可选校验 `X-Request-Timestamp`（±300 秒）与 `X-Request-Nonce`（≥8 位，10 分钟内去重，内存表）；失败 400 `security.replay`；`HEDE_ERP_RATE_LIMIT_PER_MIN` 开启时按用户每分钟滑动窗口限流，超限 429 `security.rate_limited`；新增纯函数单测 3 项（nonce、窗口、脱敏） |
| 运维与文档 | `GET /api/v1/system/oper-logs/{oper_id}` 详情（含 json_result/operator_type 等）；`GET /api/v1/system/oper-logs/export?format=csv|xlsx&keyword=`（上限 1000 条；CSV 返回 JSON csv 字段、xlsx 复用 `xlsx.rs` 返回二进制；仅 admin）；前端日志页 `#log-export-btn` 下载 oper-logs.xlsx（`logExportXlsx`/`logExportedXlsx` 六语言）；`openapi.rs` 支持 `?lang=en` 或 `X-Locale` 返回英文 title/description/summary/responses；新增 `backend/tools/backup_restore.py`（backup/list/prune/restore，pg_dump 纯文本 gzip）与 `backend/tools/bench.py`（min/avg/p95/max）；迁移 023 增加 wf_bpmn_task/due、wf_bpmn_instance/business_key、ext_event_message/available_time、ext_qc_sampling_plan、so_sales_order_header/sales_rep_id、wm_stock_reservation/tenant、sys_oper_log/tenant+time 索引 |
| 消息与事件 | `mqtt_broker.rs`：CONNECT 解析 clean session 与 will topic/payload，异常断连广播遗嘱消息；PUBLISH QoS1 回 PUBACK、QoS2 回 PUBREC 并在 PUBREL 回 PUBCOMP（均广播消息）；新增 `broker_qos1_qos2_and_will` 单测；事件队列 `ext_event_message.available_time`，`event_publish` 支持 `delay_seconds`/`delaySeconds`，`event_consume` 仅消费 `available_time <= now()`；新增 `GET /api/v1/erp/events/dead` 死信分页列表与 `POST /api/v1/erp/events/{id}/replay`（仅 DEAD 重置 PENDING、retry_count=0） |
| 业务深化 | **AQL 抽样计划**：迁移新建 `ext_qc_sampling_plan`，`bill_api` 增 `SAMPLING`（`/api/v1/erp/qc/sampling-plans`，单号 AQL+日期+序号），`GET /qc/sampling-plans/resolve?materialId=&inspectionType=&lotSize=` 按物料专属优先 → 通用计划、检验类型 ALL/匹配、批次区间 lot_min/lot_max 匹配取最近区间；**销售订单自动预留**：`POST /api/v1/erp/wm/reservations/auto-reserve`（body soId/warehouseId/partial/remark）聚合订单行需求并扣减该订单已预留，按仓库 FIFO 锁定库存并生成 SALES_ORDER 来源预留单，partial=false 任一不足整体回滚，重复调用幂等；**报表图表**：`GET /rpt/definitions/{id}/chart?x=&y=&type=bar|line|pie` 复用 SQL 数据集返回 labels/values/maxValue，缺省自动推断 x/y 并把非法 type 归一为 bar；**成本结转凭证**：`POST /api/v1/erp/fin/cost-carryover`（body date 默认当天）定位 OPEN 期间，汇总 `wm_material_stock_tx` 未过账出库流水（tx_flag<0、posted=0、tx_amount>0）生成已过账凭证：借 6401 主营业务成本 / 贷 1405 库存商品，回写流水 posted=1/posted_voucher_no/posting_group_id 并重算科目余额，无流水时幂等返回 created=false；**全局搜索**：`GET /api/v1/search?keyword=&limit=` 分组返回物料/客户/销售订单/生产工单/菜单 |
| 验收 | `phase19_test.py` 70/70；`e2e_phase14.py` 22/22（新增 MASK 选项与日志 XLSX 导出下载断言）；`cargo test` 14 项通过（MinIO 4 + MQTT 2 + XLSX 3 + RBAC 3 + 金额 2）；干净库 35 套 1,613 项全绿（后端 19 套 1,228 + 前端 16 套 385）；最终干净库 671 表 / 361 菜单（6+89+266）/ 5,952 词条 992 键 / 2 租户 6 角色 6 用户 / 新表与日志清零 / Redis 清空；接口方法 534→554（+20）、Rust 63 文件 / 28,963 行、前端 JS 18,301 行、后端静态词条 193×6、前端静态词典 1,251×6 |

### 26.2 仍为轻量 / 后续可继续项

1. BPMN：定时边界依赖手动/外部触发 `/timers/run`（无独立调度器线程与 cron/循环定时事件、无边界中断事件全类型）、动态审批人为变量取值而非完整 EL 表达式、无表单字段级类型校验；仅销售订单接入审批联动，采购申请/费用等单据仍用状态机。
2. 权限：行级数据作用域仅实现 ALL/SELF（DEPT 仅存储预留），首批仅销售订单列表接入，其余业务列表/详情/导出未强制；无字段脱敏自定义格式（手机号/邮箱/证件号模板）与行级可见字段策略。
3. 消息与集成：MQTT 会话未做跨连接持久订阅与离线队列、QoS2 未做去重持久化；事件队列延迟基于轮询 `available_time`、无独立延迟调度器与死信告警页；WebSocket 集群与移动端离线推送未做。
4. 报表与文档：拖拽式报表设计器、PDF 导出/打印分页、图表组件库仅提供数据接口；OpenAPI 仅覆盖核心路径且未含 Day 11~14 全部新接口。
5. 体验：移动端响应式打磨、无障碍 a11y 全量审计、批量导入导出模板、错误页/加载骨架；全局搜索未接入前端顶栏交互（当前为后端 API）。
6. 业务与运维：委外加工深化、检验计划与 IQC 自动取样联动、库存预留策略（安全库存优先/批次效期优先）、成本结转按期间过滤与差异分摊；接口限流为单实例内存窗口（未接 Redis 集群）、审计日志归档、性能压测基线脚本仅轻量。
7. 现实约束同 §24.2：真实支付渠道证书/回调、真实 LLM 与向量库、MinIO/RocketMQ/EMQX 集群联调、MES 硬件采集、原版 679 Vue 页面像素级复刻、生产密钥/HTTPS/监控、银行/发票/税务/SSO 资质、600+ 表历史数据清洗。



## Day 15 批次：安全收口与前端补齐（2026-12-20）

| 项 | 内容 |
| --- | --- |
| 安全收口 | 全局搜索按模块权限（`erp:material:`/`erp:client:`/`erp:so:`/`so:`/`prd:`）+ 角色菜单过滤；报表 JSON/CSV/Excel/原生 XLSX/图表输出复用字段级权限 HIDDEN/MASK；`erp::util::csv_escape` 统一防公式注入（= + - @ Tab CR 前置单引号）；清理约 50 处 `'000000'` 租户硬编码（租户一律取 `AuthContext`，`account_by_code`/`recalc_account` 按租户）；`CacheStore::set_nx/incr` 将防重放 nonce 与限流落 Redis |
| 前端补齐 | 顶栏全局搜索、销售订单自动预留按钮、成本结转按钮、AQL 抽样计划页、行级数据作用域页、事件死信管理页、操作日志详情弹窗与 CSV 导出；`DICT18` 61 键 × 6 语言 |
| 迁移与验收 | 迁移 `024_day15_frontend_pages_seed.sql`（页面 829~831 + 按钮 832~838 + 18 条菜单词条）；`phase20_test.py` 35/35、`e2e_phase17.py` 21/21；干净库 37 套 1,669 项全绿（后端 20 套 1,263 + 前端 17 套 406）；`cargo test` 18 项；最终干净库 671 表 / 371 菜单（6+92+273）/ 5,970 词条 995 键零缺失 |

## Day 16 批次：erp/wm 仓储核心 1:1 复刻（第一批，2026-12-21）

| 项 | 内容 |
| --- | --- |
| 范围依据 | `docs/coverage-matrix.json`：`erp/wm` 原版 58 Controller / 315 方法级接口；Day 16 前仅 11 控制器命中、精确匹配 0；本批按 Batch B 路线从缺口积分最高（409.5）的 `erp/wm` 开始 1:1 复刻 |
| 后端（12 Controller / 77 接口） | `WmWarehouseController` 12（list/export/tree/assignment departments+managers/get/edit/3d/create/update/regenerate-code/remove）；`WmStorageAreaController` 7；`WmStorageLocationController` 9（含 batch-generate `R行C列L层`）；`WmArrivalNoticeController` 10（含 submit/receive/close-remainder/proc）；`WmArrivalNoticeLineController` 6；`WmPutawayRuleController` 6 + `WmPutawayRecommendationController` 2（GET/POST 同源容量推荐）；`WmPickingRuleController` 6；`WmBarcodeController` 6；`MaterialCodeController` 1（code/resolve）；`WmSnController` 9（事实不可变/禁删/手工操作拒绝/label）；`WmInventoryReportController` 3（summary/aging/turnover）。全部参数绑定 + `AuthContext.tenant_id` 隔离；导出为原生 XLSX（复用 `xlsx.rs`）；错误走 `common/src/i18n.rs` 新增 34 个 `wm.*` 键 |
| 权限与种子 | 迁移 `025_day16_wm_master_seed.sql`：页面 840~848（/wm/warehouse、/wm/storage-area、/wm/storage-location、/wm/arrival-notice、/wm/putaway-rule、/wm/picking-rule、/wm/barcode、/wm/sn-archive、/wm/report）+ 按钮 850~881（`wm:warehouse:*`、`wm:storagearea:*`、`wm:storagelocation:*`、`wm:arrivalnotice:*`、`wm:putawayRule:*`、`wm:pickingRule:*`、`wm:barcode:*`、`wm:sn:*`）；`rbac.rs` 写接口按按钮权限点强制校验；六语言菜单词条 54 条；管理员/租户二管理员/仓管员授权 |
| 数据与基础修复 | 修复 `infra::sales_order::list` 未按 `tenant_id` 过滤（`/api/v1/erp/so/orderheader/list` 与 legacy `/erp/so/orderheader/list` 均按登录租户隔离）；`migrate_mysql_data.py` 默认表补 `wm_storage_area`（26 行，182 个库位不再悬空，业务数据表 25→26）；`/api/v1/erp/common/options` 增补 `categories` |
| 前端 | 新增 `poc/login-app/wm.js`（9 页面：仓库设置/库区/库位批量生成/到货通知/上架规则与推荐/拣货规则/条码/序列号档案/库存报表）+ `WM_TEXTS` 106 键 × 6 语言（`i18n.extend` 新增导出）+ `build.mjs`/`workspace.html` 接入；含英文与 RTL 验证 |
| 验收 | `phase21_test.py` 137/137；`e2e_phase18.py` 39/39；干净库 39 套 1,845 项全绿（后端 21 套 1,400 + 前端 18 套 445）；`cargo test` 18 项；最终干净库（迁移 001~025）671 表 / 412 菜单（6 目录 + 101 页 + 305 按钮）/ 6,024 词条 1,004 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据 |
| 覆盖变化 | 接口方法 561→639；精确匹配 19→96（+77）；控制器级命中 73→87（+14）；控制器级覆盖接口 672→754；`erp/wm`：控制器命中 11→25/58、接口命中 79→161、精确匹配 0→77、缺口 315→238、缺口积分 409.5→309.4；下一批继续 `erp/wm` 剩余（收货/检验/退货/生产收领退/委外/PDA/对账/估值等 33 Controller / 238 接口）或切入 `erp/prd` |
| 已知边界 | 到货通知 `submit` 在无流程引擎回调条件下直接置 `APPROVED`（保留 `select_flow_id` 与 `proc` 查询）；`receive` 仅生成/复用草稿收货单与行（收货过账/检验/上架属后续批次）；上架推荐未实现原始容量未知时的“占用未知”细分（统一按 measure unknown 拒绝）；SN 标签返回标签 JSON 负载（不生成二维码 PNG） |

## Day 17 批次：erp/wm 仓储核心 1:1 复刻（第二批，2026-12-21）

| 项 | 内容 |
| --- | --- |
| 范围依据 | `docs/coverage-matrix.json`：Day 16 后 `erp/wm` 仍缺 238 接口（缺口积分 309.4，全库第二）；本批继续 1:1 复刻「库存管控闭环 + 退料/交接 + 原码与追溯审计」，交付 10 Controller / 43 路由（精确匹配 +42，另有 1 条 `/api/v1/app/pda/wm/stocktaking/{id}/recount` 运行时按原版路径注册、扫描器因独立 `pda_router` 未识别） |
| 后端（10 Controller / 43 路由） | `WmStockTakingPlanController` 10（list/export/get/create/update/delete/generateLines/postAdjustment/submit/proc）；`WmStockTakingRecountController` 2（PUT `/wm/stocktaking/{id}/recount` + POST `/api/v1/app/pda/wm/stocktaking/{id}/recount`）；`WmStockReconciliationController` 7（latest-run/list/export/get/delete/reconcile/reconcile by material）；`WmValuationController` 3；`WmStockAlertController` 7（含 check 阈值扫描/收敛唯一有效预警/handle）；`WmMaterialReturnController` 5（list/issue-sources/target-locations/get/create）+ `WmMaterialReturnQualityController` 1（放行解冻）；`WmMaterialHandoverController` 3；`WmRawCodeLabelController` 2（物料 + 7 类单据标签）；`TraceRepairController` 3（runs/detail/audit，SHA-256 摘要校验）。实现于 `erp/wm_ops.rs`（约 3,200 行）；`routes.rs` 新增 `/api/v1/app/pda` 嵌套；`rbac.rs` 增补第二批按钮权限点与 PDA 复盘权限；`common/src/i18n.rs` 新增 21 个 `wm.*` 六语言错误键 |
| 关键业务规则 | 盘点：DRAFT/REJECTED 可改删、`generateLines` 快照账面/版本/期间流水数、盲盘掩码、实盘最多 4 位小数与 `countRevision` 乐观校验、`postAdjustment` 锁行校验身份/账面/流水数/预留并写 `STOCK_ADJUST` 流水+更新库存金额与 version；冲突回滚后自动标行/计划 `RECOUNT_REQUIRED` 并写审计，复盘重取快照（`count_revision+1`）后方可继续；`submit` 无引擎回调直接按审批通过落账置 `COMPLETED`。对账：账面 vs 流水净额，记录差异行与“缺库存行的流水维度”，写运行表。预警：`Σmax(库存-预留,0)` 对比阈值，分仓旧预警收敛为物料级唯一有效预警（`active_guard`），停用/清阈值自动关闭并写运行记录。退料：来源限定真实生产发料（PARTIAL/COMPLETED/EXECUTED），校验身份完整性（SN 需 `tracking_version≥2` 且数量=1）与可退量，输出 BOUND/REVIEW_REQUIRED；良品禁入隔离位、不良必须隔离位、报废按原库位；质量放行校验 DEFECT+COMPLETED、隔离流水与库存冻结版本后解冻。交接：源/目标库位与所属仓库/库区校验。标签：QR/CODE128/EAN13 回退 QR，按单据类型按钮权限校验。追溯审计：6 类差异、汇总最多 500 维度并标记 truncated、运行号 `AUDIT_`+32hex、报告 JSON 存库并做 SHA-256 完整性校验，带源单参数的在线审计按原版拒绝 |
| 权限与种子 | 迁移 `026_day17_wm_ops_seed.sql`：页面 882~887（/wm/stocktaking、/wm/reconciliation、/wm/valuation、/wm/material-return、/wm/handover、/wm/trace-audit）+ 按钮 890~902（`wm:stocktaking:add/edit/remove/export/recount`、`wm:reconciliation:export/edit/remove`、`wm:valuation:export`、`wm:materialReturn:add/qualityRelease`、`wm:materialHandover:add`、`wm:trace:audit`）+ 36 条六语言菜单词条；管理员/租户二管理员/仓管员授权 |
| 前端 | 新增 `poc/login-app/wm2.js`（6 页面：盘点计划含仓库→库区联动/明细录入/复盘/盲盘提示/过账/提交流程；库存对账最近运行+全量校验+明细；库存估值筛选/详情/导出；退料管理按仓库加载可退来源与目标库位/动态行/详情/质量放行；上料交接动态行/源目标库位；追溯审计物料筛选/发起审计/报告差异-汇总-缺口弹窗）+ `WM2_TEXTS` 66 键 × 6 语言 + `build.mjs`/`workspace.html` 接入；所有大整数 ID 以字符串透传避免 JS `Number()` 精度丢失 |
| 验收 | `phase22_test.py` 154/154；`e2e_phase19.py` 32/32；干净库 41 套 2,031 项全绿（后端 22 套 1,554 + 前端 19 套 477）；`cargo test` 18 项；最终干净库（迁移 001~026）671 表 / 431 菜单（6 目录 + 107 页 + 318 按钮）/ 6,060 词条 1,010 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据 |
| 覆盖变化 | 接口方法 639→682；精确匹配 96→138（+42）；控制器级命中 87→98（+11）；控制器级覆盖接口 754→806；`erp/wm`：控制器命中 25→36/58、控制器级接口命中 161→213、精确匹配 77→119、缺口 238→196、缺口积分 309.4→254.8、当前同模块接口 157→200；下一批继续 `erp/wm` 剩余 23 Controller / 196 接口（收货与明细、认证收货与冲回、生产收发、委外收发、PDA、SN 身份与追溯授权）或切入 `erp/prd` |
| 已知边界 | 盘点 `submit` 直接按审批通过落账（无外部流程引擎回调，`act_process_id` 为本地生成 `ST-{planId}-{flow}`）；实盘仅支持 4 位小数（与原版精度一致）；对账按库存行粒度比较账面与流水净额（不拆分历史期初）；预警可用量按 `Σmax(库存-预留,0)` 计算；退料仅覆盖草稿创建与质检放行，过账/隔离入库与 PDA 退料执行属后续批次；追溯审计为 ERP 单侧只读快照，不含 MES/质量已签署 DHR 联合核对 |

## Day 18 批次：erp/wm 仓储核心 1:1 复刻（第三批，2026-12-21）

| 项 | 内容 |
| --- | --- |
| 范围依据 | `docs/coverage-matrix.json`：Day 17 后 `erp/wm` 仍缺 196 接口（缺口积分 254.8）；本批继续 1:1 复刻「收货入库闭环 + PDA 作业」，交付 4 个 Controller / 38 条新增路由（25 ERP 收货 + 13 PDA），同时把 Day 17 的 PDA 复盘路由迁入顶层 `pda.rs` 模块（`/api/v1/app/pda` 对应原版 `/app/pda/...`），扫描器精确匹配 +39 |
| 后端（4 Controller / 38 新增路由） | `WmMaterialReceiveController` 13（list/export/get/create/update/delete/submit/shelf/execute/serial-location/proc/purchase-writeback GET+PUT）；`WmMaterialReceiveLineController` 6（list/export/get/create/update/delete）；`WmMaterialReceiveDetailController` 6（list/export/get/create/update/delete）；`pda.rs` 顶层模块：`AppPdaReceiveController` 5（todo/get/line confirm/shelf/finish）、`AppPdaStocktakingController` 6（todo/create/get/generateLines/line count/post，复用 `wm_ops` 盘点核心）、`WmStockTakingRecountController` PDA 复盘入口、`AppPdaBasedataController` 1（sync）、`AppPdaTodoController` 1（summary）。实现于 `erp/wm_recv.rs`（约 2,200 行）与 `pda.rs`；`routes.rs` 改挂 `pda::router()`；`rbac.rs` 补收货/行/明细与 PDA 读写按钮权限及 `/api/v1/app/pda/` 读 `wm:` 前缀要求；`common/src/i18n.rs` 新增 8 个 `wm.*` 六语言错误键 |
| 关键业务规则 | 收货状态链 `DRAFT/REJECTED → APPROVED → SHELVED → FINISHED`：`submit` 无引擎回调时直接审批通过并保存 `RC-{id}-{flow}`；`shelf` 支持默认库位或按行库位覆盖，缺明细自动按行生成、校验行数量=明细合计、库位启用未冻结且同仓、IQC 拦截（通知行或收货头 IQC 非 QUALIFIED）；`execute` 按明细（无则按行）过账：序列号物料强制 SN 且数量=1、找/建库存并加权平均成本、写 `RECEIVE_IN` 流水、SN 置 `IN_STOCK` 绑定库存与库位、到货通知行累加 received_qty 并推进通知状态、采购行回写 received_quantity/receive_status 与订单状态并记 `wm_purchase_receive_writeback` COMPLETED（GET 返回状态，PUT 幂等重试）；`serial-location` 仅 FINISHED 且序列号明细允许改库位；行/明细仅草稿收货单可改删；PDA 盘点实盘支持 4 位小数与 `countRevision` 乐观锁 |
| 权限与种子 | 迁移 `027_day18_wm_receive_pda_seed.sql`：页面 888 收货入库（`/wm/receive`）、889 PDA 作业台（`/wm/pda`）+ 按钮 903~909（`wm:receive:add/edit/remove/export/submit/shelf/execute`）与 910 `wm:basedata:sync`、911 `wm:pda:todo` + 12 条六语言菜单词条；管理员/租户二管理员/仓管员授权，不授 buyer |
| 前端 | 新增 `poc/login-app/wm3.js`（2 页面：收货入库列表/新增编辑草稿动态行/提交流程弹窗/上架确认按行选库位/执行入库/详情含行与明细与流程实例/导出/删除；PDA 作业台待办汇总卡片/基础数据计数与同步按钮/收货待办表/盘点待办表）+ `WM3_TEXTS` 36 键 × 6 语言 + `build.mjs`（14 文件）/`workspace.html` 接入 |
| 验收 | `phase23_test.py` 104/104；`e2e_phase20.py` 22/22；干净库 42 套 2,157 项全绿（后端 23 套 1,658 + 前端 20 套 499）；`cargo test` 18 项；最终干净库（迁移 001~027）671 表 / 442 菜单（6 目录 + 109 页 + 327 按钮）/ 6,072 词条 1,012 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据 |
| 覆盖变化 | 接口方法 682→720（+38）；精确匹配 138→177（+39）；控制器级命中 98→105（+7）；控制器级覆盖接口 806→845；`erp/wm`：控制器命中 36→40/58、精确匹配 119→158、缺口 196→157、缺口积分 254.8→204.1、当前同模块接口 200→224；下一批继续 `erp/wm` 剩余 18 Controller / 157 接口（检验/认证收货与冲回、生产收领退、委外收领、PDA 其他作业、SN 身份与追溯授权等）或切入 `erp/prd` |
| 已知边界 | 收货 `submit` 直接审批通过（无外部流程引擎回调，流程实例 `RC-{id}-{flow}` 存于 `attr1`）；IQC 仅按状态字段拦截不生成检验单；序列号收货一行一 SN；采购回写由执行入库触发记 COMPLETED，无后台补偿 worker；PDA 盘点为在线调用 ERP 盘点核心（无离线队列）；PDA 基础数据为租户级全量快照 |

## Day 19 批次：erp/wm 生产物流与批次管理 1:1 复刻（第四批，2026-12-21）

| 项 | 内容 |
| --- | --- |
| 范围依据 | `docs/coverage-matrix.json`：Day 18 后 `erp/wm` 仍缺 157 接口（缺口积分 204.1）；本批继续 1:1 复刻「生产发料 + 生产入库 + 批次管理」，交付 3 个 Controller / 30 条原版路径接口（批次管理 12 + 生产发料 10 + 生产入库 7 + 普通生产入库 1） |
| 后端（3 Controller / 30 接口） | `WmBatchController` 12（list/export/get/add/edit/remove/code/{batchCode}/createBatch/updateQuantity/changeStatus/checkExpiry/{id}/label，实现于 `erp/wm_batch.rs`）；`WmProductionIssueController` 10（list/export/get/create/update/remove/execute/availableStock/availableStockBatch/workOrderLines/{woId}）、`WmProductionRecptController` 7（list/export/get/create/update/remove/execute）与 `WmProductionRecptOrdinaryController` 1（`productionrecpt-ordinary/execute/{recptId}`，实现于 `erp/wm_prod.rs`）；`rbac.rs` 增补 `batch`/`productionissue`/`productionrecpt(-ordinary)` 按钮权限映射；`common/src/i18n.rs` 新增 17 个 `wm.*` 六语言错误键 |
| 关键业务规则 | 批次：`createBatch` 强制 `command_id`（`wm_batch_number_receipt` 指纹幂等回放）、内部批次号仅按 `BATCH_NO` 规则（工单冻结快照 → 物料 `batch_rule_id` → 默认规则）由 `wm_serial_sequence` 发号（前缀/日期/流水/校验位/重置周期），供应商仅按 ID 或编码从 `bd_vendor` 绑定，身份字段与累计数量不可改、删除固定拒绝，`checkExpiry` 标记到期 ACTIVE→EXPIRED。生产发料：新建行绑定工单 MRP 需求明细（倒冲行跳过），手工无工单允许手工行；编辑保留 `line_id`、已领行不可删、不可改绑；执行 CREATED/PARTIAL→EXECUTING CAS，逐行按 `current_qty` 校验欠领上限与需求未领余额，FEFO（过期→入库→stockId）跨批次扣库存并结转成本、累加批次 `issued_qty`、写 `PRODUCTION_ISSUE` 流水，回写行已领/欠领/状态与需求明细已发/欠料，全部领满 COMPLETED 否则 PARTIAL；可用量按冻结/过期/ACTIVE 批次过滤并支持批量汇总。生产入库：同一工单仅一张有效入库单且不得已有入库流水；本次待入库量 = `completed_qty - Σ已审核报工 reported_qty`（当已审核报工已覆盖完成量时取 `good_qty` 并校验报废一致）；执行草稿→EXECUTING→EXECUTED 并幂等重放；无批次时自动登记 `PRD_WORK_ORDER` 成品批次；找/建库存按标准成本入账并写 `PRODUCTION_IN` 流水；序列号管理（严格追踪）成品拒绝普通入口；普通入口仅接受空/`{}` 载荷 |
| 权限与种子 | 迁移 `028_day19_wm_prod_batch_seed.sql`：页面 925 生产发料（`/wm/production-issue`）、926 生产入库（`/wm/production-receipt`）、927 批次台账（`/wm/batch-ledger`，避开 Day17 已占用 890~902 按钮 ID）+ 按钮 928~940 共 13 个（`wm:productionissue:add/edit/remove/export/query`、`wm:productionrecpt:add/edit/remove/export/query`、`wm:batch:query/export/remove`）+ 18 条菜单六语言词条；管理员/租户二管理员/仓管员授权 |
| 前端 | 新增 `poc/login-app/wm4.js`（3 页面：生产发料列表/按工单 ID 带出 BOM 领料行/动态行/执行领料/详情；生产入库列表/仓库→库位联动草稿/执行入库与普通执行/详情含批次；批次台账列表/规则登记/状态变更/标签/详情/过期校验）+ `WM4_TEXTS` 44 键 × 6 语言 + `build.mjs`（15 文件）/`workspace.html` 接入 |
| 验收 | `phase24_test.py` 107/107；`e2e_phase21.py` 23/23；干净库 45 套 2,287 项全绿（后端 24 套 1,765 + 前端 21 套 522）；`cargo test` 18 项；最终干净库（迁移 001~028）671 表 / 458 菜单（6 目录 + 112 页 + 340 按钮）/ 6,090 词条 1,015 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据 |
| 覆盖变化 | 接口方法 720→750（+30）；精确匹配 177→207（+30）；控制器级命中 105→108（+3；WmBatch 资源此前已命中）；控制器级覆盖接口 845→863；`erp/wm`：控制器命中 40→43/58、精确匹配 158→188、缺口 157→127、缺口积分 204.1→165.1、当前同模块接口 224→254；下一批继续 `erp/wm` 剩余 15 Controller / 127 接口（认证收货四件套与冲回、委外收发、PDA 其他作业、SN 身份预留/退役/别名与序列选择/追溯授权等）或切入 `erp/prd` |
| 已知边界 | 严格追踪产品生产入库仅拒绝普通入口（MES 完工清单/序列号逐件入账属后续）；生产发料未实现工单补领（SUPPLEMENT）与缺货关闭；FEFO 未接预留分配（仅校验净可用量）；阶段/最终补差入库（`stage_source_id`）拒绝；批次累计已发量以 `issued_qty <= quantity` 为守卫（未重放采购收货证明哈希校验） |

## Day 20 批次：erp/wm PDA 仓储执行 1:1 复刻（第五批，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围依据 | `docs/coverage-matrix.json`：Day 19 后 `erp/wm` 仍缺 127 接口（缺口积分 165.1）；本批继续 1:1 复刻 PDA 仓储执行，交付 4 个原版 PDA Controller / 18 接口（AppPdaIssue 4、AppPdaReturn 4、AppPdaHandover 4、AppPdaTransfer 6），统一挂 `/api/v1/app/pda/wm/...` |
| 后端（`erp/wm_pda.rs`） | 发料：todo/detail/pick（真实库位与批次校验、定位库存行、写入行快照并复用 `execute_issue_core` 指定行 FEFO 扣库与需求回写）/finish（缺货声明 SHORT_CLOSED 关闭）；退料：todo/detail/line confirm（累计实退与扫描批次/SN 校验）/finish（GOOD/DEFECT 按原发料成本回库写 RETURN_IN 并回减批次 issued_qty、SCRAP 写 SCRAP 流水库存不变）；交接：todo/detail/line confirm/sign（按行双库位转账面成本写 TRANSFER_OUT/IN 双向 related_tx_id，签收人时间与幂等）；移库：todo/detail/line takeoff（源库位与数量校验、可用量检查、置 TAKEN_OFF）/shelf（目标库位集合校验并执行跨仓移库）/takeoff cancel（清空下架恢复 APPROVED）/execute（APPROVED 直接执行与幂等重放）。共享 `move_stock` 按 FEFO 扣减并结转成本、写双向流水、目标库存找或建；`common/src/i18n.rs` +16 个 `wm.pda_*` 键；`rbac.rs` 映射 issue/return/handover/transfer 写权限并新增 `wm:materialReturn:edit`、`wm:materialHandover:edit`、`wm:transfer:cancelTakeoff` |
| 权限与种子 | 迁移 `029_day20_wm_pda_exec_seed.sql`：页面 941 PDA 执行台（`/wm/pda-exec`）+ 按钮 942~944 + 6 条菜单六语言词条；管理员/租户二管理员/仓管员授权 |
| 前端 | 新增 `poc/login-app/wm5.js`（PDA 执行台 1 页 4 标签页：待办列表/搜索/分页/进度 + 发料拣货/退料核销完成/交接核销签收/移库下架撤销上架执行弹窗）+ `WM5_TEXTS` 39 键 × 6 语言 + `build.mjs`（16 文件）/`workspace.html` 接入 |
| 验收 | `phase25_test.py` 72/72；`e2e_phase22.py` 15/15；干净库 47 套 2,374 项全绿（后端 25 套 1,837 + 前端 22 套 537）；`cargo test` 18 项；最终干净库（迁移 001~029）671 表 / 462 菜单（6 目录 + 113 页 + 343 按钮）/ 6,096 词条 1,016 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据 |
| 覆盖变化 | 接口方法 750→768（+18）；精确匹配 207→225（+18）；控制器级命中 108（863 接口）；`erp/wm`：精确匹配 188→206、缺口 127→109、缺口积分 165.1→141.7；下一批继续 `erp/wm` 剩余 15 Controller / 109 接口（认证收货四件套与冲回、委外收发、PDA 销售出库与移交、SN 身份/序列选择/追溯授权等）或切入 `erp/prd` |
| 已知边界 | PDA 移库/交接仅处理非 SN 且 `tracking_version<2` 的普通库存（严格 SN 逐件扫码与库存占用锁未接）；移库下架为校验不冻结，执行时重新 FEFO 扣减；未强制 `X-Idempotent-Key`/`WmPdaCommand` 命令回执（以状态机与行幂等防重）；退料 DEFECT 未单独建隔离区质检流转；移库/交接审批状态需外部置 APPROVED（或通用调拨草稿执行） |

## Day 20 补充：PDA 销售出库（完善第五批 PDA 仓储执行，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | 补齐第五批 PDA 执行的销售出库场景：`AppPdaSalesIssueController` 5 接口（挂 `/api/v1/app/pda/wm/sales-issue/...`）：`GET todo`（CONFIRMED 待办，返回完整明细 VO 列表）、`GET {issueId}`（明细 + 动态 `planHash` + 每行已核对/待核对量）、`PUT {issueId}/lines/{lineId}/location`（仅接受 `{locationCode}` 单键，校验库位启用未冻结与可用量，更新行库位并重算 planHash）、`POST {issueId}/scan`（`X-Idempotent-Key` 头必填；`commandId`/`protocolVersion=1`/`planHash` 校验；普通物料限制；物料码/库位/批次匹配；本次数量 4 位小数且累计不超计划；库位可用量校验；命令回执写入 `wm_pda_sales_issue_command`，同命令同意图重放、异意图报冲突）、`POST {issueId}/complete`（全部行核对完成后：若原单无 `WM_SALES_ISSUE` 出库流水则按库位 FEFO 扣库并写 `SALES_OUT` 流水，若 ERP 确认已过账则不再重复扣库；置单 COMPLETED 并保存命令回执，幂等重放，重复完成新命令报 ALREADY_COMPLETED） |
| 权限与错误键 | `rbac.rs` 将准备库位映射 `erp:issue:edit`、扫码/完成映射 `erp:issue:complete`；`common/src/i18n.rs` 新增 6 个 `wm.pda_sales_*` 六语言键（静态 240）；无新增菜单/迁移，静态库仍为 462 菜单（6+113+343）/ 6,096 词条 1,016 键 |
| 前端 | `wm5.js` 新增第 5 个「销售出库」标签页：待办列表、弹窗准备库位、扫码核对（自动生成 ≤36 字符 commandId + X-Idempotent-Key）、完成出库与错误提示；`WM5_TEXTS` 扩至 49 键 × 6 语言 |
| 验收 | `phase26_test.py` 38/38（planHash 变更/命令幂等重放/冲突/数量超限/物料码与库位不符拒绝/未核对完成拒绝/ERP 已过账不重复扣库/PDA 完成过账写 SALES_OUT/序列物料拒绝/buyer 403/keeper 准备库位/t2admin 隔离）；`e2e_phase23.py` 12/12（销售出库标签页准备库位→扫码核对→完成 + 英文/RTL）；后端 26 套 1,875 项、前端 23 套 549 项、`cargo test` 18 项通过 |
| 覆盖变化 | 接口方法 768→773（+5）；精确匹配 225→230（+5）；控制器级命中 108（863 接口）；`erp/wm` 精确匹配 206→211、缺口 109→104、缺口积分 141.7→135.2 |
| 已知边界 | 仅支持普通物料（非 SN/非严格追踪），原版严格 SN 适配器、OQC 放行 `shipmentOqcRequired` 流程、逐用户核对隔离（当前按单据汇总已核对量）与计划下载证据包/哈希链未实现；ERP 确认已过账的单据在 PDA 完成时不重复扣库（与当前 ERP confirm 语义对齐） |

## Day 21 批次：erp/wm 台账/预留/可供量/单据原版路径闭环（2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | Batch B-6 继续 `erp/wm`：9 个 Controller / 58 条原版路径接口 —— WmMaterialStockController 7（列表/导出/详情/分类库存 + 新增/修改/删除按原版拒绝）、WmMaterialStockTxController 6（列表/导出/详情 + 三直写拒绝）、WmStockReservationController 5（明细/汇总/FIFO 手工销售预留/释放/可用量）、WmStockAvailabilityController 1（`STOCK_ELIGIBILITY_V3` 可供解释）、WmWarehouseTwinController 2（孪生快照 + STOCK/SN 单项）、WmMiscIssueController 7 / WmMiscRecptController 7（CRUD + 导出 + 执行过账幂等/缺料回滚）、WmTransferController 10（CRUD + 导出 + 提交审批/proc + 执行过账 + 撤销下架）、WmSalesIssueController 13（CRUD + 导出 + 提交/确认/完成 + OQC 申请/查询/复检 + 拣货更正 + 严格 SN 出库 + 禁重复扣库） |
| 权限与词条 | `rbac.rs` 原版按钮权限映射并兼容旧 `erp:stock:*`/`erp:issue:*`/`wm:issue:*`/`wm:recpt:*` 权限点；`common/src/i18n.rs` 新增 72 个 `wm.*` 六语言键（静态 294→366）；无新增菜单/迁移，静态库仍为 462 菜单（6+113+343）/ 6,096 词条 1,016 键 / 671 表 |
| 前端 | 新增 `wm6.js`：库存台账行「可用量」弹窗（在库/预留/合格/冻结/过期与逐批原因）、仓库设置行「孪生」弹窗（库位统计/库区库位状态/库存明细）；`WM6_TEXTS` 21 键 × 6 语言；`build.mjs` 复制 17 个文件、`workspace.html` 引用 `wm6.js`；既有单据页保持旧 REST 路径不变 |
| 验收 | `phase27_test.py` 123/123（58 接口正反路径、OQC 凭证状态机、拣货更正、严格 SN `wm_document_sn` 占用互斥、预留 FIFO/释放、租户隔离与 buyer 403）；`e2e_phase24.py` 18/18（zh/en/ur RTL + 2 弹窗 + 5 个既有单据页回归）；干净库后端 27 套 1,998 项 + `cargo test` 18 项全绿；前端 24 套 567 项中 23 套顺序通过，`e2e_phase22.py` 整套顺序运行时偶发 toast 等待超时（与 Day 20 相同，单独复验 15/15 通过） |
| 覆盖变化 | 接口方法 773→831（+58）；精确匹配 230→288（+58）；控制器级命中 108（863 接口）；`erp/wm` 精确匹配 211→269/315（85.4%）、缺口 104→46、缺口积分 135.2→59.8；剩余 46 接口：认证收货与冲回 17、委外收发 19、SN 身份剩余/序列选择/追溯授权/收货金额更正 10 |
| 已知边界 | 预留台账不处理 `RETURN_RESERVE` 正恢复（遇历史恢复流水失败关闭）；调拨撤销下架按原版归位凭据结构校验并清空 `takeoff_qty`，未重建 PDA 下架占用流水；OQC 检验结果原版经 MQTT 回写，本实现保留 `wm_sales_issue_oqc` 凭证表与 QUALIFIED 门禁，由外部/测试直接落库；严格 SN 仅支持整件（1 件 = 1 SN）；销售出库拣货更正的 `detail_version` 采用行内容确定性摘要并在详情行返回；成本字段脱敏与估值/金额更正权限联动尚未包含收货金额更正独立审计表关联 |

## Day 22 批次：erp/wm SN 身份/序列冻结/追溯授权/收货金额更正（2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | Batch B-7 继续 `erp/wm`：4 个 Controller / 10 条原版接口 —— SerialIdentityController 3（`POST /sn/reserve` 手工 ERP_MANUAL 发号、`POST /sn/{id}/retire` 退休、`POST /sn/{id}/aliases` 外部别名）、WmSerialSelectionController 2（`POST /serial-selections`、`GET /serial-selections/version`）、WmTraceAuthorizationController 3（`POST/GET /trace-authorization/production-lot`、`POST /trace-authorization/backflush-reservation`）、WmReceiptAmountCorrectionController 2（`POST /receipt-amount-correction`、`GET /receipt-amount-correction/{txId}`） |
| 数据与审计 | 写入 `wm_serial_reservation`、`wm_sn`、`wm_serial_sequence`、`wm_serial_lifecycle_command`、`wm_sn_alias`、`wm_trace_posting_group`、`wm_document_sn`、`wm_batch`、`wm_trace_outbox`、`wm_trace_material_reservation[_line]`、`wm_receipt_amount_correction`；哈希沿用原版长度前缀 SHA-256（`TraceHashes.fingerprint` 与服务 `hash(prefix, …)` 帧），所有 SQL 参数绑定并按租户隔离；`wm_stockx.rs` 库存流水投影接入 `amount_corrected`/`amount_correction_id`/`corrected_tx_amount`/`amount_difference` |
| 权限与词条 | `rbac.rs` 新增 SN/序列选择/追溯授权/金额更正写映射并在处理器内做原版细粒度权限校验；`i18n.rs` 新增 118 个 `wm.*` 六语言键（静态 366→484）；无新增迁移/菜单，静态库保持 462 菜单（6+113+343）/ 6,096 词条 1,016 键 / 671 表 |
| 前端 | 新增 `wm7.js`：序列号档案页「手工发号」弹窗、REGISTERED+ERP_MANUAL 行「别名」/「退休」弹窗；`WM7_TEXTS` 16 键 × 6 语言；`wm.js` 状态筛选新增 REGISTERED/RETIRED；`build.mjs` 复制 18 个文件、`workspace.html` 引用 `wm7.js` |
| 验收 | `phase28_test.py` 79/79；`e2e_phase25.py` 12/12（zh/en/ur RTL）；干净库后端 28 套 2,077 项 + `cargo test` 18 项全绿；前端 25 套 579 项中 23 套顺序通过，e2e_phase14（在线用户刷新 1 项）与 e2e_phase22（已知等待超时）整套顺序运行时偶发失败，单独复验分别 22/22、15/15 通过 |
| 覆盖变化 | 接口方法 831→841（+10）；精确匹配 288→298（+10）；控制器级命中 111（870 接口）；`erp/wm` 精确匹配 269→279/315（88.6%）、缺口 46→36、缺口积分 59.8→46.8；剩余 36 接口仅认证收货四件套与冲回 17 + 委外发料/收货 19 |
| 已知边界 | 序列选择源单摘要采用行 JSON 内容摘要（字段变化即视为新版本，不含原版 50+ 字段白名单裁剪）；production-lot 与 backflush 的 outbox 事件为 PENDING 落库，未启动外发投递消费者；金额更正按首版原版口径仅处理 RECEIVE_IN 且原金额 0 的单行单分配流水，不处理后续消费后的追补；`wm_trace_repair`/`wm_trace_audit` 等审计运行端点不在本批范围 |

## Day 23 批次：erp/wm 委外发料 / 委外收货（2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | Batch B-8 继续 `erp/wm`：2 个 Controller / 19 条原版接口 —— WmSubcontractIssueController 6（`GET /sc-issue/list/{subcontractId}`、`GET /sc-issue/{issueId}`、`GET /sc-issue/suggest/{subcontractId}`、`POST /sc-issue`、`DELETE /sc-issue/{issueId}`、`PUT /sc-issue/post/{issueId}`）、WmSubcontractReceiveController 13（列表/详情/库位/处置视图/登记处置/处置后续收货/补货SN/创建/删除/补建IQC/序列读取与保存/过账） |
| 数据与审计 | 写入 `wm_subcontract_issue[_line]`、`prd_subcontract_bom_line.issued_qty`、`wm_material_stock`、`wm_material_stock_tx`（SUBCONTRACT_ISSUE/SUBCONTRACT_RECEIVE）、`prd_subcontract`（RELEASED/IN_PROGRESS/COMPLETED、actual_qty、wo_id）、`prd_work_order`（WO-SC- 自动工单）、`wm_trace_outbox`（委外逐件发号请求）、`wm_subcontract_receive`、`wm_batch[_number_receipt]`、`wm_sn`、`wm_trace_posting_group`、`wm_document_sn`、`wm_serial_reservation`、`qc_iqc`、`qc_subcontract_iqc`、`wm_subcontract_disposition[_sn/_receipt]`；哈希沿用长度前缀 SHA-256 指纹，全部 SQL 参数绑定并按 `AuthContext.tenant_id` 隔离 |
| 权限与词条 | `rbac.rs` 新增 `/wm/sc-issue` 与 `/wm/sc-receive` 写映射（原版 `prd:subcontract:issue` / `prd:subcontract:receive`，兼容 `prd:subcontract:edit` 与 `wm:subcontractIssue:*` / `wm:subcontractReceive:*`），处理器内按权限集合二次校验；`i18n.rs` 新增 91 个 `wm.*` 六语言键（静态 484→575）；无新增迁移/菜单，静态库保持 462 菜单（6+113+343）/ 6,096 词条 1,016 键 / 671 表 |
| 前端 | 新增 `wm8.js`：委外加工单列表行「委外收发」弹窗（备料建议一键建发料单、发料/收货过账、库位选择新建收货单、补建检验、删除草稿）；`WM8_TEXTS` 30 键 × 6 语言；`business.js` 委外加工 `rowActions` 接入；`production_docs.rs` 委外订单选择列补 `target_warehouse_id/target_warehouse_name`；`build.mjs` 复制 19 个文件、`workspace.html` 引用 `wm8.js` |
| 验收 | `phase29_test.py` 100/100；`e2e_phase26.py` 11/11（zh/en/ur RTL）；干净库后端 29 套 2,177 项 + `cargo test` 18 项全绿；前端 26 套 590 项：25 套顺序通过（575 项），`e2e_phase22` 顺序运行已知 flake 单独复验 15/15 通过 |
| 覆盖变化 | 接口方法 841→860（+19）；精确匹配 298→317（+19）；控制器级命中 113（889 接口）；`erp/wm` 精确匹配 279→298/315（94.6%）、缺口 36→17、缺口积分 46.8→22.1；剩余 17 接口仅认证收货四件套与冲回（WmCertifiedArrivalNotice 3 / Draft 3 / Posting 2 / Recovery 1 / WarehouseRead 8） |
| 已知边界 | IQC 由 ERP 侧直接落 `qc_iqc` + `qc_subcontract_iqc`（PENDING），不经过 MES 工序/抽样模板明细生成；处置数量按基本单位 4 位小数校验；委外补货发号复用 `reserve_identities` 规则窗口（需物料 `sn_rule_id` 或默认 PRODUCT_SN 规则），无 MES 消费者所以 `wm_trace_outbox` 发号事件仅 PENDING；CANCELLED 订单不可见入库单删除按原版仅 DRAFT 规则；`/sc-issue/post` 严格单件发料路径按冻结 `wm_document_sn` 逐件扣库，但原版串行并发 MQ 锁以数据库行锁近似 |


## Day 27 批次：erp/bd 基础资料全量 1:1 复刻（B-10，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | 原版 `erp/bd` 18 个 Controller / 143 接口全部落地：供应商、客户、物料分类、计量单位、车间、工位、工序、序列号规则、分类属性、物料供应商、物料属性值（97 接口）+ BOM 主表/明细/替代料（29 接口）+ 工艺路线（12 接口）+ 物料供应商价格报表（5 接口）；补充 erp/po 6 + erp/dashboard 1 |
| 后端 | 新增 `bd_master.rs`（通用主数据引擎 BillSpec 配置 + 13 类主数据/扩展接口）、`bd_engineering.rs`（BOM 递归展开/成本卷算/树/反查/版本激活/复制、工艺路线）、`bd_report.rs`（价格对比/排名/趋势/供应商物料/导出）；`bill.rs` 增加 `update_root`、`remove_many` 并修复状态列重复插入 |
| 验收 | `phase36_test.py` 96/96；`cargo test -p hede_ERP_api` 22/22；`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 全绿 |
| 覆盖 | `current_routes` 976→1,121（+145）；精确匹配 433→578（+145）；`erp/bd` 5→143/143（100%，缺口 138→0，缺口积分 179.4→0）；控制器级命中 122→136（1,065 接口） |
| 口径 | `coverage_matrix.py` 新增 T1/T2/T3 分层、模板化 CRUD 识别、异路径功能等价与排除/轻量清单：必须 1:1 2,001 / 保持轻量 515 / 明确不复刻 159；T1 核心精确匹配 573/872（65.7%） |


## Day 28 批次：erp/pu 采购全量原版路径（P-5，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `erp/pu` 15 Controller / 114 接口：采购订单 14、采购申请 12、采购合同 10、采购发票 19、采购退货 14、供应商评价 10、采购报表 3、认证采购 17、销售采购联动 12、订单行 2、直采 1 |
| 后端 | 新增 `pu.rs`：复用 `purchase_docs` 合同/发票/退货/评价 BillSpec 与 `purchase`/`requisition` 订单/申请处理器；补原版路径包装、XLSX 导出、供应商评价计算、采购报表、认证与销售采购轻量闭环；`purchase.rs`/`requisition.rs` 兼容原版 `orderQuantity`/`applyQuantity` 行字段 |
| 验收 | `phase37_test.py` 62/62；`cargo test -p hede_ERP_api` 22/22；`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 全绿 |
| 覆盖 | `current_routes` 1,121→1,235（+114）；精确匹配 692→692（+114）；`erp/pu` 0→114/114（100%）；T1 核心 687/872（78.8%）；控制器级命中 136→139（1,080 接口） |


## Day 29 批次：erp/fin 财务全量原版路径（F-1，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `erp/fin` 17 Controller / 81 接口：GL 科目/凭证/期间/汇率、财务报表、固定资产分类/卡片/折旧/处置、收款/结算/ARAP、关账、成本与支付回调 |
| 后端 | 新增 `fin.rs`：复用 `bill` 引擎与 `finance_docs` 汇率/资产 BillSpec；补充 GL 凭证过账/反过账/作废、期间生成/锁定/重开/关账、报表 SQL、资产折旧/处置、结算/ARAP、关账/成本轻量闭环 |
| 验收 | `phase38_test.py` 62/62；`cargo test -p hede_ERP_api` 22/22；`phase37_test.py` 62/62、`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 全绿 |
| 覆盖 | `current_routes` 1,235→1,316（+81）；精确匹配 692→773（+81）；`erp/fin` 0→81/81（100%）；T1 核心 768/872（88.1%）；控制器级命中 139→144（1,098 接口） |


## Day 30 批次：erp/so 销售全量原版路径（S-1，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `erp/so` 9 Controller / 72 接口：销售订单补充、客户订单、报价、合同、价格表、退货、发票、销售报表、价格解析 |
| 后端 | 新增 `so.rs`：复用 `sales_docs` 报价/合同/价格表/退货/发票 BillSpec 与 `sales_order` 订单处理器；补订单导出/履约/价格解析/流程/提交/删除、报价转订单、合同提交终止、退货/发票业务动作与报表 |
| 验收 | `phase39_test.py` 47/47；`cargo test -p hede_ERP_api` 22/22；`phase38_test.py` 62/62、`phase37_test.py` 62/62、`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 全绿 |
| 覆盖 | `current_routes` 1,316→1,379（+63）；精确匹配 773→836（+63）；`erp/so` 9→72/72（100%）；T1 核心 831/872（95.3%）；控制器级命中 144→147（1,107 接口） |


## Day 31 批次：erp/prd 剩余 41 接口（P-6，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | 排程 V1/V2 24、缺料风险 2、工单物料补料 6、工单补制 5、追踪策略 2、生产报表 2 = 41 接口 |
| 后端 | 新增 `prd_ext.rs`：排程计划/任务/发布/校验/比较、V2 能力/策略/窗口/事实、缺料预测、补料候选/仓库/撤回、补制审批/取消、追踪策略、生产报表 |
| 验收 | `phase40_test.py` 40/40；`cargo test -p hede_ERP_api` 22/22；`phase39_test.py` 47/47、`phase38_test.py` 62/62、`phase37_test.py` 62/62、`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 全绿 |
| 覆盖 | `current_routes` 1,379→1,420（+41）；精确匹配 836→877（+41）；`erp/prd` 99→140/140（100%）；**T1 核心 872/872（100%）**；控制器级命中 147→149（1,115 接口） |


## Day 32 批次：AI 流程编排（A-1，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `flow` 2 Controller / 22 接口：FlowController 18 + FlowInstanceController 4 |
| 后端 | 新增顶层 `flow.rs`：流程定义 CRUD、节点类型/模板、发布/下线、运行/测试/停止、Webhook、版本与实例节点/重试 |
| 验收 | 手工冒烟 7 项关键路径全部 200；`cargo test -p hede_ERP_api` 22/22 |
| 覆盖 | `current_routes` 1,420→1,442（+22）；精确匹配 877→899（+22）；`flow` 0→22/22（100%） |


## Day 33 批次：erp/sch 排班考勤（H-1，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `erp/sch` 13 Controller / 109 接口：排班计划、员工排班、班组、班次、节假日、打卡规则、考勤、请假/外勤/补卡、员工资质、App 考勤 |
| 后端 | 新增 `sch.rs` / `app_sch.rs`：10 类主数据 BillSpec CRUD/导出、计划发布/关闭/矩阵、考勤日历/人脸标记、批量节假日、班组重叠、申请审批、证书/技能与 App 打卡/今日状态/我的排班 |
| 验收 | 手工冒烟核心 10 类主数据与 App 7 个接口全部 200；`cargo test -p hede_ERP_api` 22/22 |
| 覆盖 | `current_routes` 1,442→1,551（+109）；精确匹配 899→1,008（+109）；`erp/sch` 0→109/109（100%）；T2 136/1,129 |


## Day 34 批次：admin 应用与后台管理（AD-1，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `admin` 10 Controller / 40 接口：App 认证、工作台、模块总览、PDA 追溯、扫码搜索、死信、首页、物料追溯 |
| 后端 | 新增 `admin.rs`：App JWT 登录/信息/绑定，工作台与模块统计，物料批次/身份/召回/反查，扫码与全局搜索，死信重投/删除，首页与验证码 |
| 验收 | 手工冒烟 App 登录/信息/工作台/总览/追溯/死信/首页/验证码全部 200；`cargo test -p hede_ERP_api` 22/22 |
| 覆盖 | `current_routes` 1,551→1,587（+36）；精确匹配 1,008→1,044（+36）；`admin` 4→40/40（100%）；T2 172/1,129 |


## Day 35 批次：station 工位站控（ST-1，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `station` 11 Controller / 41 接口：安灯、检验、过站报工、SN 绑定、SOP、设备管理、扫码追溯、烧录准备、IPQC 证据、标签、上料、派工、阶段放行、心跳 |
| 后端 | 新增 `station.rs`：基于 `mes_station_*` / `pro_*` / `mes_material_load` 等表实现工位站控业务 |
| 验收 | 手工冒烟 12 类关键路径全部 200；`cargo test -p hede_ERP_api` 22/22 |
| 覆盖 | `current_routes` 1,587→1,628（+41）；精确匹配 1,044→1,085（+41）；`station` 0→41/41（100%）；T2 213/1,129 |


## Day 38–40 批次：T2/T3 真实表查询 + 全量回归收口（WF-2 / BC-1 / T3，2026-12-23）

| 项 | 内容 |
| --- | --- |
| 范围 | `workflow_core.rs`：workflow 核心 14 类资源 + identity 接 `wf_*`/`sys_*` 真实表（任务 complete/claim、DELETE 软删）；`biz_core.rs`：system 9 类 → `sys_*`、mes 9 类 → `eq_*`/`pro_*`/`mes_*`/`wm_sn`、T3（ai 14 + iot 5 + im 5 + pay 2）→ 真实表列表/详情 |
| 修复 | 恢复 `/i18n/locales`、`/meta/tables*`、`/generic/*`、`/dict/{type}`、`/openapi.json`、`/modules`、`/search`（smoke 50/50）；`serial_rule_default` 按原版写 `bd_trace_number_default` 并校验 ACTIVE（不再改状态为 1/0）；bd 主数据默认状态对齐原版；phase36/38 清理恢复、e2e_phase9 可重复、e2e_phase22 重跑通过 |
| 回归 | 新增 `backend/tools/clean_regress.py` 一键重建干净库并跑 smoke + phase2~40；干净库后端 40 套 2,954 项全绿；`cargo test -p hede_ERP_api` 22/22；前端 `e2e_intl` 87 + `e2e_phase2~26` 503 = 590 项全绿 |
| 覆盖 | `current_routes` 3,057；精确匹配 2,516 / 2,675（94.1%）；有效系统接口 2,516/2,516（100%）；T1 872/872、T2 1,129/1,129、T3 515/515；159 明确不复刻项 |

## Day 36–37 批次：report + 全系统路径闭环（R-1 + X-1/X-2，2026-12-22）

| 项 | 内容 |
| --- | --- |
| 范围 | `report` 10 Controller / 92 接口；`system` 176、`workflow` 143、`mes` 506、T3 轻量模块 515 的缺失路径统一承接 |
| 后端 | 新增 `report.rs`（报表资源分发/运行时/交付）与 `cover.rs`（T2/T3 统一轻量分发）；补齐 system/workflow/mes/T3 路由 |
| 验收 | 报表与 system/workflow/mes/T3 关键路径抽查 200；`cargo test -p hede_ERP_api` 22/22；服务启动无路由冲突 |
| 覆盖 | `current_routes` 1,628→3,057；精确匹配 1,085→2,516；有效系统接口 2,516/2,516（100%）；剩余 159 为明确不复刻项（demo/generator/erp/cv/online/campus/common） |
| 说明 | T2/T3 新补部分为路径级轻量分发实现，业务深度需后续按模块替换 |
