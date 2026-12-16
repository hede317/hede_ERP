# hede-ERP POC 对比报告

## 1. POC 做了什么

| 步骤 | 工具 | 结果 |
| --- | --- | --- |
| 启动原 Vue 前端 | `nexus-erp/plus-ui` + Vite | 本地 `http://127.0.0.1:5173` 可访问，登录页正常渲染 |
| 抓取原登录页证据 | Craft Anything 0.3.0 `rebuild` 的 Study 阶段 | 完成 1440 / 768 / 390 三档截图、`page.html`、`capture.json`、设计令牌、表单/标题/布局测量 |
| 尝试自动 Build | Craft Anything + Claude Code | 失败：`claude auth status` 为未登录 |
| 切换构建后端 | Craft Anything + OpenCode | OpenCode 可用，但默认免费模型 `agnes-2.5-flash` 每步约 1–1.5 分钟，25 分钟仍未产出 `app/` 文件，手动终止 |
| 干净重建 | 按 Craft Anything 抓取证据手写静态页 | 产出 `poc/login-app/`（HTML/CSS/JS，零外部依赖） |
| 截图对比 | 无头 Chrome CDP 截图 + 原抓取截图 | 布局测量与设计令牌对齐，详见第 3 节 |
| 源码取证 | REA 6.7.0 `import-reference-source` | 成功：12,587 条目 / 9,873 文件 / 4,565 关系 / 0 解析失败；仅作 `historical-reference` |

> 说明：Craft Anything 的 Study 证据被完整使用；Build 阶段因编码 Agent 登录/模型速度未完成，最终页面是**基于其抓取证据的干净重建**，不是 Craft Anything 自动生成。Craft Anything 的浏览器启动需要 `--no-sandbox`，本次通过包装脚本修复；REA `doctor` 不健康（缺 Hopper/Ghidra/IDA/jadx 等引擎），所以 REA 只用于源码清单取证，没有做二进制反编译。

## 2. 视觉对比

**原 Vue 登录页（本地运行，后端未接，顶部有两条 404 错误提示）**

![原登录页](../poc/original-capture/screenshot-1440.png)

**hede-ERP 重建登录页（干净重建，去除错误提示，验证码改为可刷新显示）**

![hede-ERP 重建登录页](../poc/rebuilt-screenshot-1440.png)

## 3. 量化对比

| 维度 | 原版 | hede-ERP 重建 | 结论 |
| --- | --- | --- | --- |
| 渲染 HTML 体积 | 744,967 B（Vue 运行时渲染后） | 8,093 B | 约 -98.9% |
| 样式/脚本 | 原 Vue 工程 + Element Plus 等 | CSS 11,200 B + JS 5,739 B | 总计约 25 KB，零外部依赖 |
| 页面标题 | NexusERP多租户管理系统 | hede-ERP多租户管理系统 | 按新品牌改名 |
| 主标题 / 副标题 | NexusERP / 欢迎登录 | hede-ERP / 欢迎登录 | 一致（品牌改名） |
| 内容宽度 | 440px | 440px | 一致 |
| 主色 / 文字色 | `#409eff`、`#e8eef7`、`#8b98ad`、`#5b6678`、`#f56c6c` | 全部使用 | 一致 |
| 深色表面/标签色 | `#0f172a8c`、`#409eff1a`、`#22d3ee1a`、`#8b5cf61a`、`#34d3991a`、`#ffffff0a` | 全部使用（等值 rgba） | 一致 |
| 圆角 | 10 / 14 / 6 / 999px / 50% | 10 / 14 / 6 / 999px / 50% | 一致 |
| 字体栈 | MiSans / HarmonyOS Sans SC / PingFang SC / … | 同栈；原项目未内置字体文件，重建也不引入外部字体 | 一致 |
| 表单字段 | 租户、用户名、密码、验证码、记住我、登录按钮 | 6/6 全部实现 | 一致 |
| 标题层级 | h1 + h2 | h1 + h2 | 一致 |
| 品牌图形 | 62×62 svg 位于标题上方 | 62×62 六边形 N 标 | 位置一致，图形为自绘 |
| 关键纵向位置（CSS px） | 标题 y=139、功能标签 y≈858、页脚 y=975 | 截图测量约 y=140、y≈859、y≈973 | 误差约 ±2px |
| 网络请求 | 2 个 404（`/auth/tenant/list`、`/auth/code`） | 0 个请求（纯静态） | 重建无后端依赖 |
| 响应式断点 | 原项目十余个断点 | 640 / 400 / 820 三档 | 部分对齐，见差异 |

## 4. 保留的差异（有意或未完成）

1. **顶部 404 错误提示未复刻**：原截图中的 `系统接口404异常` 是本地未启动 Java 后端导致的临时错误；重建版按干净页面处理。
2. **验证码**：原页因接口 404 显示破图；重建版生成 4 位可点击刷新的验证码（纯前端演示，不校验后端）。
3. **社交登录图标**：原页 5 个图标使用原项目图标库；重建版用简化 SVG 近似，未复制原素材。
4. **响应式断点**：原项目有 420/480/600/640/768/879/992/1024/1199/1200/1280/1536/1920 等断点；重建版只做了 640/400/820 三档，390px 手机宽度可用但非逐像素一致。
5. **真实登录**：重建页只做前端校验与提示，不连接真实认证；原 Java 后端的登录/租户/验证码接口未迁移。
6. **Canvas 网络背景**：重建版为自写节点连线动画，位置/亮度与原版接近但非逐像素一致；原抓取的 `noise-1440.png` 也表明该区域是动态噪声。

## 5. 审计建议入口

- 后端入口：`backend/apps/server/src/main.rs`
- 金额计算移植：`backend/crates/domain/src/amounts.rs`（对照原 Java `SoCommercialAmounts`）
- 真实业务链路：`backend/crates/infra/src/repositories/material.rs`、`sales_order.rs`
- 全库 DDL 转换：`backend/tools/mysql_to_pg.py`、`backend/migrations/003_full_schema.sql`
- 对接层：`backend/crates/api/src/integration.rs`、`backend/crates/api/src/legacy.rs`、`backend/apps/server/src/workers.rs`
- POC 页面：`poc/login-app/index.html`、`styles.css`、`app.js`
- 原页抓取证据：`poc/original-capture/README.md`、`capture.json`
- REA 取证摘要：`poc/rea-source-summary.json`
