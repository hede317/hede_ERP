# hede_ERP 复刻差距核对报告（原版 NexusERP vs hede_ERP）

> Day 188 / 生产级深水项（2026-12-25）：pgvector（迁移 089：`embedding_vec`/`embedding_vec_1536`/HNSW 索引，检索返回 `vectorStore=pgvector`）；Redis pubsub 跨实例 IM SSE（8082+8083 实测 17ms 送达）；MinIO/S3 客户端自动建桶与上传下载删除（本机以 S3 兼容 RustFS 容器联调，官方 MinIO 镜像拉取受限；compose 已提供 MinIO 服务）；Modbus TCP 真实采集与模拟器（6 点位）、OPC-UA 真实客户端与模拟器（5 节点，当前仅 None 安全策略）；外部 MQTT（用户名密码+持久会话）桥接 IoT 核心；支付宝电脑网站支付 RSA2 下链/异步通知验签、微信 APIv3 Native 下单签名/回调验签+AES-256-GCM 解密（自签密钥+mock 网关验证，未做真实商户生产交易）；新增 `deploy/docker-compose.yml`、`.env.example`、迁移 092（4 张新表六语言词条，业务表 678→682）、`phase188_test.py` 69/0、`phase184_test.py` 56/0；全量 phase2–188 **182 suites / 6,944 passed / 0 failed（656.7s）**，`cargo test` 24/0、`smoke_test.py` 50/0、`e2e_i18n_meta.py` 23/0、`e2e_tables_ux.py` 14/0、`e2e_report_dashboard.py` 22/0、`e2e_original_routes.py` 8/0、`e2e_all_menu_routes.py` 748/0、`i18n_audit.py` keys=1353 missing=0。Day 186/187 之前记录：`phase187_test.py` 41/0、`e2e_report_dashboard.py` 22/0、全量 181 suites/6,820 passed/0 failed。

> 2026-12-25 全量复核（Day 188 后）：重新生成覆盖矩阵——当前源码方法级接口 **3,108** 个；**有效系统接口 2,516 / 2,516（100%）路径精确匹配**（必须 1:1 核心 2,001/2,001、T3 轻量 515/515），明确不复刻 159 个（demo/generator/erp-cv/online/campus/common，其中 29 个异路径功能等价）；原版 639/639 张表全部建齐，当前总表 682，新增 4 张 IoT 采集配置表六语言词条缺失为 0；前端原版 256 个菜单页面 250 映射 + 6 不复刻 + 0 未对齐，当前 748 页面全路由巡检 0 失败；全量回归 phase2–188 182 套 / 6,944 项 / 0 失败；代码无 `todo!/unimplemented!` 或未实现占位页面。此前历史段落中的“仍待深化/未实现”均为当时批次快照，最新状态以本复核与顶部 Day 188 记录为准。

> Day 186 / 187 / 六语言补齐、报表拖拽设计器、Embedding 网关与支付 RSA2（2026-12-25）：158 个 `prd.*` 后端词条六语言补齐；`report_designer.js` 报表看板拖拽设计器（拖拽/缩放/保存/发布/预览，六语言+RTL）；OpenAI 兼容 Embedding 网关（批量/排序/Bearer/失败回退 32 维哈希/历史兼容）；支付回调 RSA2（PKCS#1 v1.5 + SHA-256）验签并保留 HMAC；`phase187_test.py` 41/0、`e2e_report_dashboard.py` 22/0、RSA Rust 单测 2/0；全量 phase2–187 **181 suites / 6,820 passed / 0 failed**；`e2e_i18n_meta.py` 23/0、`e2e_tables_ux.py` 14/0、`e2e_all_menu_routes.py` 748/0、`i18n_audit.py` keys=1353 missing=0。

> Day 184 / T3 外围模块真实化与轻量 POC 替代（2026-12-25）：AI 对话接入 OpenAI 兼容真实 LLM 网关并保留本地回退；网页抓取真实 HTTP + SSRF 校验并写入 `ai_document_parse`；OCR 导入真实写 `ai_knowledge_document`/`ai_knowledge_chunk`；向量检索混合评分；支付回调 HMAC 验签；IoT 视频回调落库与真实 MPEG-TS 分片；`phase185_test.py` 40/0。

> Day 185 / IM SSE 跨实例推送兜底（2026-12-25）：`/api/v1/erp/im/chat/stream` 在进程内广播之外每 1.5s 轮询 `ext_chat_message`，共享数据库即可跨实例收到新消息；`phase186_test.py` 7/0。

> Day 183 / 六国语言与元数据驱动表格完善（2026-12-25）：补全 25 模块 + 678 表 + 115 高频列六语言词条，元数据表增加详情/列搜索/类型化表单并完成 AI/工作流/报表/SN/系统页六语言化，`phase184_test.py` 56/0、`e2e_i18n_meta.py` 23/0。

> Day 182 / 生产部署安全加固（2026-12-25）：生产启动 fail-closed 配置校验与演示口令拦截落地，`phase183_test.py` 14/0；三项收尾工作全部完成。

> Day 181 / 全业务表数据作用域扩展（2026-12-25）：generic 与 table_core 通用表统一接入行级作用域并强制归属，`phase182_test.py` 49/0；覆盖矩阵与测试校准完成。

> Day 180 / IoT T3 业务深化（2026-12-25）：UNKNOWN OTA 人工核验与工业 OTA 回执受控重排落地，`phase181_test.py` 26/0。

> Day 179 / 运行时只读观测（2026-12-25）：runtime attestation 真实化并完成 Day 164–179 收尾，`phase180_test.py` 21/0。

> Day 178 / 社交绑定（2026-12-25）：社交绑定列表与取消授权真实化，`phase179_test.py` 19/0。

> Day 177 / 系统监控（2026-12-25）：在线用户真实会话/强退，操作日志与登录日志查询/导出/删除/清空真实化，`phase178_test.py` 51/0。

> Day 176 / OSS 配置与文件（2026-12-25）：OSS 配置 CRUD/校验/master 保护与文件上传下载删除真实化，`phase177_test.py` 40/0。

> Day 175 / 客户端管理（2026-12-25）：客户端 CRUD、唯一与格式校验、超时默认值与校验、状态切换、导出、逻辑删除全部真实落库，`phase176_test.py` 28/0。

> Day 174 / 租户与套餐（2026-12-25）：租户与租户套餐 CRUD、唯一校验、启停、默认租户保护、动态切换标记、套餐同步、租户占用删除保护全部真实落库，`phase175_test.py` 58/0。

> Day 173 / 配置与通知（2026-12-25）：参数配置 CRUD/按 key 读写/导出/缓存刷新、通知公告 CRUD 与 bytea 内容编解码、APP 最新有效公告与协议同意记录真实落库，`phase174_test.py` 49/0。

> Day 172 / 字典管理（2026-12-25）：字典类型与字典数据 CRUD、唯一校验、类型改名级联、按类型排序查询、导出/选项/缓存刷新、类型删除保护全部真实落库，`phase173_test.py` 36/0。

> Day 171 / 岗位与区域管理（2026-12-25）：岗位 CRUD/唯一校验/用户占用保护/选项与导出；区域层级 CRUD、省市级联、子树与排除、移动层级传播、删除保护全部真实落库，`phase172_test.py` 48/0。

> Day 170 / 部门管理（2026-12-26）：部门列表/详情/选项/移动影响、新增修改防环与祖先传播、删除占用保护与逻辑删除真实落库，`phase171_test.py` 32/0。

> Day 169 / 菜单 CRUD 与级联删除（2026-12-26）：菜单详情/新增/修改含重名、父级、防环校验，删除含子菜单与角色占用保护及递归级联清理，`phase170_test.py` 25/0。

> Day 168 / 菜单树与动态路由（2026-12-26）：菜单树、角色/套餐菜单勾选树、菜单列表与按角色裁剪的 getRouters 真实实现，`phase169_test.py` 11/0。

> Day 167 / 角色授权用户（2026-12-26）：角色已分配/未分配用户查询、批量授权、单用户/批量取消及校验幂等真实落库，`phase168_test.py` 26/0。

> Day 166 / 角色核心与数据范围（2026-12-26）：角色 CRUD、启停用、菜单/部门树与授权、数据范围落库及内置角色保护全部真实化，`phase167_test.py` 35/0。

> Day 165 / 用户管理 CRUD 与导入导出（2026-12-26）：用户列表筛选、详情、新增/修改/改密、删除保护与关联清理、导出、批量导入与模板真实落库，`phase166_test.py` 27/0。

> Day 164 / 系统用户安全与个人中心（2026-12-26）：新增 `system_core.rs` 真实实现用户重置密码、启停用、角色岗位授权、部门树、按部门分页、个人资料/改密/头像/调岗，`phase165_test.py` 34/0。

> Day 163 / PDA 生产报工（2026-12-25）：PDA 报工待办/详情/装机/预检/开工/完工/分次报工/事件/冲正全链路真实实现，`phase164_test.py` 37/0。

> Day 162 / PDA SN 绑定与排程（2026-12-25）：SN 查询/绑定/解绑与已发布排程任务读取全部真实实现并覆盖校验，`phase163_test.py` 35/0。

> Day 161 / PDA 保养维保（2026-12-25）：到期保养待办、详情与最近记录、执行校验/落库/到期推进 next_date 真实实现，`phase162_test.py` 16/0。

> Day 160 / PDA 设备点检（2026-12-25）：PDA 设备待办、点检模板/上次结果、提交写记录与 last_inspection、不合格置 FAULT+安灯、合格结束保养真实落库，`phase161_test.py` 16/0。

> Day 159 / IQC/OQC、PDA 三检与 AQL（2026-12-25）：IQC/OQC 建单/快照/明细判定/人工检验、PDA 三检与幂等回执、AQL 抽样表真实落库，`phase160_test.py` 54/0。

> Day 158 / QC 模板、IPQC 与证据复核（2026-12-25）：模板生命周期、IPQC 建单/快照/判定/完成/证据/复核全链路真实落库，`phase159_test.py` 56/0。

> Day 157 / PRO 工单、WIP、追溯与完工清单（2026-12-25）：工单全流程与进度重建、WIP v2、正反向追溯、完工清单重投/取消/重冻结真实落库，`phase158_test.py` 51/0。

> Day 156 / PRO 流转卡与 SN（2026-12-25）：流转卡全流程（创建/发布/进出站/工序/跳站/完工/关闭/标签/阶段发布/操作员）与 SN 生成、状态流转、追溯真实落库，`phase157_test.py` 67/0。

> Day 155 / PRO 生产执行第一批（2026-12-25）：MBOM、安灯、领料追溯、派工/报工/逆向冲销/工装挂载、技能、参数限值、步骤校验规则与作业指引真实落库，`phase156_test.py` 101/0。

> Day 154 / TG 工装保养与 SPC 控制图（2026-12-25）：工装全生命周期、保养计划记录、校准预警、适配与事件，SPC 控制图与数据点分析、OOC 标记真实落库，`phase155_test.py` 83/0。

> Day 153 / Release 发布包与 SOP 文档（2026-12-25）：发布包配置/固件/BOM 与提交审批默认匹配、SOP 文档版本/工序绑定/按步骤物料查询、推送查看与签收软删真实落库，`phase154_test.py` 69/0。

> Day 152 / NCR 不合格品（2026-12-25）：缺陷代码/明细、NCR 审核处置签字、隔离批次、返工/报废结算与 8D 闭环真实落库，`phase153_test.py` 44/0。

> Day 151 / 标签与批次追溯（2026-12-25）：标签模板/打印/补打、批次 FEFO/状态/拆分、SN 绑定、工单投料与 SN 追溯真实落库，并修复 bpchar 截断，`phase152_test.py` 55/0。

> Day 150 / flash 测试与烧录执行（2026-12-25）：测试项、测试记录、烧录记录、资源池导入分配与自动报表接口真实落库，`phase151_test.py` 37/0。

> Day 149 / flash 固件与内容库（2026-12-25）：固件提交/审批/默认版本互斥与内容文件发布真实落库，`phase150_test.py` 29/0。

> Day 148 / DC 数据采集（2026-12-25）：采集点、采集记录、执行上下文绑定切换与关闭留痕真实落库，`phase149_test.py` 25/0。

> Day 147 / DHR 批记录（2026-12-25）：DHR 构建、分段哈希、快照防篡改校验、生命周期状态机与重建真实落库，`phase148_test.py` 26/0。

> Day 146 / 设备健康评分（2026-12-25）：健康分评估、等级、评分变化与趋势真实落库，`phase147_test.py` 12/0。

> Day 145 / 设备 OEE 与 v2 事实（2026-12-25）：OEE 聚合/分析统计与班次/运行/周期事实落库，`phase146_test.py` 24/0。

> Day 144 / 设备备件与退库（2026-12-25）：备件台账、库存流水、低库存补货申请、ERP 同步重试、编码快照同步与退库确认回库真实落库，`phase145_test.py` 31/0。

> Day 143 / 设备维修真实化（2026-12-25）：维修状态机/统计汇总/导出与维修备件批量新增/删除真实落库，`phase144_test.py` 24/0。

> Day 142 / 设备巡检真实化（2026-12-25）：巡检路线/任务/记录 CRUD、任务完成、批量记录与导出全部真实落库，`phase143_test.py` 28/0。

> Day 141 / 设备保养真实化（2026-12-25）：保养计划 CRUD/完成生单/日期推进与保养记录 CRUD/按设备查询/导出全部真实落库，`phase142_test.py` 23/0。

> Day 140 / MES 设备域真实化（2026-12-25）：新增 `mes_core.rs` 承接 `/api/v1/mes/eq/*`，设备台账 CRUD/汇总/IoT 绑定与解绑审计/遥测/点检/保养收尾/事件核验恢复转工单全部真实落库，`phase141_test.py` 36/0；冒烟 50/0。

> Day 139 / 租户隔离与全量回归收尾（2026-12-25）：工作流通用读写/模型/任务动作全部加租户范围校验，`phase140_test.py` 29/0；全量 134 套件 6617 passed / 10 failed（7 个历史无关套件：phase16/18/24/29/30/37/124，日期/期望值/数据状态原因），Day120–139 新批次全绿。

> Day 138 / 流程配置与规则（2026-12-25）：flowConfig CRUD/过滤、getConfigRule/editConfigRule 整表替换与级联删除真实化，`phase139_test.py` 25/0。

> Day 137 / 任务高级动作与流程表单（2026-12-25）：加签/多人加签/跳转/人工任务/退回列表/首发起人/结束活动，按数据启动、ddtobpmn 与部署表单绑定真实落库，`phase138_test.py` 31/0。

> Day 136 / 工作流查询与实例详情（2026-12-25）：流程/待办/认领/已办/抄送列表、实例详情、流程变量、操作历史、流程图与流程 XML 全部真实化，`phase137_test.py` 26/0。

> Day 135 / 流程模型与部署生命周期（2026-12-25）：模型保存/部署/历史/最新版/XML/导出与发布状态切换真实化，查询串透传修复，`phase136_test.py` 24/0。

> Day 134 / 工作流任务动作与流程启动（2026-12-25）：补齐 task 九种动作、process 启动、instance 状态/停止/删除真实落库与 404/400 校验，`phase135_test.py` 26/0。

> Day 133 / 流程执行与实例真实化（2026-12-25）：`flow.rs` 运行/测试/Webhook 统一走 `execute_instance` 写实例与 `ai_flow_node_run`，补齐停止/重试/版本恢复/实例详情的 404 与状态校验；`phase134_test.py` 18/0。

> Day 132 / 工作流核心真实化（2026-12-25）：`workflow_core.rs` 从 `{saved:true}` 占位升级为真实表读写，支持 14 类资源 CRUD、租户/软删过滤、动态列白名单与 JSON 校验，任务 complete/claim 真实更新并校验存在性；`phase133_test.py` 19/0。

> Day 131 / 报表批次真实化（2026-12-24）：`batches_response` 读写 `rpt_batch`/`rpt_batch_version`/`rpt_batch_item`，覆盖批次 CRUD、版本发布、条目新增与列表、启动入队、状态机、运行期写保护与级联删除；`phase132_test.py` 22/0。

> Day 130 / 报表资产真实化（2026-12-24）：`assets_response` 读写 `rpt_asset`/`rpt_asset_version`，覆盖资产 CRUD、版本发布、版本详情/元数据/文件内容、状态机、删除与引用校验；`phase131_test.py` 18/0。

> Day 129 / 报表目录与 ACL 真实化（2026-12-24）：`catalogs_response` 读写 `rpt_catalog`（CRUD、防环、删除保护）；`acl_response` 读写 `rpt_acl`（授权清单读取与整表替换、输入校验）；`phase130_test.py` 23/0。

> Day 128 / 报表订阅真实化（2026-12-24）：`subscriptions_response` 真实读写 `rpt_subscription`/`rpt_subscription_version`/`rpt_subscription_run`，覆盖订阅 CRUD、发布版本、调度读取、执行队列、取消/重试、状态机与 404/400；`phase129_test.py` 21/0。

> Day 127 / 报表数据集真实化（2026-12-24）：`datasets_response` 真实读写 `rpt_dataset`/`rpt_dataset_version`，覆盖分页筛选、创建/详情/更新/删除、版本递增与 checksum、抽样、状态机、版本差异；`phase128_test.py` 16/0。

> Day 126 / 报表查询定义真实 CRUD 与版本发布（2026-12-24）：
> 1）`queries_response` 真实读写 `rpt_query_definition`，列表分页/status/keyword、catalog、详情/新建/更新递增 revision、preview 校验；
> 2）publish 写入 `rpt_query_version`（version_no/checksum/dependency_json），versions 倒序查询，state 状态机；
> 3）`phase127_test.py` 15/0，`run_all` 默认 `--to 127`。

> Day 125 / 报表定义真实 CRUD 与版本发布（2026-12-24）：
> 1）`report.rs` 新增 `definitions_response`：列表分页/status/keyword/软删除过滤，GET/POST/PUT/DELETE 真实读写 `rpt_definition`，draft_revision 自动递增；
> 2）validate/preview 校验 SELECT/WITH/JSON 定义；publish 写入 `rpt_version`（version_no/checksum/dsl_json）并更新发布指针；published/rollback/state/state-impact 全部真实实现；
> 3）`phase126_test.py` 21/0，phase92 回归通过，`run_all` 默认 `--to 126`。

> Day 124 / OpenAPI 工作流/集成/外围域扩展（2026-12-24）：
> 1）新增 `openapi_erp_ext.rs`，登记 112 路径 / 152 操作（`/wf` `/events` `/iot` `/ai` `/im` `/pay` `/base` `/common` `/api/v1/integration` `/api/v1/app/pda`），总路径 924 → 1036；
> 2）支持路径参数、TODO/列表分页参数、写请求 body，英文摘要/描述无中文残留；
> 3）`phase125_test.py` 15/0，`run_all` 默认 `--to 125`。

> Day 123 / OpenAPI 生产/排程/MES/质检/设备/成本域扩展（2026-12-24）：
> 1）新增 `openapi_erp_core.rs`，登记 167 路径 / 239 操作（`/sch` `/prd` `/mes` `/qc` `/eq` `/cost`），`/openapi.json` 总路径 757 → 924；
> 2）补充路径参数、分页查询参数、写请求 body 与英文摘要/描述（无中文残留），导出 POST 不附请求体；
> 3）`phase124_test.py` 17/0，`run_all` 默认 `--to 124`。

> Day 122 / 排程/质检/设备/MES 按钮权限补漏（2026-12-24）：
> 1）补齐 `/api/v1/erp/sch/*` 全组写接口按钮权限映射（原落入 `Requirement::Any`，任意登录用户可写）；覆盖 plan/employeeSchedule/attendance/shift/team/holiday/punchRule/worker/apply/teamSchedule/planteam；
> 2）QC IPQC/OQC/sampling-plans、设备点检、MES 安灯写入接入按钮权限，无独立按钮模块映射到同模块既有按钮（QC IQC/设备/派工）；IQC `/judge` 要求 pass/fail 而非 edit；
> 3）`phase123_test.py` 139/0（列表读 200、写 403、授按钮放行），phase16/phase117 回归通过，`run_all` 默认 `--to 123`。

> Day 121 / 销售/采购单据动作数据作用域（2026-12-24）：
> 1）新增 `bill::ensure_doc_action_scoped`；7 类销售/采购单据的确认、提交、审批/核验、取消/终止、转换/生成订单、执行及流程查询接口统一接入数据作用域校验；
> 2）隐藏记录全部动作 403 且状态不变；admin/ALL 正常；采购退货来源明细接入采购订单作用域；
> 3）`phase122_test.py` 49/0，`run_all` 默认 `--to 122`。

> Day 120 / 数据作用域全链路扩展（2026-12-24）：
> 1）新增 `bill::ensure_table_scoped_access` 通用单据级作用域校验，支持任意业务表（表/主键/资源/归属列/部门列参数化），返回 404/403 一致；
> 2）采购订单（buyer_id/dept_id）、采购申请（create_by/dept_id）、生产工单（create_by/create_dept）的详情、修改、删除及全部状态动作/认证流包装路由接入校验；
> 3）新增 `backend/tools/phase121_test.py`（68 项）：SELF/DEPT/ALL 详情与列表可见性、越权 GET/PUT/DELETE/动作 403、缺失 404、admin 不受限、本人闭环、越权写后数据状态不变；
> 4）`run_all` 默认 `--to 121`；`phase121` 68/0。

> Day 119 / Day 115–119 收尾与全量回归（2026-12-24）：
> 1）Day 115–118 五个批次全部落地：数据作用域详情/改/删闭环、财务/质检/设备 7 表扩表、销售/采购/财务按钮权限强制补漏、OpenAPI 报表/系统/监控域扩展；
> 2）收尾修复 `bill::remove_scoped` 保留单删 `ensure_editable` 状态锁定（phase12 IQC PASS 删除恢复 400 locked），phase14 Redis 断言兼容 memory fallback；
> 3）新增 `backend/tools/phase120_test.py`（51 项），`run_all` 默认 `--to 120`，114 个 phase 脚本覆盖 2–40,43–88,92–120；
> 4）全量回归 phase2–120：114 suites / 6,607 passed / 0 failed；冒烟 50/50；
> 下一阶段方向：其余专用模块（质检 IPQC/OQC、设备动作、仓储细粒度按钮）按钮权限补漏、PDA/MES/IoT/AI 等集成域 OpenAPI 扩展、更多业务表数据作用域深化。

> Day 118 / OpenAPI 报表/系统域扩展（2026-12-24）：
> 1）新增 `backend/crates/api/src/openapi_report_sys.rs` 并注册到 `lib.rs`/`openapi.rs`，`/openapi.json` 总路径 504 → 757；
> 2）报表中心 `/api/v1/report/*` 80 路径 / 94 操作、系统管理 `/api/v1/system/*` 156 路径、系统监控 `/api/v1/monitor/*` 17 路径全部登记；
> 3）自动补充路径参数、GET 列表分页查询参数、POST/PUT/PATCH 请求体、200 响应描述；`?lang=en-US` 英文摘要与描述无中文残留；
> 4）新增 `backend/tools/phase119_test.py`（61 项）验证双语文档、路径/方法样本、参数与既有路径保留，全绿；
> 仍待深化：其余集成域（PDA/MES/IoT/AI 等）OpenAPI 覆盖可继续扩展。

> Day 117 / 按钮权限后端强制补漏（2026-12-24）：
> 1）`rbac.rs::write_perm` 补齐销售单数路径（`/so/quotation|contract|return|invoice`）CRUD 与动作按钮映射、导出走 `*:list`；
> 2）补齐采购单数路径（`/pu/contract|invoice|return`）CRUD 与 submit/createOrder/自动开票/核验/取消/确认/执行等按钮映射；
> 3）补齐财务实际路径：`/fin/gl/account`、`/fin/gl/voucher`、`/fin/arap/receipt` 的按钮权限（此前映射在旧路径 `/fin/vouchers` 等未生效）；
> 4）新增 `backend/tools/phase118_test.py`（80 项）：只读角色 10 列表/4 导出 200、56 写请求 403 无权限、9 个授权后请求通过权限层，finally 恢复 buyer 授权；同步 phase114/phase116/phase117 临时按钮夹具；
> 仍待深化：其余专用模块（质检 IPQC/OQC、设备动作、仓储细粒度按钮）的按钮权限补漏与前端显隐联动。

> Day 116 / 数据作用域扩表第三轮（财务/质检/设备 7 表）（2026-12-24）：
> 1）新增通用宏 `scoped_master_api!`（body 主键 + 导出）与 `scoped_bill_api!`（路径主键 + action），`bill.rs` 补 `update_scoped`/`action_scoped` 并开放 crate 内 `ensure_scoped_access`；
> 2）接入 `gl_voucher`、`fin_receipt`、`fa_asset`、`qc_iqc`、`qc_ipqc`、`qc_oqc`、`eq_equipment` 共 7 表，归属 `create_by`/`create_dept`；
> 3）创建按当前用户写归属；凭证过账/反过账/取消、收款确认/取消、资产处置、IQC/IPQC/OQC 判定均在动作前校验归属；
> 4）新增 `backend/tools/phase117_test.py`（114 项），覆盖 7 表 SELF/ALL 列表 total、详情/改/删越权 403、创建归属 2|103、admin、404、6 个自定义动作 403 与 2 个 scoped 导出；默认 `--to` 更新为 117；
> 仍待深化：其余业务模块扩表、单据动作接口扩展、按钮权限后端强制补漏。

> Day 115 / 数据作用域访问闭环（详情/更新/删除）（2026-12-24）：
> 1）`bill.rs` 新增 `ensure_scoped_access`（404 先判存在、再按 ALL 放行或归属人/部门匹配，不命中 403 `auth.forbidden`）；
> 2）新增 `get_scoped`/`update_root_scoped`/`remove_many_scoped`；批量删除先全量校验，越权任一 ID 即整体拒绝、不部分删除；
> 3）`so.rs`/`pu.rs` 的 `scoped_doc_api!` 宏将销售报价/合同/退货/发票、采购合同/发票/退货的 GET/PUT/DELETE 接入 scoped 版本；
> 4）新增 `backend/tools/phase116_test.py`（85 项，7 单据 × SELF 越权读改删 403/本人读写删/ALL 放行/404），连跑两次 85 passed 全绿；`run_all` 默认 `--to` 更新为 116；
> 仍待深化：单据业务动作接口（退货确认/执行等）的作用域校验、其余模块扩表与按钮权限后端强制。

> Day 114 / Day 95–114 二十批次收尾总览（2026-12-24）：
> 1）修复 `phase16_test.py` 工单触发器夹具（不足 2 条 RELEASED 时自行创建并下达），全量回归 `run_all --from 2 --to 114` 108 suites / 6,186 passed / 0 failed（603.2s），冒烟 `smoke_test.py` 50/50；
> 2）汇总 Day 95–114 共 20 批次：迁移 080–087、新增 `report_dashboard.rs`/`openapi_sales.rs`/`openapi_wm_pu.rs`、`bill.rs` 作用域函数与 7 类单据接入、AQL IPQC/OQC、预留超时/核销、事件重试统计等；
> 3）新增 `backend/tools/phase115_test.py`（31 项）并更新 `run_all` 默认 `--to 115`，回归 95–115 21 suites / 630 passed 全绿；
> 4）README/GAP-ANALYSIS 增加 Day 114 总览与 Day 95–114 小节校验，回归注册 109 套测试齐全，进度清单 95–114 全部勾选。
> 仍待深化：行级数据作用域继续扩表、前端按钮权限后端强制覆盖其余模块、移动端/a11y 深度打磨等长期项。

> Day 113 / 数据作用域扩表第二轮（2026-12-24）：
> 1）`bill.rs` 新增 `list_scoped`/`export_scoped`/`create_scoped`，`insert_header` 支持写入当前用户 `create_by`/`create_dept` 与归属人列；
> 2）`so.rs` 销售报价/销售合同/销售退货（`sales_rep_id`）与销售发票（`create_by`）接入行级作用域；
> 3）`pu.rs` 采购合同/采购发票/采购退货（`create_by`）接入行级作用域；
> 4）SELF/DEPT/CUSTOM/ALL 列表与导出同口径过滤，admin 不受限；创建归属取当前登录用户；
> 5）新增 `backend/tools/phase114_test.py`（79 项），回归 95–114 20 suites / 599 passed 全绿；默认 `--to` 更新为 114。
> 仍待深化：Day 114 收尾（全量回归 / 文档总览）。

> Day 112 / 报表拖拽布局（看板）保存与发布（2026-12-24）：
> 1）新增 `api/src/report_dashboard.rs` 并接入 `/api/v1/report/dashboards/*`，真实读写 `rpt_dashboard`/`rpt_dashboard_version`/`rpt_dashboard_favorite`；
> 2）布局规范化与校验（cols/rowHeight/gap、widget id/type/坐标/宽高边界/重叠/config/reportId 存在性）与草稿创建/更新（revision 递增）、列表搜索分页、详情、删除级联；
> 3）发布生成版本快照（version_no 自增 + sha256 checksum + 依赖报表清单），已发布查询、版本列表、sources 去重、收藏与状态机（DRAFT/PUBLISHED/ARCHIVED）；
> 4）`render` 支持默认已发布 / 草稿 preview / 历史 versionId，text/kpi/table/chart 组件复用 SQL 数据集与字段级脱敏；
> 5）新增 `backend/tools/phase113_test.py`（63 项），回归 95–113 19 suites / 520 passed 全绿；默认 `--to` 更新为 113。
> 仍待深化：数据作用域扩表第二轮、收尾全量回归与文档总览。

> Day 111 / AQL 联动 IPQC、OQC（2026-12-24）：
> 1）`migrations/087_day111_qc_aql_ipqc_oqc.sql` 为 `qc_ipqc`、`qc_oqc` 增加 `sampling_plan_id/sampling_plan_code/aql/accept_qty/reject_qty`；
> 2）`api/src/erp/mes_ext.rs`：`ipqc_create_auto`/`oqc_create_auto` 创建时按批量与检验类型匹配 ACTIVE 抽样方案（专用优先、ALL 兜底、显式 sampleQty/autoAql=false 跳过）；
> 3）新增 `ipqc_judge`/`oqc_judge` 按 `defect <= accept_qty` 自动判定 PASS/FAIL，写检验结果/检验员/时间，IPQC 同步写 defect_rate，缺阈值返回 `qc.aql_basis_missing`；
> 4）`api/src/erp/mod.rs` 注册 `/qc/ipqc`、`/qc/oqc` 自动建单与 `/qc/ipqc/{id}/judge`、`/qc/oqc/{id}/judge` 路由，保留历史 actions；
> 5）新增 `backend/tools/phase112_test.py`（33 项）；默认 `--to` 更新为 112。
> 仍待深化：报表布局保存/发布、数据作用域扩表第二轮、收尾全量回归。

> Day 110 / 事件投递失败批量重试/统计（2026-12-24）：
> 1）`api/src/erp/more_ext.rs` 新增 `GET /events/deliveries/stats`：按消息/订阅/handler/topic 过滤汇总状态、成功率、仍失败消息数、可重试投递数、最近失败时间及 byHandler/byTopic 明细；
> 2）新增 `POST /events/deliveries/retry-failed`：仅重试最新 FAILED 投递，支持过滤/limit/dryRun，逐条追加新投递并自动把全订阅成功的消息补偿为 CONSUMED；
> 3）`api/src/erp/mod.rs` 注册两条 `/events/deliveries/*` 路由；
> 4）新增 `backend/tools/phase111_test.py`（25 项），回归 95–111 17 suites / 424 passed；默认 `--to` 更新为 111。
> 仍待深化：AQL 联动 IPQC/OQC、报表布局保存发布、数据作用域第二轮。

> Day 109 / 销售出库过账核销预留（2026-12-24）：
> 1）迁移 `086_day109_sales_issue_reservation_writeoff.sql`：`wm_stock_reservation` 增加 `consumed_quantity`/`consumed_time`/`consumed_by_doc_type`/`consumed_by_doc_id`/`consumed_by_doc_no`；
> 2）`api/src/erp/wm_salesdocs.rs`：新增 `write_off_sales_reservations`，销售出库过账按本次预留消耗量核销对应 SO 预留（部分扣减 quantity/累计 consumed_quantity，全额 CONSUMED），返回 `reservationWriteoff`；同步修复存在预留时库存行并发校验误判 `wm.stock_conflict` 的条件；
> 3）预留列表输出核销字段，部分核销剩余量与到期释放逻辑兼容；
> 4）新增 `backend/tools/phase110_test.py`（23 项），回归 95–110 16 suites / 399 passed，phase27 123/0；默认 `--to` 更新为 110。
> 仍待深化：事件投递失败批量重试/统计、AQL 联动 IPQC/OQC、报表布局保存发布、数据作用域第二轮。

> Day 108 / 预留超时自动释放（2026-12-24）：
> 1）迁移 `085_day108_reservation_expiry.sql`：`wm_stock_reservation` 增加 `expire_time`/`release_time`/`release_reason` 与到期索引；
> 2）`api/src/erp/warehouse_day8.rs`：创建支持 ttlSeconds / expireTime / neverExpire / 默认 24h；`expire_due_reservations` 扫描到期 ACTIVE 预留并释放库存（EXPIRED + TIMEOUT），新增 `POST /wm/reservations/expire`；自动预留带默认超时，改派拆分继承原超时；
> 3）`apps/server/src/workers.rs` 新增 `spawn_reservation_expiry_worker` 并在 main.rs 启动；OpenAPI 仓储路由表补 `/wm/reservations/expire`；
> 4）新增 `backend/tools/phase109_test.py`（37 项），回归 95–109 376/0；默认 `--to` 更新为 109。
> 仍待深化：销售出库过账核销预留、事件失败批量重试、AQL 联动 IPQC/OQC、报表布局保存发布、数据作用域第二轮。

> Day 107 / OpenAPI 仓储+采购域扩展（2026-12-24）：
> 1）新增 `api/src/openapi_wm_pu.rs`：`ROUTES` 静态表 382 路径 / 501 操作（仓储 258、采购 124），`wm_pu_paths(en)` 生成 paths 并自动补路径参数、列表查询参数、请求体与响应描述；`api/src/openapi.rs` 合并并按 locale 输出中英文；
> 2）OpenAPI 127→503 paths / 666 operations；移除 6 条旧 sc-issue/sc-receive 手写重复登记；
> 3）新增 `backend/tools/phase108_test.py`（33 项），回归 95–108 339/0；默认 `--to` 更新为 108。
> 仍待深化：预留超时释放、销售出库过账核销预留、事件失败批量重试、AQL 联动 IPQC/OQC、报表布局保存发布、数据作用域第二轮。

> Day 106 / OpenAPI 销售域扩展（2026-12-24）：
> 1）新增 `api/src/openapi_sales.rs`：`sales_paths()` 登记 72 个新路径（销售订单补充/客户订单/报价/合同/价格表/退货/发票/报表/定价 + 配置驱动单据 + 客户信用）；`api/src/openapi.rs` 合并路径并把英文翻译应用到 summary/description/response；
> 2）OpenAPI paths 49→127，`/so/*` 78 路径 110 操作，全部带路径参数声明、列表查询参数与 requestBody；
> 3）新增 `backend/tools/phase107_test.py`（24 项），回归 95–107 306/0；默认 `--to` 更新为 107。
> 仍待深化：OpenAPI 仓储+采购域、预留超时释放、出库过账核销预留、事件失败批量重试、AQL 联动 IPQC/OQC、报表布局保存发布、数据作用域第二轮。

> Day 105 / 报表 PDF 导出（2026-12-24）：
> 1）新增 `api/src/pdf.rs`（纯 Rust PDF 1.4，STSong-Light + UniGB-UCS2-H，A4 分页/表格线/列宽/页脚）；
> 2）`api/src/report.rs`：运行时导出与重试支持 `pdf`，新增 `GET /report/batches/{id}/pdf` 批量合并导出；`api/src/erp/report_extra.rs` 的报表运行支持 `format=pdf`；
> 3）新增 `backend/tools/phase106_test.py`（17 项），回归 95–106 282/0 + phase92 29/0；默认 `--to` 更新为 106。
> 仍待深化：OpenAPI 扩展、预留超时释放、出库过账核销预留、事件失败批量重试、AQL 联动 IPQC/OQC、报表布局保存发布、数据作用域第二轮。

> Day 104 / BPMN 定时事件补全（2026-12-24）：
> 1）迁移 `084_day104_bpmn_timer.sql`：`wf_bpmn_timer`；
> 2）`api/src/erp/bpmn.rs`：`TimerSpec` 解析（timerSeconds / ISO 时长 / timerDate / timerCycle）、`timer_spec_of`；`run_token` 支持 `intermediateCatchEvent|timerCatchEvent|timer` 中间捕获等待与 `boundaryEvent` 定时挂接；`task_complete` / `finish_instance` / `settle_instance` 取消对应定时器；`run_due_timers` 扫描 `wf_bpmn_timer` 处理 CATCH / BOUNDARY / START（循环重排、挂起定义跳过、创建实例）；`def_create` / `def_action` 登记 START；新增 `timer_list`（`GET /wf/bpmn/timers`），实例详情增加 `timers`；
> 3）新增 `backend/tools/phase105_test.py`（34 项），回归 95–105 265/0 + phase19 70/0 + phase92 29/0；默认 `--to` 更新为 105。
> 仍待深化：报表 PDF、OpenAPI 扩展、预留超时释放、出库过账核销预留、报表布局保存/发布、数据作用域第二轮。

> Day 103 / 行级数据作用域扩表（2026-12-24）：
> 1）`api/src/rbac.rs`：`scoped_owners` / `ids_literal`；
> 2）`api/src/erp/purchase.rs`（`ORDER_LIST_SELECT` + 列表/计数/导出作用域、创建归属取 auth）、`pu.rs`（路由转发、导出、转订单传 user_id）、`requisition.rs`（列表/计数/创建归属）、`production.rs`（工单列表/计数/创建归属）；
> 3）新增 `backend/tools/phase104_test.py`（31 项：SELF/DEPT/CUSTOM/ALL × 采购订单/采购申请/生产工单、别名、导出、admin、创建归属），回归 95–104 231/0；`run_all_phase_tests.py` 默认 `--to` 更新为 104。
> 仍待深化：BPMN 定时事件、报表 PDF、OpenAPI 扩展、预留超时释放、出库过账核销预留、数据作用域第二轮。

> Day 102 / 成本结转跨期间与跨科目（2026-12-24）：
> 1）迁移 `083_day102_cost_rule.sql`：`fin_cost_account_rule`；
> 2）`api/src/erp/finance_day8.rs`：`cost_carryover` 支持 `period` 单期间 / `periods` 多期间 / `splitByPeriod` 自动分组（每期独立凭证、原子回滚、关账与缺期间校验），按仓库规则（专属→默认→6401/1405，仅 enabled）汇总多科目借贷行并重算余额；新增 `cost_account_rule_list/create/remove`（upsert、科目校验、软删）；`api/src/erp/mod.rs` 注册 `/fin/cost-account-rules` 路由；
> 3）新增 `backend/tools/phase103_test.py`（31 项：规则 CRUD、单期间/多期间/跨科目三行凭证、关账/缺期间/原子回滚/幂等），phase19 70/0 回归；`run_all_phase_tests.py` 默认 `--to` 更新为 103。
> 仍待深化：AQL×IPQC/OQC、报表拖拽设计器与 PDF、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、出库过账核销预留、数据作用域扩表。

> Day 101 / AQL 抽样 × IQC 检验联动（2026-12-24）：
> 1）迁移 `082_day101_iqc_aql.sql`：`qc_iqc` 增 `sampling_plan_id / sampling_plan_code / aql / accept_qty / reject_qty`；
> 2）`api/src/erp/mes_ext.rs`：抽出 `resolve_sampling_plan`（物料专属优先、通用回退、lot_min 降序）；`api/src/erp/day7_docs.rs`：`iqc_create_auto`（未给 sampleQty 且未 autoAql=false 时自动匹配 IQC/ALL ACTIVE 方案带入阈值）、`iqc_judge`（`POST /qc/iqcs/{id}/judge`，PENDING 可判，defect<=accept PASS 否则 FAIL，defect>sample 400，缺阈值 `qc.aql_basis_missing`）；IQC_FIELDS/select 暴露新列；`bill::detail` 改为 `pub(crate)`；`api/src/erp/mod.rs` 换创建路由并加 judge 路由；`common/i18n.rs` 新增 `qc.aql_basis_missing`；
> 3）新增 `backend/tools/phase102_test.py`（31 项：专属优先/通用回退/无区间不阻断/显式与 autoAql=false、PASS/FAIL 全边界、非法状态/缺阈值/404、actions 回归），`run_all_phase_tests.py` 默认 `--to` 更新为 102。
> 仍待深化：AQL×IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、出库过账核销预留、数据作用域扩表。

> Day 100 / 事件 handler 插件化 + HTTP_WEBHOOK（2026-12-24）：
> 1）迁移 `081_day100_event_handler_plugin.sql`：`ext_event_subscription.config_json` + 新表 `ext_event_handler_plugin`；
> 2）`api/src/erp/more_ext.rs`：`deliver_http_webhook`（POST {topic,payload}，headers/timeoutSec，2xx 成功记 `webhook:<status>`，非 2xx 失败）、`run_event_handler` 支持内置 AUDIT/NOTICE、直接 HTTP_WEBHOOK（订阅 config）、以及按插件表解析自定义 handler_code（订阅 config 含 url 覆盖插件配置，禁用/未注册明确报错）；新增 `GET/POST /events/handlers` 与 `DELETE /events/handlers/{id}`（编码与类型校验，保留内置名）；`common/i18n.rs` 新增 `evt.handler_invalid`；
> 3）新增 `backend/tools/phase101_test.py`（21 项：webhook 成功载荷/头校验、500 失败→改配置重放补偿、缺 config、插件 CRUD/校验/upsert、订阅引用插件/配置覆盖/禁用/删除、AUDIT 回归），`run_all_phase_tests.py` 默认 `--to` 更新为 101。
> 仍待深化：AQL×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、出库过账核销预留、数据作用域扩表。

> Day 99 / 事件投递重放与消息补偿（2026-12-24）：
> 1）`api/src/erp/more_ext.rs`：抽出 `run_event_handler` 共用；新增 `POST /events/deliveries/{id}/replay`（仅 FAILED，追加新投递尝试保留历史，按订阅当前 handler 重跑，全部订阅最新投递成功后消息自动 CONSUMED）与 `POST /events/{id}/compensate`（FAILED/PENDING 消息按订阅重跑最新失败投递并追加尝试，部分成功保持 FAILED、全成功置 CONSUMED）；
> 2）辅助函数 `count_unresolved_subscriptions` / `refresh_event_message_after_compensation`（按订阅取最新一次投递状态）；
> 3）新增 `backend/tools/phase100_test.py`（18 项：重放仍失败/非 FAILED 400/404、修复 handler 后重放自动 CONSUMED、尝试历史保留、两订阅分段补偿、PENDING 补偿、夹具清理），`run_all_phase_tests.py` 默认 `--to` 更新为 100。
> 仍待深化：handler 插件化+HTTP_WEBHOOK、AQL×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、出库过账核销预留、数据作用域扩表。

> Day 98 / 事件订阅 topic/tag 前缀通配（2026-12-24）：
> 1）`api/src/erp/more_ext.rs`：新增 `valid_event_pattern`/`event_pattern_matches`；`POST /events/subscriptions` 校验 topic/tag 仅允许末尾单个 `*`（非法返回 `evt.invalid_pattern`）；`process_event_queue_once` 改为拉取启用订阅后按 topic/tag 模式过滤（空/`*` 全匹配、`prefix*` 前缀、其余精确）；
> 2）`common/i18n.rs` 新增 `evt.invalid_pattern` 六语言文案；
> 3）新增 `backend/tools/phase99_test.py`（20 项：非法模式 400、tag=`so.*` 命中/边界不命中/无 tag 不命中、前缀+精确+`*` 三订阅同时命中、NOTICE 落库、topic `P99.WM.*` 组合、空 tag 订阅回归），`run_all_phase_tests.py` 默认 `--to` 更新为 99。
> 仍待深化：投递重放/补偿接口、handler 插件化+HTTP_WEBHOOK、AQL×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、出库过账核销预留、数据作用域扩表。

> Day 97 / 预留手工指定批次与改派（2026-12-24）：
> 1）`api/src/erp/warehouse_day8.rs`：`reservation_create` 支持 `batch_id`/`batch_code`，只在指定批次可用行占用并落 `batch_id/batch_code/expire_date`；新增 `POST /wm/reservations/{id}/reassign`（整单/部分拆分/跨仓改派，原批次释放与目标占用同事务，失败回滚，历史无批次预留回退仓库汇总 FIFO）；
> 2）`infra/repositories/stock_reservation.rs`：新增 `reserve_in_specific_batch` / `release_from_specific_batch` / `BatchAllocation`；`common/i18n.rs` 新增 `wm.batch_not_found`、`wm.reservation_same_batch` 六语言；`api/Cargo.toml` 增加 `rust_decimal`；
> 3）新增 `backend/tools/phase98_test.py`（27 项：指定批次创建、批次内不足/未知/冻结校验、整单跨仓改派、部分改派拆分、目标不足回滚、非 ACTIVE 拒绝、历史无批次改派、释放回零），`run_all_phase_tests.py` 默认 `--to` 更新为 98。
> 仍待深化：事件订阅 tag 前缀通配与投递重放/批量重试、handler 插件化+HTTP_WEBHOOK、AQL×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、出库过账核销预留、数据作用域扩表。

> Day 96 / BPMN 审批通过自动预留联动（2026-12-24）：
> 1）`api/src/erp/bpmn.rs`：`sync_business_document` 的 COMPLETED 分支查询 `prev_status`，SO 由 `DRAFT→APPROVED` 时在同一事务内 `SAVEPOINT so_approve_reserve` 调用 `stock_reservation::reserve_for_sales_order` 按 FEFO 自动预留，`Ok` 释放保存点，`Err` 回滚到保存点并 `warn!` 不阻断审批；仅 DRAFT 首次完成触发，重复/终止不重复占库；
> 2）新增迁移 `080_day96_unfreeze_seed_stock.sql`：解冻 2026-12-24 前创建、数量 > 0 且 `frozen_flag=1` 的历史种子库存行，修复 Day 95 严格过滤后的 phase19 连带回归；
> 3）新增 `backend/tools/phase97_test.py`（18 项：审批后 APPROVED+ACTIVE 预留 reserved=3、重复 complete 幂等、库存不足审批成功无预留、terminate 不预留、cancel 释放、清理）；phase19 回归 70/0；`run_all_phase_tests.py` 默认 `--to` 更新为 97。
> 仍待深化：预留手工指定批次/改派、事件订阅 tag 前缀通配与投递重放/批量重试、handler 插件化+HTTP_WEBHOOK、AQL×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、出库过账核销预留、数据作用域扩表。

> Day 95 / 预留 FEFO 补强（2026-12-24）：在 Day 94（commit `bf02d0d`）之后补强效期优先规则：
> 1）`infra/repositories/stock_reservation.rs`：`reserve_in_warehouse` 与 `reserve_for_sales_order` 的仓库可用量汇总统一增加 `COALESCE(frozen_flag, 0) = 0` 与 `(expire_date IS NULL OR expire_date >= now())` 过滤，冻结与已过期批次不参与新预留；
> 2）排序改为 `expire_date ASC NULLS LAST, production_date ASC NULLS LAST, recpt_date ASC NULLS LAST, stock_id ASC`（同效期按生产日期、入库日期早者先出）；
> 3）新增 `backend/tools/phase96_test.py`（12 项：冻结/过期跳过、同效期生产日期次序、恰等于可用量可确认、不足回滚、取消回退），同步修正 phase93/phase95 夹具 `frozen_flag` 为 0，`run_all_phase_tests.py` 默认 `--to` 更新为 96。
> 仍待深化：预留未支持按批次手工指定/改派；提交/审批完成自动预留未联动（仅确认动作触发）；事件订阅 handler 未插件化（仅 AUDIT/NOTICE）；AQL 抽样计划与 IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展仍未迁移。

> Day 94 / 库存预留批次效期 FIFO（2026-12-24）：在 Day 93（commit `2658dea`）之后消化“预留仅按库存行顺序扣锁（未按批次/FIFO 效期策略）”缺口：
> 1）新增迁移 `079_day94_reservation_batch_fifo.sql`：`wm_stock_reservation` 增加 `batch_id`（bigint）、`batch_code`（varchar）、`expire_date`（timestamptz），均可空兼容旧数据；
> 2）`infra/repositories/stock_reservation.rs`：`reserve_in_warehouse` 改为按 `expire_date ASC NULLS LAST, stock_id ASC` 锁定库存行（近效期先出、无有效期最后），返回逐库存行占用明细；`reserve_for_sales_order` 按占用明细逐条写 `wm_stock_reservation`（每条带该库存行的 `batch_id`/`batch_code`/`expire_date`），跨仓库仍按 `warehouse_id` 升序，重复确认幂等（按物料汇总 ACTIVE 数量）与不足整体回滚保持不变；
> 3）释放：`release_for_sales_order` 对带批次信息的预留记录按 `material_id + warehouse_id + batch_id/batch_code` 精确回退对应库存行 `reserved_quantity`（不低于 0）；历史无批次数据（`batch_id` 与 `batch_code` 均为空）回退旧逻辑 `release_in_warehouse`；批次行找不到时也回退旧逻辑；
> 4）`api/erp/warehouse_day8.rs`：`RESERVATION_COLUMNS` 增加 `batch_id, batch_code, expire_date`，预留列表/详情返回批次与效期字段；
> 5）新增 `backend/tools/phase95_test.py`（同物料同仓 3 个库存行：近效期/远效期/无批次，覆盖近效期优先、跨批次逐条落记录、取消按批次精确回退、历史无批次兼容释放、不足回滚、接口返回新字段），`run_all_phase_tests.py` 默认 `--to` 更新为 95。
> 仍待深化：预留 FIFO 未考虑冻结/质检状态库存行与生产日期维度；预留未支持按批次手工指定/改派；提交/审批完成自动预留未联动（仅确认动作触发）；事件订阅 handler 未插件化（仅 AUDIT/NOTICE）；AQL 抽样计划与 IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展仍未迁移。

> Day 93 / 事件队列消费接入真实业务订阅分发（2026-12-24）：在 Day 92（commit `e844251`）之后消化“事件队列消费仅为 JSON 校验”缺口：
> 1）新增迁移 `078_day93_event_subscription.sql`：`ext_event_subscription`（`subscription_id`/`tenant_id`/`name`/`topic` 精确或 `*`/`tag` 空为任意/`handler` 默认 AUDIT/`enabled` 默认 true/`create_time`/`update_time`）与 `ext_event_delivery`（`delivery_id`/`tenant_id`/`message_id`/`subscription_id`/`handler`/`status` SUCCESS|FAILED/`result`/`error`/`create_time`）；放宽 `sys_notice.notice_type` 为 `VARCHAR(16)` 以支持 `EVENT` 类型；
> 2）`more_ext::process_event_queue_once` 保留 `FOR UPDATE SKIP LOCKED` 领取与 retry/backoff；合法 JSON 时按同租户启用订阅（topic 精确或 `*`、tag 空或相等）逐个分发并写投递回执：`AUDIT`→SUCCESS + `audited`，`NOTICE`→往 `sys_notice` 插站内通知（`util::next_id` 生成 `notice_id`、类型 `EVENT`、标题 `事件通知: {topic}`、内容 payload）并 SUCCESS，未知 handler/执行失败→该订阅 FAILED + error；SAVEPOINT 隔离各订阅成败；全部成功消息 CONSUMED，任一失败走现有 retry/耗尽 FAILED；无订阅匹配或无合法 JSON 保持 Day 92 行为；
> 3）新增 HTTP：`GET/POST /events/subscriptions`、`POST /events/subscriptions/{id}/toggle`、`DELETE /events/subscriptions/{id}`、`GET /events/deliveries?messageId=`（租户隔离、items+total）；静态路由置前避免与 `/events/{id}/...` 冲突；
> 4）新增 `backend/tools/phase94_test.py` 覆盖订阅 CRUD、精确/通配/tag 匹配、AUDIT/NOTICE 处理、多订阅命中、未知 handler 重试/失败、无订阅兼容、非法 JSON 重试；`run_all_phase_tests.py` 默认 `--to` 更新为 94。
> 仍待深化：订阅 handler 仅内置 AUDIT/NOTICE（未插件化注册业务处理器/Webhook 转发）；订阅匹配不支持 tag 通配前缀；投递记录未提供重放/补偿接口；预留仅按库存行顺序扣锁（未按批次/FIFO 效期策略）；提交/审批完成自动预留未联动（仅确认动作触发）；AQL 抽样计划与 IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展仍未迁移。

> Day 92 / 自动预留联动与事件队列 worker（2026-12-24）：在 Day 91（commit `62f0247`）之后消化两项深水区缺口：
> 1）销售订单确认自动预留：新增 infra 仓储 `repositories/stock_reservation.rs`（`reserve_for_sales_order` / `release_for_sales_order`），`confirm_order` 在同一事务内按明细合并同物料、按库存行顺序锁定 `wm_material_stock.reserved_quantity` 并写 `wm_stock_reservation`（`status='ACTIVE'`、`source_doc_no=so_no`）；重复确认按 `source_doc_no + ACTIVE` 幂等；可用量不足返回六语言 `so.stock_not_enough` 并整体回滚；
> 2）取消/关闭订单释放：`cancel_order` / `close_order` 将订单仍为 ACTIVE 的预留置 RELEASED 并写 `release_time`（迁移 `077_day92_stock_reservation_release_time.sql`），按记录数量回退 `reserved_quantity` 且不低于 0；
> 3）事件队列独立后台 worker：`more_ext::process_event_queue_once` 跨租户 `FOR UPDATE SKIP LOCKED` 领取到期 PENDING 消息，payload 合法 JSON 置 CONSUMED + `consumed_at`，失败 `retry_count+1`，达到 `max_retry` 置 FAILED，否则按 `retry_count*30s` 推迟 `available_time`；`workers::spawn_event_queue_worker` 随服务启动（`HEDE_ERP_EVENT_WORKER_INTERVAL_MS` 默认 5000ms）；HTTP 手动消费接口保持不变；
> 4）新增 `backend/tools/phase93_test.py` 覆盖预留合并/幂等/不足回滚/取消关闭释放与 worker 自动消费/重试耗尽 FAILED，`run_all_phase_tests.py` 默认上限更新为 93。
> 仍待深化：事件队列“消费”目前仅为 payload JSON 校验 + 日志（未接入真实业务订阅读取）；预留仅按库存行顺序扣锁（未按批次/FIFO 效期策略）；提交/审批完成自动预留未联动（仅确认动作触发）；AQL 抽样计划与 IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展仍未迁移。

> Day 91 / 商业级深度深化（2026-12-24）：在 Day 90（commit `ea8b785`）之后继续消化三项深水区缺口：
> 1）BPMN 定时边界新增独立后台 worker：`bpmn::run_due_timers(pool, tenant)` 支持全租户扫描，`workers::spawn_bpmn_timer_worker` 随服务启动，默认 5s 轮询（`HEDE_ERP_BPMN_TIMER_INTERVAL_MS`），到期任务自动 CANCELLED/TIMEOUT 并沿 timer 边生成升级待办；手动接口 `/api/v1/erp/wf/bpmn/timers/run` 保留；
> 2）行级数据作用域从 ALL/SELF 扩展到 ALL/SELF/DEPT/DEPT_AND_CHILD/CUSTOM：DEPT 递归 `sys_dept` 子树并汇总成员，CUSTOM 读取 `sys_role_dept`（无配置回退本人部门），销售订单列表 SQL 支持 `sales_rep_id = ANY(...) OR dept_id = ANY(...)`；数据作用域 CRUD 与前端新增 CUSTOM 选项及六语言文案；
> 3）报表运行时真实执行：新增迁移 `076_report_runtime_results.sql`（`rpt_run_result`、`rpt_export_file`）；`POST /report/runtime/runs` 执行只读 SQL、应用字段权限并落库 `rpt_run` + 结果快照；GET run/page/contract/layout/drill/pivot 返回真实数据；导出任务生成 CSV/HTML/XLSX 字节并落库，`/exports/{id}/file` 可下载；前端报表中心显示运行结果与导出按钮；
> 4）新增 `backend/tools/phase92_test.py`（29 项全绿），`run_all_phase_tests.py` 默认上限更新为 92。
> 仍待深化：数据作用域仅接入销售订单列表（未覆盖全部业务表）、BPMN 定时边界未覆盖全部 BPMN 定时事件类型（仅 timer 边/人工任务 due_time）、报表拖拽设计器与 PDF 仍未迁移、OpenAPI 仍仅 28 个 GET paths。

> Day 90 / 最终收尾 20 项（2026-12-24）：在 Day 89（commit `9bb3173`，47 组 / 748 页）之后完成最后一轮体验、巡检与回归收口：
> 1）Redis 客户端改为长连接并支持断线重连，解决每命令新建 TCP 连接导致 TIME_WAIT 暴涨、Docker 转发偶发空回复的问题（`phase14` 83/83、`phase17` 44/44）；
> 2）修复旧测试残留数据断言（`phase13` 103/103）；
> 3）新增全量 phase 回归执行器 `backend/tools/run_all_phase_tests.py`（85 套，自动注入 `/opt/homebrew/bin` 以找到 `psql`）；
> 4）通用表页面支持点击表头升/降序排序（后端 `orderBy/orderDir`）；
> 5）新增 CSV 导出（最多 5000 行、UTF-8 BOM、公式注入防护）；
> 6）新增列显示/隐藏设置弹窗与 localStorage 记忆；
> 7）新增每页 20/50/100 条切换与记忆；
> 8）新增复选框全选与批量删除（逐条 DELETE、确认弹窗）；
> 9）生成原版前端页面覆盖矩阵 `docs/FRONTEND-COVERAGE.md` / `docs/frontend-coverage.json`（原版 256 个 C 页面：250 已映射、6 明确不复刻、0 未对齐）；
> 10）新增原版完整路径兼容表 `poc/login-app/original-routes.js`（250 个别名，原版链接可直接打开复刻页）；
> 11）新增 AI 智能对话页（会话列表、新建、历史消息、发送、能力/模型信息）；
> 12）新增 AI 工作流可视化查看页（流程定义节点/JSON、运行实例）；
> 13）新增流程任务四泳道看板（待办/已认领/已完成/已取消，认领/通过/驳回）；
> 14）新增报表中心（报表定义、SQL 草稿、运行、导出任务）；
> 15）新增 SN 追溯时间线（`pro_sn` / `wm_sn` 回退、物料/仓库/批次/来源单据/工序/绑定时间线）；
> 16）增强系统信息页（后端状态、Redis 键数、在线用户、数据表/菜单/页面/用户/日志统计与快捷入口）；
> 17）新增 `poc/e2e_all_menu_routes.py` 遍历全部 748 个菜单页面做占位与 JS 报错冒烟；
> 18）新增 `backend/tools/api_route_sweep.py` 遍历 OpenAPI GET 路由做健康巡检（28 个 GET：23 个 2xx、5 个预期 4xx、0 个 5xx）；
> 19）新增 `backend/tools/i18n_audit.py` 审计 1321 个前端 `t()` key（0 缺失）并补上缺失的 `view` 六语言词条；
> 20）修复历史种子迁移 `menu_id` 冲突导致 209 个按钮权限被后续模块覆盖的问题（`075_repair_button_collisions.sql`，恢复后 `phase56/59–72` 全绿），并同步覆盖矩阵、README 与缺失说明。
> 最终验证：冒烟 50/50、`cargo test -p hede_ERP_api` 22/22、全量 phase 85 套 5518 项全绿、菜单路由冒烟 748/748、前端 e2e（tables UX 14/14、original routes 8/8、AI assistant 5/5、专用页面 6/6）；当前覆盖：3,059 方法级路由 / 2,516 精确匹配（有效系统 2,516/2,516，100%）、671 张表（原版 639/639）、748 个页面。

> Day 60 / Batch GL-FA（2026-12-24）：新增「总账与资产」目录 + 15 个真实表通用前端页面（`045_day60_ledger_frontend_menu_seed.sql`：1 目录 + 15 页面 + 60 按钮 + 六语言词条），`phase59_test.py` 66/66、`e2e_phase37.py` 34/34；旧菜单断言同步到 18 组 / 310 页。
> Day 61 / Batch INT-ES（2026-12-24）：新增「签章与集成」目录 + 16 个真实表通用前端页面（`046_day61_integration_frontend_menu_seed.sql`：1 目录 + 16 页面 + 64 按钮 + 六语言词条），`phase60_test.py` 70/70、`e2e_phase38.py` 36/36；旧菜单断言同步到 19 组 / 326 页。
> Day 62 / Batch SJ（2026-12-24）：新增「任务调度」目录 + 23 个真实表通用前端页面（`047_day62_scheduler_frontend_menu_seed.sql`：1 目录 + 23 页面 + 92 按钮 + 六语言词条），`phase61_test.py` 98/98、`e2e_phase39.py` 50/50；旧菜单断言同步到 20 组 / 349 页。
> Day 63 / Batch PRO（2026-12-24）：新增「生产执行」目录 + 23 个真实表通用前端页面（`048_day63_prodexec_frontend_menu_seed.sql`：1 目录 + 23 页面 + 92 按钮 + 六语言词条），`phase62_test.py` 98/98、`e2e_phase40.py` 50/50；旧菜单断言同步到 21 组 / 372 页。
> Day 64 / Batch WM-OPS（2026-12-24）：新增「仓储作业」目录 + 38 个真实表通用前端页面（`049_day64_wmops_frontend_menu_seed.sql`：1 目录 + 38 页面 + 152 按钮 + 六语言词条），`phase63_test.py` 158/158、`e2e_phase41.py` 80/80；旧菜单断言同步到 22 组 / 410 页。
> Day 65 / Batch WM-TRACE（2026-12-24）：新增「仓储追溯」目录 + 38 个真实表通用前端页面（`050_day65_wmtrace_frontend_menu_seed.sql`：1 目录 + 38 页面 + 152 按钮 + 六语言词条），`phase64_test.py` 158/158、`e2e_phase42.py` 80/80；旧菜单断言同步到 23 组 / 448 页。
> Day 66 / Batch PU-UI（2026-12-24）：新增「采购协同」目录 + 24 个真实表通用前端页面（`051_day66_purcollab_frontend_menu_seed.sql`：1 目录 + 24 页面 + 96 按钮 + 六语言词条），`phase65_test.py` 102/102、`e2e_phase43.py` 52/52；旧菜单断言同步到 24 组 / 472 页。
> Day 67 / Batch SO-BD（2026-12-24）：新增「销售与主数据」目录 + 30 个真实表通用前端页面（`052_day67_salesmaster_frontend_menu_seed.sql`：1 目录 + 30 页面 + 120 按钮 + 六语言词条），`phase66_test.py` 126/126、`e2e_phase44.py` 64/64；旧菜单断言同步到 25 组 / 502 页。
> Day 68 / Batch PRD-LT（2026-12-24）：新增「生产计划与批次」目录 + 30 个真实表通用前端页面（`053_day68_planlot_frontend_menu_seed.sql`：1 目录 + 30 页面 + 120 按钮 + 六语言词条），`phase67_test.py` 126/126、`e2e_phase45.py` 64/64；旧菜单断言同步到 26 组 / 532 页。
> Day 69 / Batch AI-OPS（2026-12-24）：新增「AI 运营」目录 + 40 个真实表通用前端页面（`054_day69_aiops_frontend_menu_seed.sql`：1 目录 + 40 页面 + 160 按钮 + 六语言词条），`phase68_test.py` 166/166、`e2e_phase46.py` 84/84；旧菜单断言同步到 27 组 / 572 页。
> Day 70 / Batch AI-KNOW（2026-12-24）：新增「AI 知识库」目录 + 9 个真实表通用前端页面（`055_day70_aiknow_frontend_menu_seed.sql`：1 目录 + 9 页面 + 36 按钮 + 六语言词条），`phase69_test.py` 42/42、`e2e_phase47.py` 22/22；旧菜单断言同步到 28 组 / 581 页。
> Day 71 / Batch AI-MEM（2026-12-24）：新增「AI 记忆」目录 + 13 个真实表通用前端页面（`056_day71_aimem_frontend_menu_seed.sql`：1 目录 + 13 页面 + 52 按钮 + 六语言词条），`phase70_test.py` 58/58、`e2e_phase48.py` 30/30；旧菜单断言同步到 29 组 / 594 页。
> Day 72 / Batch AI-MODEL（2026-12-24）：新增「AI 对话与模型」目录 + 11 个真实表通用前端页面（`057_day72_aimodel_frontend_menu_seed.sql`：1 目录 + 11 页面 + 44 按钮 + 六语言词条），`phase71_test.py` 50/50、`e2e_phase49.py` 26/26；旧菜单断言同步到 30 组 / 605 页。
> Day 73 / Batch AI-QUAL（2026-12-24）：新增「AI 质量评测」目录 + 5 个真实表通用前端页面（`058_day73_aiqual_frontend_menu_seed.sql`：1 目录 + 5 页面 + 20 按钮 + 六语言词条），`phase72_test.py` 26/26、`e2e_phase50.py` 14/14；旧菜单断言同步到 31 组 / 610 页。
> Day 74 / Batch IOT-NET（2026-12-24）：新增「IoT 设备与网络」目录 + 14 个真实表通用前端页面（`059_day74_iotnet_frontend_menu_seed.sql`：1 目录 + 14 页面 + 56 按钮 + 六语言词条），`phase73_test.py` 62/62、`e2e_phase51.py` 32/32；旧菜单断言同步到 32 组 / 624 页。
> Day 75 / Batch IOT-CTL（2026-12-24）：新增「IoT 控制与告警」目录 + 11 个真实表通用前端页面（`060_day75_iotctl_frontend_menu_seed.sql`：1 目录 + 11 页面 + 44 按钮 + 六语言词条），`phase74_test.py` 50/50、`e2e_phase52.py` 26/26；旧菜单断言同步到 33 组 / 635 页。
> Day 76 / Batch IOT-OTA（2026-12-24）：新增「IoT OTA 与视频」目录 + 9 个真实表通用前端页面（`061_day76_iotota_frontend_menu_seed.sql`：1 目录 + 9 页面 + 36 按钮 + 六语言词条），`phase75_test.py` 42/42、`e2e_phase53.py` 22/22；旧菜单断言同步到 34 组 / 644 页。
> Day 77 / Batch EXT-A（2026-12-24）：新增「扩展协作档案」目录 + 9 个真实表通用前端页面（`062_day77_extcollab_frontend_menu_seed.sql`：1 目录 + 9 页面 + 36 按钮 + 六语言词条），`phase76_test.py` 42/42、`e2e_phase54.py` 22/22；旧菜单断言同步到 35 组 / 653 页。
> Day 78 / Batch EXT-B（2026-12-24）：新增「扩展业务档案」目录 + 9 个真实表通用前端页面（`063_day78_extdomain_frontend_menu_seed.sql`：1 目录 + 9 页面 + 36 按钮 + 六语言词条），`phase77_test.py` 42/42、`e2e_phase55.py` 22/22；旧菜单断言同步到 36 组 / 662 页。
> Day 79 / Batch SCH-A（2026-12-24）：新增「排班考勤」目录 + 8 个真实表通用前端页面（`064_day79_schatt_frontend_menu_seed.sql`：1 目录 + 8 页面 + 32 按钮 + 六语言词条），`phase78_test.py` 38/38、`e2e_phase56.py` 20/20；旧菜单断言同步到 37 组 / 670 页。
> Day 80 / Batch SCH-B（2026-12-24）：新增「排班班组人员」目录 + 8 个真实表通用前端页面（`065_day80_schteam_frontend_menu_seed.sql`：1 目录 + 8 页面 + 32 按钮 + 六语言词条），`phase79_test.py` 38/38、`e2e_phase57.py` 20/20；旧菜单断言同步到 38 组 / 678 页。
> Day 81 / Batch FLOW-RT（2026-12-24）：新增「流程运行时」目录 + 20 个真实表通用前端页面（`066_day81_flowrt_frontend_menu_seed.sql`：1 目录 + 20 页面 + 80 按钮 + 六语言词条），`phase80_test.py` 86/86、`e2e_phase58.py` 44/44；旧菜单断言同步到 39 组 / 698 页。
> Day 82 / Batch FLOW-HIS（2026-12-24）：新增「流程历史与身份」目录 + 19 个真实表通用前端页面（`067_day82_flowhis_frontend_menu_seed.sql`：1 目录 + 19 页面 + 76 按钮 + 六语言词条），`phase81_test.py` 82/82、`e2e_phase59.py` 42/42；旧菜单断言同步到 40 组 / 717 页。
> Day 83 / Batch FLW（2026-12-24）：新增「事件流引擎」目录 + 8 个真实表通用前端页面（`068_day83_flowevt_frontend_menu_seed.sql`：1 目录 + 8 页面 + 32 按钮 + 六语言词条），`phase82_test.py` 38/38、`e2e_phase60.py` 20/20；旧菜单断言同步到 41 组 / 725 页。
> Day 84 / Batch CAMPUS（2026-12-24）：新增「园区管理」目录 + 4 个真实表通用前端页面（`069_day84_campus_frontend_menu_seed.sql`：1 目录 + 4 页面 + 16 按钮 + 六语言词条），`phase83_test.py` 22/22、`e2e_phase61.py` 12/12；旧菜单断言同步到 42 组 / 729 页。
> Day 85 / Batch SOP（2026-12-24）：新增「SOP 文档」目录 + 4 个真实表通用前端页面（`070_day85_sop_frontend_menu_seed.sql`：1 目录 + 4 页面 + 16 按钮 + 六语言词条），`phase84_test.py` 22/22、`e2e_phase62.py` 12/12；旧菜单断言同步到 43 组 / 733 页。
> Day 86 / Batch MES-EQ（2026-12-24）：新增「制造设备补充」目录 + 4 个真实表通用前端页面（`071_day86_mosextra_frontend_menu_seed.sql`：1 目录 + 4 页面 + 16 按钮 + 六语言词条），`phase85_test.py` 22/22、`e2e_phase63.py` 12/12；旧菜单断言同步到 44 组 / 737 页。
> Day 87 / Batch QC-ERP（2026-12-24）：新增「质量与 ERP 补充」目录 + 4 个真实表通用前端页面（`072_day87_qcerpextra_frontend_menu_seed.sql`：1 目录 + 4 页面 + 16 按钮 + 六语言词条），`phase86_test.py` 22/22、`e2e_phase64.py` 12/12；旧菜单断言同步到 45 组 / 741 页。
> Day 88 / Batch PLT（2026-12-24）：新增「平台补充」目录 + 4 个真实表通用前端页面（`073_day88_pltextra_frontend_menu_seed.sql`：1 目录 + 4 页面 + 16 按钮 + 六语言词条），`phase87_test.py` 22/22、`e2e_phase65.py` 12/12；旧菜单断言同步到 46 组 / 745 页。
> Day 89 / Batch GEN（2026-12-24）：新增「代码生成」目录 + 3 个真实表通用前端页面（`074_day89_codegen_frontend_menu_seed.sql`：1 目录 + 3 页面 + 12 按钮 + 六语言词条），`phase88_test.py` 18/18、`e2e_phase66.py` 10/10；旧菜单断言同步到 47 组 / 748 页。
> Day 59 / Batch RPT-UI（2026-12-24）：新增「报表管理」目录 + 37 个报表真实表通用前端页面（`044_day59_report_frontend_menu_seed.sql`：1 目录 + 37 页面 + 148 按钮 + 六语言词条），`phase58_test.py` 154/154、`e2e_phase36.py` 78/78；旧菜单断言同步到 17 组 / 295 页（113 核心 + 9 排班 + 18 AI + 20 IoT + 24 MES + 20 质量 + 30 设备 + 37 报表 + 16 工作流 + 6 IM + 2 支付）。
> Day 58 / Batch EQ-UI（2026-12-23）：新增「设备管理」目录 + 30 个设备/工装真实表通用前端页面（`043_day58_equipment_frontend_menu_seed.sql`：1 目录 + 30 页面 + 120 按钮 + 六语言词条），`phase57_test.py` 126/126、`e2e_phase35.py` 64/64；旧菜单断言同步到 16 组 / 258 页（113 核心 + 9 排班 + 18 AI + 20 IoT + 24 MES + 20 质量 + 30 设备 + 16 工作流 + 6 IM + 2 支付）。
> Day 57 / Batch QC-UI（2026-12-23）：新增「质量管理」目录 + 20 个质量真实表通用前端页面（`042_day57_qc_frontend_menu_seed.sql`：1 目录 + 20 页面 + 80 按钮 + 六语言词条），`phase56_test.py` 86/86、`e2e_phase34.py` 44/44；旧菜单断言同步到 15 组 / 228 页（113 核心 + 9 排班 + 18 AI + 20 IoT + 24 MES + 20 质量 + 16 工作流 + 6 IM + 2 支付）。
> Day 56 / Batch MES-UI（2026-12-23）：新增「MES 管理」目录 + 24 个 MES 真实表通用前端页面（`041_day56_mes_frontend_menu_seed.sql`：1 目录 + 24 页面 + 96 按钮 + 六语言词条），`phase55_test.py` 102/102、`e2e_phase33.py` 52/52；旧菜单断言同步到 14 组 / 208 页（113 核心 + 9 排班 + 18 AI + 20 IoT + 24 MES + 16 工作流 + 6 IM + 2 支付）。
> Day 55 / Batch WF-UI（2026-12-23）：新增「工作流管理」目录 + 16 个工作流真实表通用前端页面（`040_day55_workflow_frontend_menu_seed.sql`：1 目录 + 16 页面 + 64 按钮 + 六语言词条），`phase54_test.py` 70/70、`e2e_phase32.py` 36/36；旧菜单断言同步到 13 组 / 184 页（113 核心 + 9 排班 + 18 AI + 20 IoT + 16 工作流 + 6 IM + 2 支付）。
> Day 54 / Batch IM-PAY-UI（2026-12-23）：新增「IM 管理」（6 页）+「支付管理」（2 页）前端目录与真实表通用页面（`039_day54_im_pay_frontend_menu_seed.sql`：2 目录 + 8 页面 + 32 按钮 + 六语言词条），`phase53_test.py` 39/39、`e2e_phase31.py` 20/20；旧菜单断言同步到 12 组 / 168 页（113 核心 + 9 排班 + 18 AI + 20 IoT + 6 IM + 2 支付）。
> Day 53 / Batch IoT-UI（2026-12-23）：新增「IoT 管理」目录 + 20 个 IoT 真实表通用前端页面（`038_day53_iot_frontend_menu_seed.sql`：1 目录 + 20 页面 + 80 按钮 + 六语言菜单/表名词条），`phase52_test.py` 86/86、`e2e_phase30.py` 44/44；旧菜单断言同步到 10 组 / 160 页（113 核心 + 9 排班 + 18 AI + 20 IoT）。
> Day 52 / Batch AI-UI（2026-12-23）：新增「AI 管理」目录 + 18 个 AI 真实表通用前端页面（`037_day51_ai_frontend_menu_seed.sql`：1 目录 + 18 页面 + 72 按钮 + 六语言菜单/表名词条），`phase51_test.py` 78/78、`e2e_phase29.py` 40/40；旧菜单断言同步到 9 组 / 140 页（113 核心 + 9 排班 + 18 AI）；覆盖口径：当前方法级路由 3,059 / 精确匹配 2,516（有效系统 2,516/2,516，100%）/ 不复刻 159 / 原表 639 → 当前表 671（缺失表 0）。
> Day 51 / Batch H-2（2026-12-23）：补齐 `erp/sch` 排班考勤 9 个前端页面 + 左侧菜单目录（1 目录 + 9 页面 + 44 按钮 + 六语言词条），`phase50_test.py` 27/27、`e2e_phase28.py` 24/24；修复 `teamSchedule` `week_day` 搜索类型错误与 `pay_order` 序列冲突；旧测试菜单断言同步到 8 组 / 122 页，phase2–50 全部通过。
> Day 49–50 / 收尾校准（2026-12-23）：AI 剩余动作层 `ai_ext.rs` 落地（知识发布包、质量试运行、工程连接器/设备/任务、应用 fetch/OCR/ASR/TTS），新增 `phase49_test.py` 48 项；新增 `clean_test_fixtures.py` 清理旧回归夹具并修复 phase6–14/17/18 固定数据断言与 `psql` 路径；全量 phase2–40 39 套 **0 失败**、`cargo test -p hede_ERP_api` 22/22、smoke 50/50、phase49 48/48。覆盖口径：当前方法级路由 3,059 / 精确匹配 2,516（有效系统 2,516/2,516，100%）/ 必须 1:1 2,001 / 轻量 515 / 不复刻 159 / 原表 639 → 当前表 674（缺失表 0）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 38–40 / Batch WF-2 + BC-1 + T3 校准（2026-12-23）：`workflow` 核心资源（category/process/model/deploy/task/instance/flowConfig/form/customForm/customRule/ddFlow/defaultOperate/demo/myBusiness/nform/operateRule + identity）在 `workflow_core.rs` 接 `wf_*` / `sys_dept` / `sys_user` 真实表；`system` 9 类、`mes` 9 类、T3 24 类（ai 14 / iot 5 / im 5 / pay 2）在 `biz_core.rs` 升级为真实表查询；恢复 meta/generic/i18n/dict/openapi/modules/search 路由（smoke 50/50）；对照原版修正 `serial_rule_default`（校验 ACTIVE 并写 `bd_trace_number_default`）与 bd 主数据默认状态；新增 `backend/tools/clean_regress.py`；干净库全量回归：后端 40 套 2,954 项全绿、`cargo test -p hede_ERP_api` 22/22、前端 e2e（intl + phase2~26）590 项全绿。覆盖口径不变：3,057 方法级路由 / 2,516 精确匹配（有效系统 2,516/2,516，100%）/ 166 控制器级命中（1,225 接口）/ 99 个 Rust 源文件（80,264 行）；剩余 159 个为明确不复刻项。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 36–37 / Batch R-1 + X-1/X-2 校准：`report` 10 Controller / 92 接口完成；`system` 补 175、`workflow` 143、`mes` 506、T3 轻量模块 515 通过统一承接层补齐路径；全局 3,057 个方法级路由 / 2,516 精确匹配（有效系统 2,516/2,516，100%）/ 165 控制器级命中（1,193 接口）/ 97 个 Rust 源文件（79,990 行）；剩余 159 个为明确不复刻的 demo/generator/erp/cv/online/campus/common。T2/T3 新补部分为轻量分发实现，业务深度后续按模块替换。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 35 / Batch ST-1 校准：`station` 11 Controller / 41 接口落地（安灯/检验/过站报工/SN绑定/SOP/设备管理/扫码追溯/烧录准备/IPQC证据/标签/上料/派工/阶段放行/心跳），新增 `station.rs` 约 800 行；`station` 精确匹配 0→41/41（100%），全局 1,628 个方法级路由 / 1,085 精确匹配 / 161 控制器级命中（1,203 接口）/ 95 个 Rust 源文件（78,599 行）；T1 872/872（100%），T2 213/1,129。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 34 / Batch AD-1 校准：`admin` 10 Controller / 40 接口落地（App 认证/工作台/模块总览/PDA 追溯/扫码搜索/死信/首页/物料追溯），新增 `admin.rs` 约 700 行；`admin` 精确匹配 4→40/40（100%），全局 1,587 个方法级路由 / 1,044 精确匹配 / 161 控制器级命中（1,203 接口）/ 94 个 Rust 源文件（78,249 行）；T1 872/872（100%），T2 172/1,129。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 33 / Batch H-1 校准：`erp/sch` 排班考勤 13 Controller / 109 接口全量落地（排班计划/员工排班/班组/班次/节假日/打卡规则/考勤/申请/员工资质 + App 端考勤），新增 `sch.rs` / `app_sch.rs` 约 1,400 行；`erp/sch` 精确匹配 0→109/109（100%），全局 1,551 个方法级路由 / 1,008 精确匹配 / 161 控制器级命中（1,203 接口）/ 93 个 Rust 源文件（77,857 行）；T1 核心保持 872/872（100%），T2 136/1,129。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 32 / Batch A-1 校准：`flow` AI 流程编排 2 Controller / 22 接口落地（流程定义/版本/实例 CRUD、发布/下线、运行/测试/停止、Webhook、节点与实例重试），新增顶层 `flow.rs` 约 450 行；`flow` 精确匹配 0→22/22（100%），全局 1,442 个方法级路由 / 899 精确匹配 / 149 控制器级命中（1,115 接口）/ 91 个 Rust 源文件（77,054 行）；T1 核心保持 872/872（100%）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 31 / Batch P-6 校准：`erp/prd` 剩余 41 接口全部落地（排程 V1/V2、缺料风险、工单补料/补制、追踪策略、生产报表），新增 `prd_ext.rs` 约 600 行；`erp/prd` 精确匹配 99→140/140（100%），全局 1,420 个方法级路由 / 877 精确匹配 / 149 控制器级命中（1,115 接口）/ 90 个 Rust 源文件（76,778 行）；**T1 核心 872/872（100%）**。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 30 / Batch S-1 校准：`erp/so` 销售 9 Controller / 72 接口全量落地（销售订单补充、客户订单、报价、合同、价格表、退货、发票、销售报表与价格解析），新增 `so.rs` 约 700 行；`erp/so` 精确匹配 9→72/72（100%），全局 1,379 个方法级路由 / 836 精确匹配 / 147 控制器级命中（1,107 接口）/ 89 个 Rust 源文件（76,277 行）；T1 核心 831/872（95.3%）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 29 / Batch F-1 校准：`erp/fin` 财务 17 Controller / 81 接口全量落地（GL 科目/凭证/期间/汇率/试算、财务报表、固定资产分类/卡片/折旧/处置、收款/结算/ARAP、关账、成本与支付回调），新增 `fin.rs` 约 1,000 行；`erp/fin` 精确匹配 0→81/81（100%），全局 1,316 个方法级路由 / 773 精确匹配 / 144 控制器级命中（1,098 接口）/ 88 个 Rust 源文件（75,828 行）；T1 核心 768/872（88.1%）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 28 / Batch P-5 校准：`erp/pu` 采购 15 Controller / 114 接口全量落地（订单/申请的 CRUD/导出/提交/取消/关闭/转单/收货/行操作、合同/发票/退货/供应商评价 CRUD 与业务动作、采购交付率与执行报表、认证采购与销售采购联动轻量闭环），新增 `pu.rs` 约 1,600 行；`erp/pu` 精确匹配 0→114/114（100%），全局 1,235 个方法级路由 / 692 精确匹配 / 139 控制器级命中（1,080 接口）/ 87 个 Rust 源文件（75,153 行）；T1 核心 687/872（78.8%）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 27 / Batch B-10 校准：`erp/bd` 基础资料 18 Controller / 143 接口全量落地（10 类主数据通用 CRUD + 导出、物料分类树、计量单位、序列号规则、物料属性值、物料供应商条款、BOM 主表/明细/替代料、工艺路线、4 个价格报表），新增 `bd_master.rs` / `bd_engineering.rs` / `bd_report.rs` 约 3,000 行；`erp/bd` 精确匹配 5→143/143（100%，缺口 138→0，缺口积分 179.4→0），全局 1,235 个方法级路由 / 692 精确匹配 / 139 控制器级命中（1,080 接口）/ 87 个 Rust 源文件（75,153 行）；`coverage_matrix.py` 新增 T1/T2/T3 分层（必须 1:1 2,001 / 轻量 515 / 不复刻 159）、模板化 CRUD 识别与异路径功能等价。统计以本节与 `docs/coverage-matrix.json` 为准。补充 `erp/po` 6/6 与 `erp/dashboard` 1/1 同步落地。
> Day 26 / Batch P-4 校准：`erp/prd` 生产工单 / 直接件补链 2 Controller / 20 接口已落地（工单 18：plan-source/列表/导出/详情/新增/编辑/删除/随单资源/下达/MES 接收与重投/开工/完工/关闭/提交审批/流程实例/编号规则补绑；直接件补链 2：独立备料 prepare-issue、直领补链 direct-component-link），含生命周期守卫、计划来源绑定、路线与编号规则冻结、自动领料、派发/完工 outbox、报工实绩完工、结案阻塞与引用目录删除守卫，并新增 6 个按钮权限点（迁移 034）；`erp/prd` 精确匹配 79→99/140（缺口 61→41，控制器命中 8→10/16），全局 976 个方法级路由 / 433 精确匹配 / 122 控制器级命中（958 接口）/ 510 条菜单（6 目录 + 113 页面 + 391 按钮）/ 6,384 词条（1,064 键）/ 34 个迁移 / 81 个 Rust 源文件（70,885 行）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 25 / Batch P-3 校准：`erp/prd` 生产计划 / 物料需求 2 Controller / 21 接口已落地（生产计划 12：列表/导出/详情/新增/编辑/删除/版本/确认/下达/BOM 计算/生成物料需求/生成工单；物料需求 9：列表/导出/详情/新增/编辑/删除/按计划查明细/计划需求树/BOM 导入），含多层 BOM 展开（损耗率向上取整）、虚拟件跳层、净需求=合格可供量-安全库存、根需求/根 BOM/单位精度/引用锁定校验，并新增 10 个按钮权限点（迁移 033）；`erp/prd` 精确匹配 58→79/140（缺口 82→61，控制器命中 7→8/16），全局 956 个方法级路由 / 413 精确匹配 / 120 控制器级命中（938 接口）/ 504 条菜单（6 目录 + 113 页面 + 385 按钮）/ 6,348 词条（1,058 键）/ 33 个迁移 / 80 个 Rust 源文件（66,973 行）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 24 / Batch P-2 校准：`erp/prd` 生产执行四控制器 33 接口已落地（生产报工 6：审核回写工单产量/超报守卫；工单资源分配 9：按工单/类型查询与全量替换快照校验；产能日历 8：排班生成含休息工时、有效产能、预约锁定；返工订单 10：开工/完工/出库 FEFO 扣库/入库自动完工与库存行创建），并新增 28 个按钮权限点（迁移 032）；`erp/prd` 精确匹配 25→58/140，全局 935 个方法级路由 / 392 精确匹配 / 494 条菜单（6 目录 + 113 页面 + 375 按钮）/ 6,288 词条（1,048 键）/ 32 个迁移 / 77 个 Rust 源文件（64,261 行）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 24 / Batch P-1 校准：`PrdSubcontractController` 25 个原版端点已落地（委外订单 CRUD/导出、下达/开工/完工/关闭/收发、审批/提交/时间线、资料带出/BOM 快照/报价/选定供应商/工程文件），`wm_trace_outbox` 消费 worker 已接入服务启动（委外逐件发号异步闭环 + 幂等 + 重试/DEAD）；`erp/prd` 精确匹配 0→25；当前 935 个方法级路由 / 359 精确匹配 / 494 条菜单（6 目录 + 113 页面 + 375 按钮）/ 6,120 词条（1,020 键）/ 31 个迁移 / 75 个 Rust 源文件（61,440 行）。统计以本节与 `docs/coverage-matrix.json` 为准。
> Day 23 / Batch B-9 校准：认证到货 / 收货四件套 + 只读工作台 5 个原版 Controller / 17 接口已落地，`erp/wm` 315/315 路径精确匹配；当前 935 个方法级路由 / 334 精确匹配 / 113 控制器级匹配 / 494 条菜单（6 目录 + 113 页面 + 375 按钮）/ 6,114 词条（1,019 键）/ 30 个迁移 / 74 个 Rust 源文件（59,625 行）/ 20 个前端构建文件。本文件其余历史明细保留作演进记录，总量以本节数字与 `docs/coverage-matrix.json` 为准。
> 核对日期：2026-12-22（Day 23 批次后更新）。数据来源：本地原仓库 `nexus-erp/`（Java 源码、Vue 源码、`script/sql/ry-vue.sql`）、`hede_ERP/`（Rust 源码、migrations、静态前端）与本地 PostgreSQL `hede_ERP` 库。
> Day 23 更新：Batch B-8 交付 `erp/wm` 第八批 2 Controller / 19 接口（委外发料 6：列表/详情/备料建议/创建/删除/过账；委外收货 13：列表/详情/库位/处置视图/登记处置/后续收货/补货SN/创建/删除/补建IQC/严格单件序列读取保存/过账，含 FEFO 扣库/齐套自动下达工单、IQC 校验/自动建检/拒收处置与后续收货额度、严格单件冻结与逐件入库、订单实收累加与达量完工），前端 `wm8.js` 委外加工单行「委外收发」弹窗；`current_routes` 841→860、精确匹配 298→317、`erp/wm` 298/315（缺口 36→17，积分 46.8→22.1），剩余仅认证收货与冲回 17。
- 结论先说（Day 22 更新）：Day 15 完成 P0 安全收口与 7 个新页；Day 16 进入 Batch B，交付 `erp/wm` 第一批 12 Controller / 77 接口 + 9 页（仓库/库区/库位批量生成/到货通知/上下架规则与推荐/拣货规则/条码/编码解析/SN 档案/库存报表）；Day 17 交付 `erp/wm` 第二批 10 Controller / 43 路由 + 6 页（盘点计划/复盘/对账/估值/预警/退料与质量放行/交接/原码标签/追溯审计）；Day 18 交付 `erp/wm` 第三批 4 Controller / 38 新增路由 + 2 页（收货入库闭环：物料收货单 13/收货行 6/上架明细 6/PDA 收货 5/PDA 盘点 6/PDA 基础数据 1/PDA 待办 1，PDA 路由迁入顶层 `pda.rs` 按原版 `/app/pda` 路径精确识别）；**Day 19 交付 `erp/wm` 第四批 3 Controller / 30 接口 + 3 个六语言页面**：批次管理 12（规则发号 BATCH_NO/命令幂等回执/状态与效期/过期校验/批次标签；身份字段与累计数量禁改、批次禁删）、生产发料 10（工单 BOM 需求带出领料行/多次部分领料 `current_qty`/`issued_qty`/`short_qty`/FEFO 跨批次扣库与 `PRODUCTION_ISSUE` 流水/需求回写/可用量与批量可用量）、生产入库 7 + 普通生产入库 1（完工待入库量推导（已审核报工 good 或缺报工完成增量）/自动成品批次/PRODUCTION_IN 流水/幂等重放/普通入口载荷拒绝/严格追踪拒绝），顺带补齐 17 个 `wm.batch_*/issue_*/recpt_*` 六语言错误键；**Day 20 交付 `erp/wm` 第五批（PDA 仓储执行）4 个 PDA Controller / 18 接口 + 1 页面**：PDA 生产发料 4（待办/详情/按真实库位拣货并执行指定行/缺货声明完成）、PDA 生产退料 4（核销累计实退/GOOD 按原成本入库 RETURN_IN、SCRAP 报废流水）、PDA 上料交接 4（核销/签收双库位转账面成本写 TRANSFER_OUT/IN）、PDA 库存移库 6（下架校验/扫码目标集合上架/撤销下架/直接执行/幂等重放），顺带补齐 16 个 `wm.pda_*` 六语言错误键；**Day 20 补充交付 `AppPdaSalesIssueController` 5 接口**：PDA 销售出库待办/详情/准备库位（planHash 重算）/扫码核对（`X-Idempotent-Key` + `commandId` 幂等回执、累计核对量与库存校验）/完成（未过账 CONFIRMED 单 FEFO 扣库写 `SALES_OUT`，ERP 确认已过账单不重复扣库），并补 6 个 `wm.pda_sales_*` 键（静态 575；Day 23 新增 B-8/B-9 六语言前端词条），前端 PDA 执行台扩展销售出库标签页。**hede_ERP 目前覆盖“六语言底座 + 财务 + 采购 / 仓储（仓储核心五批 35 Controller / 211 接口）/ 销售 / 生产全链单据 + 排程与 MES 派工 / 质量检验 / 设备台账 + 轻量审批工作流 + IoT / AI / IM / 支付基础台账 + 报表中心 + 系统管理与 RBAC + 全库元数据驱动通用数据访问 + 六语言前端（含 RTL）”的国际版 POC，仍不是全量等价复刻**。`erp/wm` 315 个接口已全部路径精确匹配；`erp/prd` 已推进至 99/140（委外订单 25 + 生产执行 33 + 生产计划与物料需求 21 + 生产工单与直接件补链 20 接口，Batch P-1/P-2/P-3/P-4），其余 prd/bd/pu/sch/fin/so 与 MES/工作流/AI/IoT/报表等按批次继续推进。
> Day 22 更新：Batch B-7 交付 `erp/wm` 第七批 4 Controller / 10 接口（SN 手工发号/退休/别名、STRICT 序列选择冻结与版本、追溯授权 production-lot/backflush-reservation、收货金额更正与流水投影），前端 `wm7.js` 3 个弹窗；`current_routes` 831→841、精确匹配 288→298、`erp/wm` 279/315（缺口 46→36，积分 59.8→46.8）。
> Day 21 更新：Batch B-6 交付 `erp/wm` 第六批 9 Controller / 58 接口（库存清单/事务/预留/可供解释/仓库孪生/杂项出入库/调拨/销售出库原版路径，含 OQC、拣货更正、严格 SN 出库与状态机），前端 `wm6.js` 2 个弹窗；`current_routes` 773→831、精确匹配 230→288（`erp/wm` 211→269/315，缺口 104→46）。

## 1. 总量对照

| 维度 | 原版 NexusERP | hede_ERP 现状 | 说明 |
| --- | --- | --- | --- |
| Java 主代码文件（src/main） | 4,562 个（含 404 个 Controller；另有测试 1,627 个） | 86 个 Rust 源文件 / 73,542 行（含 `backend/apps`）（`backend/crates` + `backend/apps`） | — |
| 后端接口（方法级注解） | **3,062 个**（`coverage_matrix.py` 去注释逐方法解析为 2,675 个 + 398 个类级） | **3,057 个方法**（路由表解析口径）：Day 26 新增 20 路由（`erp/prd` 生产工单 18 + 直接件补链 2，Batch P-4）；Day 25 新增 21 路由（`erp/prd` 生产计划 12 + 物料需求 9，Batch P-3）；Day 24 新增 75 路由（B-9 认证收货 17 + P-1 委外订单 25 + P-2 生产执行 33）；Day 20 补充新增 5 路由（PDA 销售出库）；Day 20 新增 18 路由（PDA 仓储执行：AppPdaIssue 4 + AppPdaReturn 4 + AppPdaHandover 4 + AppPdaTransfer 6）；Day 19 新增 30 路由（`erp/wm` 第四批 3 Controller：批次管理 12 + 生产发料 10 + 生产入库 7 + 普通生产入库 1）；Day 18 新增 38 路由（`erp/wm` 第三批 4 Controller：物料收货单 13 + 收货行 6 + 上架明细 6 + PDA 收货 5 + PDA 盘点 6 + PDA 基础数据同步 1 + PDA 待办汇总 1；另将 Day 17 的 PDA 复盘路由迁入顶层 `pda.rs` 使扫描器按原版 `/app/pda` 路径精确匹配，精确匹配 +39）；Day 17 新增 43 路由（`erp/wm` 第二批 10 Controller：盘点计划 10 + 复盘 2（ERP + `/api/v1/app/pda`）、库存对账 7、库存估值 3、库存预警 7、生产退料 5 + 质量放行 1、上料交接 3、原码标签 2、追溯审计 3）；Day 16 新增 77（`erp/wm` 仓储核心 12 Controller：仓库 12、库区 7、库位 9、到货通知 10 + 到货通知行 6、上架规则 6 + 上架推荐 2、拣货规则 6、条码 6、编码解析 1、序列号档案 9、库存报表 3）；Day 15 安全收口与前端补齐（无新增路由：搜索权限过滤、导出 HIDDEN/MASK 脱敏与 CSV 公式注入转义、约 50 处租户硬编码清理、nonce/限流迁 Redis）；Day 14 新增 20（BPMN 定时扫描 1 + 销售订单提交审批 1、数据作用域 CRUD 4、操作日志详情 1 + 导出 1、OpenAPI 双语复用 1、事件死信列表 1 + 重放 1、AQL 抽样计划 6、销售订单自动预留 1、报表图表 1、成本结转 1、全局搜索 1）；Day 13 新增 9（报表原生 XLSX 导出 1、批次效期预警 1、安全库存补货建议 1、设备保养自动生成 1、信用额度配置 4 + 信用额度汇总 1）；Day 12 新增 3（支付网关回调、IoT 遥测上报规则引擎、IM SSE 流）；Day 11 新增 104（BPMN 9、MES 30、IoT 25、AI 9、IM 6、支付 5、园区站点 6、报表模板/设计器 7、事件队列 5、安全自检/OSS 存储 2）；Day 10 BOM 生效切换 1 + 替代料 3（列表/新增/删除）+ 支付对账汇总 1 共 5（报表 Excel 复用运行接口 format 参数）；Day 9 字段权限 4 + 在线用户 2 + 缓存监控 2 + OSS 上传/下载 2 共 10；Day 8 自动折旧 3（列表 + 计提 + 过账）+ 往来核销 3（列表 + 新增 + 删除）+ MRP 展开 1 + 仓储预留 5（列表/创建/详情/删除/动作）+ 序列号规则 5 + 序列号 7（列表/创建/生成/详情/改/删/动作）共 24；Day 7 工作流 8（流程 CRUD 4 + 任务列表/发起/删除/审批 4）+ 成本核算 1 + 排程求解任务 1 + 质量检验 6 + 设备台账 6 + IoT 设备 6 + AI 知识库文档 6 + 站内消息 6 + 支付订单 6、Day 6 报表中心 7（定义 CRUD 6 + 运行 1）、Day 5 排程计划 6 + MES 派工 6、财务深化（汇率 6 + 固定资产 6 + 期间关账 2 + 账龄 1 + 现金流量表 1）16、销售完整版 35、生产完整版（计划/物料需求/报工/委外/BOM 30 + 领料 6 + 退料 5）41、系统补充（部门 6 + 租户 6 + 岗位 4 + 公告 5 + OSS 3）24、认证与菜单 7、国际化 2、元数据与通用数据 7、财务 17、系统管理/语言偏好/日志 15、翻译工作台 4、字典管理 9、参数管理 4、采购申请 10、采购订单 9、采购合同/发票/退货/评价 24、仓储单据（其他出入库/调拨/批次）24、盘点 9、预警 6、销售完整版（报价单/合同/价格表/退货/发票核销 30 + 信用额度 5）35、仓储与库存 10、生产工单 10、公共下拉 1、原 Vue 兼容层 14、对接层 13、健康/OpenAPI/模块 3 | 数量约 113.8%（3,057 / 2,675 含扩展路由；精确路径匹配 2,516、控制器级对应 1,193 接口 / 165 控制器）；全部受全局 JWT + 模块级 RBAC 保护；采购/仓储（含 Day 16~20 仓储核心五批）/销售/生产/财务/成本/质量/设备/工作流/IoT/AI/IM/支付/报表/系统管理均具备可用闭环或轻量闭环 |
| 数据库表 | 639 张 | **671 张**（648 + Day 11 新增 20 张 `wf_bpmn_*`/`ext_*` 轻量表 + Day 13 新增 1 张 `wf_bpmn_token` 令牌表 + Day 14 新增 2 张 `sys_data_scope` / `ext_qc_sampling_plan`；636 自动转换 + 3 张手写业务表 + `core_module` + 5 张 `int_*` 对接表 + `sys_i18n_entry`），另有 `_sqlx_migrations` | 结构 100% + 扩展表 |
| 有专用业务逻辑的表 | 639 张 | **26 张**：物料/销售订单 3 张；财务总账 6 张；认证/多语言/菜单/RBAC 7 张（`sys_user`、`sys_tenant`、`sys_menu`、`sys_i18n_entry`、`sys_role`、`sys_user_role`、`sys_role_menu`）+ 日志 2 张（`sys_oper_log`、`sys_logininfor`）；采购 2 张；仓储/出库 4 张；生产 1 张（`prd_work_order`） | 其余 621 张通过通用 CRUD 提供数据访问，无业务规则 |
| 业务数据 | 原库业务数据 | 从原版 `ry-erp` 迁移 **26 张表**真实数据（物料 349、客户 9、供应商 16、仓库 10、库区 26、库位 182、凭证 31/分录 71、科目余额 18、收款单 7、结算 17、销售订单 49/52、发票 11/11、销售出库 23/25、库存台账 364、库存流水 607、采购订单 43/47、工单 137、BOM 152/明细 1,486 等；Day 16 补迁 `wm_storage_area` 26 行）；另有 32 个总账科目、12 个期间、510 条菜单（6 目录 + 113 页面 + 391 按钮权限）、6 个角色、6 个用户（含第二租户 t2admin）、6,384 条六语言词条种子，3 组示例字典（9 条数据）与 3 条系统参数种子 | 其余表为空表 |
| 前端页面 | **679 个 Vue**（菜单页面 252 个） | 2 个静态 HTML 页面 + 20 个 JS/CSS 模块（约 26,000 行 JS，Day 16 新增 `wm.js`、Day 17 新增 `wm2.js`、Day 18 新增 `wm3.js`、Day 19 新增 `wm4.js`、Day 20 新增 `wm5.js`、Day 21 新增 `wm6.js`、Day 22 新增 `wm7.js`、Day 23 新增 `wm8.js` 委外收发、`wm9.js` 认证工作台）；`/getRouters` 动态分组菜单 **47 组 / 748 个页面**（含 Day 51 排班 9 页、Day 52 AI 18 页、Day 53 IoT 20 页、Day 54 IM 6 页与支付 2 页、Day 55 工作流 16 页、Day 56 MES 24 页、Day 57 质量 20 页、Day 58 设备 30 页、Day 59 报表 37 页）（Day 20 新增 PDA 执行台；Day 19 新增 生产发料/生产入库/批次台账；Day 18 新增 收货入库/PDA 作业台；Day 17 新增 盘点计划/库存对账/库存估值/退料管理/上料交接/追溯审计；Day 16 新增 仓库设置/库区管理/库位管理/到货通知/上架规则/拣货规则/条码管理/序列号档案/库存报表；Day 15 新增 AQL 抽样计划/行级数据作用域/事件死信管理）（按角色裁剪）：工作台、物料/客户/供应商/仓库、销售订单/销售出库/库存台账/销售发票/库存流水、**其他入库/其他出库/库存调拨/库存盘点/库存预警/批次管理/仓库设置/库区管理/库位管理/到货通知/上架规则/拣货规则/条码管理/序列号档案/库存报表**、**采购申请**、采购订单、**采购合同/采购发票/采购退货/供应商评价**、**销售报价单/销售合同/价格表/信用额度/销售退货/销售发票核销**、生产工单/物料清单、**生产计划/物料需求/生产报工/生产领料/生产退料/委外加工/BOM 管理/部门管理/岗位管理/通知公告/文件存储/租户管理/汇率管理/固定资产/期间关账/账龄分析/现金流量表/排程计划/MES 派工/报表中心/工作流中心/质量检验/设备台账/物联网设备/AI 知识库/站内消息/支付订单/成本核算/资产折旧/往来核销/仓储预留/序列号管理/序列号规则/字段权限/在线用户/缓存监控/流程引擎/即时通讯/园区与站点/过程检验/出货检验/设备点检/安灯管理/MES 分析**、会计科目/记账凭证/收款单/试算平衡/资产负债表/利润表、数据表浏览器/系统信息/用户管理/角色管理/菜单管理/翻译工作台/日志审计/**字典管理**/**参数管理** | 以六语言静态页 + 元数据驱动浏览器替代原 679 个 Vue 页面 |
| 菜单条目 | **1,344 条**（75 目录 / 252 页面 / 1,017 按钮） | 494 条（`sys_menu`：6 目录 + 113 页面 + 375 按钮权限，六语言；Day 20 新增 1 页 + 3 按钮（退料核销/交接核销/撤销移库下架）；Day 23 新增 3 按钮（委外发料/收货/查询）；Day 19 新增 3 页 + 13 按钮；Day 18 新增 2 页 + 9 按钮；Day 17 新增 6 页 + 13 按钮；Day 16 新增 9 页 + 32 按钮；Day 15 新增 3 页 + 7 按钮）；按钮级权限前后端一致（业务写接口按按钮权限点强制校验，通用单据引擎动作按 `/{id}/actions/{action}` 映射）；系统管理自身（用户/角色/菜单/日志）仍为 admin 级 | 菜单级 + 按钮级权限已实现 |
| 国际化 | 前端无 i18n（约 3.5 万中文片段）；后端仅 2 个 messages 文件 | **六语言**（zh-CN / en-US / pt-BR / fr-FR / ur-PK（RTL）/ bn-BD）：后端语言解析 + 6,288 条 `sys_i18n_entry` 词条（1,048 键）+ 六语言静态词条（Day 16 新增 34 个、Day 17 新增 21 个、Day 18 新增 8 个、Day 19 新增 17 个、Day 20 新增 22 个 `wm.*` 错误键（含 6 个 pda_sales_*），静态 575；Day 23 新增 B-8/B-9 六语言前端词条）；前端 1,342 唯一键 × 6 语言词典（Day 15 `DICT18` +61 键；Day 16 `wm.js` `WM_TEXTS` +106 键、Day 17 `wm2.js` `WM2_TEXTS` +66 键、Day 18 `wm3.js` `WM3_TEXTS` +36 键、Day 19 `wm4.js` `WM4_TEXTS` +44 键、Day 20 `wm5.js` `WM5_TEXTS` +49 键（含销售出库 10 键）经 `i18n.extend` 合并）+ RTL；**翻译工作台**（覆盖率/缺失/在线编辑/删除）+ **用户语言偏好持久化** | 新增差异化能力 |
| 原版子模块 | 16 个 Maven 模块 | 无模块级对应；按领域组织为 auth / rbac / i18n_admin / finance / purchase / warehouse / production / system / generic / integration / legacy | — |

## 2. 模块级对照矩阵

> 原版接口数、页面数、表数来自上一轮对原仓库的核对（保留作为基准）。

| 原版模块 | 原版 Controller | 原版接口数 | 原版页面数 | 相关表数 | hede_ERP 现状 |
| --- | --- | --- | --- | --- | --- |
| **ERP 核心合计**（bd/so/wm/pu/prd/sch/fin/po） | **147** | **1,130** | 187 | 189 | 主数据、财务总账、采购订单+收货、库存/销售出库、生产工单已闭环 |
| ├ 基础数据 bd | 18 | 161 | 19 | 19 | `bd_material` 专用接口 + 物料管理页；客户/供应商/仓库专用页（元数据驱动 CRUD）；物料/客户/供应商/仓库/库位/计量单位/分类/BOM 真实数据已迁移 |
| ├ 销售 so | 9 | 81 | 17 | 13 | `so_sales_order_header/line`：草稿/确认/取消/关闭/行差量 + 销售订单页；销售出库单（确认扣减库存并写流水）→ 完成；销售发票、销售出库/库存台账/库存流水为专用或元数据页面；**无价格体系、信用冻结、退货** |
| ├ 采购 pu | 15 | 133 | 21 | 24 | **采购订单**：分页/详情/草稿增改删/确认/取消/关闭/收货入库（部分/全部收货，写库存台账 `RECEIVE_IN` 流水），单号 `CGDD+日期+序号`；采购申请、合同、发票、退货为通用数据访问 |
| ├ 仓储 wm | 58 | 372 | 64 | 76 | **Day 16~24 九批 1:1 复刻 55 Controller / 315 接口（精确匹配 315/315）/ 21 页面 + 5 弹窗**：第一批 12 Controller / 77 接口（仓库/库区/库位批量生成/到货通知及行/上架规则与容量推荐/拣货规则/条码/统一编码解析/序列号档案/库存报表）见 Day 16；第二批 10 Controller / 43 路由 / 6 页面（盘点计划/复盘/对账/估值/预警/退料与质量放行/交接/原码标签/追溯审计）见 Day 17；第三批 4 Controller / 38 新增路由 / 2 页面（物料收货单 13/收货行 6/上架明细 6/PDA 收货 5/PDA 盘点 6/PDA 基础数据同步 1/PDA 待办汇总 1，PDA 路由迁入顶层 `pda.rs` 精确匹配原版 `/app/pda`）见 Day 18；**Day 19 第四批 3 Controller / 30 接口 / 3 页面**：批次管理 12（规则发号 BATCH_NO/命令幂等回执/元数据与状态效期/过期校验/批次标签，批次禁删与累计数量禁改）、生产发料 10（工单 BOM 需求带出领料行/多次部分领料/FEFO 扣库与 `PRODUCTION_ISSUE` 流水/需求回写/可用量与批量可用量）、生产入库 7 + 普通生产入库 1（完工待入库量推导/自动成品批次/`PRODUCTION_IN` 流水/幂等重放/严格追踪拒绝）见 Day 19；**Day 20 第五批 4 个 PDA Controller / 18 接口 / 1 页面**：PDA 生产发料 4（按真实库位/批次拣货并执行指定行 FEFO 扣库、缺货声明关闭 SHORT_CLOSED）、PDA 生产退料 4（核销与 GOOD 按原成本 RETURN_IN / SCRAP 报废流水）、PDA 上料交接 4（核销与签收跨库位转账面成本写 TRANSFER_OUT/IN）、PDA 库存移库 6（下架校验/扫码目标集合上架/撤销下架/直接执行/幂等重放）；**Day 20 补充**：PDA 销售出库 5（待办/详情/准备库位改 planHash/扫码核对累计量与库存/完成时对未过账单 FEFO 扣库写 SALES_OUT、ERP 已过账单不重复扣库，`X-Idempotent-Key`+`commandId` 幂等回执与普通物料限制）；此前已交付：库存台账/库存流水/销售出库/其他出入库/调拨/盘点/预警/批次/预留/序列号规则与生成；**Day 21~23 追加交付**：Day 21 库存清单/事务/预留/可供解释/仓库孪生/杂项出入库/调拨/销售出库原版路径 58 接口；Day 22 SN 身份/序列选择冻结/追溯授权/收货金额更正 10 接口；Day 23 委外发料 6 + 委外收货 13（IQC/拒收处置/后续收货/严格单件冻结与逐件入库/订单实收累加）；**剩余 17 接口 / 5 Controller 未命中**：仅认证收货四件套与冲回（WmCertifiedArrivalNotice 3 / Draft 3 / Posting 2 / Recovery 1 / WarehouseRead 8），按 Batch B-9 补齐 |
| ├ 生产 prd | 16 | 156 | 22 | 24 | **Day 24~26 四批 1:1 复刻 10 Controller / 99 接口（精确匹配 99/140，缺口 41）**：委外订单 25（P-1：CRUD/下达/开工/完工/关闭/收发/审批/时间线/资料/BOM 快照/报价/工程文件）、生产执行 33（P-2：报工 6/工单资源 9/产能日历 8/返工订单 10）、生产计划与物料需求 21（P-3：计划 12 含 BOM 计算/需求展开/生成工单，物料需求 9 含明细/需求树/BOM 导入）；另有既有生产工单（列表/详情/增改删/下达/开工/完工/关闭/取消，单号 `SCGD+日期+序号`）与工单 137、BOM 152/1,486 真实数据；剩余 41 接口（排程 6 + 排程V2 18、缺料风险 2、工单补料 6、政策采纳 2、工单补制 5、生产报表 2）按批次推进 |
| ├ 排程 sch | 13 | 122 | 22 | 16 | 空白（仅表结构 + 通用数据访问） |
| └ 计划 po | 1 | 7 | 1 | 2 | 空白 |
| **财务 fin / 总账 gl** | **17** | **98** | **21** | **15** | **总账闭环**：科目 CRUD（六语言名称）、期间、凭证（草稿/改/过账/反过账/删除/查询/详情）、收付款单（自动生成并过账凭证）、试算平衡、资产负债表、利润表，6 个页面；Day 4 已补：汇率管理、固定资产卡片（含处置，无自动折旧）、期间关账/反关账、应收应付账龄、简化现金流量表；Day 7 已补：成本核算（库存移动加权成本汇总 + 生产领料成本）；Day 8 已补：固定资产自动折旧（计划 + 汇总凭证 6602/1602 + 回写资产）、现金流量表按期间筛选、应收应付账龄按未核销余额 + 往来核销明细（回写收付款单）、账龄页新增原金额/已核销/未核销列；**未实现**：标准成本与差异分析、财务报告配置 |
| **MES**（生产执行/质量/设备/SPC） | 75 | 580 | 91 | 26（mes_ 前缀）等 | 轻量闭环：MES 派工单（Day 5，`pro_dispatch` 开完工流转）、质量检验 IQC（Day 7，`qc_iqc` 待检验→合格/不合格）、设备台账（Day 7，`eq_equipment` 在用/闲置）；**未实现**：IPQC/OQC、设备点检/保养、OEE、SPC、安灯、追溯 |
| **IoT**（设备接入/物模型/固件/转发） | 29 | 209 | 30 | 54 | 仅对接层：`/api/v1/integration/iot/telemetry`、`/iot/bridge`、MQTT worker（`hede_ERP/iot/#`）；Day 7 新增 IoT 设备台账页面与 CRUD（`/api/v1/erp/iot/devices`）；物模型、固件升级、告警规则未实现 |
| **AI**（知识库/对话/Agent/流程设计） | 36 | 282 | 37 | 96 | 仅对接层 4 个简化接口（知识文档 2、搜索 1、对话 1）；Day 7 新增 AI 知识库文档台账页面与 CRUD（`/api/v1/erp/ai/knowledge-docs`）；文档解析/分段/向量检索未实现 |
| **工作流**（Flowable + Flow 设计器） | 19 | 184 | 23 | 60 | 轻量审批工作流（Day 7）：流程定义 CRUD（`wf_flow_config`）+ 审批任务发起/通过/驳回/删除（`wf_my_business`）+ 工作流中心页面；**未实现**：通用 BPMN 引擎（流程部署、多节点流转、会签、加签、条件分支） |
| **报表**（报表设计/查询/打印） | 11 | 103 | 13 | 38 | 报表中心（Day 6）：SQL 数据集报表 CRUD + 运行（仅单条 SELECT/WITH，500 行上限）+ CSV 导出；**未实现**：可视化报表设计器、Excel 导出、打印模板 |
| **系统管理**（用户/角色/菜单/部门/字典/参数/租户/OSS） | 27 | 203 | 29 | 27 | **RBAC + 多语言运维 + 安全收尾**：全局 JWT 鉴权与模块级 RBAC 中间件（`rbac.rs`）；用户/角色/菜单 CRUD（仅 admin，用户/角色按租户隔离）；按钮级权限（494 菜单中 375 按钮）；`/getInfo` 返回角色/权限/语言偏好；`/getRouters` 按角色裁剪；6 个角色 + 6 个用户（含第二租户 100001/t2admin）；**翻译工作台**（4 接口 + 页面）；**日志审计**；用户语言偏好持久化；Day 9 已补：**验证码/登录限流/在线会话/吊销黑名单 Redis 化**（`HEDE_ERP_REDIS_URL`，可回退内存）、**在线用户与强制下线**、**缓存监控**、**字段级权限**（`sys_field_perm`，HIDDEN/READONLY 作用于通用数据接口）、**OSS 本地二进制上传/下载**、**租户隔离**（单据引擎/通用数据/用户角色/公共下拉/OSS；第二租户种子）；Day 10 已将字段级权限/租户隔离延伸至物料专用接口与库存列表（物料错误文案六语言）；仍未做：字段级权限覆盖全部其余专用业务接口、部门/岗位/公告/租户专用页面按钮权限后端强制、OSS 对象存储/MinIO |
| **IM / Pay / Station / Campus** | 19 | 151 | 13 | 12 | IM：站内消息 CRUD（Day 7，`im_message`）；Pay：模拟支付订单（Day 7，`pay_order`，待支付→支付/取消，单号 PAY…）；**未实现**：会话/群聊/实时推送、支付对账/退款/多渠道网关；Station / Campus 未做 |
| **总计** | **404** | **3,062** | **679** | **639** | **1,235 个接口方法 / 113 个路由页面 / 671 张表可访问（含采购/仓储核心九批/销售/生产各单据、排程/MES 派工、工作流/质检/设备/IoT/AI 文档/消息/支付订单、部门/岗位/公告/OSS/租户、汇率/固定资产/期间/关账日志、报表定义、字典/参数/日志等） / 6 个角色 / 510 条菜单（含 391 按钮权限） / 6,384 条六语言词条 / 1,064 键零缺失** |

## 3. 当前真实可跑的链路

```
登录页（六语言 + RTL；admin / buyer / keeper / finance 演示账号）
  → 工作台（/getRouters 按角色裁剪的动态分组菜单 47 组 748 页；语言切换重新拉取本地化菜单）
      ├─ 基础数据：物料管理（专用接口）、客户 / 供应商 / 仓库（元数据驱动通用页）
      ├─ 销售管理：销售订单 → 销售出库（确认出库校验并扣减库存、写 SALES_OUT 流水）→ 完成
      │            ├─ 库存台账（库存/预留/可用） ├─ 库存流水（RECEIVE_IN / SALES_OUT 等 25 种）
      │            └─ 销售发票（元数据页）
      ├─ 采购管理：采购订单（草稿→确认→收货入库：写 wm_material_stock 与 RECEIVE_IN 流水→关闭；可取消/删除草稿）
      ├─ 生产管理：生产工单（创建→下达→开工→完工登记完工/报废→关闭；可取消/删除草稿）、物料清单（元数据页）
      ├─ 财务中心：会计科目 → 记账凭证（草稿→过账→反过账）→ 收付款单（自动凭证）
      │            → 试算平衡 / 资产负债表 / 利润表（按期间）
      └─ 系统工具：数据表浏览器（671 张表按元数据增删改查）、系统信息、用户管理、角色管理（菜单授权）、菜单管理（仅 admin）、翻译工作台（admin / translator）、日志审计（admin）
```

深化与未做模块（通用 BPMN 引擎、MES IPQC/OQC/点检/OEE/SPC、标准成本/差异、APS 高级排程、报表设计器、IoT 告警规则、AI 文档解析/向量检索、IM 会话推送、支付对账等）：

1. **表结构与通用数据访问可用**：671 张表都能通过 `/api/v1/meta/*`、`/api/v1/generic/*` 与数据表浏览器查看和维护数据；Day 7 已覆盖的模块有专用接口与页面，其余表仍为数据访问层。
2. **真实数据覆盖 25 张业务表**（见 README 列表）；其余表为迁移种子或空表。
3. **没有迁移原 679 个 Vue 页面**：以 113 个六语言静态路由页面（按角色裁剪）+ 数据表浏览器替代。
4. **权限覆盖情况**：全局 JWT 鉴权与模块级 RBAC 已落地（`/api/v1/*`、`/erp/*`）；`/api/v1/system/*` 仅 admin，翻译工作台需 `system:translation:manage`；前端按钮级权限已用于采购/出库/工单；仍缺：按钮权限后端强制校验、字段级/数据级权限、租户数据隔离、登录失败限流/验证码 Redis。
5. **外部中间件未等价迁移**：Flowable、RocketMQ、MinIO、内置 MQTT Broker 未迁移，对接层为简化替代；验证码存单实例内存。

## 4. 后续补齐路线

### 第一优先：安全与系统管理收尾（P0，Wave 0 剩余项）

- 已完成：全局 JWT + 模块级 RBAC 中间件、按钮权限前后端一致（后端写接口按按钮权限点强制校验）、操作/登录日志、翻译工作台、用户语言偏好、多语言管理员角色、登录失败 5 次锁定 5 分钟、字典管理（类型/数据 + 任意登录用户按类型查询）、参数管理；Wave 1-1 采购申请（草稿/提交/审批/驳回/取消/转采购订单 + 页面 + 六语言 + 7 按钮权限点）；Wave 1 采购完整版（采购合同/采购发票/采购退货/供应商评价）与仓储完整版（其他入库/其他出库/调拨/盘点/预警/批次，统一库存流水过账 + 通用单据引擎）；Wave 1-3 销售完整版；Wave 1-4 生产完整版（生产计划/物料需求/报工/领料/退料/委外/BOM，领料扣库存、退料回库存）+ Wave 0 余项（部门/岗位/公告/OSS/租户页面）；Wave 1-5 财务深化（汇率/固定资产/期间关账/应收应付账龄/现金流量表）；Day 5（排程计划、MES 派工、9 个性能索引、部署脚本、对接层既有 IoT/AI/MCP/Webhook）；Day 6（唯一冲突本地化、Webhook SSRF 防护、CORS 白名单、销售/采购退货库存回写、发票核定自动凭证并重算余额、报工/领料回写工单触发器、报表中心 SQL 数据集运行与 CSV 导出）；Day 7（轻量审批工作流中心、MES 来料检验 IQC、设备台账、成本核算汇总、排程一键求解、IoT 设备 / AI 知识库文档 / 站内消息 / 支付订单页面与接口）；Day 8（固定资产自动折旧与凭证、现金流量表按期间筛选、MRP BOM 多级展开、仓储预留/释放/出库、序列号规则与批量生成、账龄未核销余额与往来核销明细）；Day 9~15（Redis 化/租户隔离/字段权限/多语言收尾/BPMN/MES 扩展/APS/IoT/AI/IM/支付/报表/安全收口，见 README 4.1~4.x）；Day 16 起进入 Batch B 逐模块 1:1 复刻：`erp/wm` 第一批 12 Controller / 77 接口 + 9 个六语言页面（仓库/库区/库位批量生成/到货通知/上下架规则与推荐/条码/编码解析/SN 档案/库存报表）。
- 待补：字段级/数据级权限与租户数据隔离；验证码迁移 Redis（当前内存 + 单实例限流）；关闭 `HEDE_ERP_CAPTCHA_DEBUG` 并替换演示账号与 JWT 密钥；收紧 CORS / Webhook SSRF / MCP 回调权限。
- 系统管理补全：部门、岗位、公告、租户、OSS 专用页面与接口（当前为通用数据访问）。

### 第二优先：业务单据主链深化（P0/P1）

- 仓储：采购退货、其他入库/出库、调拨、盘点、批次/序列号、预留与释放、库存预警。
- 销售：报价、价格表、信用额度、发货计划、退货、销售发票开具与核销。
- 采购：采购申请、采购合同、采购发票、供应商评价。
- 生产：MRP、生产计划、报工、领料/退料、委外、排程 `sch`、MES 质量/设备/SPC。

### 第三优先：财务深化与外围模块（P1/P2）

- 应收应付核销与账龄、成本核算、固定资产、关账、现金流量表、汇率、业务事件自动过账。
- IoT 平台、AI 平台、工作流、报表设计器、IM、Pay、Station、Campus。

### 现实的工作量判断

- 原版 404 个 Controller、3,062 个接口、679 个 Vue 页面、4,562 个 Java 主文件，是多年积累的完整产品；当前 hede_ERP 是“国际版 + 系统管理 RBAC + 财务/采购/仓储核心五批/销售/生产闭环 + 通用数据层”的 POC，接口数量约占原版 46.2%（1,379 / 2,675 精确解析口径，精确路径匹配 836）。
- 若要达到“可实际使用的完整 ERP”，仍需按模块分期投入（安全收口 → 仓储/销售/采购单据深化 → 生产与 MES → 财务深化 → 外围模块）。

## 5. 本次核对用到的可复现命令

```bash
# 原版规模（上一轮核对）
find nexus-erp -name '*Controller.java' | wc -l                        # 404
grep -rhoE '@(Get|Post|Put|Delete|Request)Mapping' nexus-erp/ruoyi-modules nexus-erp/ruoyi-admin --include='*.java' | wc -l  # 3062
find nexus-erp/plus-ui/src -name '*.vue' | wc -l                       # 679

# hede_ERP 规模
find backend/crates backend/apps -name '*.rs' | wc -l                  # 56
grep -c "CREATE TABLE" backend/migrations/003_full_schema.sql          # 636

# hede_ERP 数据库（本地开发）
PGPASSWORD=hede_ERP_dev psql -h 127.0.0.1 -U hede_ERP -d hede_ERP -Atc \
  "select count(*) from pg_tables where schemaname='public' and tablename<>'_sqlx_migrations';"  # 671
PGPASSWORD=hede_ERP_dev psql -h 127.0.0.1 -U hede_ERP -d hede_ERP -Atc \
  "select count(*) from sys_i18n_entry; select count(*) from sys_menu; select count(*) from sys_role where del_flag='0';"  # 6096 / 462 / 6

# 自动化验收（干净库上顺序执行）
python3 backend/tools/smoke_test.py http://127.0.0.1:8082               # 50 passed, 0 failed
python3 backend/tools/phase2_test.py                                    # 84 passed, 0 failed
python3 backend/tools/phase3_test.py                                    # 68 passed, 0 failed
python3 backend/tools/phase4_test.py                                    # 53 passed, 0 failed
python3 backend/tools/phase5_test.py                                    # 37 passed, 0 failed
python3 backend/tools/phase6_test.py                                    # 95 passed, 0 failed
python3 backend/tools/phase7_test.py                                    # 71 passed, 0 failed
python3 backend/tools/phase8_test.py                                    # 61 passed, 0 failed
python3 backend/tools/phase9_test.py                                    # 39 passed, 0 failed
python3 backend/tools/phase10_test.py                                   # 31 passed, 0 failed
python3 backend/tools/phase11_test.py                                   # 44 passed, 0 failed
python3 backend/tools/phase12_test.py                                   # 85 passed, 0 failed
python3 backend/tools/phase13_test.py                                   # 103 passed, 0 failed
python3 backend/tools/phase14_test.py                                   # 83 passed, 0 failed（HEDE_ERP_REDIS_URL）
python3 backend/tools/phase15_test.py                                   # 49 passed, 0 failed
python3 backend/tools/phase16_test.py                                   # 99 passed, 0 failed
python3 backend/tools/phase17_test.py                                   # 44 passed, 0 failed
python3 backend/tools/phase18_test.py                                   # 62 passed, 0 failed（Day 13）
python3 backend/tools/phase19_test.py                                   # 70 passed, 0 failed（Day 14）
python3 backend/tools/phase20_test.py                                   # 35 passed, 0 failed（Day 15）
python3 backend/tools/phase21_test.py                                   # 137 passed, 0 failed（Day 16 / Batch B-1 erp/wm）
python3 backend/tools/phase22_test.py                                   # 154 passed, 0 failed（Day 17 / Batch B-2 erp/wm）
python3 backend/tools/phase23_test.py                                   # 104 passed, 0 failed（Day 18 / Batch B-3 erp/wm 收货入库与 PDA 作业）
python3 backend/tools/phase24_test.py                                   # 107 passed, 0 failed（Day 19 / Batch B-4 erp/wm 生产发料/生产入库/批次管理）
python3 backend/tools/phase25_test.py                                   # 72 passed, 0 failed（Day 20 / Batch B-5 erp/wm PDA 执行）
python3 backend/tools/phase26_test.py                                   # 38 passed, 0 failed（Day 20 补充 PDA 销售出库）
python3 backend/tools/phase27_test.py                                   # 123 passed, 0 failed（Day 21 / Batch B-6 erp/wm 台账/预留/可供量/单据原版路径闭环）
python3 backend/tools/phase28_test.py                                   # 79 passed, 0 failed（Day 22 / Batch B-7 SN 身份/序列选择/追溯授权/收货金额更正）
python3 backend/tools/phase29_test.py                                   # 100 passed, 0 failed（Day 23 / Batch B-8 委外发料 / 委外收货）
python3 poc/e2e_intl.py http://127.0.0.1:8100 poc/intl-shots            # 87 passed, 0 failed
python3 poc/e2e_phase2.py poc/intl-shots                                # 42 passed, 0 failed
python3 poc/e2e_phase3.py poc/intl-shots                                # 27 passed, 0 failed
python3 poc/e2e_phase4.py poc/intl-shots                                # 18 passed, 0 failed
python3 poc/e2e_phase5.py poc/intl-shots                                # 12 passed, 0 failed
python3 poc/e2e_phase6.py poc/intl-shots                                # 20 passed, 0 failed
python3 poc/e2e_phase7.py poc/intl-shots                                # 18 passed, 0 failed
python3 poc/e2e_phase8.py poc/intl-shots                                # 22 passed, 0 failed
python3 poc/e2e_phase9.py poc/intl-shots                                # 12 passed, 0 failed
python3 poc/e2e_phase10.py poc/intl-shots                               # 7 passed, 0 failed
python3 poc/e2e_phase11.py poc/intl-shots                               # 6 passed, 0 failed
python3 poc/e2e_phase12.py poc/intl-shots                               # 28 passed, 0 failed
python3 poc/e2e_phase13.py poc/intl-shots                               # 27 passed, 0 failed
python3 poc/e2e_phase14.py poc/intl-shots                               # 22 passed, 0 failed
python3 poc/e2e_phase15.py poc/intl-shots                               # 11 passed, 0 failed
python3 poc/e2e_phase16.py poc/intl-shots                               # 26 passed, 0 failed
python3 poc/e2e_phase17.py poc/intl-shots                               # 21 passed, 0 failed（Day 15）
python3 poc/e2e_phase18.py poc/intl-shots                               # 39 passed, 0 failed（Day 16 / Batch B-1 仓储核心 9 页）
python3 poc/e2e_phase19.py poc/intl-shots                               # 32 passed, 0 failed（Day 17 / Batch B-2 仓储第二批 6 页）
python3 poc/e2e_phase20.py poc/intl-shots                               # 22 passed, 0 failed（Day 18 / Batch B-3 收货入库与 PDA 作业台）
python3 poc/e2e_phase21.py poc/intl-shots                               # 23 passed, 0 failed（Day 19 / Batch B-4 生产发料/生产入库/批次台账）
python3 poc/e2e_phase22.py poc/intl-shots                               # 15 passed, 0 failed（Day 20 / Batch B-5 PDA 执行台）
python3 poc/e2e_phase23.py poc/intl-shots                               # 12 passed, 0 failed（Day 20 补充 PDA 销售出库）
python3 poc/e2e_phase24.py poc/intl-shots                               # 18 passed, 0 failed（Day 21 可用量/孪生弹窗与既有单据页回归）
python3 poc/e2e_phase25.py poc/intl-shots                               # 12 passed, 0 failed（Day 22 序列号档案手工发号/别名/退休弹窗）
python3 poc/e2e_phase26.py poc/intl-shots                               # 11 passed, 0 failed（Day 23 委外加工单「委外收发」弹窗）
```
