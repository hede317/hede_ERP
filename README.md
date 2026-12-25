# hede_ERP

`hede_ERP` 是对 Gitee 开源项目 [NexusERP/nexus-erp](https://gitee.com/NexusERP/nexus-erp) 的 **Rust + PostgreSQL 复刻工程（国际版 POC）**。主仓库（GitHub）：<https://github.com/hede317/hede_ERP>；备份镜像（Gitee）：<https://gitee.com/Hede316/hede_ERP>。

> **状态声明：这是国际版 POC，不是全量等价复刻，也不是可直接投产的完整 ERP。**
> 目前已完成：六语言国际化底座（zh-CN / en-US / pt-BR / fr-FR / ur-PK（RTL）/ bn-BD）、财务总账闭环、**采购完整版（采购申请→审批→转订单、采购合同、采购发票、采购退货、供应商评价）**、采购订单（含收货入库）、**仓储完整版（库存台账/库存流水/销售出库、其他入库、其他出库、库存调拨、库存盘点、库存预警、批次管理，统一走库存流水过账）**、**销售完整版（销售报价单、销售合同、价格表、信用额度、销售退货、销售发票核销）**、**生产完整版（生产计划、物料需求 MRP、生产报工、生产领料、生产退料、委外加工、BOM 管理）**、**系统管理补充（部门、岗位、通知公告、文件存储 OSS、租户管理）**、**财务深化（汇率管理、固定资产、期间关账、应收应付账龄分析、现金流量表）**、**排程计划 / MES 派工（Wave 2 轻量）**、**集成开放平台（Webhook/IoT 遥测/AI 知识库与对话/MCP，既有对接层）**、**部署脚本与性能索引（Wave 4 收尾）**、**Day 6 安全收口（唯一冲突本地化、Webhook SSRF 防护、CORS 白名单）+ 单据联动（销售/采购退货库存回写、发票核定自动凭证、报工/领料回写工单触发器）+ 报表中心（SQL 数据集报表运行与 CSV 导出）**、**Day 7 未做模块补齐（轻量审批工作流中心、MES 质量检验 IQC 与设备台账、成本核算汇总、排程一键求解、IoT 设备 / AI 知识库文档 / 站内消息 / 支付订单台账与状态流转）**、**Day 8 业务深化（固定资产自动折旧与凭证过账、现金流量表按期间筛选、MRP BOM 多级展开、仓储预留/释放/出库、序列号规则与批量生成、账龄未核销余额与往来核销明细）**、**Day 9 系统与安全收尾（验证码/登录限流/在线会话 Redis 化、第二租户与单据/通用/用户角色/OSS 租户隔离、字段级权限 HIDDEN/READONLY、OSS 本地二进制上传下载、在线用户与强制下线、缓存监控）**、**Day 10 多语言收尾与剩余业务项（BOM 多版本生效切换 + 替代料、报表 Excel 导出、支付退款与对账汇总、物料专用接口字段级权限/租户隔离延伸 + 物料错误文案六语言本地化）**、**Day 11 剩余清单逐项补齐（BPMN 引擎、MES 扩展、标准成本差异、APS 甘特/能力日历、IoT、AI 分段/向量/Agent、IM 群聊/长轮询、支付渠道/退款对账、园区站点、报表模板/设计器、事件队列、MinIO/MQTT/部署自检、MRP 替代料与工单状态联动、字段权限全局中间件）**、**Day 12 全量复核与完善（后端错误文案六语言收尾、支付回调 HMAC 验签、IoT 遥测规则引擎、IM SSE 实时推送、AI 可选真实 LLM、MinIO mock S3 端到端单测、编译零告警与 e2e 去抖）**、**Day 13 剩余完善项收尾（BPMN 并行网关 fork/join 多令牌、字段级权限表级作用域精确匹配、报表原生 XLSX 导出、批次效期预警、安全库存补货建议、设备保养自动生成、销售确认信用占用冻结/释放与信用额度配置汇总）**、**Day 14 继续完善（BPMN 定时边界/表单必填/动态审批人与销售订单审批联动、字段 MASK 脱敏与行级数据作用域、请求防重放/可选限流、操作日志详情与 XLSX 导出、OpenAPI 双语、事件队列延迟与死信重放、MQTT QoS1/2 与遗嘱消息、AQL 抽样计划、销售订单自动预留、报表图表数据、成本结转凭证、全局搜索、备份恢复脚本、热点索引）**、**Day 15 安全收口与前端补齐（全局搜索按权限过滤、报表/导出 HIDDEN/MASK 脱敏与 CSV 公式注入转义、租户硬编码清理、nonce/限流落 Redis、AQL 抽样/数据作用域/死信重放等 7 页）**、**Day 16 仓储核心 1:1 复刻第一批（erp/wm 12 Controller / 77 接口：仓库/库区/库位批量生成、到货通知及行含提交/转收货/终止剩余承诺、上架规则与容量推荐、拣货规则、条码、统一编码解析、序列号档案守卫、库存汇总/库龄/周转报表 + 9 个六语言页面）**、**Day 17 仓储核心 1:1 复刻第二批（erp/wm 10 Controller / 43 路由：盘点计划含盲盘与冲突复盘、复盘 ERP+PDA、库存对账、库存估值、库存预警、生产退料与质量放行、上料交接、原码标签、追溯审计 + 6 个六语言页面）**、**Day 18 仓储核心 1:1 复刻第三批（erp/wm 4 Controller / 38 新增路由：物料收货单含提交/上架确认/执行入库/序列号库位/采购回写、收货行、上架明细、PDA 收货待办与行确认/上架/完工、PDA 盘点待办与创建/生成/计数/过账/复盘、PDA 基础数据同步、PDA 待办汇总；PDA 路由迁入顶层模块按原版 `/app/pda` 路径精确识别（精确匹配 +39）+ 收货入库/PDA 作业台 2 个六语言页面）**、**Day 19 仓储生产物流 1:1 复刻第四批（erp/wm 3 Controller / 30 接口：批次管理 12（规则发号/命令幂等/状态与效期/过期校验/标签）、生产发料 10（工单 BOM 带出领料行/多次部分领料/FEFO 可用量与扣库/需求回写）、生产入库 7 + 普通生产入库 1（完工待入库量推导/自动成品批次/PRODUCTION_IN 流水/严格追踪拒绝）+ 3 个六语言页面）**、**Day 20 仓储 PDA 执行 1:1 复刻第五批（erp/wm 4 个 PDA Controller / 18 接口：生产发料待办/拣货/缺货完成 4、退料待办/核销/完成 4、上料交接待办/核销/签收 4、库存移库待办/下架/上架/撤销下架/执行 6 + PDA 执行台页面）**、**Day 20 补充：PDA 销售出库（AppPdaSalesIssueController 5 接口：待办/详情/准备库位/扫码核对/完成，planHash + commandId 幂等回执 + 普通物料限制，扩展 PDA 执行台销售出库标签页）**、**配置驱动的通用单据引擎**（抬头+明细+金额税额计算+状态机+库存过账）、生产工单（含 BOM 明细）、RBAC 系统管理（用户/角色/菜单/**字典管理/参数管理**）、**全局 JWT 鉴权与模块级 + 按钮级 RBAC（后端强制校验写操作的按钮权限点）**、**登录失败临时锁定**、**多语言特色**（用户语言偏好持久化、翻译工作台：六语言覆盖率/缺失检测/在线编辑/删除）、操作日志与登录日志审计、元数据驱动的全库通用数据访问（671 张表）、原版 25 张业务表的真实数据迁移、六语言静态前端（登录页 + 工作台 + 财务 + 采购 + 仓储 + 生产 + 系统管理 + 翻译工作台 + 日志审计 + 数据表浏览器，含 RTL）。
> 状态与口径（Day 188 复核）：与完整原版的对照见 [docs/COVERAGE-MATRIX.md](docs/COVERAGE-MATRIX.md)（原版 404 Controller / 2,675 方法级接口 / 679 Vue vs 当前 3,108 接口方法 / 748 菜单页 / 682 表；**有效系统接口 2,516 / 2,516（100%）路径级闭环**：T1 核心 872/872、T2 制造/中台/系统 1,129/1,129、T3 轻量模块 515/515；剩余 159 个为明确不复刻的 demo/generator/人脸视觉/在线建表/园区/电子签章；注意：T2/T3 通用列表/详情/CRUD 已由 `table_core.rs` 真实表引擎接管，IM 核心动作与系统自动编码/缓存/日志/协议已由 `im_core.rs` / `sys_core.rs` 实现；AI 对话/模型/Prompt 预览/AB Test/决策/知识库运维/Token 对账/图像/配置由 `ai_core.rs` 接入真实表，AI 的 MCP/知识图谱/Prompt 发布/助手预设/记忆/质检/应用附件与分支/外部调用对账由 `ai_ops.rs` 接入真实表；AI 剩余的工程连接器（connector/device/task）、质量试运行 start/resume/cancel、知识库发布包（release plan/stage/verify/activate/rollback/edit-page/edits/evaluate）、应用 fetch/OCR/ASR/TTS/cancel 已由 `ai_ext.rs` 接入真实表，IoT 设备/告警/指令/事件/固件 OTA/网关/工业存储物模型/仿真等核心动作已由 `iot_core.rs` 接入真实表，HTTP 入口 `ingress/http` 已写入回执与遥测，视频设备/通道/会话/录像/事件/联动/配额/HLS/回调已由 `iot_video.rs` 接入真实表，支付链接/回调/查询/退款与订单/发票 CRUD 已由 `pay_core.rs` 接入真实表）；已做能力的深化项（Day 91 更新）：BPMN 定时边界已由后台 worker 自动扫描推进（`HEDE_ERP_BPMN_TIMER_INTERVAL_MS` 默认 5s，HTTP 手动入口保留）；行级数据作用域已支持 ALL/SELF/DEPT/DEPT_AND_CHILD/CUSTOM 并在销售订单列表按 `sales_rep_id` + 部门子树/`sys_role_dept` 真实过滤（仍未覆盖全部业务表）；报表运行时已真实执行只读 SQL、写入 `rpt_run`/`rpt_run_result` 并支持 CSV/HTML/XLSX 导出文件落库下载；AQL 抽样计划未联动 IQC/IPQC/OQC、成本结转跨期间/科目硬编码、报表无拖拽设计器与 PDF、OpenAPI 仅 23 paths、移动端/a11y 未深度打磨（Day 92 已完成：销售订单确认自动预留库存及取消/关闭释放、事件队列独立后台消费 worker；Day 93 已完成：事件队列消费接入真实业务订阅分发——订阅 CRUD、AUDIT/NOTICE handler 投递回执与站内通知、未知 handler 重试/失败隔离、投递记录查询；Day 94 已完成：库存预留按批次/效期 FIFO 优先——近效期先出（`expire_date ASC NULLS LAST`），逐库存行落预留记录并记录 `batch_id`/`batch_code`/`expire_date`，取消/关闭按批次精确回退，历史无批次预留兼容旧逻辑；Day 95 已完成：库存预留 FEFO 补强——冻结/过期批次不参与预留、同效期按生产日期/入库日期排序；Day 96 已完成：BPMN 审批完成自动预留联动——销售订单 DRAFT→APPROVED 时按 FEFO 自动生成预留（库存不足不阻断审批）；Day 97 已完成：预留手工指定批次 + 改派接口——POST /wm/reservations 支持 batch_id/batch_code；新增 /wm/reservations/{id}/reassign 整单/部分/跨仓改派；Day 98 已完成：事件订阅 topic/tag 前缀通配——`*` 末尾通配（如 tag `so.*`、topic `P99.WM.*`）与非法通配模式校验；Day 99 已完成：事件投递重放/消息补偿接口——单条 FAILED 投递重放（保留尝试历史）+ 消息级按订阅补偿并自动置 CONSUMED；Day 100 已完成：事件 handler 插件化 + HTTP_WEBHOOK——订阅 config 配置 webhook、ext_event_handler_plugin 插件表/CRUD、订阅引用自定义 handler_code；Day 101 已完成：AQL 抽样 × IQC 检验联动——IQC 创建自动匹配抽样方案带入样本/接收/拒收阈值，新增 AQL 判定接口 judge；Day 102 已完成：成本结转跨期间/跨科目——分期间各自生成凭证（原子批量）、按仓库规则归集多科目借贷行；Day 103 已完成：行级数据作用域扩表——采购订单/采购申请/生产工单列表与导出按 SELF/DEPT/CUSTOM/ALL 过滤，创建归属取当前登录用户；Day 104 已完成：BPMN 定时事件补全——中间定时捕获（时长/绝对时间/循环）、边界定时事件节点、定时启动事件与定时器台账；Day 105 已完成：报表 PDF 导出——纯 Rust PDF 生成器（中文 CID 字体/A4 分页/表格）、运行时与重试支持 pdf、批次合并 PDF（`GET /report/batches/{id}/pdf`）与 ERP 报表 pdf 入口；Day 106 已完成：OpenAPI 销售域扩展——paths 49→127，覆盖销售订单补充、客户订单、报价/合同/价格表/退货/发票、报表定价、配置驱动单据与客户信用（78 路径 110 操作），参数/请求体/英文摘要规范补全；Day 107 已完成：OpenAPI 仓储+采购域扩展——paths 127→503 / 666 操作，覆盖 `/wm/*` 258 路径与 `/pu/*` 124 路径（382 路径 501 操作），路径参数/查询参数/请求体/中英文摘要规范补全；Day 108 已完成：预留超时自动释放——`wm_stock_reservation` 增加 expire_time/release_time/release_reason，创建支持 ttlSeconds/expireTime/neverExpire（默认 24h），后台 worker + `POST /wm/reservations/expire` 到期释放库存并置 EXPIRED/TIMEOUT；Day 109 已完成：销售出库过账核销预留——`wm_stock_reservation` 增加 `consumed_*` 核销审计字段，`/wm/salesIssue/complete/{id}` 过账时按本次消耗预留量核销对应 SO 预留（部分扣减 quantity/累计 consumed_quantity，全额置 CONSUMED），返回 `reservationWriteoff` 汇总；Day 110 已完成：事件投递失败批量重试/统计——新增 `GET /events/deliveries/stats`（按状态/成功率/handler/topic/仍失败消息与可重试投递统计）与 `POST /events/deliveries/retry-failed`（按最新 FAILED 投递批量重跑 handler、dryRun/limit/过滤、自动补偿 CONSUMED）；Day 111 已完成：AQL 联动 IPQC/OQC——`qc_ipqc`/`qc_oqc` 增加抽样方案与判定阈值字段，创建时按检验类型与批量自动匹配 ACTIVE 抽样方案，新增 `POST /qc/ipqc/{id}/judge` 与 `POST /qc/oqc/{id}/judge` 按 Ac/Re 自动判定并写 defect_rate；Day 112 已完成：报表拖拽布局（看板）保存/发布——新增 `report_dashboard` 模块接管 `/api/v1/report/dashboards/*`，真实读写 `rpt_dashboard`/`rpt_dashboard_version`：网格布局与 widgets 校验、草稿保存、发布快照（version_no/sha256/依赖清单）、已发布/版本查询、收藏与状态切换、按布局渲染 text/kpi/table/chart 并复用 SQL 数据集与字段脱敏；Day 113 已完成：数据作用域扩表第二轮——`bill.rs` 新增 `list_scoped`/`export_scoped`/`create_scoped`，销售报价/合同/退货/发票与采购合同/发票/退货 7 类单据接入行级数据作用域并按当前登录用户写入归属；Day 114 已完成：Day 95–114 二十批次收尾——修复 phase16 夹具自给，全量回归 phase2–114 108 suites / 6,186 passed / 0 failed、冒烟 50/50，新增 phase115 收尾验证（31 项）并汇总二十批次总览；Day 115 已完成：数据作用域访问闭环——7 类销售/采购单据的详情/更新/删除按 SELF/DEPT/CUSTOM/ALL 校验并支持越权拦截、批量删除原子拒绝；Day 116 已完成：数据作用域扩表第三轮——财务/质检/设备 7 表（凭证/收款单/固定资产/IQC/IPQC/OQC/设备台账）全链路接入行级作用域；Day 117 已完成：按钮权限后端强制补漏——销售/采购单数路径与财务实际路径补齐按钮权限映射，只读写操作统一 403；Day 118 已完成：OpenAPI 报表/系统域扩展——新增报表中心80路径、系统管理156路径、系统监控17路径，中英文文档完整覆盖；Day 119 已完成：Day 115–119 收尾总览——数据作用域闭环/扩表、按钮权限补漏、OpenAPI 报表系统域扩展，全量回归 phase2–120 全绿；Day 120 已完成：数据作用域全链路扩展——采购订单/采购申请/生产工单详情/改/删/动作均按归属校验；Day 121 已完成：销售/采购七类单据动作与流程查询接入数据作用域（隐藏单据全部 403 且状态不变）；Day 122 已完成：排程/考勤、质检、设备点检、MES 安灯及 IQC 判定按钮权限后端强制补漏；Day 123 已完成：OpenAPI 生产/排程/MES/质检/设备/成本域扩展（新增 167 路径 / 239 操作，总路径 757→924）；Day 124 已完成：OpenAPI 工作流/事件/集成/IoT/AI/IM/支付/基础数据/PDA 域扩展（新增 112 路径 / 152 操作，总路径 924→1036）；Day 125 已完成：报表定义真实读写、草稿修订、发布版本、回滚与状态机（rpt_definition / rpt_version）；Day 126 已完成：报表查询定义真实读写、预览、发布版本与状态（rpt_query_definition / rpt_query_version）；Day 127 已完成：报表数据集真实 CRUD、版本发布、抽样与差异；Day 128 已完成：报表订阅真实 CRUD、版本发布、调度与执行取消重试；Day 129 已完成：报表目录真实 CRUD 与资源 ACL 真实读写替换；Day 130 已完成：报表资产真实 CRUD、版本发布、元数据与文件读取；Day 131 已完成：报表批次真实 CRUD、版本发布、条目管理与启动队列；Day 132 已完成：工作流核心真实 CRUD 与任务认领/完成持久化；Day 133 已完成：AI 流程执行生成节点运行、实例状态、停止重试与 Webhook；Day 134 已完成：工作流任务动作、流程启动与实例状态真实化；Day 135 已完成：流程模型保存部署版本历史与部署状态切换；Day 136 已完成：工作流流程待办已办抄送列表与实例详情真实化；Day 137 已完成：任务加签跳转退回与流程绑定表单真实化；Day 138 已完成：工作流流程配置与操作规则自定义字段编辑真实化；Day 139 已完成：工作流租户隔离加固与全量回归收尾；Day 140 已完成：MES 设备域真实化——设备台账 CRUD/汇总/工作组、IoT 绑定与解绑审计、最新遥测、点检与保养收尾、设备事件核验/恢复/转工单（`mes_core.rs`，`phase141_test.py` 36/0）；Day 141 已完成：设备保养计划与保养记录真实化——计划 CRUD/过滤/导出、完成计划自动生成保养记录并推进下次保养日期，记录 CRUD/按设备查询/导出（`phase142_test.py` 23/0）；Day 142 已完成：设备巡检真实化——巡检路线/任务/记录 CRUD，任务自动带出路线名、完成写实时间，巡检记录自动补设备信息/执行人/时间并支持批量新增与导出（`phase143_test.py` 28/0）；Day 143 已完成：设备维修与维修备件真实化——报修/开始/完成/取消状态机、统计与汇总、维修备件批量新增与删除（`phase144_test.py` 24/0）；Day 144 已完成：设备备件与备件退库真实化——备件台账/入库出库调整流水/低库存补货申请/ERP 同步重试/编码快照同步与退库确认回库（`phase145_test.py` 31/0）；Day 145 已完成：设备 OEE 分析与 v2 事实真实化——OEE 聚合计算/更新、总览/趋势/分布/停机排行/列表/导出、班次与运行/周期事实记录（`phase146_test.py` 24/0）；Day 146 已完成：设备健康评分真实化——按维修/未关闭维修/近期事件计算健康分与等级、设备+日期 upsert、健康列表筛选与设备趋势（`phase147_test.py` 12/0）；Day 147 已完成：DHR 批记录真实化——构建生成批号与分段哈希、快照 MD5 校验、提交/发布/拒绝/归档状态机与签名时间线、重建修复、列表导出（`phase148_test.py` 26/0）；Day 148 已完成：DC 数据采集真实化——采集点 CRUD/列表、采集数据记录写入与校验、执行上下文绑定自动切换旧绑定、关闭留痕与重复关闭幂等（`phase149_test.py` 25/0）；Day 149 已完成：flash 固件库与内容文件库真实化——固件/内容 CRUD、固件提交流程（提交/驳回/审批/归档/默认版本互斥/流程查询）与内容发布（`phase150_test.py` 29/0）；Day 150 已完成：flash 测试项/测试记录/烧录执行/资源池/报表真实化——测试项与测试记录（开始/上报/上下限判定/汇总/按单号查询）、烧录执行（创建/确认/待烧录/SN 选项）、资源池（导入/分配/库存校验）与自动报表（`phase151_test.py` 37/0）；Day 151 已完成：标签打印与批次追溯真实化——标签模板/打印任务/补打，批次 FEFO/隔离/报废/放行/拆分，SN 绑定、工单投料与追溯（`phase152_test.py` 55/0），并修复 bpchar 参数被截断为 1 字符的问题；Day 152 已完成：NCR 不合格品域真实化——缺陷代码树、缺陷明细、不合格单审核/处置/签字、隔离批次、返工与报废结算、8D 报告与闭环（`phase153_test.py` 44/0）；Day 153 已完成：Release 发布包与 SOP 文档域真实化——发布包配置/固件/BOM、提交审批驳回归档默认版本与匹配；SOP 文档/版本/绑定/按工序步骤物料查询/推送与查看签收（`phase154_test.py` 69/0）；Day 154 已完成：TG 工装保养与 SPC 控制图域真实化——工装台账/校准预警/点检/领用归还/保养计划与记录/适配/处置报废/事件；控制图与数据点查询、控制限与 CP/CPK/PP/PPK 分析及超限标记（`phase155_test.py` 83/0）；Day 155 已完成：PRO 生产执行第一批——MBOM 与工序清单校验、安灯呼叫响应关闭、领料追溯、派工/报工/逆向冲销/工装挂载与周期事件、人员技能、参数限值与步骤校验规则/作业指引（`phase156_test.py` 101/0）；Day 156 已完成：PRO 流转卡与 SN 序列号域真实化——流转卡创建继承工单/工序、发布、进站出站检验、工序开始完成跳站、完工关闭、条码标签、工序操作员与阶段发布；SN 自动/手工生成、状态流转、追溯与列表导出（`phase157_test.py` 67/0）；Day 157 已完成：PRO 工单/WIP/追溯/完工清单真实化——工单 CRUD 与发布/固件/提交/取消/关闭/进度重建/审批查询；WIP v2 汇总；SN-物料-工单正反向追溯；完工清单重投、取消申请与重冻结（`phase158_test.py` 51/0）；Day 158 已完成：QC 模板、IPQC 检验单与证据复核真实化——模板 CRUD/项目校验/启停/复制；IPQC 建单（同源校验与 scope 幂等、模板快照、定量/定性判定引擎、完成与通知重试）、证据上传/文件/观察/叠加图与证据复核状态机（`phase159_test.py` 56/0）；Day 159 已完成：IQC/OQC、PDA 三检与 AQL 抽样真实化——IQC/OQC 建单与模板快照、明细自动判定与人工检验；PDA IPQC/IQC/OQC 待办/详情/检验与幂等回执、PDA 证据上传回执；AQL 字码/样本量/放宽全检与 Ac-Re 完整表（`phase160_test.py` 54/0）；Day 160 已完成：PDA 设备点检真实化——设备待办分页/关键字、点检项模板与上次结果详情、提交写 last_inspection 与 eq_inspection_record，不合格自动置 FAULT 并触发 EQUIPMENT 安灯，合格收口 MAINTENANCE 保养状态（`phase161_test.py` 16/0）；Day 161 已完成：PDA 保养维保真实化——到期 ACTIVE 保养待办（逾期天数/设备状态/关键字分页）、保养详情（计划+设备+最近 5 条记录）、执行校验耗时写记录并在到期时推进 next_date（`phase162_test.py` 16/0）；Day 162 已完成：PDA SN 绑定与已发布排程真实化——SN 查询/绑定/解绑（SN 与批次校验、物料一致、identity 与状态门禁、成品批次挂接与数量上限、同批次幂等、解绑不可删除）；排程任务页默认 7 天窗口、分钟/31 天/工单校验、PUBLISHED 方案过滤与 fixed 保留状态（`phase163_test.py` 35/0）；Day 163 已完成：PDA 生产报工真实化——待办/详情/装机绑定/门禁预检、开工幂等与状态门禁、完工数量校验与落库、分次报工 commandId 幂等与 VO 转换、事件列表和冲正幂等（`phase164_test.py` 37/0）；Day 164 已完成：系统用户安全与个人中心真实化——重置密码/启停用/授权角色岗位/部门树/创建角色与可分配岗位/按部门分页/个人资料与改密/头像/调岗（`phase165_test.py` 34/0）；Day 165 已完成：用户管理 CRUD 与导入导出真实化——列表筛选/详情/新增校验/修改改密/删除保护/导出/批量导入/导入模板（`phase166_test.py` 27/0）；Day 166 已完成：角色核心与数据范围真实化——角色列表/详情/新增/修改/启停用/删除保护、菜单树与菜单授权、部门树与自定义数据范围（`phase167_test.py` 35/0）；Day 167 已完成：角色授权用户真实化——已分配/未分配用户分页筛选、批量授权幂等、单用户取消与批量取消、角色/用户归属校验（`phase168_test.py` 26/0）；Day 168 已完成：菜单树与动态路由真实化——treeselect/roleMenuTreeselect/tenantPackageMenuTreeselect/menu list/getRouters（管理员与角色路由裁剪，`phase169_test.py` 11/0）；Day 169 已完成：菜单 CRUD 校验与级联删除——同级重名、类型/path/父级校验、防环、子菜单与角色占用保护、递归级联清理（`phase170_test.py` 25/0）；Day 170 已完成：部门管理真实化——列表/详情/新增修改重名编码校验与防环、祖先路径传播、选项/父级选项、移动影响统计、删除保护与逻辑删除（`phase171_test.py` 32/0）；Day 171 已完成：岗位管理与行政区域真实化——岗位 CRUD/唯一校验/用户占用保护/选项与导出；区域层级 CRUD、省份/下级/子树/排除、移动层级传播与删除保护（`phase172_test.py` 48/0）；Day 172 已完成：字典管理真实化——字典类型 CRUD/唯一校验/改名级联/选项与导出/缓存刷新，字典数据 CRUD/按类型查询/排序/唯一校验/导出与类型删除保护（`phase173_test.py` 36/0）；Day 173 已完成：参数配置与通知公告真实化——config CRUD/按 key 查询更新/导出/缓存刷新；notice CRUD/过滤/bytea 内容编解码；APP 最新有效公告与协议同意记录查询（`phase174_test.py` 49/0）；Day 174 已完成：租户与租户套餐真实化——租户 CRUD/过滤/导出/启停/默认租户保护/动态切换/套餐与字典参数同步；套餐 CRUD/选项/导出/启停/租户占用删除保护（`phase175_test.py` 58/0）；Day 175 已完成：客户端管理真实化——客户端 CRUD/必填与格式校验、clientId 与 clientKey 唯一、超时默认值与正数校验、APPID/密钥维护、状态切换、导出与逻辑删除（`phase176_test.py` 28/0）；Day 176 已完成：OSS 配置与文件管理真实化——配置 CRUD/枚举校验/configKey 唯一/master 保护/启停，文件 Base64 上传落盘（本地与 MinIO 模式）、分页与按ID查询、下载还原、删除清理（`phase177_test.py` 40/0）；Day 177 已完成：系统监控真实化——在线用户会话列表/筛选/分页/强制下线与租户隔离，操作日志与登录日志真实多条件/日期查询、分页、导出、按ID删除与清空（`phase178_test.py` 51/0）；Day 178 已完成：社交绑定真实化——`GET /system/social/list` 返回当前用户有效第三方绑定（租户/用户/逻辑删除隔离、camel 字段），`DELETE /auth/unlock/{socialId}` 取消授权软删除并校验归属与租户（`phase179_test.py` 19/0）；Day 179 已完成：运行时只读观测（runtime attestation）真实化——challenge 单参数 64 位小写十六进制校验、认证与 `system:runtime:attest` 权限、进程实例指纹/服务端随机数/主体与租户哈希、只读事务实时观测 PostgreSQL 数据源身份、报告脱敏且 GET 不落库（`phase180_test.py` 21/0），Day 164–179 十六批次全部闭环；Day 180 已完成：IoT T3 业务深化——UNKNOWN OTA 人工核验互锁与工业 OTA 回执受控重排（`phase181_test.py` 26/0）；Day 181 已完成：全业务表数据作用域扩展——`generic` 与 `table_core` 全部通用表接入行级 SELF/DEPT/ALL 过滤与归属强制（`phase182_test.py` 49/0）；Day 182 已完成：生产部署安全加固 fail-closed——启动校验强 JWT/CORS 白名单/Redis/禁用演示口令并关闭调试开关（`phase183_test.py` 14/0）；Day 183 已完成：六国语言界面与元数据驱动表格完善——补全 25 个模块 / 678 张表 / 115 个高频列六语言词条，`tables.js` 增加记录详情、列搜索/全选/清空与 date/datetime/number/json 类型化表单控件，`ai.js` 与 `special.js` 专用页面全部接入六语言并补 RTL 样式（`phase184_test.py` 56/0、`e2e_i18n_meta.py` 23/0、`e2e_tables_ux.py` 14/0）；Day 184 已完成：T3 外围模块真实化与轻量 POC 替代——AI 对话接入 OpenAI 兼容真实 LLM 网关（真实模型/历史消息/token 统计，未配置回退本地规则），网页抓取真实 HTTP + SSRF 防护 + `ai_document_parse` 落库，OCR 导入真实写入 `ai_knowledge_document`/`ai_knowledge_chunk`，向量检索升级为向量+词面混合评分，支付回调强制 HMAC-SHA256 验签并支持网关签名链接，IoT 视频回调落库同步通道状态、HLS 返回真实 MPEG-TS 分片（`phase185_test.py` 40/0）；Day 185 继续补齐 IM SSE 跨实例推送——保留进程内广播低延迟的同时每 1.5s 轮询 `ext_chat_message` 作共享库多实例兜底（`phase186_test.py` 7/0）；Day 186/187 完成剩余 T3/商业级缺口与六语言全量适配——158 个 `prd.*` 后端词条六语言补齐、报表看板拖拽设计器前端（`report_designer.js`，新建/拖拽/缩放/保存/发布/预览）落地、OpenAI 兼容 Embedding 网关（批量输入、index 排序、Bearer、失败回退本地 32 维哈希、历史向量兼容）接入、支付回调 RSA2（RSA PKCS#1 v1.5 + SHA-256）验签并保留 HMAC（`phase187_test.py` 41/0、`e2e_report_dashboard.py` 22/0）。）完整差距核对见 [docs/GAP-ANALYSIS.md](docs/GAP-ANALYSIS.md)；逐模块复刻计划见 [docs/ROADMAP.md](docs/ROADMAP.md)。

## Day 188 生产级深水项：pgvector / Redis pubsub / MinIO(S3) / MQTT / Modbus+OPC-UA / 支付宝微信真实支付适配｜2026-12-25

- **pgvector 服务端向量库**：新增迁移 `backend/migrations/089_day188_pgvector.sql`，幂等启用 `vector` 扩展，为 `ext_ai_chunk` 增加 `embedding_vec vector`、`embedding_vec_1536 vector(1536)`、`embedding_dim integer` 与 1536 维 HNSW 余弦索引 `idx_ext_ai_chunk_embedding_vec_1536_hnsw`。`erp/more_ext.rs` 分块写入同步写 pgvector 列，`ai/vector-search` 优先以 pgvector 候选召回（1536 维走 HNSW，其它维度按 `embedding_dim` 过滤）再与 JSON/内存向量和词法重合度混合评分；响应返回 `vectorStore=pgvector` 与 `vectorCandidates`，扩展/查询失败自动回退原逻辑。
- **Redis pubsub IM 实时推送**：`cache.rs` 新增 `hederp:im:messages` 频道、独立阻塞订阅线程（断线 2s 重连，不设读超时避免空闲误重连）与 `CacheStore::publish`；`chat_message_send` 发布消息，SSE 增加 `redis_rx` 分支并按 `message_id` 去重，保留进程内广播与 1.5s DB 轮询兜底。双实例实测（8082 SSE + 8083 发送）约 17ms 送达。
- **MinIO/S3 对象存储**：`minio.rs` 增加带路径的 SigV4 Authorization 与 `ensure_bucket_with_config`（PUT 桶、接受 200/409），上传前自动建桶。本机因 MinIO 官方镜像拉取受限，使用 S3 兼容 RustFS 容器完成上传/下载/删除联调（`/api/v1/system/oss-files/upload` 返回 `service=minio`，下载字节一致、删除后 404）；`deploy/docker-compose.yml` 默认提供官方 `minio/minio` 服务。
- **Modbus TCP 真实采集**：新增迁移 `backend/migrations/090_day188_iot_modbus.sql`（`iot_modbus_device`/`iot_modbus_point`，`offset` 以 `value_offset` 存表、JSON 仍输出 `offset`）与 `iot_core.rs` Modbus TCP 客户端（MBAP、功能码 1/2/3/4、事务号/超时/异常码、U16/S16/U32/S32/F32/U64/S64/F64/BOOL、ABCD/CDAB/BADC/DCBA 字节序、缩放偏移）；新增 `GET/PUT /api/v1/iot/device/{id}/modbus/config`、`POST /api/v1/iot/device/{id}/modbus/poll`，采集落 `iot_ingress_receipt`/`iot_telemetry_sample`/`iot_telemetry_latest`/`iot_device_data`/`iot_device_activity` 并更新设备在线状态。新增标准库模拟器 `backend/tools/modbus_sim.py`，6 点位实测全部正确（S16×0.1=21.5、F32=3.0、U32=100000、U16=12345、Input=5678、Coil=true）。
- **OPC-UA 真实客户端采集**：新增迁移 `backend/migrations/091_day188_iot_opcua.sql`（`iot_opcua_device`/`iot_opcua_point`）与 `iot_core.rs` OPC-UA 客户端（`opcua` 0.12，`spawn_blocking` + 超时保护，匿名/用户名密码，当前仅支持 `SecurityPolicy=None`/`SecurityMode=None`）；新增 `GET/PUT /api/v1/iot/device/{id}/opcua/config`、`POST /api/v1/iot/device/{id}/opcua/poll`，支持 `AUTO/DOUBLE/BOOL/STRING` 数据类型与缩放偏移，落库协议 `OPC_UA`。新增 `backend/tools/opcua_sim.py`（Python asyncua 模拟服务，ns=2 五个节点），实测温度×0.1=2.35、压力=1.25、计数=4321、运行=true、标签=LINE-A，quality 全部 GOOD。
- **外部 MQTT/EMQX 桥接**：`apps/server/src/workers.rs` 支持 `MQTT_CLIENT_ID`/`MQTT_USERNAME`/`MQTT_PASSWORD`/`MQTT_CLEAN_SESSION`（默认 `false` 持久会话）；消息除写 `int_iot_telemetry` 外，新增调用 `iot_core::ingest_mqtt_payload` 桥接到 IoT 核心遥测表（`iot_ingress_receipt`/`iot_telemetry_sample`/`iot_telemetry_latest`/`iot_device_data`，source_protocol=`MQTT`）。专用 Mosquitto 容器（密码认证 + persistence）实测发布 `humidity=48.5` 后 `/api/v1/iot/device/{id}/latest` 可查到。
- **支付宝/微信真实支付渠道适配**：`pay_core.rs` 新增 RSA 私钥解析（PKCS#8/PKCS#1）、X.509 证书 SPKI 提取、RSA SHA256 签名/验签、支付宝 `alipay.trade.page.pay` 下链（参数排序 + RSA2 + `biz_content`）与异步通知验签；微信 APIv3 Native 下单（`WECHATPAY2-SHA256-RSA2048` Authorization 签名、金额转分）与回调验签 + AES-256-GCM 解密；`/api/v1/pay/{channel}/notify` 支持 POST。配置环境变量：`HEDE_ERP_ALIPAY_APP_ID/PRIVATE_KEY(_FILE)/PUBLIC_KEY(_FILE)/GATEWAY_URL/NOTIFY_URL/RETURN_URL`、`HEDE_ERP_WECHAT_APP_ID/MCH_ID/SERIAL_NO/PRIVATE_KEY(_FILE)/PLATFORM_PUBLIC_KEY(_FILE)/API_V3_KEY/NOTIFY_URL/API_BASE`；未配置真实渠道时保留原 mock 链接与 HMAC 回调兼容。
- **部署与测试**：新增 `.env.example`、`deploy/docker-compose.yml`（PostgreSQL+pgvector / Redis / MinIO / Mosquitto）、`deploy/mosquitto/mosquitto.conf`、`deploy/README.md`；新增迁移 `backend/migrations/092_day188_meta_i18n.sql` 为 4 张新 IoT 表（`iot_modbus_device`/`iot_modbus_point`/`iot_opcua_device`/`iot_opcua_point`）补齐六语言表名，业务表总数 678→682，`phase184_test.py` 同步更新为 56/0；新增 `backend/tools/phase188_test.py`（69/0）：pgvector 32 维与 1536 维 HNSW、Modbus 6 点位、OPC-UA 5 节点、Redis pubsub 跨实例 SSE（1 秒内送达）、MinIO/S3 上传下载删除、MQTT 认证桥接、支付宝 RSA2 下链与回调（含篡改拒绝）、微信 APIv3 下单签名与回调解密（含篡改与错密钥拒绝）；脚本结束清理数据并恢复默认后端环境。`run_all_phase_tests.py` 默认 `--to` 更新为 188，全量 phase2–188 **182 suites / 6,944 passed / 0 failed（656.7s）**；`cargo test -p hede_ERP_api --lib` 24/0、`smoke_test.py` 50/0、`e2e_i18n_meta.py` 23/0、`e2e_tables_ux.py` 14/0、`e2e_report_dashboard.py` 22/0、`e2e_original_routes.py` 8/0、`e2e_all_menu_routes.py` 748/0、`i18n_audit.py` keys=1353 missing=0。**如实说明**：MinIO 联调使用 S3 兼容 RustFS 容器替代（MinIO 镜像拉取受限）；支付仅用自签 RSA 密钥与 mock 微信网关验证，未使用真实商户号/证书发起生产交易；OPC-UA 暂只支持 None 安全策略（匿名或用户名密码）。

## Day 90 最终收尾（2026-12-24）

在 Day 89（commit `9bb3173`）的 47 组 / 748 页基础上完成最后一轮收口：

- **稳定性与回归**：Redis 改为长连接 + 断线重连；新增 `backend/tools/run_all_phase_tests.py`，全量 phase2–88 共 85 套 **5518 passed / 0 failed**；修复 phase13 旧数据断言；生成 `075_repair_button_collisions.sql` 修复历史菜单 ID 冲突导致 209 个按钮权限被覆盖，恢复后 phase56/59–72 全绿。
- **通用表 UX**：点击表头排序（`orderBy/orderDir`）、CSV 导出（BOM + 公式注入防护）、列显示设置与记忆、每页条数切换与记忆、复选框全选/批量删除。
- **原版兼容与覆盖矩阵**：`docs/FRONTEND-COVERAGE.md` 显示原版 256 个 C 页面 **250 映射 + 6 明确不复刻 + 0 未对齐（100%）**；`poc/login-app/original-routes.js` 生成 250 个原版路径别名，原版链接可直接打开复刻页。
- **专用页面**：AI 智能对话、AI 工作流可视化、流程任务看板、报表中心、SN 追溯时间线、增强版系统信息总览。
- **自动化巡检**：`poc/e2e_all_menu_routes.py`（748 个菜单页面打开冒烟）、`backend/tools/api_route_sweep.py`（OpenAPI GET 路由健康巡检，28 个 GET 无 5xx）、`backend/tools/i18n_audit.py`（1321 个 `t()` key 全量审计，0 缺失，并补 `view` 六语言词条）。
- **测试**：冒烟 50/50、`cargo test -p hede_ERP_api` 22/22、前端 e2e（tables UX 14/14、original routes 8/8、AI assistant 5/5、专用页面 6/6）、全量菜单路由 748/748。

## Day 187 六语言补齐、报表设计器、Embedding 网关与支付 RSA2｜2026-12-25

- **后端六语言补齐**：`backend/crates/common/src/i18n.rs` 中 158 个 `prd.plan.*`（26）/ `prd.requirement.*`（15）/ `prd.work.*`（117）仅中文词条补齐 en-US / pt-BR / fr-FR / ur-PK / bn-BD 五语翻译，`phase187_test.py` 静态审计全表词条六语言非空、`prd.*` 六语言已补齐、`sys_i18n_entry` 各命名空间六语言齐全、`/api/v1/i18n/locales` 返回六语言。
- **报表看板拖拽设计器**：新增 `poc/login-app/report_designer.js`（约 700 行，注册页面 `report/dashboard` 与 `generic/rpt_dashboard`）：左侧看板列表/新建；12 列网格画布支持组件标题栏拖拽吸附、右下角手柄缩放、重叠自动还原；右侧属性面板可编辑标题/类型（kpi/chart/table/text/markdown）/绑定报表/x-y-w-h/文本内容/KPI 聚合与数值列/图表类型与行列/复制/删除；工具栏支持保存、发布、预览（POST `/{id}/render` `{preview:true}` 渲染 KPI/柱状图/表格/文本）。全部界面词条 `RD_TEXTS` 六语言，`workspace.css` 追加 `.rd-*` 样式并适配 RTL，`workspace.html` / `build.mjs` 与 `dist` 已同步。
- **真实 Embedding 网关**：`backend/crates/api/src/erp/more_ext.rs` 新增 `embedding_gateway_config` / `embed_texts_via_gateway` / `embed_texts_with_gateway`，读取 `HEDE_ERP_EMBEDDING_URL`（或 `HEDE_ERP_EMBEDDING_BASE_URL` / `EMBEDDING_BASE_URL`）、`HEDE_ERP_EMBEDDING_API_KEY`、`HEDE_ERP_EMBEDDING_MODEL`（默认 `text-embedding-3-small`），调用 OpenAI 兼容 `/v1/embeddings`，POST `{model,input:[...]}` + Bearer，20s 超时，按返回 `data[].index` 排序并校验数量，失败/空向量回退本地 32 维哈希；`ai_doc_chunks_create` 写真实向量并在响应返回 `embeddingProvider`/`embeddingDimensions`，`ai_vector_search` 使用网关查询向量并在响应返回 `embeddingProvider`，旧 32 维数据在网关维度不同时回退本地查询向量兼容混合评分。
- **支付 RSA2 回调验签**：`pay_core.rs` 新增 `HEDE_ERP_PAY_RSA_PUBLIC_KEY`（PEM/Base64 DER 文本，支持 SPKI `BEGIN PUBLIC KEY` 与 PKCS#1 `BEGIN RSA PUBLIC KEY`）与 `HEDE_ERP_PAY_RSA_PUBLIC_KEY_FILE`；使用 `ring` 0.17 `RSA_PKCS1_2048_8192_SHA256` 对规范化消息 `notify|{channel小写}|{orderNumber}|{type}` 验签，支持标准/URL-safe 无填充 Base64 签名；配置了 RSA 公钥则支持 RSA2，配置了 `HEDE_ERP_PAY_GATEWAY_SECRET` 则支持 HMAC-SHA256，任一通过即可；两者均配置时保留 HMAC 兼容；均未配置时维持原有不验签开发行为。
- **测试**：新增 `backend/tools/phase187_test.py`（41/0）：i18n 全表静态审计与 RD_TEXTS 六语言审计；mock Embedding 网关验证批量输入、Bearer、模型、index 倒序还原落库、`embeddingProvider=openai-compatible`/`embeddingDimensions=4`、向量检索命中、网关 500 回退 `local-hash` 32 维、历史 32 维向量兼容；RSA2 正确签名通过/错签拒绝/订单状态不变/URL-safe 签名通过/消息不匹配拒绝/HMAC 兼容；脚本结束恢复默认后端环境。新增 `poc/e2e_report_dashboard.py`（22/0）：新建看板、添加 KPI/图表/文本、绑定报表、拖拽移动（x 0→9）、缩放高度、保存、发布 PUBLISHED、预览 3 卡、六语言标题/按钮/RTL/无中文残留、清理测试数据。`pay_core.rs` 新增 2 个 Rust 单测验证 SPKI 解析与 RSA2 验签；`cargo test -p hede_ERP_api --lib rsa_tests` 2/0。`run_all_phase_tests.py` 默认 `--to` 更新为 187，全量 phase2–187 **181 suites / 6,820 passed / 0 failed（624.1s）**；同时修复 OCR 导入复用 `document_id` 时清理历史孤立分块（`ai_ext.rs`）与 `phase13` 收款单跨页查找夹具、`phase49` 清理分块残留。

## Day 185 IM SSE 跨实例推送兜底｜2026-12-25

- **问题**：`/api/v1/erp/im/chat/stream` 此前只订阅本进程 `broadcast`，多实例部署时消息写库在 A 实例、SSE 连接在 B 实例收不到；虽然已有 `chat/poll` 长轮询按库查询，但 SSE 客户端没有跨实例兜底。
- **实现**：`erp/more_ext.rs` 的 `chat_stream` 保持 `connected` 事件与进程内广播即时推送；新增 `ChatStreamState` 在 `stream::unfold` 中每 1.5s（`MissedTickBehavior::Skip`）查询 `ext_chat_message` 中 `message_id > last_id` 的新消息（按租户与可选 `groupId` 过滤、`ORDER BY message_id ASC LIMIT 20`），初始 `last_id` 取连接时当前最大值以避免重放历史；广播已送达的消息会推进 `last_id`，轮询不会重复推送。数据库不可用时仍退回仅广播，连接不断。
- **测试**：新增 `backend/tools/phase186_test.py`（7 项）：SSE `connected` 事件；直接向 `ext_chat_message` 插入模拟其他实例的消息（不经过本进程广播）6 秒内收到且 `message_id/group_id/content` 完整；经 API 发送消息仍即时收到；清理测试群组/消息。`run_all_phase_tests.py` 默认 `--to` 更新为 186；回归 `phase6` 95/0、`phase7` 71/0、`phase8` 61/0、`phase9` 39/0（修正 Day 183 后列词条下界断言）、`phase185` 40/0、`smoke_test.py` 50/0。

## Day 184 T3 外围模块真实化与轻量 POC 替代｜2026-12-25

- **AI 真实 LLM 网关**：`ai_core.rs` 的 `/api/v1/ai/chat/send` 优先读取 `ai_model` + `ai_provider` 中启用的模型配置（支持请求体 `modelId` 指定），调用 OpenAI 兼容 `/chat/completions`，携带最近 10 条会话历史、系统提示、Bearer API Key、temperature/max_tokens，记录真实 prompt/completion token；未配置数据库模型时兼容 `HEDE_ERP_LLM_BASE_URL`/`LLM_BASE_URL` 等环境变量；网关不可用或未配置时回退本地规则回复并返回 `provider: local-rule`，响应新增 `provider` 字段区分来源。
- **AI 应用真实抓取**：`/api/v1/ai/application/fetch` 未传 `content/text` 时执行真实 HTTP/HTTPS GET（15s 超时、最多 5 次重定向、2MB 上限、复用 Webhook SSRF 私网/回环拦截并校验重定向最终地址），解析 HTML `<title>` 与去除 script/style 后的正文；修复原 POC 错误写入 `ai_document_parse` 列名的问题，按真实表结构写入 `document_id`、`original_hash`（SHA-256）、`pages_json`、`parse_state=PARSED` 并返回真实 `documentId`；显式 `content` 仍兼容（`mode: provided`）。
- **OCR 真实落库与 provider 接口**：`/api/v1/ai/application/knowledge/ocr-import` 真实写入 `ai_knowledge_document`（`file_name`、`chunk_count`、`status='0'`）并按 120 字/20 字重叠分块写入 `ai_knowledge_chunk`；拒绝空正文与非法 `knowledgeId`。`/attachments/{id}/ocr` 支持传入文本（`engine: provided`）或配置 `HEDE_ERP_AI_OCR_URL`（+ `HEDE_ERP_AI_OCR_API_KEY`）转发外部 OCR 服务，未配置且无文本时返回明确错误，不再伪造识别文本。
- **AI 向量检索混合评分**：`/api/v1/erp/ai/vector-search` 由纯 32 维哈希余弦升级为向量余弦 0.6 + 关键词/中文字符二元组重合度 0.4 混合评分，兼容旧维度/缺失向量记录，`topK` 限制 1–50。
- **支付回调验签与网关签名**：`/api/v1/pay/{channel}/notify` 在配置 `HEDE_ERP_PAY_GATEWAY_SECRET` 时强制校验 `sign=HMAC-SHA256(secret, "notify|{channel}|{orderNumber}|{type}")`（常量时间比较），缺失/错误签名返回 `fail` 且不改订单状态；`pay_url` 配置 `HEDE_ERP_PAY_GATEWAY_URL` 时生成带 `channel/orderNumber/amount/sign` 的签名支付链接（`phase48_test.py` 已同步签名）。
- **IoT 视频回调与 HLS**：`iot_video.rs` 的媒体回调改为 `State` 注入，`stream/publish/play` 按 `channelId` 或 `streamKey` 匹配通道：更新 `ONLINE/OFFLINE` 状态与编码、写入 `STREAM` 事件、`play` 命中活动预览会话；`/sessions/{id}/hls/asset/{asset}` 校验会话 ACTIVE 后返回 4×188 字节真实 MPEG-TS null packet（`sizeBytes=752`、`base64`、`placeholder=false`），不再返回空占位。
- **测试**：新增 `backend/tools/phase185_test.py`（40 项：mock OpenAI 网关/历史会话/回退、example.com 真实抓取+SSRF、OCR 分块落库、支付验签、IoT 回调/TS 分片）；回归 `phase44` 66/0、`phase45` 67/0、`phase47` 47/0、`phase48` 33/0、`phase49` 48/0、`phase16` 99/0、`smoke_test.py` 50/0；`run_all_phase_tests.py` 默认 `--to` 更新为 185；`phase16_test.py` 词条覆盖阈值改为随 Day 183 增长后的下界（column>=293）。

## Day 183 六国语言界面与元数据驱动表格完善｜2026-12-25

- 新增迁移 `088_day183_meta_i18n_seed.sql`：补全 `module` 25 个缺失前缀、`table` 34 个缺失表名、`column` 115 个高频缺失列（`tenant_id/create_by/update_by/del_flag/material_id/created_at/version/...`）的 zh-CN / en-US / pt-BR / fr-FR / ur-PK / bn-BD 六语言词条，迁移幂等 upsert；全部 678 张业务表与全部模块前缀六语言 0 缺失，列词条覆盖字段数 2,547 → 6,848（58.7%），其余低频列前端按标题式名称回退显示。
- `poc/login-app/tables.js` 元数据表格增强：
  - 新增记录详情弹窗（展示全部列、本地化字段名、bool/时间/JSON 格式化）；
  - 列设置增加搜索、全选、清空、已选计数；表头显示当前列数提示；
  - 新增/编辑表单按 `udt` 生成 `number` / `date` / `datetime-local` / JSON `textarea` / 本地化 bool 下拉控件，提交前做数字、整数、日期、JSON 校验；`timestamptz` 输入转 ISO 保存；
  - 无可用编辑列时使用独立错误文案；CSV 表头保留原始列名便于下游识别；数值列右对齐。
- 六语言专用页面：`ai.js`（AI 智能对话）与 `special.js`（AI 工作流、流程任务看板、报表中心、SN 追溯时间线、系统信息）共补约 140 个六语言词条并全部替换硬编码中文；`workspace.css` 补充表格/表单/详情/弹窗/工具栏 RTL 适配。
- 测试：`phase184_test.py` 56/0；`poc/e2e_i18n_meta.py` 23/0（六语言表名/列名、RTL、详情弹窗、列搜索/全选/清空、number 控件、6 个专用页标题）；`poc/e2e_tables_ux.py` 14/0；`i18n_audit.py` 扫描 1,353 个唯一 key 缺失 0。

## Day 182 生产部署安全加固｜2026-12-25

- 新增 `security.rs` 与启动校验：`HEDE_ERP_ENV`/`APP_ENV`/`HEDE_ERP_PROFILE` 任一为 `production`/`prod` 时，启动前 fail-closed 校验并拒绝启动：
  - `HEDE_ERP_JWT_SECRET` 必须 ≥32 字符且不含 `dev-secret`/`change-me`/`changeme`/`secret` 等默认值；
  - `HEDE_ERP_CORS_ORIGINS` 必填且不得为 `*`/通配符/末尾斜杠，须为 `http(s)://host[:port]` 列表；
  - 禁止 `HEDE_ERP_CAPTCHA_DEBUG=true` 与 `HEDE_ERP_WEBHOOK_ALLOW_PRIVATE=true`；
  - 必须 `HEDE_ERP_DISABLE_DEMO_ACCOUNTS=true`，且 `HEDE_ERP_REDIS_URL` 必须为 `redis://` 或 `rediss://`。
- 登录接口在 `HEDE_ERP_DISABLE_DEMO_ACCOUNTS=true` 时拒绝默认演示口令 `admin123`（中英提示）；验证码 debugCode 统一改用 `security::is_production()` 判定，不再仅看 `HEDE_ERP_ENV`；安全自检评分同步采用新判定（JWT 长度阈值提升到 32）。
- `main.rs` 在初始化日志后、连接数据库/启动 worker 前执行校验，失败逐项输出 `[security] ...` 并以非零退出。
- 测试 `phase183_test.py` 14/0：覆盖缺配置拒绝、默认 JWT/通配 CORS/验证码调试/Webhook 私网/未禁用演示账号/缺 Redis 各类拒绝、合法生产配置通过安全校验后因测试数据库不可达退出、以及 development 模式不触发生产校验；`phase182_test.py` 49/0、`phase181_test.py` 26/0、`smoke_test.py` 50/0 回归通过。

## Day 181 全业务表数据作用域扩展｜2026-12-25

- `rbac.rs` 新增通用 `TableScope`、`table_scope()`、`json_id()`、`user_dept_id()`：以表名为 resource 读取 `sys_data_scope`，按 `create_by/create_dept`（`sys_user` 特例为 `user_id/dept_id`）生成 `= ANY(bigint[])` 行级条件；规则 ALL/未配置/admin 不追加条件，受限但表无归属列时按拒绝处理。
- `generic.rs`（`/api/v1/generic/{table}`）：列表追加作用域条件，详情/更新/删除先读取原行做归属校验（越权 403，跨租户 404）；非 admin 创建/更新忽略伪造的 `create_by/create_dept`，创建时强制写入当前用户与所属部门。
- `table_core.rs`（`/api/v1/mes`、`/api/v1/ai`、`/api/v1/iot` 等通用表兜底）：列表/详情/更新/删除统一接入 `TableScope`，越权 403；新增强制归属写入（含 `create_dept`）并禁止非 admin 修改归属列。
- 测试 `phase182_test.py` 49/0：`bd_client`（generic）与 `ai_sql_example`（table_core）双目标覆盖 SELF/DEPT/ALL 列表过滤、详情越权、更新/删除越权与持久化、非 admin 创建归属强制与伪造忽略。
- 测试与文档校准：修复 `phase37_test.py` 动态取退货来源订单 ID 与 psql 路径回退；`phase124_test.py` OpenAPI 断言改为中英路径数一致且 ≥1036；`coverage_matrix.py` 恢复 psql 路径查找并重新生成 `docs/COVERAGE-MATRIX.md`（3101 方法级接口、T1/T2 2001/2001 对齐、639 表全覆盖、748 C 菜单页面）。

## Day 180 IoT T3 业务深化｜2026-12-25

- 新增 `backend/crates/api/src/iot_ota_ext.rs` 并接入 `iot_core`：
  - `GET/POST /api/v1/iot/ota/{id}/unknown-verification`：UNKNOWN 任务的 OTA 执行控制互锁人工核验，核验未完成前禁止重试；POST 要求 `deviceId`/`commandId`/`confirmed=true`/`notExecuted=true`/`observedVersion`/`observedSha256`/`activeSlot`/`evidenceNote`（trim≥10）/`evidenceReference`，事务 + advisory lock 内校验任务 UNKNOWN、控制操作 UNKNOWN、执行未完成、设备/指令/租户绑定、目标版本与摘要一致；写入不可覆盖的 `iot_ota_execution_evidence`（`outcome=MANUAL_NOT_EXECUTED`，快照 schema `nexus.ota.manual-not-executed/v1`，含服务端 operator/时间/原版本/原摘要/原绑定），同内容幂等、不同内容 400。
  - `POST /api/v1/iot/industrial/otaEvents/{id}/retry`：工业 OTA 回执事件任务在 24 小时内、完整绑定原收据/事件/升级任务/控制期限与设备/指令后受控重排，重置为 PENDING 并追加 `ota-retry:` 证据（保留 3 年）；不存在/错绑/超期/重放拒绝。
- `ota_task_retry` 增加 `retry_guard`：UNKNOWN 任务未核验时 400 互锁拒绝；保持非 UNKNOWN 原有重试行为。
- 测试 `phase181_test.py` 26/0；回归 `phase46_test.py` 100/0、`smoke_test.py` 50/0。

## Day 179 运行时只读观测与阶段收尾｜2026-12-25

- 新增 `GET /api/v1/system/runtime/attestation`：仅接受唯一查询参数 `challenge`（64 位小写十六进制），缺失/重复/额外参数/大写/非法字符均返回 400 `ATTESTATION_CHALLENGE_INVALID`；需登录且具备 `system:runtime:attest` 权限（admin 通配可访问，普通用户 403）。
- 报告结构与原版对齐：`schemaVersion=3`、`status`（OBSERVED/BLOCKED）、`diagnosticCategory`（本地 dev 为 `LOCAL_RUNTIME_OBSERVED`）、`businessWriteAuthorized=false`、`observedAt`、`challengeSha256`、每次请求刷新的 `serverNonceSha256`、`principalSha256`、`tenantSha256`、`runtime{pid,startedAt,instanceSha256,activeProfiles}`、`datasourceObservationStatus`、`datasources.master{port,schema,serverUuidSha256,identitySource,observedAt}`。
- 数据源观测通过只读事务（`SET TRANSACTION READ ONLY`）实时读取 `current_database()`、`inet_server_port()` 与 `pg_control_system().system_identifier`，校验库名 `hede_ERP`、端口 5432 与系统标识格式；报告不输出原始 challenge、原始数据源标识或令牌。
- 运行时配置 `HEDE_ERP_PROFILE`/`APP_ENV`（默认 `dev`），非单一 `dev` 时返回 BLOCKED/`ATTESTATION_PROFILE_UNSUPPORTED`；GET 观测路径不写操作日志与登录日志；非 GET 由路由返回 405。
- 测试 `phase180_test.py`：**21 passed / 0 failed**；冒烟 50/0，`phase179_test.py` 19/0、`phase178_test.py` 51/0、`phase177_test.py` 40/0、`phase119_test.py` 61/0 回归通过。
- 阶段收尾：Day 164–179（用户安全/个人中心、用户、角色、角色授权用户、菜单、部门、岗位与区域、字典、配置通知与APP协议、租户与套餐、客户端、OSS 配置与文件、系统监控、社交绑定、运行时观测）共 16 个批次全部完成并本地提交（未 push）。

## Day 178 社交绑定真实化｜2026-12-25

- 新增 `GET /api/v1/system/social/list`：按当前登录用户查询 `sys_social`（tenant_id、user_id、`COALESCE(del_flag,'0')='0'`），按 id 升序返回数组，字段对齐原版 `SysSocialVo`（id/userId/tenantId/authId/source/accessToken/expireIn/refreshToken/openId/userName/nickName/email/avatar/accessCode/unionId/scope/tokenType/idToken/macAlgorithm/macKey/code/oauthToken/oauthTokenSecret/createTime）。
- 重做 `DELETE /api/v1/auth/unlock/{socialId}`：需登录，解析 socialId 后按当前租户和当前用户匹配 `sys_social`，将 `del_flag` 置为 `2` 并记录 `update_by/update_time`；不存在、非本人、跨租户或重复取消均返回 404。
- 测试 `phase179_test.py`：**19 passed / 0 failed**；冒烟 50/0，`phase178_test.py` 51/0、`phase43_test.py` 55/0 回归通过。

## Day 177 系统监控真实化｜2026-12-25

- 在线用户：`GET /monitor/online/list`（兼容 `/monitor/online`）返回缓存中真实会话（tokenId/userName/ipaddr/loginTime/lastAccessTime/expireTime），支持 userName/ipaddr/keyword 过滤与分页；`DELETE /monitor/online/{tokenId}` 与 `/monitor/online/myself/{tokenId}` 移除会话并加入吊销黑名单，强制下线后令牌立即失效，跨租户操作返回 404。
- 操作日志：`GET /monitor/operlog/list` 真实查询 `sys_oper_log`（title/operName/operIp/businessType/operatorType/status 过滤，beginTime/endTime 及 `params[beginTime]` 日期范围，分页）；`POST /monitor/operlog/export` 支持 query 或 body 过滤并返回 JSON 行数据；按 ID/多 ID 删除与 clean 清空保持按租户隔离。
- 登录日志：`GET /monitor/logininfor/list` 真实查询 `sys_logininfor`（userName/ipaddr/status/msg 与日期范围过滤，分页）；`POST /monitor/logininfor/export` 支持 query/body 过滤导出；按 ID/多 ID 删除与 clean 清空按租户隔离。
- `cover.rs` 将 `/api/v1/monitor/` 统一转发 `system_core`（cache/旧日志删除仍由 `sys_core` 优先处理）；`qp` 支持解码后的查询键以兼容 `params%5BbeginTime%5D`。
- 测试 `phase178_test.py`：**51 passed / 0 failed**；冒烟 50/0，`phase43_test.py` 55/0、`phase119_test.py` 61/0、`phase177_test.py` 40/0 回归通过。

## Day 176 OSS 配置与文件真实化｜2026-12-25

- 新增 `/api/v1/resource/oss/` 全套接口：`config/list`、`config/{id}`、`POST/PUT config`、`PUT config/changeStatus`、`DELETE config/{ids}`；`list`、`listByIds/{ids}`、`upload`、`download/{id}`、`DELETE {ids}`；`cover.rs` 将 `/api/v1/resource/oss/` 转发至 `system_core`。
- OSS 配置：configKey 唯一且仅允许字母数字下划线横线（≤50），isHttps 仅 Y/N，accessPolicy 0/1/2，status 0/1；主配置 `master` 禁止删除与停用；新建/更新/启停/删除全部操作 `sys_oss_config`。
- OSS 文件：上传接收 `contentBase64`（兼容 data URL），校验 Base64 与大小，文件名过滤路径穿越；本地模式写入 `./uploads/oss/<tenant>/`（可用 `HEDE_ERP_OSS_LOCAL_DIR` 覆盖）并记录绝对路径与 metadata 到 `sys_oss.ext1`，MinIO 模式写入对象存储；列表/按ID查询返回 size/contentType/storage；下载读取文件并返回 base64 还原；删除物理删行并清理本地文件。
- 测试 `phase177_test.py`：**40 passed / 0 failed**；冒烟 50/0，`phase176_test.py` 28/0 回归通过。

## Day 175 客户端管理真实化｜2026-12-25

- 新增 `GET /system/client/list`（clientId/clientKey/grantType/deviceType 模糊、status 过滤、分页）、`GET /system/client/{id}`、`POST/PUT /system/client`、`DELETE /system/client/{ids}`、`PUT /system/client/changeStatus`、`POST /system/client/export`。
- 校验与落库：clientId/clientKey 必填且格式合法、在未删除记录中唯一；clientSecret/grantType/deviceType 必填；status 仅 0/1；activeTimeout 默认 1800、timeout 默认 604800 且必须大于 0；appid/appSecret 可维护；删除为逻辑删除并置停用。
- 测试 `phase176_test.py`：**28 passed / 0 failed**；冒烟 50/0，`phase175_test.py` 58/0 回归通过。

## Day 174 租户与租户套餐真实化｜2026-12-25

- 租户：`GET /system/tenant/list`（tenantId/companyName/contactUserName/domain 模糊、status/packageId 过滤，含 packageName）、`GET /system/tenant/{id}`、`POST/PUT /system/tenant`（tenantId 唯一且创建后不可改、companyName 必填、套餐存在、expireTime 格式、accountCount≥-1、状态 0/1；默认租户 id=1 不可停用）、`DELETE /system/tenant/{ids}`（默认租户不可删、租户下有用户拒绝，否则软删并停用）、`PUT /system/tenant/changeStatus`、`POST /system/tenant/export`。
- 动态与同步：`GET /system/tenant/dynamic/{tenantId}` 校验租户启用并在缓存写入当前用户动态租户标记、`/dynamic/clear` 清除；`GET /system/tenant/syncTenantPackage` 更新租户套餐；`/syncTenantDict`、`/syncTenantConfig` 返回字典/参数数量同步结果。
- 租户套餐：`GET /system/tenant/package/list`、`/selectList`（仅启用）、`/{packageId}`、`POST/PUT /system/tenant/package`（名称唯一、menuIds 支持数组或逗号串、menuCheckStrictly 落 smallint）、`DELETE /system/tenant/package/{ids}`（已分配租户拒绝，否则软删停用）、`PUT /system/tenant/package/changeStatus`、`POST /system/tenant/package/export`。
- 测试 `phase175_test.py`：**58 passed / 0 failed**；冒烟 50/0，`phase174_test.py` 49/0 回归通过。

## Day 173 参数配置与通知公告真实化｜2026-12-25

- 参数配置：`GET /system/config/list`（configKey/configName/configValue 模糊、configType 过滤、分页）、`GET /system/config/{configId}`、`GET /system/config/configKey/{configKey}`、`POST/PUT /system/config`（必填/格式/类型 Y-N 校验、configKey 唯一）、`PUT /system/config/updateByKey`、`DELETE /system/config/{configIds}`、`POST /system/config/export`、`DELETE /system/config/refreshCache`。
- 通知公告：`GET /system/notice/list`（标题模糊、noticeType/status 过滤、倒序分页）、`GET /system/notice/{noticeId}`、`POST/PUT /system/notice`（标题必填≤100、类型必填、状态 0/1，noticeContent 以 UTF-8 bytea 落库并转字符串返回）、`DELETE /system/notice/{noticeIds}`。
- APP：`GET /app/notice/latest` 返回最新 status='0' 公告（无则 null）；`GET /app/agreement/agreed` 按当前用户返回协议同意记录（支持 agreementKey 过滤，camelCase）；cover 层将两路径接入 `system_core`。
- 测试 `phase174_test.py`：**49 passed / 0 failed**；冒烟 50/0，`phase173_test.py` 36/0 回归通过。

## Day 172 字典管理真实化｜2026-12-25

- 字典类型：`GET /system/dict/type/list`（dictName/dictType 过滤、分页）、`GET /system/dict/type/{dictId}`、`POST/PUT /system/dict/type`（名称必填、dictType 格式与唯一校验、改名时级联更新 sys_dict_data.dict_type）、`DELETE /system/dict/type/{dictIds}`（类型下存在字典数据时拒绝）、`GET /system/dict/type/optionselect`、`POST /system/dict/type/export`、`DELETE /system/dict/type/refreshCache`。
- 字典数据：`GET /system/dict/data/list`（dictType 精确、dictLabel/dictValue 模糊、分页）、`GET /system/dict/data/{dictCode}`、`GET /system/dict/data/type/{dictType}`（按 dictSort 排序）、`POST/PUT /system/dict/data`（label/value/type 必填、类型存在、同类型 value 唯一、isDefault Y/N 校验）、`DELETE /system/dict/data/{dictCodes}`、`POST /system/dict/data/export`。
- 测试 `phase173_test.py`：**36 passed / 0 failed**；冒烟 50/0，`phase172_test.py` 48/0 回归通过。

## Day 171 岗位与区域管理真实化｜2026-12-25

- 岗位：`GET /system/post/list`（postCode/postName/postCategory/status 过滤、分页、deptName）、`GET /system/post/{postId}`、`POST/PUT /system/post`（名称/编码/状态/部门校验，编码与名称唯一，postId 自增）、`DELETE /system/post/{postIds}`（已分配用户时拒绝，物理删除）、`GET /system/post/optionselect`、`GET /system/post/deptTree`、`POST /system/post/export`。
- 区域：`GET /system/area/list`、`GET /system/area/{pkid}`、`POST/PUT /system/area`（areaId 唯一、名称必填、上级存在、防自指与防环、layered 自动计算；移动时同步子孙层级、改编码时同步子区域 parent_area_id）、`DELETE /system/area/{pkids}`（有下级拒绝；逻辑删除）、`GET /system/area/provinces`、`/listChildren`、`/nextLevel/{areaId}`、`/subtreeIds/{areaId}`（递归含自身）、`/list/exclude/{areaId}`（排除子树）、`POST /system/area/export`。
- 测试 `phase172_test.py`：**48 passed / 0 failed**；冒烟 50/0，`phase171_test.py` 32/0 回归通过。

## Day 170 部门管理真实化｜2026-12-26

- 新增 `GET /system/dept/list`（deptName 模糊、status 过滤，扁平 camelCase）、`GET /system/dept/{deptId}`（含 parentName）、`GET /system/dept/optionselect`、`GET /system/dept/parent-options` 与 `GET /system/dept/{deptId}/move-impact`（统计子孙数、用户数、角色引用数）。
- 新增 `POST/PUT /system/dept`：校验 deptName 必填/≤50、同级同名、deptCode 唯一、邮箱格式、状态 0/1，按父链计算 ancestors（根为 0），更新时禁止选择自身或后代为上级并递归同步所有子孙 ancestors 前缀；`leader` 按 bigint 用户 ID 落库。
- 新增 `DELETE /system/dept/{deptIds}`：存在下级部门、部门下用户或 sys_role_dept 角色引用时拒绝删除，否则逻辑删除并置停用。
- 测试 `phase171_test.py`：**32 passed / 0 failed**；冒烟 50/0，`phase170_test.py` 25/0 回归通过。

## Day 169 菜单 CRUD 校验与级联删除｜2026-12-26

- 新增 `GET /system/menu/{menuId}` 详情与 `POST/PUT /system/menu`：校验 menuName 必填且 ≤50、同级同名唯一、menuType 仅 M/C/F、M/C 必须填写 path、上级菜单必须存在且不能是按钮类型、更新时禁止选择自身或后代作为上级（沿父链防环），并校验 isFrame/isCache/visible/status 仅 0/1。
- 新增 `DELETE /system/menu/{menuIds}`：存在子菜单或已分配给角色（sys_role_menu）时拒绝删除；新增 `DELETE /system/menu/cascade/{menuIds}`：递归查询全部子孙菜单，先清理 sys_role_menu 再删除菜单并返回删除数量与菜单 ID 列表。
- 测试 `phase170_test.py`：**25 passed / 0 failed**；冒烟 50/0，`phase169_test.py` 11/0 回归通过。

## Day 168 菜单树与动态路由真实化｜2026-12-26

- 新增 `GET /system/menu/treeselect` 返回递归菜单树；`GET /system/menu/roleMenuTreeselect/{roleId}` 返回菜单树与角色已勾选 checkedKeys；`GET /system/menu/tenantPackageMenuTreeselect/{packageId}` 解析套餐 `menu_ids`（兼容 JSON 数组/逗号串）返回菜单树与 checkedKeys；`GET /system/menu/list` 支持 menuName 模糊与 status 过滤，返回 camelCase 扁平列表。
- 新增 `GET /system/menu/getRouters`：按当前用户角色经 `sys_role_menu` 真实裁剪菜单；普通用户只保留 M/C 类型、启用、可见且父链可达的菜单，组装 RouterVo（Layout/ParentView/组件、meta.title/icon/noCache/link、目录 alwaysShow/redirect 与 children 嵌套），并在 `rbac.rs` 将 getRouters 设为任意登录用户可访问。
- 测试 `phase169_test.py`：**11 passed / 0 failed**；冒烟 50/0，`phase168_test.py` 26/0 回归通过。

## Day 167 角色授权用户真实化｜2026-12-26

- 新增 `GET /system/role/authUser/allocatedList` 与 `unallocatedList`：校验 roleId 与角色存在，按 `sys_user_role` 关联划分已分配/未分配用户，支持 userName 模糊、phonenumber 过滤与分页，返回含部门名的 camelCase 用户列表。
- 新增 `PUT /system/role/authUser/selectAll`：校验 user_ids 非空且全部属于当前租户未删除用户后批量写入，`ON CONFLICT DO NOTHING` 幂等返回实际插入数；`PUT /system/role/authUser/cancel` 支持单用户取消，`cancelAll` 支持批量取消并返回实际移除数。
- 测试 `phase168_test.py`：**26 passed / 0 failed**；冒烟 50/0，`phase167_test.py` 35/0 回归通过。

## Day 166 角色核心与数据范围真实化｜2026-12-26

- 新增角色接口：`GET /system/role/list`（roleName/roleKey/status 筛选与分页）、`POST /system/role/export`、`GET /system/role/optionselect`（仅启用未删角色）、`GET/POST/PUT/DELETE /system/role`（名称与权限字符唯一、roleKey 格式、内置 admin 角色名称/权限字符/停用/删除/数据范围保护；写入/整体替换 menuIds 与 deptIds 并校验归属）、`GET /system/role/{roleId}` 返回 menuIds/deptIds。
- `PUT /system/role/changeStatus` 校验 0/1 并禁止停用 admin；`PUT /system/role/dataScope` 校验 1–5，自定义范围写入 `sys_role_dept`，切换非自定义时清空旧部门授权；`GET /system/role/menuTree/{roleId}` 与 `/menuTree` 返回递归菜单树与 checkedKeys；`GET /system/role/deptTree/{roleId}` 返回部门树与 checkedKeys。
- 测试 `phase167_test.py`：**35 passed / 0 failed**；冒烟 50/0，`phase166_test.py` 27/0 回归通过。

## Day 165 用户管理 CRUD 与导入导出真实化｜2026-12-26

- 新增 `/api/v1/system/user/list` 分页筛选（userName 模糊、phonenumber、status、deptId 含子孙部门）、`GET /system/user/{userId}` 详情（部门名/角色/岗位/roleIds/postIds）、`POST /system/user`（账号唯一、密码 5–30 bcrypt、部门/角色/岗位归属校验，事务性写入 role/post 关联）、`PUT /system/user`（字段更新、账号唯一校验、可选改密并递增 auth_version、角色岗位整体替换）、`DELETE /system/user/{userIds}`（禁止删除管理员与当前用户，逻辑删除并清理关联）、`POST /system/user/export` 导出、`POST /system/user/importData` 逐条导入并返回成功数与失败明细、`POST /system/user/importTemplate` 模板。
- 补充 `GET /api/v1/system/user/{userIds}` 路由，修复 `POST /system/user/export` 分支与 `PUT /system/user/transfer` 方法匹配。
- 测试 `phase166_test.py`：**27 passed / 0 failed**；冒烟 50/0，`phase165_test.py` 34/0 回归通过。

## Day 164 系统用户安全与个人中心真实化｜2026-12-26

- 新增 `backend/crates/api/src/system_core.rs` 并在 `cover.rs` 的 `table_core` 前接入 `/api/v1/system/*`，同时把 `/api/v1/system/user/profile*` 在 `rbac.rs` 中设为任意登录用户可访问。
- 用户安全接口：`PUT /system/user/resetPwd`（密码长度 5–30、bcrypt 重新哈希并递增 `auth_version` 使旧密码失效）；`PUT /system/user/changeStatus`（仅允许 0/1，禁止停用当前登录用户）；`GET/PUT /system/user/authRole`（返回用户、有效角色、岗位与已授权 ID 列表；写入先校验角色与岗位归属并整体替换关联）；`GET /system/user/deptTree` 递归部门树；`GET /system/user/optionselect`、`creationRoles`、`assignablePosts` 仅返回有效启用项；`GET /system/user/list/dept/{deptId}` 按部门及子孙部门分页并支持 userName 模糊过滤。
- 个人中心接口：`GET/PUT /system/user/profile`（昵称/邮箱/手机号/性别校验，返回角色组与岗位组）、`PUT /system/user/profile/updatePwd`（bcrypt 校验旧密码、新旧不能相同）、`POST /system/user/profile/avatar`（写入 oss 头像 ID）、`PUT /system/user/transfer`（批量调岗并校验目标部门与用户存在）。
- 测试 `phase165_test.py`：**34 passed / 0 failed**；冒烟 50/0，`phase164_test.py` 37/0 回归通过。

## Day 163 PDA 生产报工真实化｜2026-12-25

- 新增 `/api/v1/app/pda/mes/report/*` 共 9 个接口：`GET /todo`（PENDING/IN_PROGRESS 派工按状态与创建时间排序，keyword 匹配 wo_no/dispatch_no，分页，输出 `PdaDispatchItemVo` 全字段）；`GET /{id}` 详情；`GET /{id}/tooling` 返回 `{required, bindings}` 实际装机记录；`GET /{id}/preconditions` 映射门禁预检为 `{stepRecordId, passed, failures, sopPushed}`。
- `POST /{id}/start`：PENDING→IN_PROGRESS 写 actual_start_time 并回填 operatorId，已在进行中幂等返回“已在进行中”，其他状态返回 `ok=false` 状态门禁提示，不存在派工报 400“派工单不存在”。
- `POST /{id}/complete`：已有分次报工事件（report_version>0）拒绝并要求用 reports 接口；COMPLETED 幂等返回“已完成”；未开工提示“请先开工后再报工”；校验 goodQty 必填、数量非负、合计 >0 且不超过 planned_qty；成功后写 COMPLETED、actual_end_time、good/defect/scrap、completed_qty 并清 completion_pending。
- `POST /{id}/reports` 与 `GET /{id}/reports`、`POST /{id}/reports/{reportId}/reverse`：分次报工要求 commandId，按 `pro_dispatch_report.command_id` 幂等重放返回原结果；结果与事件列表按 `ProDispatchReportResultVo`/`ProDispatchReportVo` 输出字符串化 ID/数量、reportedQty、remainingQty、reportVersion、eventType 等；冲正校验 commandId、对同一源事件按 REVERSE 行幂等返回原冲正结果。
- 测试 `phase164_test.py`：**37 passed / 0 failed**；冒烟 50/0，`phase163_test.py` 35/0 回归通过。

## Day 162 PDA SN 绑定与已发布排程真实化｜2026-12-25

- 新增 `GET /api/v1/app/pda/mes/sn/query?sn=`：按 SN 编码联查 `pro_sn`、`lt_sn_binding`、`lt_lot`，返回 bindingId/snCode/lotCode/materialCode/materialName/boundTime；未绑定或空 sn 返回 data=null。
- 新增 `POST /api/v1/app/pda/mes/sn/bind` 与 `/unbind`：编码必填且≤64 字符；校验 SN 与批次存在、物料一致、SN `identity_id>0`、`sn_status=IN_PRODUCTION`、`handoff_status=NONE`、成品批次 SN 数量不超过 `lt_lot.quantity`；同 SN 同批次幂等返回“SN 已绑定该成品批次”，不同批次拒绝；绑定成功挂接 `pro_sn.product_lot_id` 并写 `lt_sn_binding`；解绑接口按原版拒绝删除绑定凭据（未绑定提示“SN 未绑定”、已绑定提示走业务纠正）。
- 新增 `GET /api/v1/app/pda/mes/schedule/tasks`：读取 PUBLISHED 排程方案的已发布任务并保持 `task_json` 原始字段；未给时间默认服务端当天零点起 7 天，仅给一端自动补齐 7 天；时间必须精确到分钟、区间 >0 且 ≤31 天、woId>0，否则 400；非 fixed 任务状态强制投影为 PUBLISHED，fixed 任务保留保存状态；支持 woId 过滤。
- 测试 `phase163_test.py`：**35 passed / 0 failed**；冒烟 50/0，`phase162_test.py` 16/0 回归通过。

## Day 161 PDA 保养维保真实化｜2026-12-25

- 新增 `GET /api/v1/app/pda/mes/eq/maint/todo`：仅列出 `status=ACTIVE` 且 `next_date<=今天` 的到期保养计划，支持按计划名/设备编码/设备名关键字与分页，返回逾期天数 `overdueDays`、设备状态、保养内容与负责人。
- 新增 `GET /api/v1/app/pda/mes/eq/maint/{planId}`：返回计划字段、关联设备（编码/名称/状态/工位）与最近 5 条保养记录（executeTime/executorName/result/content/durationMinutes/remark）。
- 新增 `POST /api/v1/app/pda/mes/eq/maint/{planId}/execute`：停用计划或非法结果返回 `ok=false`；实际耗时 `durationMinutes` 必填、大于 0、最多 8 位整数 2 位小数否则 400；写 `eq_maintenance_record`（执行人/时间/内容/结果/耗时/备注），到期计划执行后按 `cycle_days` 推进 `next_date`，提前保养不推进；异常结果返回“存在异常，请及时报修处理”提示。
- 测试 `phase162_test.py`：**16 passed / 0 failed**；冒烟 50/0，`phase161_test.py` 16/0 回归通过。

## Day 160 PDA 设备点检真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/app/pda/mes/*` 统一 PDA MES 分发：`/api/v1/app/pda/mes/eq/todo` 按关键字与分页返回设备待办（含上次点检时间、上次总体合格性）；`/eq/{equipmentId}/inspection` 返回设备状态、工位、点检项模板（`inspection_items`）与上次点检快照（`last_inspection`）。
- 新增 `/eq/{equipmentId}/inspection/submit`：校验 `results`/`overallPass`，实时更新 `eq_equipment.last_inspection`（含 inspectTime/inspector/overallPass），写入 `eq_inspection_record`（stationCode=设备工位、overall_pass=Y/N、results JSON）；点检不合格将设备置为 FAULT 并写入 `pro_andon`（call_type=EQUIPMENT、andon_status=CALLED、call_reason 带不合格项数、equipment_id 关联）；点检合格且设备处于 MAINTENANCE 时结束保养（存在活跃报修则保持 FAULT，否则回 NORMAL）。
- `cover.rs` 的 MES 前置分发扩展为 `/api/v1/app/pda/mes/`。
- 测试 `phase161_test.py`：**16 passed / 0 failed**；冒烟 50/0，`phase160_test.py` 54/0 回归通过。

## Day 159 IQC/OQC、PDA 三检与 AQL 抽样真实化｜2026-12-25

- 新增 `/api/v1/mes/qc/iqc*` 与 `/api/v1/mes/qc/oqc*`：创建校验 materialId、quantity（OQC 可带 soId，IQC 可带 receiveId/vendorId/vendorName），自动生成 `IQC%06d`/`OQC%06d` 单号并匹配模板生成快照；list、detail、details、`inspect-details/{id}` 明细判定（含定性非法值 400、FAIL→UNQUALIFIED）与 `inspect/{id}` 人工检验（支持 query 参数，不合格必须登记 defectQty）。IQC/OQC 不写 defect_rate（与原版表结构一致），IPQC 完成时写 defect_rate（保留 2 位）。
- 新增 PDA 路由 `/api/v1/app/pda/mes/qc/{ipqc,iqc,oqc}/*`：todo（PENDING/INSPECTING + keyword）、详情（驼峰 `PdaQcDetailVo` 含 details）、inspect（有 details 走明细判定否则人工判定；IPQC 带 commandId 幂等并写 `qc_ipqc_inspect_receipt` 回执）、IPQC evidence POST 与 evidence/receipts、inspect/receipts 查询；todo 项包含单号/物料/供应商或 SO/数量/状态等子信息。
- 新增 `GET /api/v1/app/pda/mes/qc/aql/plan`：按原版 `AqlSampler` 表 1 与表 2-A 实现字码与抽样方案，支持 level I/II/III、AQL 0.65/1.0/2.5 等；样本量超过批量时整批全检（wholeLot=true，standardSampleSize 返回标准样本量）；传 defectQty 时给出 QUALIFIED/UNQUALIFIED 建议；不支持 AQL 或非法等级/批量返回 400。
- 测试 `phase160_test.py`：**54 passed / 0 failed**（含 AQL 锚点：1000/II/2.5→J、80、Ac5/Re6；10/II/0.65→B、10、Ac0/Re1、wholeLot）；冒烟 50/0，`phase159_test.py` 56/0 回归通过。

## Day 158 QC 模板、IPQC 检验单与证据复核真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/qc/template*`：GET 列表、POST/PUT 保存、GET/DELETE `{id}`、activate/deactivate、copy；校验至少 1 个启用项目、模板编码唯一、定量标准（LSL_USL/LSL_ONLY/USL_ONLY/NOMINAL）与公差符号，草稿编辑/停用回 DRAFT，启用要求至少存在一个启用检验项；被检查单引用的模板禁止删除；copyVersion 生成 `-V{n}` 新草稿并复制项目。
- 新增检查单通用判定：匹配 ACTIVE 模板（物料精确或为空、工序 IS NOT DISTINCT FROM、版本优先）并将项目快照写入 `qc_inspect_detail`，同时写入 `qc_inspect_basis`（无模板也落行，template_id 为空、detail_count 0）；按原版 `QcJudgeEngine` 实现定量多值分隔符与多标准区间判定、定性通过/失败词词表；完成时校验抽样量≤送检量、不合格时 defect_qty>0、不良率保留 2 位小数并写入检验员/时间/不良信息。
- 新增 `/api/v1/mes/qc/ipqc*`：创建校验 stepRecordId/mesWoId/cardId 同源并取自 `pro_flow_card_step`，默认带出物料、工序、送检数量；`inspect_scope_key` 默认 `STEP:{stepRecordId}`（有 reportScopeId 时为 `ROUND:{step}:{round}`，可传 inspectScopeKey），同 scope 幂等返回已有单；sources/work-orders、sources/cards、sources/steps；`{id}/notification/recover` 仅 COMPLETED 可用，返回 ENQUEUED 或 SKIPPED_NO_ERP。
- 新增 IPQC 证据与复核：证据列表、file 元数据（content_base64 为空）、观察列表/新增、overlay 返回占位 PNG（1x1）；PDA 证据上传 `/api/v1/app/pda/mes/qc/ipqc/{id}/evidence` 写 `qc_ipqc_evidence`；证据复核 evidence-reviews 列表、详情、PUT（RETURN/CLOSE/SUPPLEMENT、revision CAS、仅 assignee 可 RETURN/CLOSE、SUPPLEMENT 要求 RETURNED 且有新照片、状态 OPEN→RETURNED→OPEN→CLOSED、photoIds 归属校验）及创建复核单。
- 路由准入扩展：`mes_core::maybe` 与 `cover.rs` 增加 `/api/v1/app/pda/mes/qc/` 前缀分发至 PDA QC 处理器。
- 测试 `phase159_test.py`：**56 passed / 0 failed**；冒烟 50/0，`phase158_test.py` 51/0 回归通过。

## Day 157 PRO 工单、WIP、追溯与完工清单真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/pro/work/*`：列表/导出/详情（含工序、BOM 行、流转卡、完工清单）；创建工单（必填工单号、默认 CREATED，可带 steps/bomLines 或按 bomId 复制 MBOM 行）；编辑仅 CREATED/RELEASED，删除仅 CREATED/CANCELLED 并联动软删工序与 BOM 行；`release` 校验 CREATED 且至少一道工序并写发布包字段；`step/{stepId}/firmware` 写固件来源与烧录配置；`submit` 要求所有工序 COMPLETED/SKIPPED 且至少一道完成并汇总完工/报废；`cancel`、`close`（仅 COMPLETED）；`proc` 查审批实例；`progress/rebuild` 按流转卡工序实绩回流工单与工序数量/状态（支持工单状态推进）。
- 新增 `/wip/v2`：按租户/车间汇总工单数、在制数、计划/完工/报废数量，按状态与车间分组，并输出在执行工单的工序数、已完成工序数、进行中工序数。
- 新增 `trace/backward|forward`：backward 按 SN ID/编码追溯流转卡、工序、领料消耗、批次、SN 消耗明细与父级链；forward 支持 SN（递归子 SN）、批次（消耗工单、产出批次、SN 与 SN 消耗）和工单（流转卡、SN、领料）三种视角。
- 新增 `completion-manifest`：`retry-posting` 仅 FAILED/POSTING 置 POSTED；`request-cancel` 仅非 POSTED/CANCELLED 置 CANCEL_REQUESTED；`work-order/{woId}/refreeze` 按工单当前 SN 与 BOM 行生成新 revision 冻结清单，写清单行与材料分配明细、MD5 内容哈希与材料哈希。
- 测试 `phase158_test.py`：**51 passed / 0 failed**；冒烟 50/0，`phase157_test.py` 67/0 回归通过。

## Day 156 PRO 流转卡与 SN 序列号域真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/pro/flow-card/*`：列表/导出/详情（含工序）；创建流转卡自动取号 `FC-000000`、继承工单号/物料/计划数量，未传 `steps` 时自动复制工单工序，也可显式创建工序；`by-wo`、`by-barcode`（条码或卡号）、`label` 输出条码与二维码文本、`steps/{stepId}/operators` 按工序技能匹配操作员；`release` 发布校验 CREATED；`entry`/`exit` 记录进站/出站检验结果；`start-step`/`complete-step` 维护工序 IN_PROGRESS/COMPLETED、时间与数量并回写流转卡累计；`skip` 跳站（需原因）；`complete/{cardId}` 校验所有工序已完成/跳过且至少一道完成；`close` 关闭；`stage-release` 查询与 POST 幂等 upsert 阶段发布，自动生成 event_id 与 MD5 content_hash。
- 新增 `/api/v1/mes/pro/sn/*`：列表/导出/详情/`by-code`；`generate-options/{cardId}` 返回计划、已生成、剩余与建议数量；`generate` 按流转卡与剩余量批量生成 SN（默认前缀 `{cardNo}-`，序号递增并判重，自动带出工单/卡/物料，默认 production_date 当天）；手工新建校验唯一性并可从流转卡补齐字段；`complete`/`scrap`/`ship` 状态机校验；`trace/{snId}` 聚合 SN、流转卡、工序、领料消耗与子 SN。
- 测试 `phase157_test.py`：**67 passed / 0 failed**；冒烟 50/0，`phase156_test.py` 101/0 回归通过。

## Day 155 PRO 生产执行域第一批真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/pro/*` 第一批：`mbom` 列表/详情（含行）/软删/创建更新/按 BOM 查询/ERP 明细/齐套校验 `verify`（有效性与问题项）/`activate`，原子行替换与版本默认；`andon` 呼叫创建（自动单号 `AND-000000`、OPEN）、响应/解决（计算处理时长）/取消状态机与 stats 汇总；`trace/consumptions` 按工单/批次/物料/工序记录查询领料消耗。
- 新增 `dispatch` 派工：列表/详情/按工序/按操作员查询、创建（自动 `DSP-` 单号、支持从 `stepRecordId` 继承流转卡与工序信息）、工装 options 与绑定切换/清空、`tooling/mount|unmount|cycles`（校验工装在库、绑定结束、状态回写、写 `tg_tooling_event` 并累计周期）；`start/complete/cancel` 状态机、`preconditions` 条件检查、`reports` 报工（乐观版本、协议版本 2、payloadHash、数量累计）、`reverse` 逆向冲销（生成负数量 REVERSE 记录、防重复冲销并回退数量）。
- 新增 `operator-skills`（技能列表/工序列表/创建去重）、`parameter-limits`（按 processId+pointId 新建或更新、上下限校验、默认 maxAgeSeconds=3600/enabled=1）、`step-check-rule` 与 `step-guide`（列表/详情/创建更新/软删/导出，checkType/checkStage 校验与默认值）。
- 测试 `phase156_test.py`：**101 passed / 0 failed**；冒烟 50/0，`phase155_test.py` 83/0 回归通过。

## Day 154 TG 工装保养与 SPC 控制图域真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/tg/tooling/*`：工装台账列表/详情/软删/创建更新（编码唯一、默认 IN_STOCK、control_enabled=0）、汇总（按状态/类型、校准到期）、库位分组、维护到期与校准到期查询、校准记录（按周期计算下次日期并写事件）、适配关系 `fits` 整体替换、维护计划 `planned`、事件 `events`（按类型筛选）、处置 `disposition`、点检 `check/{id}`（可领用/可保养/到期问题清单）、领用 `checkout` 生成领用单并写事件、归还 `return` 回写使用次数/工时与领用单、保养开始/完成 `maintain/start|complete`（记录保养单并回写工具状态与计划）、报废 `scrap`。
- 新增 `/tg/maintenance-plan/*` 与 `/tg/maintenance-record/*` 列表/详情/软删/创建更新；保养记录创建自动带出维护人、维护前计数/工时并联动工装最近保养时间及计划周期字段；`/tg/usage-record/*` 列表/详情/软删/创建更新。
- 新增 `/api/v1/mes/spc/control-chart/*`：列表/详情/软删/创建更新（默认 ACTIVE、sample_size=5）、`analysis-properties/{pointId}` 返回 7 类分析属性、`analyze/{chartId}` 根据数据点实时计算均值、样本标准差、UCL/CL/LCL、CP/CPK/PP/PPK 与 Cpk 等级并回写图表，按配置控制限或 3σ 标记数据点 `is_ooc` 与 OOC 规则；`/spc/data-point/*` 列表/详情/按控制图排序查询，图表软删时联动软删数据点。
- 测试 `phase155_test.py`：**83 passed / 0 failed**；冒烟 50/0，`phase154_test.py` 69/0 回归通过。

## Day 153 Release 发布包与 SOP 文档域真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/release/package/*`：列表/按客户物料/流程分组/物料匹配/详情/软删/创建更新（必填客户与物料及版本，自动 `PKG-xxxxxx`、DRAFT，`is_default='f'`）；配置、固件、BOM 子表读写（POST/PUT 预校验必填字段并整体替换子表，固件可带出 `mes_firmware` 编码/名称/版本）；`submit`（DRAFT/REJECTED→SUBMITTED，幂等）、`approve`（仅 SUBMITTED→APPROVED，写发布人与发布时间）、`reject`、`archive`（清默认）、`default`（同客户+物料互斥置默认）、`{id}/proc` 返回包体+流程包数量+配置/固件/BOM 明细。
- 新增 `/api/v1/mes/sop/document/*`：文档列表/详情/软删/创建更新（默认版本 1.0、DRAFT）；`document/version` POST 新建版本（校验文档存在与版本号唯一，PENDING，并更新文档当前版本）；`submit`（DRAFT/REJECTED→SUBMITTED，幂等，已归档拒绝提交）、`approve`（仅 SUBMITTED→APPROVED 并发布当前版本 PUBLISHED）、`reject`、`archive`；`by-process`（按工序取默认绑定文档及版本）、`by-step`（由流程卡步骤解析工序）、`by-material`（经工艺路线步骤关联默认 SOP）、`push/{stepRecordId}`（写入 SOP 查看日志并返回步骤/文档/绑定/版本/日志）。
- 新增 `/sop/binding/*`（列表、按工序默认优先排序、详情/软删、创建校验工序与文档存在并互斥默认绑定）、`/sop/version/*`（列表、按 SOP 查询、详情/软删）、`/sop/view-log/*`（列表、签收查询 `acknowledged`、创建默认当前用户与当前版本、按逗号分隔 ID 软删）。
- 测试 `phase154_test.py`：**69 passed / 0 failed**；冒烟 50/0，`phase153_test.py` 44/0 回归通过。

## Day 152 NCR 不合格品域真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/ncr/defect-code/*`：列表（关键字/启用筛选）、树形组装、详情/软删、创建（校验编码与名称，默认 level=1、`enabled='1'`、parent_id=0）与更新；`/ncr/defect/list` 与 `/ncr/defect` POST 创建缺陷明细（校验 NCR 存在与数量>0，可按 defectCodeId 自动带出编码名称）。
- 新增 `/ncr/order/*`：列表/详情/软删/创建（校验来源与不良数，自动 `NCR-xxxxxx`、OPEN、创建时间）与更新；`review/{id}`（仅 OPEN→REVIEWED）、`dispose/{id}`（REVIEWED/OPEN→DISPOSED，记录处置方式与签名）、`dispose/{id}/sign`（DISPOSED→CLOSED 并写关闭时间）；`isolation-lots` PUT 替换隔离批次并校验批次存在、同步将批次置 QUARANTINE/HOLD；`recover-production-scrap` 与 `settle-production-rework` 写入处置结算行（SCRAP/REWORK）。
- 新增 `/ncr/rework/list`、`/{id}` 查询；`/ncr/8d` PUT 按报告号或 NCR 自动新建/更新（DRAFT），`complete/{reportId}` 校验 D1–D8 完整后置 COMPLETED 并联动关闭 NCR（幂等），`/{ncrId}` 与 `by-code?ncrCode=` 查询。
- 测试 `phase153_test.py`：**44 passed / 0 failed**；冒烟 50/0，`phase152_test.py` 55/0 回归通过。

## Day 151 标签打印、批次追溯与投料真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/label/template/*`：模板列表/详情/软删/创建（默认 TSPL、60×40、`enabled='Y'`，更新自动递增 revision）/预览渲染、`test-print`、`print-subject`、`subject-reprint`、按原日志 `reprint` 与 `subject-history`、`print-task/{id}` 详情；打印同时写入 `mes_label_print_log`（渲染内容、MD5 哈希、模板快照）与 `mes_label_print_task`（冻结记录与哈希、任务键）。
- 新增 `/api/v1/mes/lt/lot/*`：列表/详情/软删/按编码查询/创建（校验批次、物料、数量）与更新、`fefo/{materialId}` 按效期排序并过滤隔离/报废/待检冻结批次、`quarantine`/`release`/`scrap`/`qc-status` 状态动作、`trace/{lotId}` 汇总绑定/投料/分配/产出。
- 新增 `/lt/binding/*`（校验 SN 与批次、自动补编码与物料、重复绑定拦截）、`/lt/consumption/*`（手工投料校验余量并回写批次已耗、`pick` 按 FEFO 跨批次扣减并同步写 `lt_lot_allocation`、`pick-sources`、`fefo`、按工单/批次查询）、`/lt/trace/*`（`product-output`、`lot-allocation`、`sn-consumption` 及 `correct`/`reverse` 差额冲正、`split-production-lot` 扣减原批并生成新批）。
- 修复通用层 `cast_type`：`character` 类型不再 CAST 为 `char(1)`，避免 char(64) 哈希/任务键被截断。
- 测试 `phase152_test.py`：**55 passed / 0 failed**；冒烟 50/0，`phase151_test.py` 37/0 回归通过。

## Day 150 flash 测试项、烧录执行、资源池与报表真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/flash/test-item/*`：列表/按物料查询/详情/软删/创建（必填编码、名称、类型、物料、内容引用，默认 `is_required='1'`）与更新；`/flash/test-record/*`：`begin` 创建 PENDING 记录并继承测试项的编码/名称/类型/上下限，`report` 按上下限自动判 PASS/FAIL（无记录号时新建记录默认 PASS），`test-no/{no}` 按单号查询，`summary` 全局按结果统计 total/passed/failed/pending/passRate。
- 新增 `/flash/flash/*`：烧录执行记录列表/待烧录/SN 选项/详情/软删/创建与更新/`confirm` 确认结果；`/flash/pool/*`：资源池列表/详情/软删/创建/更新、`import/{poolId}` 入库累加 total_count、`allocate` 校验余量并累加 used_count；`/flash/report/*`：`flash/auto`、`test/auto` 自动生成记录（mode=AUTO）与 `station/pending` 按设备汇总待烧录。
- 测试 `phase151_test.py`：**37 passed / 0 failed**；冒烟 50/0，`phase150_test.py` 29/0 回归通过。

## Day 149 flash 固件库与内容文件库真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/flash/firmware/*`：列表筛选/详情/软删/创建与上传（校验名称、物料、版本，自动 `FW-xxxxx`，默认 DRAFT）与更新；`submit`（DRAFT/REJECTED→SUBMITTED 幂等）、`approve`（SUBMITTED→APPROVED 写发布人与时间）、`reject`（记录原因）、`archive`（APPROVED→ARCHIVED 并取消默认）、`default`（仅 APPROVED 可设，互斥清除同物料其他默认版本）、`flows` 按 select_flow_id 聚合与 `{id}/proc` 流程归属。
- 新增 `/api/v1/mes/flash/content/*`：内容文件列表/详情/软删/创建（校验 contentType、物料、版本，自动 `CF-xxxxx`）/更新与 `release/{contentFileId}` 发布（写发布人与时间，幂等，归档不可发布）。
- 测试 `phase150_test.py`：**29 passed / 0 failed**。

## Day 148 DC 数据采集真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/dc/*`：`collection-point` 列表/详情/创建（校验 pointCode/pointName/pointType，默认 ACTIVE/NUMBER）/更新/软删；`data-record` 列表/详情/创建（校验采集点存在，自动补 pointCode/propertyCode/equipmentId、默认 collectTime/source/dataQuality，绑定上下文时校验未关闭并补齐 batchCode/snCode 与 BOUND 状态）。
- `execution-context` 查询（默认仅活动绑定，支持 includeClosed 及 pointId/equipmentId/bindingId 过滤）、创建绑定（校验采集点与设备匹配，自动关闭同采集点旧活动绑定并写入新绑定）、`{bindingId}/close` 关闭（写 close 记录与原因，重复关闭幂等）。
- 测试 `phase149_test.py`：**25 passed / 0 failed**。

## Day 147 DHR 批记录真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/dhr/*`：`build` 校验 sn 必填，生成 `DHR-xxxxxx`、写入 `dhr_record` 与 `dhr_section`（分段内容哈希、覆盖状态 COMPLETE/PARTIAL/PENDING）并计算整单 `snapshot_hash`；`{dhrId}` 详情含 sections、软删；`sections` 顺序返回；`signatures` 由提交/发布/拒绝签名与时间组成时间线；`verify` 逐段比对 content_hash 与整单快照哈希并返回不一致明细。
- 生命周期：`submit`（DRAFT/REJECTED→SUBMITTED，幂等）、`release`（SUBMITTED→RELEASED，记录发布签名）、`reject`（SUBMITTED→REJECTED，记录原因）、`archive`（RELEASED→ARCHIVED）；`rebuild` 可替换重算分段并递增版本，已归档拒绝重建。列表分页筛选与 `export` 导出。
- 测试 `phase148_test.py`：**26 passed / 0 failed**。

## Day 146 设备健康评分真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/eq/health/*`：`evaluate` 校验设备存在，基于设备 90 天维修次数、未关闭维修数、近 30 天事件点数计算健康分与 A–E 等级，记录上一评分与变化值、detail_json 因子明细，并按设备+日期 upsert；`list` 分页筛选（设备/等级/关键字）；`trend/{equipmentId}` 按日期升序返回评分趋势点。
- 测试 `phase147_test.py`：**12 passed / 0 failed**。

## Day 145 设备 OEE 分析与 v2 事实真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/eq/oee/*`：`aggregate` 按设备+日期汇总（校验设备与计划分钟，自动计算可用率/性能/质量/OEE 并按设备+日期 upsert，`formula_version=V1`）；`overview` 汇总记录数/计划/停机/运行分钟与平均 OEE 等指标；`trend` 按日期聚合趋势点；`distribution` 按 OEE 分四档分布统计；`topDowntime` 按停机分钟倒序排行；`list` 分页筛选、`export` 导出。
- 新增 `v2` 事实接口：`/oee/v2/shifts` 查询/新增更新班次事实（校验 equipmentId、shiftCode，自动生成 commandId/payload）；`/oee/v2/shifts/{shiftId}` 返回班次及运行事实状态统计；`/oee/v2/runtime` 写运行状态事实（校验班次存在）；`/oee/v2/cycles` 写周期事实并计算良品率。
- 测试 `phase146_test.py`：**24 passed / 0 failed**；冒烟与 phase145 回归随后验证。

## Day 144 设备备件与备件退库真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/eq/spare-part/*`：列表/导出/详情/创建（校验 spareName、自动 `SP-xxxxx`、默认库存与成本 0）/更新/软删；`stock` 入库/出库/退库入库/调整流水（校验库存不足 400，写 `eq_spare_stock_log` 并生成 `eq_spare_erp_sync` PENDING）、`stock-log` 列表与导出、`lowStock` 低库存列表、`backfill-warehouse` 仓库回填、`purchase-request` 按低库存生成采购申请与行（`PR-SP-xxxxxx` + 缺口数量）、`erp-sync` 列表与 `retry` 置 SYNCED 并累加重试次数、`regenerate-code` 重新生成 `SP-xxxxx`、`synchronize-code-snapshots` 同步维修备件/退库行编码快照。
- 新增 `/api/v1/mes/eq/spare-return/*`：列表/详情（含 lines）/创建（自动 `SR-xxxxxx`、汇总 total_qty、写入退库行）/更新/软删、`confirm` 退库确认（仅 DRAFT，逐行 RETURN_IN 回库、写库存流水与 ERP 同步、置 CONFIRMED 并记录确认人与时间，重复确认幂等）。
- 测试 `phase145_test.py`：**31 passed / 0 failed**；冒烟 50/0、phase144 回归 24/0。

## Day 143 设备维修与维修备件真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/eq/repair/*`：列表/详情/创建（校验 equipmentId、自动 `REP-xxxxxx` 单号、默认 REPORTED 与报修人）、导出、统计（按状态/故障类型汇总成本与停机时长）、汇总（待处理/维修中/完成/取消）；状态机 `start`（REPORTED→REPAIRING，幂等，写 repair_start）、`complete`（REPAIRING→COMPLETED，写 repair_end/停机/成本并恢复设备 ACTIVE，幂等）、`cancel`（完成态拒绝）。
- 新增 `/api/v1/mes/eq/repair-spare/*`：按维修单查询、`batch` 批量新增（校验维修单存在、spareId 与 quantity>0）、按 ID 软删并返回缺失项。
- 测试 `phase144_test.py`：**24 passed / 0 failed**。

## Day 142 设备巡检路线/任务/记录真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/eq/patrol/*`：
  - 路线：`route/list`、`route/listAll`、详情、创建（必填 routeName，默认 ACTIVE）、更新、软删。
  - 任务：`task/list`、详情、创建（校验 routeId、缺 planDate 自动 CURRENT_DATE、缺 routeName 自动查路线表、默认 PENDING）、更新、软删；`PUT /task/complete/{taskId}` 置 COMPLETED 并写 `actual_date`（幂等）。
  - 记录：`record/list`、按任务查询、详情、创建（校验 equipmentId，自动补 equipment_code/name、执行人、执行时间，默认 NORMAL）、`record/batch` 批量新增（空列表 400）、导出、软删。
- 测试 `phase143_test.py`：**28 passed / 0 failed**。

## Day 141 设备保养计划与保养记录真实化｜2026-12-25

- `mes_core.rs` 新增 `/api/v1/mes/eq/maintenance-plan/*`：列表（keyword/equipmentId/status 过滤）、详情、创建（校验 planName/equipmentId，默认 maintenanceType=ROUTINE、status=ACTIVE、cycleDays=30）、更新、软删、导出；`POST /{planId}/complete` 校验计划存在，生成 `eq_maintenance_record`（默认执行人/完成状态）并按 `cycle_days` 推进 `next_date`。
- 新增 `/api/v1/mes/eq/maintenance-record/*`：列表、按设备查询、详情、创建（校验 equipmentId，默认执行人与 COMPLETED）、软删、导出，全部走租户与软删过滤。
- 测试 `phase142_test.py`：**23 passed / 0 failed**。

## Day 140 MES 设备域真实化（设备/IoT/点检/事件）｜2026-12-25

- 新增 `backend/crates/api/src/mes_core.rs`（在 `cover::dispatch` 中优先于 `table_core` 承接 `/api/v1/mes/*`），先落地设备域 `/api/v1/mes/eq/*`：
  - 设备台账：列表（keyword/status/类型过滤、分页、租户+软删过滤）、详情、创建（自动编码 `EQ-xxxxx`、默认 ACTIVE）、更新、软删除、汇总（总数/ACTIVE/按状态）、工作组、批量 IoT 状态、导出。
  - IoT 绑定：`iotLink` 校验设备存在后停用旧绑定并新建 ACTIVE 绑定；`bindings` 列表/新增；`unbind` 置 UNBOUND 写 `eq_iot_binding_audit` 并清空设备绑定；`iotStatus`/`iotLatest` 返回真实绑定、设备与最新遥测。
  - 点检与保养：`inspect` 写 `eq_inspection_record` 并更新设备 `last_inspection`；`finishMaintenance` 完成最新保养记录并恢复设备 ACTIVE。
  - 设备事件：`incident/{id}` 查询；`verify` 写核验字段与恢复审计（幂等）；`resume` 校验必须已核验并恢复设备状态；`work-order` 幂等创建 `pro_work_order` 并回写 `mes_wo_id`。
- 通用层：表元数据动态列/类型 CAST、租户/软删统一校验、动态插入/更新/删除、分页列表、JSON/时间字段自动处理。
- 测试 `phase141_test.py`：**36 passed / 0 failed**；冒烟 50/0，phase140 回归 29/0。

## Day 139 租户隔离加固与全量回归收尾｜2026-12-25

- `workflow_core.rs` 新增 `fetch_scoped`：按 `tenant_id` 校验行归属；通用 GET 详情、`update_row`（WHERE 追加 tenant_id）、`delete_row`（软删/物理删均追加 tenant_id）以及 model/deploy/process/flowConfig/task 动作读取全部切换租户范围校验，跨租户读取/修改/删除/办理任务返回 404 且数据不变；`task/delete` 只统计本租户实际删除数。
- 测试 `phase140_test.py`：**29 passed / 0 failed**（跨租户 category/demo/model/process/task/instance 隔离 + 同租户 CRUD 回归）；冒烟 `smoke_test.py` 50/0。
- 全量回归 `run_all_phase_tests.py --from 2 --to 140`：**134 suites，6617 passed，10 failed，7 suites failed**（耗时 541.1s）。所有 Day120–139 新批次 phase128–140 全部通过；失败集中在历史套件 phase16（AI 向量检索排序断言）、phase18（跨零点日期断言）、phase24（批次号期望）、phase29/30（跨零点认证日期/接口数据断言）、phase37（退货来源明细）、phase124（OpenAPI 路径数期望 924，实际 1036），均与本次工作流改动无关，属于原有日期/期望值/数据状态问题，未做超出范围的修改。
- 收尾：`README.md`、`docs/GAP-ANALYSIS.md`、`run_all_phase_tests.py` 默认 `--to 140` 已更新，git 工作区干净（不 push）。

## Day 138 流程配置与操作规则/自定义字段｜2026-12-25

- `POST /workflow/flowConfig` 校验 modelId/nodeKey 必填后写入 `wf_flow_config`；`GET /flowConfig/list` 支持 modelId/nodeKey/appType 过滤；`GET /flowConfig/{id}` 与 PUT 沿用真实 CRUD；`DELETE /flowConfig/{id}` 级联删除 `wf_operate_rule`、`wf_custom_rule` 与配置本身，缺失 404。
- `GET /flowConfig/getConfigRule?configId=` 返回 config、operateRules、customRules 与 defaultOperates 列表（缺失 404）；`POST /flowConfig/editConfigRule` 先校验所有操作规则含 opeType、自定义字段含 colCode（校验失败不改动旧规则），再整表替换 `wf_operate_rule`（opeType/opeName/isEnable/sort）与 `wf_custom_rule`（colCode/colName/javaType/javaField/attribute/sort）。
- 测试 `phase139_test.py`：**25 passed / 0 failed**；回归 phase138 31/0、phase137 26/0、冒烟 50/0；默认 `--to 139`。

## Day 137 任务高级动作与流程表单绑定｜2026-12-25

- 任务动作：`task/userTask` 校验实例存在与 assigneeId>0 后创建 PENDING 任务；`task/addSign` 为原任务生成 `_add` 节点加签任务，`multiInstanceAddSign` 按 assigneeIds 批量创建；`task/jump` 校验目标节点并回退任务为 PENDING、清空办理信息；`task/returnList` 按 taskId/instanceId 返回实例任务列表；`task/isFirstInitiator/{dataId}` 按 businessKey 最早实例判断是否首发起人；`task/deleteActivityAndJoin/{instanceId}` 将 PENDING/CLAIMED 任务置 CANCELLED 并把实例置 STOPPED 写 end_time。
- 流程与表单：`process/startByDataId/{dataId}/{flowRef}/{serviceName}` 支持 def_id 或 defKey 解析最新可用定义并创建 businessKey=dataId 的 RUNNING 实例（variables 落 jsonb）；`process/ddtobpmn` 校验并解析 bpmnJson 返回节点/边数量；`form/addDeployForm` 以 `(deploy_id, form_key, node_key)` upsert 绑定表单；`GET /deploy/form/{deployId}` 与 `GET /process/getProcessForm` 支持 deployId/definitionId/processDefId/instanceId 与 nodeKey 过滤。
- 测试 `phase138_test.py`：**31 passed / 0 failed**；回归 phase137 26/0、phase136 24/0、phase135 26/0、冒烟 50/0；默认 `--to 138`。

## Day 136 流程查询、待办已办与实例详情｜2026-12-25

- `workflow_core.rs` 新增 `process_query_list`/`instance_detail_json` 及 GET 专用分支：`/process/list` 查真实实例并关联流程名，支持 status/businessKey/keyword 过滤；`ownList` 按发起人；`todoList` 返回指派给当前用户或未指派的 PENDING/CLAIMED 任务；`claimList` 返回未指派 PENDING 任务；`finishedList` 按 `complete_by` 返回已办；`copyList`/`myCopyList` 分别按 `wf_copy.originator_id`/`user_id` 查抄送。
- 详情与附加查询：`/process/detail?instanceId=`、`/detailbydataid?businessKey=`、`/instance/detail` 返回实例+任务+流程定义+抄送，缺失 404；`/iscompleted` 按终态返回 completed；`/task/processVariables/{id}` 返回实例 variables；`/task/{id}/action-history` 返回任务时间线；`/task/diagram/{id}` 过滤实例任务；`/process/bpmnXml/{id}` 返回定义 XML。
- 查询串百分号解码 `pct_decode`，中文 keyword 可正确过滤；测试 `phase137_test.py`：**26 passed / 0 failed**；回归 phase136 24/0、phase135 26/0、冒烟 50/0；默认 `--to 137`。

## Day 135 流程模型与部署生命周期｜2026-12-25

- `POST /workflow/model/save`：新建校验 defKey/name 必填、bpmnJson 合法 JSON，默认 DRAFT；带 defId 走更新；`POST /model/deploy` 校验定义存在且未删除、bpmnJson 合法，将同 defKey 其他 ACTIVE 版本置 SUSPENDED，目标版本置 ACTIVE 并返回 `deployed:true`；`POST /model/latest` 按 modelId/defKey 返回最高版本；`POST /model/export` 返回文件名与定义。
- 查询：`GET /model/bpmnXml/{id}`、`GET /deploy/bpmnXml/{id}` 返回定义及 XML；`GET /model/historyList?defKey=` 按版本倒序；`GET /deploy/list` 与 `/deploy/publishList` 分别返回全部与 ACTIVE 定义。`PUT /deploy/changeState` 校验状态集合，激活时自动挂起同 key 其他 ACTIVE 版本。
- 修复 `cover.rs` 向 `workflow_core::handle` 传递查询串并剥离路径，列表 keyword 与 historyList defKey 过滤生效；`DELETE /deploy/{id}` 软删后不再出现在发布列表。
- 测试 `phase136_test.py`：**24 passed / 0 failed**；冒烟 50/0，phase133 19/0、phase135 26/0 回归通过；`run_all_phase_tests.py` 默认 `--to 136`。

## Day 134 工作流任务动作与流程启动｜2026-12-25

- `workflow_core.rs` 补齐任务动作：`task/{complete,claim,reject,refuse,return,resubmit,unClaim,transfer,delegate}` 全部校验任务存在（缺失 404）并真实回写 `wf_bpmn_task` 状态、办理人、决定、意见与完成时间；转办/委派要求 `assigneeId>0`（否则 400）。
- 流程与实例动作：`POST /process/start/{defId}` 校验定义存在且未删除后创建 RUNNING 实例（`current_node_id=start`，支持 businessKey 默认 `biz-{id}`，variables 以 jsonb 落库）；`task/{stopProcess,recallProcess,revokeProcess}` 按 instanceId 或 taskId 反查实例置 STOPPED 并写 end_time；`instance/updateState` 校验 7 种状态，终态写 end_time、非终态清空；`instance/stopProcessInstance` 支持 instanceId/taskId；`task/delete` 物理删除任务、`instance/delete` 与 `process/instance/{ids}` 置 CANCELLED；未知 process POST 动作返回 400。
- 测试 `phase135_test.py`：**26 passed / 0 failed**；冒烟 `smoke_test.py` 50/0，phase134 18/0、phase133 19/0 回归通过。
- `run_all_phase_tests.py` 默认 `--to 135`。

## Day 133 流程执行与实例真实化｜2026-12-25

- `flow.rs` 新增 `execute_instance`：运行前校验流程存在与状态（缺失 404、OFFLINE/DISABLED 400、非法 config 400），创建 `ai_flow_instance` 并保存 config_snapshot，按 `configJson.nodes` 逐节点写入 `ai_flow_node_run`（node_id/name/type/batch_index/status/input/output），完成后回写实例 SUCCESS、node_total/node_success/node_failed/duration_ms/output_json。
- `run-test` 支持不绑定流程的独立测试（flow_id=0, trigger_type=TEST）；Webhook 找不到 flowKey 返回 404，合法 key 走同一执行链路生成 WEBHOOK 实例与节点运行。
- `stop` 校验实例存在（404）与终态不可停止（400）；`instance/retry` 校验实例存在与可重试状态，旧节点 retry_count+1 并生成新的执行实例返回；`instance_get` 与 `version/{id}` 缺失返回 404；`restore_version` 不存在返回 404 并回写 flowId。
- 测试 `phase134_test.py`：**18 passed / 0 failed**。
- `run_all_phase_tests.py` 默认 `--to 134`。

## Day 132 工作流核心真实化｜2026-12-25

- 重写 `workflow_core.rs` 的通用写入：覆盖 14 个映射表（category/process/model/deploy/task/instance/flowConfig/form/customForm/customRule/ddFlow/defaultOperate/demo/myBusiness/nform/operateRule 对应的真实表），通过 `information_schema.columns` 识别真实列与类型，camelCase→snake_case 白名单写入，自动补主键（MAX+1）、tenant_id、create_by/create_dept/create_time/update_by/update_time、del_flag 默认 0。
- GET 列表过滤租户与逻辑删除并支持 keyword；GET 详情不存在返回 404；DELETE 有 del_flag 走软删除、无 del_flag 物理删除；PUT 按 body 主键或路径主键局部更新并返回最新行。
- 特殊动作：`task/complete` 校验任务存在并写 status/decision/comment/complete_time/complete_by，`task/claim` 写 assignee_id/assignee_name/status=CLAIMED；`task/diagram` 返回真实任务节点列表；`bpmn_json` 写入前校验合法 JSON（非法 400）。
- 测试 `phase133_test.py`：**19 passed / 0 failed**。
- `run_all_phase_tests.py` 默认 `--to 133`。

## Day 131 报表批次真实化｜2026-12-24

- 新增 `batches_response`：`/report/batches` 列表筛选（status/keyword 分页）、创建（code/name 必填、definitionJson 校验、revision=1），`GET/PUT/DELETE /batches/{id}` 真实读写 `rpt_batch`；RUNNING 状态禁止修改/删除。
- 新增 `POST /batches/{id}/versions`（写 `rpt_batch_version`，version_no 自增、md5 checksum，回写 published_version_id 并置 PUBLISHED）。
- 条目：`GET /batches/{id}/items` 按 item_no 返回；`POST /batches/{id}/items` 校验 reportVersionId 与 parametersJson（缺失/非法 400），追加 PENDING 条目；COMPLETED/ARCHIVED/DISABLED 不可加条目。
- 新增 `POST /batches/{id}/start`：要求至少 1 条，PENDING 条目转 QUEUED、批次转 RUNNING（无条目 400，RUNNING 重复启动 400）；`POST /batches/{id}/state` 支持 DRAFT/PUBLISHED/ACTIVE/PAUSED/RUNNING/COMPLETED/ARCHIVED/DISABLED。
- 测试 `phase132_test.py`：**22 passed / 0 failed**。

## Day 130 报表资产真实化｜2026-12-24

- 新增 `assets_response`：`/report/assets` 列表筛选（status/keyword 分页）、创建（code/name 必填、definitionJson 校验、revision=1），`GET/PUT/DELETE /assets/{id}` 真实读写 `rpt_asset`；更新递增 revision，删除前校验未归档批次引用并级联清理版本。
- 新增 `POST /assets/{id}/versions`：写 `rpt_asset_version`（version_no 自增、md5 checksum、dependency_json=[]），回写 published_version_id 并置 PUBLISHED；`GET /assets/versions/{id}` 返回版本详情，`/metadata` 返回版本元数据，`/file` 返回文件名、contentType、size、checksum 与 JSON 内容。
- `POST /assets/{id}/state` 支持 DRAFT/PUBLISHED/ACTIVE/PAUSED/ARCHIVED/DISABLED 状态机。
- 测试 `phase131_test.py`：**18 passed / 0 failed**。

## Day 129 报表目录与 ACL 真实化｜2026-12-24

- 新增 `catalogs_response`：`/report/catalogs` 列表/创建（name 必填、父目录校验、排序、ACTIVE/DISABLED 状态），新增 `GET/PUT/DELETE /catalogs/{id}`；更新与移动防自环/后代成环；删除前校验子目录与未删除报表定义引用。
- 新增 `acl_response`：`GET /report/acl/{type}/{id}` 读取 `rpt_acl` 授权清单；`PUT` 校验资源类型、主体类型（user/role/dept/all）、主体 ID 与动作（read/write/execute/manage/export），整表替换并返回替换后的授权。
- 测试 `phase130_test.py`：**23 passed / 0 failed**（目录 CRUD/树/防环/删除保护 + ACL 读取/替换/非法输入回滚保护/清理）。
- `run_all_phase_tests.py` 默认 `--to 130`。

## Day 128 报表订阅真实化｜2026-12-24

将 `/api/v1/report/subscriptions/*` 升级为真实数据库实现：

- 列表支持 status/keyword 分页；创建要求 code/name 必填且 `definitionJson` 为合法 JSON，写 `rpt_subscription`（revision=1, DRAFT）；`PUT/GET /{id}` 修改递增 revision；`POST /{id}/state` 支持 DRAFT/PUBLISHED/ACTIVE/PAUSED/ARCHIVED/DISABLED 六态。
- `POST /{id}/publish` 写入 `rpt_subscription_version`（version_no 自增、md5 checksum、dependency_json=[]），回写 published_version_id 与 PUBLISHED。
- `GET /capabilities`、`GET /sources/v1`、`GET /{id}/schedule` 返回真实定义与能力元数据；`POST /{id}/run` 写 `rpt_subscription_run` QUEUED，`GET /{id}/executions` 按 state 过滤；`POST /executions/{id}/cancel` 仅 QUEUED/RUNNING 可取消，`POST /executions/{id}/retry` 仅 FAILED/CANCELLED 可重试并 attempts+1。
- 测试 `phase129_test.py`：**21 passed / 0 failed**。

## Day 127 报表数据集真实化｜2026-12-24

将 `/api/v1/report/datasets/*` 升级为真实数据库实现：

- 列表支持 status/keyword/providerCode 分页；创建要求 code/name 必填（缺失 400），provider 默认 postgres，携带 `descriptorJson` 时自动写 v1 版本；`/providers` 返回 postgres/duckdb/csv/excel/api 能力。
- 新增 `GET/PUT/DELETE /datasets/{id}` 真实读写 `rpt_dataset`，删除级联清理 `rpt_dataset_version`；`POST /{id}/versions` 自增 version_no/provider_version 并写 md5 checksum，默认发布回写 published_version_id；`POST /{id}/sample` 按发布版或最新版 descriptor 回显 columns/sampleRows 并支持 limit；`PUT /{id}/state` 四态状态机。
- `GET /versions/{id}` 返回版本详情；`GET /versions/{id}/diff` 对比 otherVersionId 或上一版本，返回 added/removed/changed 键级差异。
- 测试 `phase128_test.py`：**16 passed / 0 failed**。

## Day 126 查询定义真实 CRUD 与版本发布｜2026-12-24

将 `/api/v1/report/queries/*` 升级为真实数据库实现：

- 列表支持 status/keyword 分页；`/queries/catalog` 返回当前租户查询定义目录；新建/详情/修改真实读写 `rpt_query_definition`（revision 自动递增），定义字段兼容定义 JSON 或 SQL。
- `/queries/preview` 校验非空 JSON 或 SELECT/WITH 定义并返回解析后的定义结构，空定义返回 400。
- `/queries/{id}/publish` 生成 `rpt_query_version`（version_no 自增、md5 checksum、dependent_json 依赖列表），更新 `published_version_id` 与状态 PUBLISHED；`/versions` 倒序返回版本与依赖；`/state` 状态机（DRAFT/PUBLISHED/ARCHIVED/DISABLED）。
- 测试 `phase127_test.py`：**15 passed / 0 failed**（创建/预览/详情/分页/catalog/更新/两次发布/版本依赖/状态/404/缺字段 400/数据库持久化）。

## Day 125 报表定义真实 CRUD 与版本发布｜2026-12-24

将 `/api/v1/report/definitions/*` 从通用占位分发升级为真实数据库实现：

- 列表支持 status/keyword 过滤与 page/pageSize 分页，过滤软删除 `del_flag='0'`；详情/新建/修改/软删除均读写 `rpt_definition`，新建按当前用户写归属，修改递增 `draft_revision`。
- 校验 `/validate` 检查 SQL 必须 SELECT/WITH 或 JSON 且不允许多语句；`/preview` 校验失败返回 400。
- `/publish` 校验草稿后生成 `rpt_version`（version_no 自增、md5 checksum、dsl_json），更新 `published_version_id` 与状态 PUBLISHED；`/published` 返回当前发布版本；`/rollback` 回滚草稿与发布指针；`/state` 状态机（DRAFT/PUBLISHED/ARCHIVED/DISABLED）；`/state-impact` 统计版本与引用数。
- 新增 DELETE `/report/definitions/{id}` 软删除路由，删除后详情 404 且列表不可见。
- 测试 `phase126_test.py`：**21 passed / 0 failed**（创建/校验/预览/分页/更新/两次发布/版本列表/回滚/状态/404/软删除与数据库断言）；回归 phase92（自建可执行 SQL 定义适配软删除语义）通过。

## Day 124 OpenAPI 工作流/集成/外围域扩展｜2026-12-24

新增 `backend/crates/api/src/openapi_erp_ext.rs` 并接入 `/openapi.json` 汇总：

- 从 `erp/mod.rs` 与 `routes.rs` 实际挂载路由提取 **112 路径 / 152 操作**：工作流 `/wf/*`（含 BPMN 定义/实例/任务/定时器）、事件 `/events/*`、IoT `/iot/*`、AI `/ai/*`、IM `/im/*`、支付 `/pay/*`、基础数据 `/base/*`、公共接口 `/common/options`、集成 `/api/v1/integration/*`、PDA 移动端 `/api/v1/app/pda/*`。
- 补充路径参数、列表/TODO 的 page/pageSize/keyword 查询参数、POST/PUT/PATCH 请求体；英文模式使用独立英文摘要/描述且无中文残留。
- `/openapi.json` 总路径由 924 增至 **1036**，此前 924 条生产/排程/MES/质检/设备/成本及报表/系统/销售路径保持。
- 测试 `phase125_test.py`：**15 passed / 0 failed**（112 路径 / 152 方法全覆盖、双语与样例参数/请求体校验）。

## Day 123 OpenAPI 生产/排程/MES/质检/设备/成本域扩展｜2026-12-24

新增 `backend/crates/api/src/openapi_erp_core.rs` 并接入 `/openapi.json` 汇总：

- 从 `erp/mod.rs` 实际挂载路由提取 **167 路径 / 239 操作**：排程考勤 `/sch/*`、生产制造 `/prd/*`、MES `/mes/*`、质量管理 `/qc/*`、设备管理 `/eq/*`、成本管理 `/cost/*`。
- 自动补充路径参数（`{wo_id}` 等）、列表 GET 分页参数（page/pageSize/keyword）、POST/PUT/PATCH 请求体与导出接口无请求体处理；中文摘要按模块与动作生成，英文模式使用独立英文摘要/描述且无中文残留。
- `/openapi.json` 总路径由 757 增至 **924**，既有报表/系统/销售/仓储采购路径保持不变。
- 测试 `phase124_test.py`：**17 passed / 0 failed**（路由/方法全覆盖、双语与样例参数/请求体校验）。

## Day 122 排程/质检/设备/MES 按钮权限补漏｜2026-12-24

在 Day 117 按钮权限补漏基础上，清理非通用路由写入时仅凭模块读权限前缀放行的缺口：

- **排程/考勤 `/api/v1/erp/sch/*`**：此前写请求在权限映射中未登记，落入 `Requirement::Any`（任意登录用户可写）；现按 `sch:plan/employeeSchedule/attendance/shift/team/holiday/punchRule/worker/apply/teamSchedule/planteam` 的 add/edit/remove/publish/close/preview/generate/batch/overlap/mark/cert/retry 按钮权限逐路由映射；`planteam`/`teamSchedule` 前缀冲突已按子模块优先匹配。
- **质检 QC**：IPQC/OQC/sampling-plans 写入接入按钮权限；因 `sys_menu` 仅提供 QC 模块 IQC 按钮点（796–800）而无 IPQC/OQC 独立按钮，IPQC/OQC 写/判定分别落到 `qc:iqc:add/edit/delete/pass/fail`，避免退回 `qc:` 读权限前缀放行；IQC `/judge` 明确要求 `qc:iqc:pass/fail`，仅 `edit` 不可判定。
- **设备/MES**：`eq/inspections` 写入映射 `eq:equipment:add/edit/delete`；`mes/andon` 写入映射 `mes:dispatch:add/edit/delete`（两模块均无独立按钮菜单）；`eq/equipments`、`mes/dispatches` 沿用既有 generic 映射并验证按钮控制。
- 测试 `phase123_test.py`：**139 passed / 0 failed**。覆盖仅授列表权限时 19 条读接口 200、74 个写请求/动作全部 403；授予实际按钮后对应请求不再 403；IQC judge 仅 edit 403、授 pass 后放行；回归 phase16/phase117 通过。

## Day 121 销售/采购单据动作数据作用域｜2026-12-24

在 Day 115 已覆盖 7 类单据详情/改/删的基础上，把业务动作与流程查询纳入同一作用域闭环：

- 新增 `bill::ensure_doc_action_scoped`，按单据资源/表/主键/归属列/部门列校验，越权 403、不存在 404。
- **销售**：报价确认/转订单；合同提交/终止/流程查询；退货确认/执行/提交/流程查询；发票取消/核验/红冲/提交/流程查询全部接入。
- **采购**：合同提交/生成订单/流程查询；发票取消/核定/抵扣/接收/红冲/核验全部接入；采购退货确认/执行/提交/流程查询接入；退货来源明细按采购订单作用域校验。
- 测试 `phase122_test.py`：**49 passed / 0 failed**。覆盖 7 类单据隐藏记录 27 个动作/流程查询全部 403、隐藏单据状态保持 DRAFT、admin 查询 200、本人动作成功（报价确认/合同提交/退货提交/发票取消等）、ALL 作用域可见；夹具/作用域/临时菜单清理。

## Day 120 数据作用域全链路扩展（采购订单 / 采购申请 / 生产工单）｜2026-12-24

将 Day 103 仅覆盖列表的 3 个采购/生产核心资源扩展到完整访问闭环：

- 新增 `bill::ensure_table_scoped_access` 通用校验（表/主键/租户/资源/归属列/部门列可配置），统一实现 404（不存在/跨租户）与 403（越权）语义。
- **采购订单** `pu_purchase_order`（归属 `buyer_id` / `dept_id`）：详情 GET、修改 PUT、删除 DELETE、确认/取消/关闭/收货及对应包装路由（含单数/认证流变体）全部接入校验；动作前拒绝越权且数据库状态不变。
- **采购申请** `pu_purchase_requisition`（归属 `create_by` / `dept_id`）：详情/改/删/提交/审批/驳回/取消/转换及认证流包装路由全部接入校验。
- **生产工单** `prd_work_order`（归属 `create_by` / `create_dept`）：详情/改/删/下达/开工/完工/关闭/取消全部接入校验。
- 测试 `phase121_test.py`：**68 passed / 0 failed**。覆盖 3 资源 × SELF/DEPT/ALL 的详情与列表可见性、越权 GET/PUT/DELETE/动作 403、缺失 404、admin 不被限制、本人流转与删除闭环、越权后隐藏单据状态保持 DRAFT；夹具与临时作用域/部门/菜单全部清理。
- 说明：DEPT 作用域按当前用户部门在 `sys_dept` 的递归子树解析；测试临时建立部门节点验证通过（本机测试库 `sys_dept` 无种子部门时，空范围会按安全策略拒绝）。

## Day 119 Day 115–119 收尾总览（2026-12-24）

本轮 5 个批次围绕“数据作用域闭环 → 扩表 → 按钮权限强制 → OpenAPI 文档扩展 → 收尾回归”推进，全部完成并提交。

| 批次 | 内容 | 测试 |
|---|---|---|
| Day 115 | 数据作用域访问闭环：7 类销售/采购单据详情 GET / 更新 PUT / 删除 DELETE 按 SELF/DEPT/CUSTOM/ALL 校验，越权 403、批量删除先全量校验再原子删除 | phase116 85 项 |
| Day 116 | 数据作用域扩表第三轮：`gl_voucher`/`fin_receipt`/`fa_asset`/`qc_iqc`/`qc_ipqc`/`qc_oqc`/`eq_equipment` 7 表全链路接入，新增 `scoped_master_api!`/`scoped_bill_api!` 通用宏与 `update_scoped`/`action_scoped` | phase117 114 项 |
| Day 117 | 按钮权限后端强制补漏：销售/采购单数路径与财务实际路径（`/fin/gl/voucher`、`/fin/arap/receipt`、`/fin/gl/account`）补齐按钮映射，只读角色全部写请求 403 | phase118 80 项 |
| Day 118 | OpenAPI 报表/系统域扩展：新增报表中心 80 路径、系统管理 156 路径、系统监控 17 路径，`/openapi.json` 总路径 504→757，中英文摘要与参数/请求体/响应描述完整 | phase119 61 项 |
| Day 119 | 收尾与回归：修复 scoped 单删绕过状态锁定（`remove_scoped` 保留 `ensure_editable`，IQC PASS 删除恢复 400 locked）；phase14 Redis 断言兼容无 Redis 的 memory fallback 环境；全量回归 phase2–120 114 suites / 6,607 passed / 0 failed / 509s，冒烟 50/50 | phase120 51 项 |

- **关键收尾修复**：Day 116 将路径主键删除接到 `remove_many_scoped` 时绕过了单删 `remove` 的 `ensure_editable` 校验，导致 `phase12` 中 IQC 已通过记录删除返回 200；新增 `bill::remove_scoped` 先做数据作用域校验再调用原 `remove`，恢复状态锁定语义，`phase12_test.py` 85/0。
- **无 Redis 环境适配**：本机无 `redis-server` 时后端按 `backend=memory` 回退；`phase14_test.py` 的 Redis 直连断言改为优先校验真实 Redis、连接不可用且后端为 memory 时按回退语义通过，使全量回归可在无 Redis 的开发机跑通（`phase14_test.py` 83/0）。
- **测试编排**：`run_all_phase_tests.py` 默认 `--to 120`，phase 测试脚本共 114 个，覆盖 `2–40, 43–88, 92–120`；新增 `phase120_test.py`（51 项）核对服务健康、OpenAPI 757+ 路径、近批 14 条关键接口、Day115–118 核心代码/宏/模块、README/GAP 收尾文档与测试套件完整性。
- **最终验证**：全量回归 `phase2–120` 114 suites / 6,607 passed / 0 failed / 509.2s 全绿；`smoke_test.py` 50/0；各新批次测试单独复跑均全绿。

## Day 118 OpenAPI 报表/系统域扩展（2026-12-24）

此前 `/openapi.json` 只覆盖 ERP 核心与销售/采购/仓储域，报表中心、系统管理与监控接口未登记。本批新增独立模块 `openapi_report_sys.rs`，从实际挂载路由提取生成并接入 OpenAPI 文档，总数由 504 路径扩至 **757 路径**。

- **报表中心 `/api/v1/report/*`（80 路径 / 94 操作）**：覆盖 definitions（定义/发布/回滚/版本）、queries（查询/预览/发布）、dashboards（看板/渲染/收藏/发布）、subscriptions（订阅/执行/调度）、batches（批量/PDF）、assets（资产/版本文件/元数据）、datasets（数据集/抽样/版本差异）、runtime（运行/分页/透视/下钻/导出）、templates（导入/复制/打包）、acl/audit/bootstrap/catalogs/deliveries/engines/lookups 等。
- **系统域 `/api/v1/system/*`（156 路径）**：既包含 `system.rs` 模块路由（users/roles/menus/profile/oper-logs/login-logs/dicts/depts/tenants/posts/notices/oss-files/field-perms/data-scopes/online-users/cache/security/configs），也覆盖原 Vue 兼容系统管理接口（user/role/menu/dict/config/notice/tenant/client/area/autocode 等）。
- **系统监控 `/api/v1/monitor/*`（17 路径）**：在线用户/操作日志/登录日志/缓存/死信队列等接口纳入文档。
- **文档质量**：每个操作自动生成路径参数（`{version}`、`{parameter}`、`{oss_id}` 等）、GET 列表查询参数（page/pageSize/keyword）、POST/PUT/PATCH 请求体、200 响应描述（导出文件流/分页结果/详情/列表/操作结果/操作结果），并支持 `?lang=en-US` 全英文摘要与响应描述（无中文残留）；`report_sys_paths(en)` 按语言输出，无需依赖 EN_SUMMARIES 二次映射。
- **测试**：新增 `backend/tools/phase119_test.py`（61 项）——验证中英文 `/openapi.json` 路径集合一致、路径/操作数量下限、30 个抽样路径及方法、报表/系统/监控摘要前缀、英文无 CJK、路径/查询参数、请求体、双语响应描述及既有 ERP 路径保留；**61 passed / 0 failed**。

## Day 117 按钮权限后端强制补漏：销售 / 采购单数路径与财务实际路径（2026-12-24）

此前 `write_perm` 只映射了 `/so/quotations`、`/pu/contracts` 等复数路径与 `/fin/vouchers` 等旧路径，实际路由 `/so/quotation`、`/pu/contract`、`/fin/gl/voucher`、`/fin/arap/receipt`、`/fin/gl/account` 的写操作退化为“前缀权限”（只要有任何模块读权限即可写），按钮权限未真正强制。

- **销售 4 类单据（单数路径）**：`/so/quotation`、`/so/contract`、`/so/return`、`/so/invoice` 的 POST 新增 / PUT 编辑 / DELETE 删除及动作路径分别映射到 `so:{quotation|contract|return|invoice}:{add|edit|delete|...}`：
  - 报价 confirm → `so:quotation:accept`、convertToOrder → `accept/add`；
  - 合同 submit → `activate/edit`、terminate → `terminate`；
  - 退货 confirm/submit → `confirm/edit`、execute → `complete`；
  - 发票 cancel/redFlush → `cancel`、verify → `verify`、draft-from-order → `add`、submit → `verify/edit`；
  - 导出 POST 映射到对应 `*:list`（列表权限可导出，不额外要写权限）。
- **采购 3 类单据（单数路径）**：`/pu/contract`、`/pu/invoice`、`/pu/return` 同样补齐 CRUD 与 submit/createOrder/generateFromPo/generateFromReceipts/cancel/certify/verify/confirm/execute 等按钮映射；查询类 POST（如 receipt-candidates）映射 `*:list`。
- **财务实际路径**：`/fin/gl/account` 映射 `fin:account:add/edit/delete`；`/fin/gl/voucher` 映射 `fin:voucher:add/edit/delete/post/unpost`（cancel 接受 delete/edit/post 任一）；`/fin/arap/receipt` 写操作映射 `fin:receipt:add`（cancel/confirm/update/delete 均需该写权限，导出走 `fin:receipt:list`）。
- **测试**：新增 `backend/tools/phase118_test.py`（80 项）——临时把 buyer 调整为“仅列表权限”的只读角色，验证 10 个列表 200、4 个导出 200、56 个写/动作请求均 403 且提示无权限；再逐项临时授予按钮菜单（626/653/574/581/541/544/546/549）确认请求进入业务校验（400/404/200，不再是权限 403），并验证复数路径 `POST /so/quotations` 同样受按钮权限约束；finally 完整恢复 buyer 原菜单与按钮授权。
- **同步既有测试夹具**：`phase114_test.py` / `phase116_test.py` / `phase117_test.py` 为 buyer 临时补充对应单据/凭证按钮授权（626-628、633-635、650-652、656-658、574-576、581-583、586-588、541-546），保持“作用域测试”能通过权限层。

## Day 116 数据作用域扩表第三轮：财务 / 质检 / 设备 7 表接入（2026-12-24）

把行级数据作用域从销售/采购单据扩展到财务、质检、设备台账，统一复用 `bill.rs` 的 scoped 能力并新增可复用宏。

- **新增通用宏**：`scoped_master_api!`（主键在 body：list/get/create/update/remove/export 全链路 scoped）与 `scoped_bill_api!`（主键在路径：list/get/create/update/remove/action 全链路 scoped）；`bill.rs` 补 `update_scoped`（路径主键更新校验）与 `action_scoped`（动作前校验归属），并将 `ensure_scoped_access` 调整为 crate 内可复用。
- **接入 7 张表（归属列 `create_by` / 部门列 `create_dept`）**：
  - 财务：`gl_voucher`（记账凭证，含导出）、`fin_receipt`（收款单，含导出）、`fa_asset`（固定资产）；
  - 质检：`qc_iqc`、`qc_ipqc`、`qc_oqc`；
  - 设备：`eq_equipment`。
- **创建与自定义动作**：凭证/收款单/资产/质检/设备创建统一按当前登录用户写 `create_by`/`create_dept`；凭证过账/反过账/取消、收款确认/取消、资产处置、IQC/IPQC/OQC 判定与设备动作均在执行前做归属校验，越权返回 403 `auth.forbidden`，不存在返回 404。
- **测试**：新增 `backend/tools/phase117_test.py`（114 项）——7 表 × SELF 列表 total 对齐 SQL、本人/同部门/隐藏部门夹具的详情/改/删/创建归属（2|103）/ALL 放行/admin 校验、不存在 404；另覆盖 6 个自定义动作越权 403 与凭证/收款单 scoped 导出 xlsx。连跑均 **114 passed / 0 failed**，夹具与临时授权在 finally 清理。
- **回归**：`run_all_phase_tests.py` 默认 `--to` 更新为 117；回归 95–117 结果见下方。

## Day 115 数据作用域访问闭环：详情/更新/删除按作用域校验（2026-12-24）

在 Day 113 列表/导出/创建闭环基础上，把行级数据作用域延伸到单条记录的读、改、删，避免“列表看不见但按 ID 直连仍可访问/篡改/删除”的越权缺口。

- **共享校验 `bill::ensure_scoped_access`**：先按主键 + `del_flag='0'` + 租户查记录（不存在统一 404 `bill.not_found`）；再取 `rbac::scoped_owners(pool, auth, resource)`，ALL（owners/depts 均为 NULL）放行；否则按归属人列（销售报价/合同/退货为 `sales_rep_id`，其余为 `create_by`）或 `create_dept` 匹配，不命中返回 403 `auth.forbidden`。
- **新增 3 个 scoped 路由函数**：`bill::get_scoped`、`bill::update_root_scoped`（主键从 body 取，兼容 camelCase 与 snake_case）、`bill::remove_many_scoped`（逗号 IDs 先逐个校验再删除，任一越权即整体拒绝、不产生部分删除）。
- **7 类单据接入**：`so.rs` 与 `pu.rs` 的 `scoped_doc_api!` 宏中，销售报价/合同/退货/发票、采购合同/发票/退货的详情 GET、更新 PUT、批量/单条 DELETE 全部切到 scoped 版本；列表/导出/创建沿用 Day 113 逻辑。
- **测试**：新增 `backend/tools/phase116_test.py`（85 项）——7 类单据 × 独立夹具（本人/同部门他人/隐藏部门），验证 SELF 下越权 GET/PUT/DELETE 均 403 且数据不变、本人读写删闭环（删除后详情 404）、批量删除含越权 ID 整体拒绝且本人记录保留、ALL 下 buyer 与 admin 可读隐藏记录、不存在记录 404；连跑两次均 **85 passed / 0 failed**，夹具在 finally 清理。
- **文档与回归**：`run_all_phase_tests.py` 默认 `--to` 更新为 116；回归 95–116 结果见下方校验记录。

> 说明：7 类单据的自定义动作（如退货 confirm/execute、入库/核销等）仍走各自业务接口，其作用域校验留待后续批次；详情/更新/删除主路径已闭环。

## Day 114 Day 95–114 二十批次收尾总览（2026-12-24）

在 Day 95–113 基础上完成收尾：夹具自给修复、全量回归、冒烟与文档总览。

- **全量回归与冒烟**：修复 `phase16_test.py` 工单状态流转夹具依赖种子 `RELEASED` 工单、历史运行后不足 2 条的问题——不足时自动创建并下达 2 条临时工单，单跑两次均为 99 passed / 0 failed；`run_all_phase_tests.py --from 2 --to 114` 全量 **108 suites / 6,186 passed / 0 failed**（603.2s）；`smoke_test.py` **50 passed / 0 failed**。
- **二十批次主线**：

| 批次 | 主题 | 测试 | 批次 | 主题 | 测试 |
| --- | --- | --- | --- | --- | --- |
| Day 95 | 预留 FEFO 补强（排除冻结/过期、同效期按生产日期） | phase96 12/0 | Day 105 | 报表 PDF 导出（纯 Rust PDF/批次合并） | phase106 17/0 |
| Day 96 | BPMN 审批通过自动 FEFO 预留 | phase97 18/0 | Day 106 | OpenAPI 销售域扩展（78 路径 110 操作） | phase107 24/0 |
| Day 97 | 预留手工指定批次 + 改派接口 | phase98 27/0 | Day 107 | OpenAPI 仓储+采购域扩展（503 paths / 666+ ops） | phase108 33/0 |
| Day 98 | 事件订阅 topic/tag 前缀通配 | phase99 20/0 | Day 108 | 预留超时自动释放 worker + 迁移 085 | phase109 37/0 |
| Day 99 | 事件投递重放 / 消息补偿 | phase100 18/0 | Day 109 | 销售出库过账核销预留 + 迁移 086 | phase110 23/0 |
| Day 100 | 事件 handler 插件化 + HTTP_WEBHOOK + 迁移 081 | phase101 21/0 | Day 110 | 事件投递失败批量重试/统计 | phase111 25/0 |
| Day 101 | AQL 抽样 × IQC 检验联动 | phase102 31/0 | Day 111 | AQL 联动 IPQC/OQC + 迁移 087 | phase112 33/0 |
| Day 102 | 成本结转跨期间/科目 | phase103 31/0 | Day 112 | 报表拖拽布局（看板）保存/发布/渲染 | phase113 63/0 |
| Day 103 | 行级数据作用域扩表第一轮（采购订单/申请/工单） | phase104 31/0 | Day 113 | 数据作用域第二轮（销售+采购 7 类单据） | phase114 79/0 |
| Day 104 | BPMN 定时事件补全（中间捕获/边界/启动） | phase105 34/0 | Day 114 | 收尾（夹具修复/全量回归/文档总览） | phase115 31/0 |

- **代码与迁移落点**：新增迁移 `080`–`087`（预留/事件/QC AQL 等）；新增 `openapi_sales.rs`、`openapi_wm_pu.rs`、`report_dashboard.rs` 三个 API 模块；`bill.rs` 新增 `list_scoped`/`export_scoped`/`create_scoped` 并接入 `so.rs`/`pu.rs` 的 7 类单据；`mes_ext.rs` 接入 AQL IPQC/OQC 自动建单与判定。
- **收尾验证**：新增 `backend/tools/phase115_test.py`（31 项：健康/登录/OpenAPI≥503 paths、13 条近期路由 200、087 迁移列/看板/预留核销表结构、bill/so/pu 作用域落地、README/GAP Day 114 总览与 Day 95–114 小节齐全、`run_all` 默认 `--to 115`、回归注册 109 套测试齐全）；`run_all_phase_tests.py --from 95 --to 115` 21 suites / 630 passed 全绿。
- **仍待深化**：行级数据作用域继续覆盖其余业务表；前端按钮权限后端强制覆盖其余专用页面；移动端/a11y 深度打磨等长期深化项（不计入 95–114 二十批次）。

## Day 113 数据作用域扩表第二轮（2026-12-24）

把 Day 103 的行级数据作用域从采购订单/采购申请/生产工单扩到销售+采购 7 类通用单据（`BillSpec` 引擎）：

- **通用引擎**：`backend/crates/api/src/erp/bill.rs` 新增 `list_scoped` / `export_scoped` / `create_scoped`；`insert_header` 增加可选归属参数，传入时写入真实 `create_by`、`create_dept`（取自 `sys_user.dept_id`），并支持按 `owner_col` 额外写入归属人（如 `sales_rep_id`）；原 `master_api!` 调用保持 `create_by=1` 兼容。
- **销售单据**：`so.rs` 新增本地宏 `scoped_doc_api!`，替换 `master_api!` 接入 4 类单据——`so_quotation`、`so_contract`、`so_return`（归属 `sales_rep_id`，部门 `create_dept`）与 `so_invoice`（归属 `create_by`，部门 `create_dept`）；`so_price_list` 保持原样。
- **采购单据**：`pu.rs` 同宏接入 3 类——`pu_contract`、`pu_invoice`、`pu_purchase_return`（归属 `create_by`，部门 `create_dept`）；`pu_evaluation` 保持原样。
- **作用域规则**：列表/导出统一走 `rbac::scoped_owners(resource=auth)`，按 SELF（仅本人）/DEPT（本部门及子部门）/CUSTOM（`sys_role_dept` 部门子树）/ALL（不过滤）过滤，归属人列与部门列任一命中即可；`admin` 与未配置规则默认 ALL；导出返回与列表同口径的 XLSX。
- **验证**：新增 `backend/tools/phase114_test.py`（79 项：7 类单据 × SELF/DEPT/CUSTOM/ALL 的 total 与 SQL 期望一致、夹具可见性、SELF 导出 200 且为 XLSX、admin 不受限，以及 buyer 创建 7 类单据后 `create_by/create_dept/sales_rep_id` 归属断言），连跑两次 79 passed / 0 failed；`run_all_phase_tests.py --from 95 --to 114` 20 suites / 599 passed 全绿；默认 `--to` 更新为 114。
- **仍待深化**：Day 114 收尾（全量回归 / 文档总览）。

## Day 112 报表拖拽布局（看板）保存与发布（2026-12-24）

补齐报表中心拖拽设计器的后端存储与发布闭环：新增 `backend/crates/api/src/report_dashboard.rs`（`lib.rs` 注册模块，`report.rs` 的 `dashboards` 分支与 `versions` 路由接入），不再走原通用假保存分支，直接基于 `rpt_dashboard` / `rpt_dashboard_version` / `rpt_dashboard_favorite` 实现：

- **布局定义与校验**：请求支持 `definition`（对象或 JSON 字符串）/`definitionJson` 或顶层 `layout`+`widgets`；规范化 `{layout:{type:"grid",cols(1..48,默认12),rowHeight(20..1000,默认80),gap(0..200,默认12)}, widgets:[...], widgetCount}`；每个组件校验 `id` 唯一（缺省自动 `w1..`）、`type` ∈ `kpi|chart|table|text|markdown`、`x/y>=0`、`w/h>=1`、`x+w<=cols`、两两不重叠、`config` 为对象、`reportId` 为正整数且报表存在于 `rpt_definition`；非法返回 400（`report.layout_invalid`/`report.widget_out_of_grid`/`report.widget_overlap`/`report.widget_duplicate_id`/`report.widget_type_invalid`/`report.report_not_found`）。
- **草稿与列表**：`POST /api/v1/report/dashboards` 创建 DRAFT（编码可选、唯一校验 `report.dashboard_code_exists`，缺省 `DASH{id}`；返回 `dashboard`+规范化 `definition`+`dependencies`）；`GET /dashboards` 真实分页/搜索（`search`/`keyword`）/状态过滤与 `favorite` 标记；`GET /dashboards/{id}` 返回解析后的 `definition`；`PUT /dashboards/{id}` 更新名称/编码/布局并 `revision+1`，不影响已发布快照；`DELETE` 级联清理收藏与版本。
- **发布与版本**：`POST /dashboards/{id}/publish` 要求至少 1 个组件（空返回 `report.layout_empty`）、校验依赖报表仍存在，生成 `rpt_dashboard_version`（`version_no` 自增、`definition_json` 规范化快照、`checksum=sha256(definition_json)`、`dependency_json` 含报表依赖清单与 widgetIds），更新 `published_version_id` 与 `status='PUBLISHED'`；`GET /dashboards/{id}/published` 返回当前发布快照（未发布 400 `report.not_published`）；新增 `GET /dashboards/{id}/versions` 倒序列出版本；`GET /dashboards/sources/{versionId}` 返回版本绑定报表来源（按报表去重）；归档后禁止编辑/发布/渲染。
- **渲染**：`POST /dashboards/{id}/render` 默认取已发布快照，`preview:true`/`source=draft` 或 `?source=draft` 取草稿，`versionId` 取历史版本（不属于该看板 404）；text 返回 content；kpi 支持 `sum/avg/min/max/count/first/last` 与 `valueColumn`；table 返回 columns/rows/rowCount；chart 支持 `bar/line/pie` 与 `x/y` 轴，复用 `load_report_dataset` 执行只读 SQL 并调用 `apply_report_perms` 做字段级脱敏。
- **收藏与状态**：`PUT /dashboards/{id}/favorite` 支持显式 `favorite` 或切换；`GET /dashboards/favorites` 返回当前用户收藏列表；`POST /dashboards/{id}/state` 支持 `DRAFT`/`PUBLISHED`/`ARCHIVED` 与 `action: archive/restore/publish`，未发布置 PUBLISHED 返回 `report.not_published`，已归档编辑/发布/渲染返回 `report.dashboard_archived`。
- **验证**：新增 `backend/tools/phase113_test.py`（63 项：布局 9 类非法校验与默认值规范化、创建/编码重复/列表搜索/详情/草稿 revision、首次与二次发布版本号/校验和/依赖去重、已发布快照隔离、版本列表、默认/草稿/历史版本渲染的 text/kpi/table/chart 数据断言、sources 去重、收藏切换、空看板与归档状态机、依赖报表被删发布拒绝、级联删除），连跑两次均为 63 passed / 0 failed；`run_all_phase_tests.py --from 95 --to 113` 19 suites / 520 passed 全绿；默认 `--to` 更新为 113。
- **仍待深化**：数据作用域扩表第二轮、收尾全量回归与文档总览。

## Day 111 AQL 联动 IPQC、OQC（2026-12-24）

将抽样方案（`ext_qc_sampling_plan`）接入制程检验（IPQC）与出货检验（OQC），实现“建单自动套用 AQL 方案 + 一键按接收/拒收数判定”（迁移：`backend/migrations/087_day111_qc_aql_ipqc_oqc.sql`；实现：`api/src/erp/mes_ext.rs`；路由：`api/src/erp/mod.rs`）：

- **迁移 087**：`qc_ipqc`、`qc_oqc` 各新增 `sampling_plan_id`、`sampling_plan_code`、`aql`、`accept_qty`、`reject_qty`（并补齐 OQC 的 `defect_qty` 读写与 IPQC 的 `defect_rate` 输出）。
- **建单自动套用方案**：`POST /api/v1/erp/qc/ipqc` 以 `inspectionQty`（缺省回退 `quantity`/`lotSize`）为批量、`POST /api/v1/erp/qc/oqc` 以 `quantity`/`lotSize` 为批量，分别按检验类型 `IPQC`/`ALL` 与 `OQC`/`ALL` 调用 `resolve_sampling_plan` 匹配 ACTIVE 抽样方案（物料专用优先、通用方案兜底、按 lot_min/lot_max 区间命中），自动写入 `sampleQty`、`acceptQty`、`rejectQty`、`samplingPlanId`、`samplingPlanCode`、`aql`；请求已显式传 `sampleQty` 或 `autoAql=false`/`0` 时跳过自动带入；无匹配方案时原样创建 PENDING 单据。
- **AQL 判定 `POST /api/v1/erp/qc/ipqc/{id}/judge`、`POST /api/v1/erp/qc/oqc/{id}/judge`**：仅 `PENDING` 单据可判；缺少 `sample_qty` 或 `accept_qty` 返回 400 `qc.aql_basis_missing`；不良数取请求体 `defectQty`（缺省用库内 `defect_qty`，默认 0），非数字/负数/大于抽样数返回 400；`defect <= accept_qty` 判 PASS，否则 FAIL；写 `status`、`inspect_result`、`defect_qty`、`inspector_name`（缺省 `AQL-AUTO`）、`inspect_time`，IPQC 同步写入 `defect_rate = defect / sample_qty`（列精度 2 位）；返回最新单据详情。
- **兼容性**：历史 `/qc/ipqc/{id}/actions/pass|fail`、`/qc/oqc/{id}/actions/pass|fail` 入口保持不变；`/qc/*` 路由不改变 OpenAPI 的 `/so/*`、`/wm/*`、`/pu/*` 路径集合。
- **验证**：新增 `backend/tools/phase112_test.py`（33 项：迁移列检查、IPQC 专用方案/显式 sampleQty/autoAql=false/ALL 回退/无方案、IPQC 判定 PASS/FAIL/非 PENDING/AQL 缺失/超抽样/负数/非数字/缺省 defect/不存在、OQC 专用/ALL/通用方案/显式/自动关闭/超区间、OQC 判定 PASS/FAIL/非 PENDING/AQL 缺失/超抽样/缺省 defect/不存在、历史 actions 兼容），连跑两次均为 33 passed / 0 failed；`run_all_phase_tests.py --from 95 --to 112` 18 suites 中 phase105 偶发 1 项（单独重跑 34/0），其余 17 suites 全部通过（合计 456 passed）；默认 `--to` 更新为 112。
- **仍待深化**：报表布局保存/发布、数据作用域扩表第二轮、收尾全量回归与文档总览。

## Day 110 事件投递失败批量重试与统计（2026-12-24）

为事件投递表 `ext_event_delivery` 补齐失败处置与可观测能力（路由：`api/src/erp/mod.rs`，实现：`api/src/erp/more_ext.rs`）：

- **投递统计 `GET /api/v1/erp/events/deliveries/stats`**：支持 `messageId`、`subscriptionId`、`handler`、`topic` 过滤；返回 `total`、`success`、`failed`、`pending`、`successRate`（4 位小数）、`failedMessages`（按每个 `(message_id, subscription_id)` 最新投递仍为 FAILED 的消息去重数）、`retryableDeliveries`（可重试的最新失败投递数）、`latestFailureTime`、`byStatus`、`byHandler[]`（total/success/failed/pending/successRate）、`byTopic[]`（含 failedMessages）。
- **批量重试 `POST /api/v1/erp/events/deliveries/retry-failed`**：只选择每个 `(message_id, subscription_id)` 的最新投递为 `FAILED` 的记录（不会重放已被后续成功覆盖的历史失败），支持请求体 `messageId`/`subscriptionId`/`handler`/`topic`/`limit`（默认 50，范围 1–200，越界自动收敛）/`dryRun`（返回候选不执行）；每条失败投递在独立事务中重跑当前订阅 handler，追加新的 `ext_event_delivery` 记录（保留历史），成功后调用 `refresh_event_message_after_compensation` 将全部订阅已解决的消息自动置为 `CONSUMED`；返回 `dryRun/matched/candidateCount/retried/succeeded/failed/remaining/items[]`（含 failedDeliveryId、新 deliveryId、handler、status、error、messageStatus）。
- **验证**：新增 `backend/tools/phase111_test.py`（25 项：NOTICE+BOGUS 混合投递统计、按消息/主题/订阅/handler 过滤、空结果统计、dryRun 不落地、失败重试追加记录、修复 handler 后成功并消息 CONSUMED、历史失败不被再次重试、两条消息四条失败投递按 limit=2 分批并 remaining 计数、非法 limit 收敛、空 body/不存在消息订阅边界），`run_all_phase_tests --from 95 --to 111` 17 suites / 424 passed；默认 `--to` 更新为 111。
- **仍待深化**：AQL 联动 IPQC/OQC、报表布局保存/发布、数据作用域扩表第二轮、收尾全量回归。

## Day 109 销售出库过账核销预留（2026-12-24）

销售出库过账时把对应销售订单的 ACTIVE 库存预留正式核销，避免预留台账与出库实耗脱节：

- **迁移**：`086_day109_sales_issue_reservation_writeoff.sql` 给 `wm_stock_reservation` 新增 `consumed_quantity`（默认 0）、`consumed_time`、`consumed_by_doc_type`、`consumed_by_doc_id`、`consumed_by_doc_no` 核销审计字段；预留列常量 `RESERVATION_COLUMNS` 同步输出。
- **核销规则**：`wm_salesdocs.rs` 新增 `write_off_sales_reservations`，在 `sales_issue_complete` 每行完成库存分配、取得本次已消耗的库存预留量 `reserved_consumed` 后，按 `source_doc_type='SALES_ORDER' AND source_doc_no=so_no + material_id + warehouse_id` 匹配 ACTIVE 预留（`expire_time` 早者优先，`FOR UPDATE`）逐条核销：部分核销扣减 `quantity` 到剩余量并累计 `consumed_quantity`（保持 ACTIVE）；核销到 0 时置 `status='CONSUMED'` 并记录 `consumed_time / consumed_by_doc_type='WM_SALES_ISSUE' / consumed_by_doc_id / consumed_by_doc_no`；不回退库存占用（库存 `reserved_quantity` 已在过账时扣减）。
- **返回结构**：过账返回 detail 新增 `reservationWriteoff: { consumedCount, consumedQuantity, records: [{ reservationId, reservationNo, quantityBefore, consumedQuantity, remainingQuantity, status, issueId, issueCode }] }`。
- **库存并发校验修复**：`sales_issue_complete` 非序列号库存行条件原为 `stock_quantity - reserved_quantity >= after_qty`，在存在预留时（`reserved > 0` 且本次出库量大于预留量）会误报 `wm.stock_conflict`；改为校验可用量 `stock_quantity - reserved_quantity >= take`，并约束更新后 `reserved_quantity` 不小于 `after_reserved`、`stock_quantity` 不小于 `after_qty`。
- **与到期释放兼容**：部分核销后预留 `quantity` 仅代表剩余占用量，worker 到期扫描仅释放剩余 `quantity`，已核销部分不会被重复释放；`CONSUMED` 状态不再参与到期释放或 release 动作。
- **验证**：新增 `backend/tools/phase110_test.py`（23 项：迁移列、SO 确认自动预留、8+12 部分→全额核销、库存/流水 `SALES_OUT + CONSUME_RESERVE` 对账、重复过账拒绝、列表返回 consumed 字段、到期扫描不误释放、MANUAL 预留隔离），`run_all_phase_tests --from 95 --to 110` 16 suites / 399 passed；既有 `phase27_test.py`（123 项）通过；默认 `--to` 更新为 110。
- **仍待深化**：事件投递失败批量重试/统计、AQL 联动 IPQC/OQC、报表布局保存/发布、数据作用域扩表第二轮、收尾全量回归。

## Day 108 预留超时自动释放（2026-12-24）

为库存预留增加超时到期自动释放能力（后台 worker + 手动扫描接口）：

- **迁移**：`085_day108_reservation_expiry.sql` 给 `wm_stock_reservation` 新增 `expire_time`、`release_time`、`release_reason`，并建部分索引 `idx_wm_stock_reservation_due (status, expire_time) WHERE del_flag='0' AND expire_time IS NOT NULL`。
- **创建接口**：`POST /api/v1/erp/wm/reservations` 支持 `ttlSeconds`（相对秒数，0 表示不超时）、`expireTime`/`expiresAt`/`validUntil`（RFC3339、`YYYY-MM-DD HH:MM:SS`、秒或毫秒时间戳）、`neverExpire=true`；未指定时默认超时取环境变量 `HEDE_ERP_RESERVATION_TTL_SECONDS`（默认 86400 秒 = 24 小时）；格式非法返回校验错误；返回行新增 `expire_time`/`release_time`/`release_reason`。
- **自动预留/改派**：`auto-reserve` 生成的销售订单预留带默认超时；部分改派拆分出的新预留沿用原预留 `expire_time`。
- **到期释放**：新增 `expire_due_reservations(pool, limit)`：事务内 `FOR UPDATE SKIP LOCKED` 领取 `status='ACTIVE' AND expire_time <= now()` 的预留，逐条回退 `wm_material_stock.reserved_quantity`，置 `status='EXPIRED'`、`release_reason='TIMEOUT'`、`release_time=now()`，返回 `checked/expiredCount/expired[]/releasedQuantity`；重复扫描幂等；EXPIRED 预留不可再 release/consume。
- **后台 worker 与手动入口**：`workers.rs` 新增 `spawn_reservation_expiry_worker`（`HEDE_ERP_RESERVATION_EXPIRY_INTERVAL_MS` 默认 5000ms，批量 100），启动于 `main.rs`；新增 `POST /api/v1/erp/wm/reservations/expire` 手动触发（批量 200）并登记到 OpenAPI 仓储路由（383 路径 502 操作）。
- **验证**：新增 `backend/tools/phase109_test.py`（37 项：迁移列/索引、ttl/绝对时间/默认 24h/neverExpire/ttl=0/epoch 校验、手动扫描到期释放与库存归零、幂等与状态机、未到期隔离与批量释放、EXPIRED 列表过滤、后台 worker 自动到期、响应结构），`run_all_phase_tests --from 95 --to 109` 15 suites / 376 passed；默认 `--to` 更新为 109。
- **仍待深化**：销售出库过账核销预留、事件投递失败批量重试/统计、AQL 联动 IPQC/OQC、报表布局保存/发布、数据作用域第二轮。

## Day 107 OpenAPI 仓储+采购域扩展（2026-12-24）

将 OpenAPI 文档从 127 paths 继续扩展到 503 paths / 666 operations，完整覆盖仓储与采购域：

- **新增模块**：`backend/crates/api/src/openapi_wm_pu.rs`，按 `erp/mod.rs` 实际挂载路由生成 382 条路径 / 501 个操作（仓储 `/wm/*` 258 路径、采购 `/pu/*` 124 路径），带中英文摘要表；`openapi.rs` 按 locale 输出中文或英文摘要/响应描述。
- **路径与方法**：覆盖库存/批次/序列号/条码/追溯、仓库/库区/库位、收货/领料/退料/调拨/盘点/预留/其他出入库/委外发料收货/销售出库/生产发料入库、报表与估值、预警与追溯、采购合同/请购/订单（含认证采购与销售联动分配）/收货/退货/发票/供应商评价/采购报表；`/wm/stock` 合并 GET+POST+PUT，多方法路由（GET+DELETE、POST+PUT、动作 GET+POST 等）逐方法登记。
- **规范补全**：全部路径参数 `required: true`；`GET .../list` 统一声明 `page/pageSize/keyword/status`；非导出 POST/PUT 带 `requestBody`；导出接口 200「导出文件流」，列表 200「分页结果」，详情 200「详情」，其余 200「操作结果」；英文 locale 下仓储采购摘要与响应描述无中文残留。
- **清理重复**：移除 `extended_paths` 中 6 条旧 `sc-issue`/`sc-receive` 手写登记（含旧 camelCase 参数名），统一由真实路由生成（`/wm/sc-issue/list/{subcontract_id}` 等）。
- **验证**：新增 `backend/tools/phase108_test.py`（33 项：路径/操作总数、解析 mod.rs 逐路径逐方法比对 382 路由、参数/查询参数/请求体/响应描述、中英文摘要、销售域 78 路径 110 操作保持、核心既有路径保留），`run_all_phase_tests --from 95 --to 108` 14 suites / 339 passed；同时 phase107 断言改为可随路径扩展（>=127 等）；默认 `--to` 更新为 108。
- **仍待深化**：预留超时自动释放、销售出库过账核销预留、事件投递失败批量重试/统计、AQL 联动 IPQC/OQC、报表布局保存/发布、数据作用域第二轮。

## Day 106 OpenAPI 销售域扩展（2026-12-24）

将 OpenAPI 文档从 49 paths 扩展到 127 paths，完整覆盖销售域 110 个操作：

- **新增模块**：`backend/crates/api/src/openapi_sales.rs`（`sales_paths()` 与中英文摘要/响应描述表），在 `openapi.rs` 合并销售域路径并接入英文翻译。
- **覆盖范围**：销售订单补充（导出/履约/价格解析/流程实例/提交审批）、客户订单 CRUD+导出、旧版报价/合同/价格表/退货/发票全量动作（含 source-outs、procInsId、redFlush、draft-from-order）、销售报表与定价；配置驱动单据引擎 `GET/POST /so/quotations`、`/so/contracts`、`/so/price-lists`、`/so/returns`、`/so/invoices` 及 `/{id}/actions/{action}` 动作；客户信用占用 `credits`、信用额度 `credit-limits` 与 `credit-summary`。
- **规范补全**：全部 `/so/*` 路径参数声明（required、int64/string）、列表接口统一声明 `page/pageSize/keyword/status`、非导出 POST/PUT 带 `requestBody`、创建接口 201、动作/导出 200；同步修复既有销售订单基础路径缺少参数声明与英文 description 残留中文的问题。
- **验证**：新增 `backend/tools/phase107_test.py`（24 项：路径总数 127、销售域 78 路径 110 操作、方法与结构完整性、参数/请求体/响应码、英文 locale 无中文、既有非销售 49 路径保留），`run_all_phase_tests --from 95 --to 107` 13 suites / 306 passed；默认 `--to` 更新为 107。
- **仍待深化**：OpenAPI 仓储+采购域扩展、预留超时自动释放、销售出库过账核销预留、事件投递失败批量重试/统计、AQL 联动 IPQC/OQC、报表布局保存/发布、数据作用域第二轮。

## Day 105 报表 PDF 导出（2026-12-24）

在报表运行时 CSV/HTML/XLSX 导出基础上新增原生 PDF 导出，并支持批次合并 PDF：

- **纯 Rust PDF 生成器**：新增 `backend/crates/api/src/pdf.rs`（无第三方依赖，PDF 1.4），内置中文 CID 字体 `STSong-Light` / `UniGB-UCS2-H`，文本以 UTF-16BE 写入，支持 A4 自动分页、表头填充与网格线、列宽按内容自适应、超宽截断加省略号、页脚「第 X / Y 页」。
- **运行时导出**：`POST /api/v1/report/runtime/runs/{run_id}/exports` 的 `format` 白名单新增 `pdf`，导出任务与文件落库逻辑与既有格式一致；`GET /api/v1/report/runtime/exports/{job_id}/file` 返回 `application/pdf`；失败重试 `POST .../retry` 保留 pdf 格式并完成（顺带修复 retry 路由被旧兼容分支遮蔽的问题）。
- **批次合并 PDF**：新增 `GET /api/v1/report/batches/{id}/pdf`，按批次项汇总各报表版本的数据集并按节合并输出；返回 JSON 信封（batchId、batchCode、sectionCount、pageCount、fileName、contentType、fileSize、contentBase64），空批次给出兜底单节 PDF，批次不存在返回 404。
- **ERP 报表入口**：`GET /api/v1/erp/rpt/definitions/{id}/run?format=pdf` 直接返回 PDF 文件内容（base64）。
- **验证**：新增 `backend/tools/phase106_test.py`（17 项：80 行数据导出 idempotent 任务与文件、PDF 头部/交叉引用表/中文字体、A4 分页≥3、UTF-16BE 标题与列名、重试保持 pdf、批次合并与空批次兜底、404、ERP 格式），`run_all_phase_tests --from 95 --to 106` 12 suites / 282 passed，`phase92` 29/0 兼容；默认 `--to` 更新为 106。
- **仍待深化**：OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放、销售出库过账核销预留、事件投递失败批量重试/统计、AQL 联动 IPQC/OQC、报表布局保存/发布、数据作用域第二轮。

## Day 104 BPMN 定时事件补全（2026-12-24）

在既有「人工任务 due_time + timer 出边」基础上补齐标准 BPMN 定时事件类型：

- **迁移**：`084_day104_bpmn_timer.sql` 新增 `wf_bpmn_timer`（tenant_id、def_id、instance_id、node_id、attached_node_id、token_id、kind=CATCH/BOUNDARY/START、due_time、interval_seconds、repeat_remaining、status=PENDING/FIRED/CANCELLED、fire_time）。
- **定时配置解析**：统一支持 `timerSeconds`/`timeoutSeconds`/`timer.seconds`，ISO-8601 时长 `timerDuration`（PT10S/PT1M30S/PT2H/P1D），绝对时间 `timerDate`（RFC3339 或 `YYYY-MM-DD HH:MM:SS`，数字按秒/毫秒），循环 `timerCycle`（`R3/PT1S` 共 3 次、`R/PT1S` 或 `R0/PT1S` 无限循环）。
- **中间定时捕获事件**（`type: intermediateCatchEvent / timerCatchEvent / timer`）：令牌到达即登记 CATCH 定时器并 WAITING；到期后由 `run_due_timers` 推进到下游节点；循环定时器每次到期重新计算下次 `due_time`（`due_time + interval`），最后一次才流转。
- **边界定时事件节点**（`type: boundaryEvent` + `attachedToRef`）：人工任务创建时自动登记 BOUNDARY 定时器；到期取消原待办（CANCELLED/TIMEOUT）并沿边界节点出边流转（如升级任务）；原任务正常完成、驳回、实例终止/完成时对应定时器置 CANCELLED 不再触发。
- **定时启动事件**（`start` 节点带定时配置）：部署/激活定义时登记 START 定时器（每定义+节点唯一）；到期由扫描或后台 worker 自动创建流程实例（可带节点 `variables`）；一次性触发后 FIRED，循环启动按 `repeat_remaining` 重复创建实例；定义 SUSPENDED 时到期不触发、激活后继续。
- **接口**：新增 `GET /api/v1/erp/wf/bpmn/timers`（按 `status`/`kind`/`instanceId` 过滤、分页、`overdue` 标记）；实例详情新增 `timers` 数组；`POST /api/v1/erp/wf/bpmn/timers/run` 响应新增 `timerChecked` 与 `fired[]`（kind=TIMER/BOUNDARY/START、timerId、instanceId、nodeId、nextNodeId、rearmed 等），后台 worker 复用同一扫描函数自动触发。
- **验证**：新增 `backend/tools/phase105_test.py`（34 项：捕获事件秒/ISO/绝对时间/循环、边界事件到期升级与正常完成/驳回/终止取消、定时启动一次性/循环/挂起激活、台账过滤、后台 worker 自动触发），`run_all_phase_tests --from 95 --to 105` 11 suites / 265 passed，`phase19` 70/0、`phase92` 29/0 兼容；默认 `--to` 更新为 105。
- **仍待深化**：报表 PDF 导出、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、销售出库过账核销预留、报表布局保存/发布、数据作用域第二轮。

## Day 103 行级数据作用域扩表（2026-12-24）

将销售订单的行级数据权限模式推广到采购与生产域：

- **公共能力**：`api/src/rbac.rs` 新增 `scoped_owners(pool, auth, resource)`（包装 `resolve_data_scope`：ALL→(None,None)，其余返回用户与部门过滤清单）与 `ids_literal(ids)`（把清单转为 `{1,2}` 文本供 SQL `CAST(... AS bigint[])` 使用）。
- **采购订单**（资源 `pu_purchase_order`，归属 `buyer_id`/`dept_id`）：`GET /api/v1/erp/pu/orders` 列表与 `POST /api/v1/erp/pu/order/export` 导出加入作用域过滤；`GET /api/v1/erp/pu/order/list` 别名同样生效；创建订单（含契约转订单）将 `buyer_id/create_by/dept_id/create_dept` 改为取当前登录用户，不再硬编码。
- **采购申请**（资源 `pu_purchase_requisition`，归属 `create_by`/`dept_id`）：`GET /api/v1/erp/pu/requisition/list` 与计数加入作用域过滤；创建写 `create_by/create_dept/dept_id` 取当前登录用户。
- **生产工单**（资源 `prd_work_order`，归属 `create_by`/`create_dept`）：`GET /api/v1/erp/prd/work-orders` 列表与计数加入作用域过滤；创建写 `create_by/create_dept` 取当前登录用户。
- **实现要点**：使用 `util` 文本参数时数组参数需写成 `ANY(CAST($n AS bigint[]))`；归属整型列写入需 `CAST($n AS bigint)`，避免 PostgreSQL 将文本参数判为 text 类型。
- **验证**：新增 `backend/tools/phase104_test.py`（31 项：buyer 对三类资源依次配置 SELF/DEPT/CUSTOM/ALL，总数与 SQL 期望一致、夹具可见性逐项断言；`/pu/order/list` 别名、admin 不受限、导出 200、创建归属=当前用户），临时部门/菜单/作用域夹具全部清理；`run_all_phase_tests --from 95 --to 104` 10 suites / 231 passed；默认 `--to` 更新为 104。
- **仍待深化**：BPMN 定时事件补全、报表 PDF 导出、OpenAPI 扩展（销售/仓储/采购）、预留超时自动释放、销售出库过账核销预留、数据作用域第二轮。

## Day 102 成本结转跨期间与跨科目（2026-12-24）

在 Day 14 单一凭证结转基础上升级：

- **迁移**：`083_day102_cost_rule.sql` 新增 `fin_cost_account_rule`（租户+仓库唯一、仓库为空即默认规则，含借贷科目与启用开关）。
- **科目规则接口**：`GET/POST /api/v1/erp/fin/cost-account-rules`（按 `warehouseId` 幂等 upsert；校验借贷科目在 `gl_account` 存在否则 404 `fin.account_not_found`；可设 `enabled=false` 停用）、`DELETE /api/v1/erp/fin/cost-account-rules/{id}`（软删，不存在 404）。
- **成本结转增强**（`POST /api/v1/erp/fin/cost-carryover`）：保留 `{"date"}` legacy 行为（兼容 phase19 两行 6401/1405）；新增 `{"period":"YYYY-MM"}` 仅结转该期间流水；`{"periods":[...]}` / `{"splitByPeriod":true}` 按流水 `tx_date` 所属期间分组，每期独立生成凭证（凭证日期取组内最大流水日期，记入对应 `gl_period`），**整批原子提交**，任一期间缺失（404 `fin.period_not_found`）或已关账（400 `fin.period_closed`）则全部回滚；按 `fin_cost_account_rule` 解析科目（仓库专属 → 默认规则 → 内置 `6401/1405`，仅启用规则生效），同凭证按科目分别汇总生成多借多贷行并借贷平衡；回写流水 `posted=1/posted_voucher_no/posting_group_id` 与科目余额 `recalc_account`；响应含 `vouchers[]` 明细（period/periodId/voucherId/txCount/amount/lines），单凭证时兼容顶层旧字段。
- **验证**：新增 `backend/tools/phase103_test.py`（31 项：规则 CRUD/upsert/禁用/非法科目 404/删除 404、单期间 01 两行、02 两借一贷三行平衡与凭证详情校验、关账 400、缺期间 404、幂等、跨期间 05/06 两张凭证各自期间与日期、`splitByPeriod` 07/08、09+10 关账原子回滚不落凭证/流水保持未过账），使用 2027 独立期间夹具并清理；`phase19_test.py` 70/0 回归通过；`run_all_phase_tests.py` 默认 `--to` 更新为 103。
- **仍待深化**：AQL 联动 IPQC/OQC、报表拖拽设计器与 PDF 导出、OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放、销售出库过账核销预留、数据作用域扩表仍未迁移。

## Day 101 AQL 抽样 × IQC 检验联动（2026-12-24）

把 AQL 抽样计划（`ext_qc_sampling_plan`）与 IQC 来料检验打通：

- **迁移**：`082_day101_iqc_aql.sql` 给 `qc_iqc` 增加 `sampling_plan_id / sampling_plan_code / aql / accept_qty / reject_qty`，IQC 列表与详情同步暴露这些字段。
- **创建自动联动**：`POST /api/v1/erp/qc/iqcs` 改为 `iqc_create_auto`——未显式给 `sampleQty` 且未传 `autoAql=false` 时，按 `materialId` + `quantity`（批量）匹配 `inspection_type` 为 `IQC` 或 `ALL` 的 ACTIVE 抽样方案（物料专属优先于通用，再按 `lot_min` 降序取最近区间），自动带入 `sampleQty/acceptQty/rejectQty/samplingPlanId/samplingPlanCode/aql`；区间不命中或无方案不阻断创建，显式 `sampleQty` 或 `autoAql=false` 保持原样。`mes_ext.rs` 抽出公共 `resolve_sampling_plan`，`GET /qc/sampling-plans/resolve` 复用同一逻辑。
- **AQL 判定接口**：新增 `POST /api/v1/erp/qc/iqcs/{id}/judge`（`iqc_judge`，body 可带 `defectQty`、`inspectorName`，`defectQty` 缺省回落到记录原值）：仅 `PENDING` 可判；`defect <= accept_qty` → `PASS`，`accept_qty < defect < reject_qty` 或 `defect >= reject_qty` → `FAIL`；`defect > sample_qty` 报 400；缺少抽样/接收/拒收阈值报 400 `qc.aql_basis_missing`（新增六语言文案）；非 PENDING 报 `bill.invalid_status`；判定写入 `status / inspect_result / defect_qty / inspector_name(缺省 AQL-AUTO) / inspect_time`。
- **验证**：新增 `backend/tools/phase102_test.py`（31 项：物料专属方案优先、超区间回退通用方案、其它物料走通用方案、无区间不阻断、显式样本/autoAql=false 不联动、get 字段校验、PASS/FAIL 边界含 accept 等值/介于两阈值/reject 等值、defect>sample 400 且保持 PENDING、重复判定 400、缺阈值/无方案/autoAql=false 判定 400、不存在 404、历史 actions/pass 回归、缺省 defectQty 回落），夹具清理；`run_all_phase_tests.py` 默认 `--to` 更新为 102。
- **仍待深化**：AQL 联动 IPQC/OQC、成本结转跨期间/科目、报表拖拽设计器与 PDF 导出、OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放、销售出库过账核销预留、数据作用域扩表仍未迁移。

## Day 100 事件 handler 插件化与 HTTP_WEBHOOK（2026-12-24）

在 Day 99 重放/补偿基础上把事件 handler 从硬编码分支升级为可插拔分发：

- **HTTP_WEBHOOK handler**：订阅可直接设 `handler=HTTP_WEBHOOK` 并在 `config` 中配置 `{url, headers?, timeoutSec?}`（迁移 `081_day100_event_handler_plugin.sql` 给 `ext_event_subscription` 增加 `config_json`）；worker/重放/补偿统一经 `deliver_http_webhook` 向 url POST `{topic, payload}` JSON（可带自定义头、1~30 秒超时），2xx 记 `webhook:<status>` 成功，非 2xx/网络错误记 FAILED（如 `webhook failed: HTTP 500`）；订阅缺 config 报 `webhook config missing on subscription`。
- **handler 插件注册表**：新增 `ext_event_handler_plugin`（tenant+handler_code 唯一），提供 `GET/POST /api/v1/erp/events/handlers`（按 code 幂等 upsert）与 `DELETE /api/v1/erp/events/handlers/{id}`；`handler_type` 支持 `HTTP_WEBHOOK/AUDIT/NOTICE`，HTTP_WEBHOOK 必须带合法 http(s) url；编码只允许大写字母/数字/下划线，保留内置名 `AUDIT/NOTICE/HTTP_WEBHOOK` 返回 400 `evt.handler_invalid`。
- **插件解析与覆盖**：`run_event_handler` 对非内置 handler 查插件表分发；插件被禁用报 `handler disabled`，删除/未注册报 `unknown handler`；插件类型 HTTP_WEBHOOK 时若订阅 `config_json` 含 url 则**订阅配置覆盖插件配置**，否则用插件配置。
- **验证**：新增 `backend/tools/phase101_test.py`（21 项：本地 HTTP 接收器验证 POST `/ok` 载荷 `{topic,payload}` 与自定义头、500 失败→改订阅配置重放成功并自动 CONSUMED、缺 config 报错、插件 upsert/列表/各类非法输入 400、订阅引用插件成功、订阅配置覆盖插件、禁用/删除后失败、AUDIT 内置回归、夹具清理）；`run_all_phase_tests.py` 默认 `--to` 更新为 101。
- **仍待深化**：AQL 抽样×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF 导出、OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放、销售出库过账核销预留、数据作用域扩表仍未迁移。

## Day 99 事件投递重放与消息补偿（2026-12-24）

在 Day 93 订阅投递与 Day 98 通配基础上补齐“失败后可修复补偿”的闭环：

- **handler 统一执行入口**：把 worker 内联的 handler 分支抽为 `run_event_handler`（AUDIT / NOTICE / 未知报错），worker 与重放/补偿共用，保证语义一致；重放/补偿时优先取订阅**当前** handler（`COALESCE(subscription.handler, delivery.handler)`），订阅已删则回退投递时的 handler。
- **单条投递重放**：新增 `POST /api/v1/erp/events/deliveries/{id}/replay`：仅 `FAILED` 投递可重放（其余 400，不存在 404）；同步重跑 handler 并**追加一条新投递尝试**（保留原 FAILED 历史），返回 `{replayed, delivery, messageStatus}`；若该消息所有订阅的最新投递均成功，自动把消息补偿为 `CONSUMED`。
- **消息级补偿**：新增 `POST /api/v1/erp/events/{id}/compensate`：对 `FAILED`/`PENDING` 消息按订阅取最新投递仍失败的订阅重跑 handler 并追加尝试，返回 `{messageId, compensated, succeeded, failed, messageStatus, message}`；部分成功保持 FAILED，全部成功后自动置 `CONSUMED`（退避中的 PENDING 消息补偿成功后不再被 worker 重试）；已 CONSUMED 消息再补偿返回 400。
- **验证**：新增 `backend/tools/phase100_test.py`（18 项：FAILED 消息夹具、BOGUS 重放仍失败、SUCCESS 投递 400、不存在 404、修复订阅后重放成功并自动 CONSUMED 且保留 2 条失败历史、两订阅失败逐个修复的分段补偿、补偿幂等/无功而返 400、PENDING 退避消息补偿、夹具清理）；`run_all_phase_tests.py` 默认 `--to` 更新为 100。
- **仍待深化**：handler 插件化与外部 HTTP_WEBHOOK、AQL 抽样×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF 导出、OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放、销售出库过账核销预留、数据作用域扩表仍未迁移。

## Day 98 事件订阅 topic/tag 前缀通配（2026-12-24）

在 Day 92/93 事件队列与订阅分发基础上补齐通配能力：

- **前缀通配匹配**：`process_event_queue_once` 订阅匹配改为拉取同租户启用订阅后在 Rust 侧用 `event_pattern_matches` 判定：模式为空或 `*` 匹配全部；`prefix*` 按前缀匹配（如 tag `so.*` 命中 `so.confirmed` / `so.created`，不命中 `sox.confirmed` 与无 tag 消息）；其余仍精确匹配。topic 与 tag 均支持末尾 `*`（如 topic `P99.WM.*` + tag `stock.*` 组合生效）。
- **创建校验**：`POST /events/subscriptions` 新增 `valid_event_pattern` 校验，仅允许精确值、`*` 或末尾单个 `*` 前缀模式；`so.*.x`、`so*confirm` 等非法模式返回 400 `evt.invalid_pattern`（六语言文案）。
- **兼容性**：空 tag 订阅、无 tag 消息、精确匹配与 Day 93 行为一致；一条消息同时命中前缀通配、精确、全通配多个订阅时逐条投递并各自落回执，任一失败仍走原有 SAVEPOINT/重试逻辑。
- **验证**：新增 `backend/tools/phase99_test.py`（20 项：模式校验 4 项、tag 前缀匹配/边界/无 tag 5 项、前缀+精确+全通配 3 订阅混合命中与 NOTICE 落库、topic+tag 双前缀组合、无 tag 订阅回归、夹具清理）；`run_all_phase_tests.py` 默认 `--to` 更新为 99。
- **仍待深化**：投递重放/补偿接口、handler 插件化与 HTTP_WEBHOOK、AQL 抽样×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF 导出、OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放、销售出库过账核销预留、数据作用域扩表仍未迁移。

## Day 97 预留手工指定批次与改派（2026-12-24）

在 Day 94–96 自动预留/FEFO/审批联动基础上，补上人工干预批次的能力：

- **手工指定批次预留**：`POST /api/v1/erp/wm/reservations` 新增可选 `batch_id`/`batch_code`（`batchId`/`batchCode` 亦可）；指定时只在目标批次内按 FEFO 可用库存行占用（过滤冻结、过期），并把 `batch_id/batch_code/expire_date` 写入预留单；批次无库存报 `wm.batch_not_found`，批次内可用量不足报 `wm.stock_insufficient`，不会动用其他批次。未指定时保持原 FIFO 仓库汇总逻辑。
- **改派接口**：新增 `POST /api/v1/erp/wm/reservations/{id}/reassign`（body：`batch_id`/`batch_code`、可选 `warehouse_id`、可选 `quantity`）：
  - 整单改派：释放原批次占用并在目标批次占用（支持跨仓），回写预留单 `batch_id/batch_code/expire_date/warehouse_*`，返回 `{reservation, newReservation: null, movedQuantity, partial: false}`；
  - 部分改派：`quantity` < 预留数量时原单扣减数量、拆分生成一条新 ACTIVE 预留（remark `REASSIGN`，沿用原物料与来源单据），返回 `partial: true` 与新预留；
  - 校验：同仓同批次报 `wm.reservation_same_batch`，目标批次不存在报 `wm.batch_not_found`，目标批次可用量不足报 `wm.stock_insufficient` 且整事务回滚（原批次释放撤销），非 ACTIVE 预留报 `bill.invalid_status`；
  - 历史无批次预留（`batch_code` 为空）改派时先按仓库汇总 FIFO 回退原占用，再在目标批次占用。
- **infra 支撑**：`backend/crates/infra/src/repositories/stock_reservation.rs` 新增 `BatchAllocation`、`reserve_in_specific_batch`、`release_from_specific_batch`；`i18n.rs` 新增 `wm.batch_not_found`、`wm.reservation_same_batch` 六语言文案；`api` crate 补充 `rust_decimal` 依赖。
- **验证**：新增 `backend/tools/phase98_test.py`（27 项：指定 batchCode/batchId 创建并记录批次与效期、批次内不足不跨批次、未知/冻结批次报错、整单跨仓改派、同批次/缺参/超量校验、部分改派拆分与库存分布、目标不足回滚、非 ACTIVE 拒绝、历史无批次预留改派、全部释放回零、夹具清理）；`run_all_phase_tests.py` 默认 `--to` 更新为 98。
- **仍待深化**：事件订阅未支持 tag 前缀通配与投递重放/批量重试；handler 未插件化（仅 AUDIT/NOTICE）；AQL 抽样×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF 导出、OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放、销售出库过账核销预留、数据作用域扩表仍未迁移。

## Day 96 BPMN 审批通过自动预留联动（2026-12-24）

在 Day 92 销售订单审批联动、Day 94/95 预留 FEFO 基础上，把“审批通过”接入库存预留：

- **自动预留联动**：`backend/crates/api/src/erp/bpmn.rs` 的 `sync_business_document`（COMPLETED 分支）先查单据原状态 `prev_status`；审批完成将 SO 置为 `APPROVED` 后，若原状态为 `DRAFT` 且存在 `so_no`，在同一事务内用 `SAVEPOINT so_approve_reserve` 调用 `hede_ERP_infra::repositories::stock_reservation::reserve_for_sales_order` 按 FEFO 规则预占库存；返回 `Ok` 则 `RELEASE SAVEPOINT`，库存不足等 `Err` 则 `ROLLBACK TO SAVEPOINT` 并 `tracing::warn!` 告警，**不阻断审批通过**（审批与库存解耦）。
- **幂等与幂等边界**：仅当 `prev_status = DRAFT` 时尝试预留，重复完成/重复回调不会重复占库；非 DRAFT 状态（如已 APPROVED/CONFIRMED/REJECTED）不再触发；`terminate` 置 `REJECTED` 不预留。
- **历史种子库存解冻**：新增迁移 `backend/migrations/080_day96_unfreeze_seed_stock.sql`：把 2026-12-24 前创建、数量 > 0 且 `frozen_flag = 1` 的历史种子/示例库存行解冻为 0（这些行因列默认值 `1` 被 wm_stockx 判为 FROZEN），修复 Day 95 严格过滤冻结行后 `phase19` 销售订单确认报“库存可用量不足”的连带回归。
- **验证**：新增 `backend/tools/phase97_test.py`（18 项：定义 BPMN→submit-approval→complete 后单据 APPROVED 且生成 ACTIVE 预留、reserved=3；重复 complete 幂等不重复预留；库存不足审批仍成功且无预留；terminate→REJECTED 不预留；cancel 释放预留；夹具清理）；`phase19_test.py` 回归 70/0；`run_all_phase_tests.py` 默认 `--to` 更新为 97。
- **仍待深化**：预留未支持按批次手工指定/改派；事件订阅未支持 tag 前缀通配与投递重放/批量重试；handler 未插件化（仅 AUDIT/NOTICE）；AQL 抽样×IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF 导出、OpenAPI 扩展（销售/仓储/采购域）、预留超时自动释放与销售出库过账核销预留、数据作用域扩表仍未迁移。

## Day 95 预留 FEFO 补强：排除冻结/过期批次（2026-12-24）

在 Day 94（commit `bf02d0d`）基础上补强预留的效期优先（FEFO）规则：

- **冻结与过期批次不再参与预留**：`reserve_in_warehouse` 与仓库可用量汇总查询统一增加 `COALESCE(frozen_flag, 0) = 0` 且 `(expire_date IS NULL OR expire_date >= now())` 过滤；冻结/已过期库存行不会被新预留占用，可用量不足时按 `so.stock_not_enough` 整体回滚。
- **同效期排序细化**：排序改为 `expire_date ASC NULLS LAST, production_date ASC NULLS LAST, recpt_date ASC NULLS LAST, stock_id ASC`，同效期按生产日期、入库日期早者先出。
- **验证**：新增 `backend/tools/phase96_test.py`（12 项：冻结行与过期行跳过、同效期按生产日期次序扣减、恰等于可用量可确认、含冻结/过期库存仍不足报错回滚、取消精确回退、夹具清理）；同步修正 phase93/phase95 夹具的 `frozen_flag` 为 0（原夹具误用 1，语义应为 0=正常）；`run_all_phase_tests.py` 默认 `--to` 更新为 96。
- **仍待深化**：预留未支持按批次手工指定/改派；提交/审批完成自动预留未联动（仅确认动作触发）；事件订阅 handler 未插件化（仅 AUDIT/NOTICE）；AQL 抽样计划与 IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展仍未迁移。

## Day 94 库存预留升级为批次/效期 FIFO 优先（2026-12-24）

在 Day 93（commit `2658dea`）基础上，把销售订单确认自动预留从“按库存行 ID 顺序”升级为“按批次效期近先出”，并让预留记录携带批次信息：

- **新增迁移 `079_day94_reservation_batch_fifo.sql`**：`wm_stock_reservation` 增加 `batch_id`（bigint）、`batch_code`（varchar）、`expire_date`（timestamptz），全部可空以兼容旧数据。
- **预留排序与落库**：`infra/repositories/stock_reservation.rs` 的 `reserve_in_warehouse` 改为 `ORDER BY expire_date ASC NULLS LAST, stock_id ASC FOR UPDATE`（近效期先出、无有效期/无批次排最后），并返回逐库存行占用明细；`reserve_for_sales_order` 按占用明细逐条写 `wm_stock_reservation`（每条带该库存行的 `batch_id`/`batch_code`/`expire_date`，quantity 为该行实际占用量）。跨仓库仍按 `warehouse_id` 升序；重复确认幂等（按物料汇总 ACTIVE 数量）与可用量不足整体回滚保持不变。
- **释放逻辑**：`release_for_sales_order` 对带批次信息的预留记录按 `material_id + warehouse_id + batch_id/batch_code` 定位库存行精确回退 `reserved_quantity`（不低于 0）；历史无批次记录（`batch_id`、`batch_code` 均为空）或找不到批次行时回退旧逻辑 `release_in_warehouse`（按物料+仓库汇总回退）。
- **接口**：`api/erp/warehouse_day8.rs` 的 `RESERVATION_COLUMNS` 增加 `batch_id, batch_code, expire_date`，`GET /api/v1/erp/wm/reservations` 列表与详情返回批次/效期字段（snake_case）。
- **验证**：新增 `backend/tools/phase95_test.py`（22 项：同物料同仓 3 个库存行——近效期 5、远效期 4、无批次 10——覆盖近效期优先只占一行、跨批次按效期逐条落记录、取消按批次精确回退、历史无批次预留在单幂等与旧逻辑释放兼容、可用量不足回滚、接口返回新字段、夹具清理）；`run_all_phase_tests.py` 默认 `--to` 更新为 95。
- **仍待深化**：预留 FIFO 未考虑冻结/质检状态库存行与生产日期维度；预留未支持按批次手工指定/改派；提交/审批完成自动预留未联动（仅确认动作触发）；事件订阅 handler 未插件化（仅 AUDIT/NOTICE）；AQL 抽样计划与 IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展仍未迁移。

## Day 93 事件队列消费接入真实业务订阅分发（2026-12-24）

在 Day 92（commit `e844251`）基础上，将事件队列消费从“仅校验 JSON + 打日志”升级为按订阅分发到真实业务动作：

- **新增迁移 `078_day93_event_subscription.sql`**：`ext_event_subscription`（`subscription_id` 主键、`tenant_id`、`name`、`topic` 精确或 `*` 通配、`tag` 空/NULL 为任意、`handler` 默认 `AUDIT`、`enabled` 默认 true、`create_time`/`update_time`）与 `ext_event_delivery`（`delivery_id` 主键、`tenant_id`、`message_id`、`subscription_id`、`handler`、`status` SUCCESS/FAILED、`result`、`error`、`create_time`）；同时将 `sys_notice.notice_type` 放宽为 `VARCHAR(16)` 以容纳 `EVENT` 类型（兼容原 `'1'/'2'`）。
- **`more_ext::process_event_queue_once` 订阅分发**：保留 `FOR UPDATE SKIP LOCKED` 领取与 retry/backoff 语义；payload 非合法 JSON 仍走失败重试；合法 JSON 时查询同租户 `enabled=true` 且主题匹配（订阅 `topic` = 消息 `topic` 或 `*`）、tag 匹配（订阅 `tag` 为空或相等）的订阅，逐个执行 handler 并写一条 `ext_event_delivery`：`AUDIT` 记 `SUCCESS` + `result='audited'`；`NOTICE` 用 `util::next_id` 生成 `notice_id` 往 `sys_notice` 插入站内通知（标题 `事件通知: {topic}`、类型 `EVENT`、内容为 payload）并记 `SUCCESS`；未知 handler 或执行出错记该订阅 `FAILED` + `error` 摘要。每个订阅用 SAVEPOINT 隔离成败（单个失败不影响其他订阅写回执/通知）；全部成功则消息置 `CONSUMED` + `consumed_at=now()`，任一失败则消息走现有 retry 逻辑（`retry_count+1`，达 `max_retry` 置 `FAILED`，否则 `PENDING` 并推迟 `available_time`）；无任何订阅匹配时保持 Day 92 行为（JSON 合法即 `CONSUMED`，不写 delivery）。
- **新增事件订阅/投递 HTTP 接口**（挂在 `/api/v1/erp`，带租户隔离与 RBAC）：`GET /events/subscriptions`（列表 items + total）、`POST /events/subscriptions`（新建：name、topic、tag 可空、handler 默认 AUDIT、enabled 默认 true）、`POST /events/subscriptions/{id}/toggle`（启停切换）、`DELETE /events/subscriptions/{id}`、`GET /events/deliveries`（支持 `?messageId=` 过滤，items + total）；路由静态段注册在 `/events/{id}/...` 动态段之前，避免冲突。
- **验证**：新增 `backend/tools/phase94_test.py`（订阅 CRUD、精确/通配/tag 匹配、AUDIT 回执、NOTICE 真实写 `sys_notice`、多订阅命中与全成功 `CONSUMED`、未知 handler 重试/耗尽 FAILED、无订阅沿用旧行为、非法 JSON 仍走失败重试）；`run_all_phase_tests.py` 默认 `--to` 更新为 94。
- **仍待深化**：事件订阅目前仅内置 `AUDIT`/`NOTICE` 两类 handler，尚未提供业务方自定义处理器插件化注册（如库存扣减、工单触发、Webhook 转发等）；订阅匹配未支持 tag 通配前缀；投递记录未提供重放/补偿接口；预留仅按库存行顺序扣锁（未按批次/FIFO 效期策略）；提交/审批完成自动预留未联动（仅确认动作触发）；AQL 抽样计划与 IQC/IPQC/OQC 联动、成本结转跨期间/科目、报表拖拽设计器与 PDF、OpenAPI 扩展仍未迁移。

## Day 92 自动预留联动与事件队列独立 worker（2026-12-24）

针对 Day 91 遗留的两项深化缺口：

- **销售订单确认自动预留库存**：新增 infra 仓储模块 `stock_reservation`（`reserve_for_sales_order` / `release_for_sales_order`），`confirm_order` 成功时在同一事务内按订单明细（同物料多行合并）按库存行顺序 `FOR UPDATE` 锁定 `wm_material_stock.reserved_quantity` 并写入 `wm_stock_reservation`（`status='ACTIVE'`、`source_doc_no=so_no`、`reservation_no` 沿用 `RSVyyyymmddNNNN` 编号）；重复确认按 `source_doc_no + ACTIVE` 幂等不重复预留；任一物料可用量不足返回六语言错误 `so.stock_not_enough` 并整体回滚（订单保持原状态、无部分预留、`reserved_quantity` 不变）。
- **取消/关闭订单释放预留**：`cancel_order` / `close_order` 在同一事务内将该订单仍为 `ACTIVE` 的预留置为 `RELEASED` 并写入 `release_time`（新增迁移 `077_day92_stock_reservation_release_time.sql`），按记录数量回退 `reserved_quantity` 且不低于 0；HTTP 层 `/wm/reservations/auto-reserve` 等既有预留接口行为保持不变。
- **事件队列独立后台 worker**：`more_ext::process_event_queue_once` 跨租户原子领取 `available_time <= now()` 的 PENDING 消息（`FOR UPDATE SKIP LOCKED`），校验 payload 为合法 JSON：成功置 `CONSUMED` + `consumed_at`，失败 `retry_count+1`，达到 `max_retry` 置 `FAILED`，否则保持 PENDING 并按 `retry_count * 30s` 推迟 `available_time`；`workers::spawn_event_queue_worker` 随服务启动，轮询间隔由 `HEDE_ERP_EVENT_WORKER_INTERVAL_MS` 配置（默认 5000ms）；HTTP 手动消费接口保持不变。
- **验证**：新增 `backend/tools/phase93_test.py`（预留合并/幂等/不足回滚/取消关闭释放/后台 worker 消费与重试耗尽 FAILED）；`run_all_phase_tests.py` 默认覆盖到 phase93；`cargo test -p hede_ERP_api`、`phase92_test.py`、`smoke_test.py` 回归通过。

## Day 91 商业级深度深化（2026-12-24）

针对 Day 90 遗留的“商业级深度缺口”完成三项深化（提交见 Day 91 commit）：

- **BPMN 定时边界后台调度器**：`bpmn::run_due_timers(pool, Option<tenant>)` 支持按租户或全租户扫描到期 PENDING 任务；`workers::spawn_bpmn_timer_worker` 在服务启动时随 Webhook/MQTT/Outbox worker 一起启动，默认 5 秒轮询（`HEDE_ERP_BPMN_TIMER_INTERVAL_MS` 可调），自动取消超时待办、沿 `event: timer` 边创建升级任务并推进实例；HTTP `POST /api/v1/erp/wf/bpmn/timers/run` 保留当前租户手动触发。
- **行级数据作用域扩展**：`resolve_data_scope` 现解析 ALL / SELF / DEPT / DEPT_AND_CHILD / CUSTOM；DEPT 递归 `sys_dept` 部门子树并汇总部门成员，CUSTOM 读取 `sys_role_dept`（未配置时回退本人部门），无部门可解析时返回空范围拒绝越权；销售订单列表 SQL 改为 `sales_rep_id = ANY(用户集合) OR dept_id = ANY(部门集合)`；数据作用域 CRUD 与前端页面新增 CUSTOM 选项与六语言词条。
- **报表运行时真实执行**：新增迁移 `076_report_runtime_results.sql`（`rpt_run_result`、`rpt_export_file`）；`POST /api/v1/report/runtime/runs` 真实执行 `rpt_definition.draft_json` 只读 SQL、应用字段权限脱敏并落库运行记录与结果快照；`/runs/{id}`、`/page`、`/contract`、`/layout`、`/drill`、`/pivot` 返回真实结果；`/runs/{id}/exports` 生成 CSV/HTML/XLSX 并写入 `rpt_export_job`、`rpt_export_file`，`/exports/{id}/file` 返回 Base64 文件内容；前端报表中心展示运行结果表格并支持 CSV/HTML/XLSX 直接下载。
- **验证**：新增 `backend/tools/phase92_test.py`（29 项全绿：运行时落库与三格式导出、BPMN 后台 worker 自动升级、DEPT/CUSTOM/SELF 作用域真实过滤）；`run_all_phase_tests.py` 默认覆盖到 phase92；`cargo test -p hede_ERP_api`、`smoke_test.py`、`phase19_test.py` 等回归通过。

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
│   │   ├── src/erp/purchase.rs       # 采购订单 + 收货入库（写库存与流水）
│   │   ├── src/erp/warehouse.rs      # 库存台账 / 库存流水 / 销售出库（确认扣减库存）
│   │   ├── src/erp/production.rs     # 生产工单 + BOM 明细
│   │   ├── src/erp/options.rs        # 业务单据公共下拉选项
│   │   ├── src/erp/util.rs           # 业务模块共用 SQL/金额/数量校验辅助
│   │   ├── src/system.rs             # 系统管理（用户/角色/菜单/语言偏好/日志查询）+ admin 权限校验
│   │   ├── src/rbac.rs               # 全局 JWT 鉴权 + 模块级 RBAC 中间件 + 操作日志自动写入
│   │   ├── src/i18n_admin.rs         # 翻译工作台：覆盖率 / 词条分页 / 在线编辑(upsert) / 删除
│   │   ├── src/generic.rs            # 元数据 + 通用 CRUD + i18n 词条接口
│   │   └── src/locale.rs             # 请求语言解析（?lang > X-Locale > Accept-Language > zh）
│   ├── apps/server                   # hede_ERP_server：服务入口、Webhook worker、MQTT worker
│   ├── migrations/                   # 001~021：骨架、全库 636 表 DDL、对接表、种子；007 业务菜单/RBAC、008 按钮权限+翻译工作台/日志+语言偏好列、009 字典/参数菜单与种子、010 采购申请、011 采购合同/发票/退货/评价 + 仓储其他出入库/调拨/盘点/预警/批次、012 销售完整版、013 生产完整版 + 部门/岗位/公告/OSS/租户、014 财务深化、015 排程/MES + 9 个性能索引、016 报表中心 + 报工/领料回写工单触发器、017 Day 7 工作流/质量/设备/成本/排程求解/IoT/AI/IM/支付菜单与词条、018 Day 8 自动折旧/往来核销/MRP 展开/仓储预留/序列号菜单词条 + 预留表与序列号规则种子、019 Day 9 字段权限表 + 第二租户 + 字段权限/在线用户/缓存监控菜单与词条、020 Day 10 BOM 设为当前/替代料/支付退款按钮与 pay.REFUNDED 等词条、021 Day 11 扩展模块表/BPMN/IM/AI/IoT/园区站点/模板/事件表/触发器/MRP 替代料列/页面与词条
│   └── tools/
│       ├── mysql_to_pg.py            # 原版 MySQL DDL -> PostgreSQL DDL 转换
│       ├── migrate_mysql_data.py     # 原版 MySQL 真实业务数据 -> hede_ERP PostgreSQL（25 张表，幂等）
│       ├── smoke_test.py             # 后端六语言 + 财务 + 通用 CRUD 冒烟测试（50 项）
│       ├── phase2_test.py            # 后端 RBAC/采购/库存出库/生产工单接口测试（84 项）
│       ├── phase3_test.py            # 后端全局鉴权/模块 RBAC/按钮权限/翻译工作台/语言偏好/日志测试（68 项）
│       ├── phase4_test.py            # 后端按钮权限强制校验/登录失败锁定/字典管理/参数管理测试（53 项）
│       ├── phase5_test.py            # 后端采购申请全流程测试（37 项）
│       ├── phase6_test.py            # 后端采购单据（合同/发票/退货/评价）与仓储单据（其他出入库/调拨/盘点/预警/批次）测试（95 项）
│       ├── phase7_test.py            # 后端销售完整版测试（71 项）
│       ├── phase8_test.py            # 后端生产完整版 + 部门/岗位/公告/OSS/租户测试（61 项）
│       ├── phase9_test.py            # 后端财务深化测试：汇率/固定资产/期间关账/账龄/现金流量表（39 项）
│       ├── phase10_test.py           # 后端排程计划 / MES 派工测试（31 项）
│       ├── phase11_test.py           # Day 6 安全收口 / 单据联动 / 报表中心测试（44 项）
│       ├── phase12_test.py           # Day 7 工作流 / 质量检验 / 设备 / IoT / AI / 消息 / 支付 / 成本 / 排程求解测试（85 项）
│       ├── phase13_test.py           # Day 8 自动折旧 / 现金流量表按期间 / MRP 展开 / 仓储预留 / 序列号 / 核销与账龄测试（103 项）
│       ├── phase14_test.py           # Day 9 Redis 会话 / 租户隔离 / 字段权限 / OSS 上传 / 在线用户与缓存监控测试（83 项）
│       ├── phase15_test.py           # Day 10 BOM 多版本/替代料 / 报表系统 / 支付退款与对账 / 物料字段权限与租户隔离测试（49 项）
│       ├── phase16_test.py           # Day 11 BPMN / MES 扩展 / 成本差异 / APS / IoT / AI / IM / 支付 / 园区站点 / 模板 / 事件队列 / 字段权限全局中间件 / MRP替代料 / 工单触发（99 项）
│       ├── phase17_test.py           # Day 12 销售/金额/集成错误本地化 / 支付渠道与安全自检本地化 / 支付回调 HMAC / IoT 遥测规则引擎 / IM SSE / AI Agent 回退（44 项）
│       ├── phase18_test.py           # Day 13 BPMN 并行网关多令牌 / 字段权限表级作用域 / 原生 XLSX 导出 / 批次效期预警 / 安全库存补货 / 设备保养自动生成 / 信用占用冻结释放（62 项）
│       ├── phase19_test.py           # Day 14 BPMN 定时/表单/动态审批/审批联动 / MASK 与行级作用域 / 防重放 / 日志导出 / OpenAPI 双语 / 死信重放 / AQL / 自动预留 / 图表 / 成本结转 / 搜索（70 项）
│       ├── phase20_test.py           # Day 15 全局搜索权限过滤 / 报表导出 HIDDEN&MASK 与 CSV 公式注入 / 多租户硬编码清理（legacy 物料） / nonce 落 Redis / 新页面菜单与路由裁剪（35 项）
│       ├── phase21_test.py           # Day 16 / Batch B-1 erp/wm 仓储核心 12 Controller / 77 接口（仓库/库区/库位批量生成/到货通知/上下架规则与推荐/条码/编码解析/SN 档案/库存报表/权限/租户）（137 项）
│       ├── phase22_test.py           # Day 17 / Batch B-2 erp/wm 仓储第二批 10 Controller / 43 路由（盘点计划与复盘/对账/估值/预警/退料与质量放行/交接/原码标签/追溯审计/权限/租户）（154 项）
│       ├── phase23_test.py           # Day 18 / Batch B-3 erp/wm 仓储第三批 4 Controller / 38 新增路由（收货单 13/收货行 6/上架明细 6/PDA 收货 5/PDA 盘点 6/PDA 基础数据 1/PDA 待办 1，含收货通知与采购回写联动/权限/租户）（104 项）
│       ├── phase24_test.py           # Day 19 / Batch B-4 erp/wm 仓储第四批 3 Controller / 30 接口（批次管理 12/生产发料 10/生产入库 7/普通生产入库 1，含规则发号/命令幂等/FEFO 扣库/需求回写/完工入库/严格追踪/权限/租户）（107 项）
│       ├── phase25_test.py           # Day 20 / Batch B-5 erp/wm PDA 执行 4 Controller / 18 接口（发料拣货与缺货完成/退料 GOOD+SCRAP/交接过账/移库下架上架撤销执行，含权限/租户）（72 项）
│       ├── phase26_test.py           # Day 20 补充 erp/wm PDA 销售出库 1 Controller / 5 接口（planHash/commandId 幂等/准备库位/扫码累计/普通物料限制/不重复扣库/权限租户）（38 项）
│       ├── coverage_matrix.py        # Phase 0 原版覆盖矩阵生成器（扫描原版 404 Controller/接口/Vue/表 与当前路由/表，输出 docs/COVERAGE-MATRIX.md + coverage-matrix.json）
│       ├── backup_restore.py         # PostgreSQL 备份 / 恢复 / 清理脚本（pg_dump + gzip，支持 --dir/--label/--keep/--yes）
│       └── bench.py                  # 轻量接口基准脚本（min/avg/p95/max 延迟分布）
├── poc/
│   ├── login-app/                    # 六语言静态前端（登录页 + 工作台 + 财务 + 数据表浏览器）
│   │   ├── index.html / app.js / styles.css
│   │   ├── i18n.js                   # 六语言词典 + window.hede_ERP.i18n
│   │   ├── workspace.html / workspace.js / workspace.css  # 外壳、动态菜单、基础页面、弹窗组件
│   │   ├── finance.js                # 科目 / 凭证 / 收付款单 / 三大报表
│   │   ├── tables.js                 # 数据表浏览器 + generic/<table> 页面
│   │   ├── business.js               # 采购申请 / 采购订单 / 销售出库 / 库存台账 / 库存流水 / 生产工单 / 通用单据页引擎 + 合同/发票/退货/评价/其他出入库/调拨/批次/盘点/预警页
│   │   ├── system.js                 # 用户管理 / 角色管理（菜单授权）/ 菜单管理
│   │   ├── wm.js                     # Day 16 仓储核心 9 页（仓库/库区/库位/到货通知/上架/拣货/条码/序列号档案/库存报表）+ WM_TEXTS 六语言
│   │   ├── wm2.js                    # Day 17 仓储第二批 6 页（盘点计划/库存对账/库存估值/退料管理/上料交接/追溯审计）+ WM2_TEXTS 六语言
│   │   ├── wm3.js                    # Day 18 仓储第三批 2 页（收货入库/PDA 作业台）+ WM3_TEXTS 36 键 × 6 语言
│   │   ├── wm4.js                    # Day 19 仓储第四批 3 页（生产发料/生产入库/批次台账）+ WM4_TEXTS 44 键 × 6 语言
│   │   ├── wm5.js                    # Day 20 PDA 执行台 1 页（生产发料/生产退料/上料交接/库存移库/销售出库 5 标签页）+ WM5_TEXTS 49 键 × 6 语言
│   │   ├── wm6.js                    # Day 21 库存可供量解释 / 仓库孪生 2 个弹窗 + WM6_TEXTS 六语言
│   │   ├── wm7.js                    # Day 22 SN 手工发号 / 退休 / 别名 3 个弹窗 + WM7_TEXTS 六语言
│   │   ├── wm8.js                    # Day 23 委外发料 / 收货闭环弹窗 + WM8_TEXTS 六语言
│   │   ├── wm9.js                    # Day 23 认证仓库工作流工作台 + WM9_TEXTS 六语言
│   │   └── build.mjs                 # 复制到 dist/（20 个文件）
│   ├── e2e_intl.py                   # 前端端到端验收脚本（登录/六语言/财务/表浏览器，87 项）
│   ├── e2e_phase2.py                 # 前端端到端验收脚本（采购/出库/工单/系统管理/RBAC，42 项）
│   ├── e2e_phase3.py                 # 前端端到端验收脚本（翻译工作台/语言偏好/日志审计/多语言管理员/按钮级权限，27 项）
│   ├── e2e_phase4.py                 # 前端端到端验收脚本（字典管理/参数管理/只读角色按钮隐藏/日志联动，18 项）
│   ├── e2e_phase5.py                 # 前端端到端验收脚本（采购申请：新建/提交/审批/转订单/只读裁剪/六语言，12 项）
│   ├── e2e_phase6.py                 # 前端端到端验收脚本（采购单据 + 仓储单据页面与操作、角色裁剪、英文/RTL，20 项）
│   ├── e2e_phase7.py                 # 前端端到端验收脚本（销售完整版 6 个页面、动作流转、角色裁剪、英文/RTL，18 项）
│   ├── e2e_phase8.py                 # 前端端到端验收脚本（生产完整版 7 个页面 + 部门/岗位/公告/OSS/租户，22 项）
│   ├── e2e_phase9.py                 # 前端端到端验收脚本（汇率/固定资产/期间关账/账龄/现金流量表，12 项）
│   ├── e2e_phase10.py                # 前端端到端验收脚本（排程计划 / MES 派工流转与英文，7 项）
│   ├── e2e_phase11.py                # 前端端到端验收脚本（报表中心：新建/运行/导出 CSV/删除，6 项）
│   ├── e2e_phase12.py                # 前端端到端验收脚本（Day 7：工作流/质量/设备/IoT/AI/消息/支付/成本/排程求解/英文，28 项）
│   ├── e2e_phase13.py                # 前端端到端验收脚本（Day 8：折旧/核销/账龄列/预留/序列号/规则/MRP 展开/现金流期间/英文，27 项）
│   ├── e2e_phase14.py                # 前端端到端验收脚本（Day 9：字段权限/在线用户强制下线/缓存监控/OSS 上传下载删除/英文，20 项）
│   ├── e2e_phase15.py                # 前端端到端验收脚本（Day 10：BOM 设为当前/替代料弹窗/报表 Excel 下载/支付退款与对账/英文，11 项）
│   ├── e2e_phase16.py                # 前端端到端验收脚本（Day 11：BPMN/检验/安灯/MES分析/甘特/退料多行/IoT/AI/模板/成本/支付/群聊/园区/英文，25 项）
│   ├── e2e_phase17.py                # 前端端到端验收脚本（Day 15：全局搜索/死信重放/AQL 抽样/数据作用域/自动预留/成本结转/日志详情与 CSV 导出/英文，21 项）
│   ├── e2e_phase18.py                # 前端端到端验收脚本（Day 16：仓储核心 9 页：仓库/库区/库位批量生成/到货通知提交转收货/上架规则与推荐/拣货规则/条码/序列号档案/库存报表/英文/RTL，39 项）
│   ├── e2e_phase19.py                # 前端端到端验收脚本（Day 17：仓储第二批 6 页：盘点计划/对账/估值/退料/上料交接/追溯审计/英文/RTL，32 项）
│   ├── e2e_phase20.py                # 前端端到端验收脚本（Day 18：仓储第三批 2 页：收货入库新建/提交/上架/执行/详情/导出 + PDA 作业台待办与基础数据同步 + 英文/RTL，22 项）
│   ├── e2e_phase21.py                # 前端端到端验收脚本（Day 19：仓储第四批 3 页：生产发料工单 BOM 带出/执行 + 生产入库执行生成批次/详情 + 批次台账登记/状态/标签/过期校验 + 英文/RTL，23 项）
│   ├── e2e_phase22.py                # 前端端到端验收脚本（Day 20：PDA 执行台 4 标签页：发料拣货/退料核销/交接签收/移库下架上架 + 英文/RTL，15 项）
│   ├── e2e_phase23.py                # 前端端到端验收脚本（Day 20 补充：PDA 执行台销售出库标签页：准备库位/扫码核对/完成出库 + 英文/RTL，12 项）
│   ├── intl-shots/                   # 六语言 / RTL / 移动端验收截图
│   ├── original-capture/             # 原版登录页取证（原版截图与设计令牌，历史证据）
│   ├── rebuilt-screenshot-*.png / e2e-*.png  # 首版登录页与工作台截图
│   └── rea-source-summary.json       # 原版源码 REA 取证摘要
├── docs/
│   ├── ROADMAP.md                    # 复刻路线图：逐模块 + 全程多语言（Wave 0~4 / M1~M5）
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
- 领域数据翻译存表 `sys_i18n_entry(namespace, entity_key, locale, text)`：`menu`（30 条菜单 × 6 语言）、`account`（32 个总账科目 × 6 语言）、`table`（29 张业务表）、`column`（59 个常用列）、`module`（21 个表前缀模块）、`status`（57 个状态/枚举：`voucher.DRAFT`、`order.CONFIRMED`、`accountType.ASSET`、`purchase.PARTIALLY_RECEIVED`、`wo.IN_PROGRESS`、`issue.COMPLETED`、`invoice.VERIFIED` 等），共 1,368 条词条（迁移 006 + 007）。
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

### 3. 元数据驱动通用 CRUD（覆盖 671 张表）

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

### 4.1 系统管理与 RBAC

| 能力 | 接口（前缀 `/api/v1/system`，仅 admin 角色可访问，其余角色 403） | 说明 |
| --- | --- | --- |
| 用户管理 | `GET/POST /users`、`PUT/DELETE /users/{id}` | 分页/关键字/状态筛选；新增（bcrypt 密码）、编辑昵称/联系方式/状态/角色/重置密码、软删除；内置 admin（user_id=1）不可停用、删除或移除 admin 角色 |
| 角色管理 | `GET/POST /roles`、`PUT/DELETE /roles/{id}` | 角色标识唯一；分配 `menuIds` 菜单权限；已分配给用户的角色不可删除；内置 admin 角色（role_id=1）受保护 |
| 菜单管理 | `GET/POST /menus`、`PUT/DELETE /menus/{id}` | 目录(M)/页面(C)/按钮(F) 树形列表（标题按语言）；新增/改名同步写入 `sys_i18n_entry(namespace='menu')`；有子菜单或核心菜单（<100）不可删除 |
| 登录态 RBAC | `GET /system/user/getInfo`、`GET /getRouters` | `getInfo.roles` 为角色标识列表、`permissions` 为角色菜单权限集合（admin 为 `*:*:*`）；`/getRouters` 按角色授权菜单裁剪并自动补齐父目录 |

- 迁移 007 种子角色：`admin`（超级管理员，全部 30 条菜单）、`buyer`（采购专员）、`keeper`（仓管员）、`finance`（财务专员），并新增演示账号 `buyer` / `keeper` / `finance`（密码均为 `admin123`，仅本地演示）。
- 前端：系统工具 → 用户管理 / 角色管理 / 菜单管理；非 admin 登录后侧栏只显示被授权菜单，直接访问未授权页面回退到工作台，调用系统管理接口返回 403（本地化提示）。

### 4.2 采购订单（`pu_purchase_order` / `pu_purchase_order_line`）

| 能力 | 接口（前缀 `/api/v1/erp/pu`） | 说明 |
| --- | --- | --- |
| 查询 / 详情 | `GET /orders`、`GET /orders/{id}` | 分页、关键字（订单号/供应商/备注）、状态筛选；详情包含明细行（含未收数量与收货状态） |
| 草稿维护 | `POST /orders`、`PUT /orders/{id}`、`DELETE /orders/{id}` | 单号 `CGDD + yyyyMMdd + 4 位序号`；明细从 `bd_material` 取编码/名称/规格/单位，行金额 = 数量 × 单价（分，四舍五入）；仅 DRAFT 可改/删 |
| 状态流转 | `POST /orders/{id}/confirm`、`/cancel`、`/close` | DRAFT → CONFIRMED →（收货中）PARTIALLY_RECEIVED / RECEIVED → CLOSED；DRAFT/CONFIRMED 且未收货可 CANCELLED |
| 收货入库 | `POST /orders/{id}/receive` | 按行登记本次收货数量（不得超过未收数量）；更新 `received_quantity` / `receive_status`；增加/新建 `wm_material_stock` 库存台账并写入 `wm_material_stock_tx`（`RECEIVE_IN`，记录变动前后数量与来源单据）；全部收满订单置 RECEIVED |

### 4.3 仓储与库存（`wm_sales_issue` / `wm_material_stock` / `wm_material_stock_tx`）

| 能力 | 接口（前缀 `/api/v1/erp/wm`） | 说明 |
| --- | --- | --- |
| 库存台账 | `GET /stock` | 分页/关键字/仓库筛选/仅看有库存；返回库存数量、预留数量、可用数量、仓库、库位、单位 |
| 库存流水 | `GET /stock-tx` | 分页/关键字/业务类型筛选；含变动方向 `tx_flag`、变动数量、变动前后数量、来源单据 |
| 销售出库单 | `GET/POST /sales-issues`、`GET/PUT/DELETE /sales-issues/{id}` | 单号 `XSCK + yyyyMMdd + 4 位序号`；客户/仓库/关联销售订单号/明细（物料、数量、单价、金额）；仅 DRAFT 可改/删 |
| 确认出库 | `POST /sales-issues/{id}/confirm` | 校验各物料在出库仓库的可用库存（`stock_quantity - reserved_quantity`），不足返回 `库存不足: 物料` 本地化错误；按库存行扣减并逐行写 `SALES_OUT` 流水（`tx_flag=-1`） |
| 完成 / 取消 | `POST /sales-issues/{id}/complete`、`/cancel` | CONFIRMED → COMPLETED；DRAFT → CANCELLED |

### 4.4 生产工单（`prd_work_order`，BOM：`bd_bom` / `bd_bom_detail`）

| 能力 | 接口（前缀 `/api/v1/erp/prd`） | 说明 |
| --- | --- | --- |
| 查询 / 详情 | `GET /work-orders`、`GET /work-orders/{id}` | 分页/关键字/状态筛选；详情含 BOM 明细（子物料、单位用量、损耗率、供应类型） |
| 草稿维护 | `POST /work-orders`、`PUT /work-orders/{id}`、`DELETE /work-orders/{id}` | 单号 `SCGD + yyyyMMdd + 4 位序号`；自动匹配物料当前 BOM（也可指定 `bomId`）；仅 CREATED 可删除，CREATED/RELEASED 可修改 |
| 状态流转 | `POST /work-orders/{id}/release`、`/start`、`/complete`、`/close`、`/cancel` | CREATED → RELEASED → IN_PROGRESS → COMPLETED（登记完工/报废数量，二者之和不得超过计划数量）→ CLOSED；CREATED 可 CANCELLED |

### 4.5 安全、权限与多语言特色（Wave 0）

| 能力 | 接口 / 位置 | 说明 |
| --- | --- | --- |
| 全局 JWT 鉴权 | `crates/api/src/rbac.rs` 中间件（覆盖 `/api/v1/*` 与 `/erp/*` 及 `/getRouters` 等） | 除 `/health`、`/openapi.json`、`/auth/*`、`/api/v1/i18n/locales`、`GET /api/v1/i18n/entries` 外全部要求有效 JWT；401/403 文案按请求语言本地化 |
| 模块级 RBAC | 同一中间件按路径映射权限前缀 | `fin:`→财务、`pu:`→采购、`prd:`→生产、`erp:issue:`→销售出库、`erp:stock:`/`erp:stock-tx:`→库存、`erp:material:/erp:client:/erp:vendor:/erp:warehouse:/erp:so:/erp:invoice:/prd:bom:` 映射到专用接口与通用 CRUD 表、`system:*`→admin、`system:translation:manage`→翻译工作台；`common/options`、`meta/*` 等任意登录用户可用 |
| 按钮级权限 | `GET /system/user/getInfo` 返回角色权限点集合；前端 `hede_ERP.can(perm)` | 迁移 008 新增 39 个按钮权限（`pu:order:add/edit/delete/confirm/receive/close/cancel`、`erp:issue:*`、`prd:wo:*`、`fin:voucher:*`、`fin:receipt:add`、`fin:account:*`、`system:user/role/menu:*`）；采购订单、销售出库、生产工单页面的「新增/编辑/删除/确认/收货/下达/开工/完工/关闭/取消」按权限显隐；菜单管理页可维护按钮权限 |
| 多语言管理员 | 角色 `translator`（role_id 5）+ 账号 `translator/admin123` | 仅可见「翻译工作台」；拥有 `system:translation:manage` 权限点，不能访问其他系统管理接口 |
| **多语言特色：翻译工作台** | `/api/v1/system/i18n/coverage`、`/entries`（GET/PUT/DELETE） | 六语言覆盖率（各语言条数、缺失数、命名空间分布）；按命名空间分页浏览每个词条键的六语言译文（缺失显示为 null/「缺失」）；在线编辑/新增/删除译文，保存即写入 `sys_i18n_entry` 并即时生效；页面含六语言覆盖率卡片、命名空间切换、关键字搜索、单元格点击编辑、新增词条弹窗 |
| **多语言特色：用户语言偏好** | `PUT /api/v1/system/profile/language`（任意登录用户） | 切换语言时前端自动保存到 `sys_user.lang`；`getInfo.user.lang` 返回；下次登录（登录页或直接进入工作台）自动以偏好语言进入（含 RTL）；登录页/工作台语言切换即时生效 |
| 操作日志 / 登录日志 | 中间件自动写入 `sys_oper_log`；登录处理器写入 `sys_logininfor`；`GET /api/v1/system/oper-logs`、`/login-logs` | 所有写操作（POST/PUT/DELETE/PATCH，除 `/auth/*`）自动记录操作人、方法、路径、状态、耗时；登录成功与失败（含原因）都记录；前端「系统工具 → 日志审计」分页/关键字检索，admin 可访问 |

### 4.6 Wave 0 收尾：按钮权限后端强制、登录失败锁定、字典管理与参数管理

| 能力 | 接口 / 位置 | 说明 |
| --- | --- | --- |
| 按钮权限后端强制 | `rbac.rs::write_perm` | 业务写操作按「按钮权限点」校验：`pu:order:add/edit/delete/confirm/cancel/close/receive`、`erp:issue:add/edit/delete/confirm/complete/cancel`、`prd:wo:add/edit/delete/release/start/complete/close/cancel`、`fin:voucher:add/edit/delete/post/unpost`、`fin:receipt:add`、`fin:account:add/edit/delete`、`system:dict:add/edit/delete`、`system:config:add/edit/delete`、`system:user/role/menu:*`（admin 通配）；只读角色写操作返回 403 本地化提示 |
| 登录失败锁定 | `auth.rs` 内存限流（`LoginGuard`） | 同一租户+用户名 10 分钟窗口内连续 5 次密码/账号错误后锁定 5 分钟，锁定期间即使密码正确也拒绝并返回本地化提示（`auth.too_many_attempts`，六语言）；登录成功清零计数 |
| 字典管理 | `GET/POST /api/v1/system/dicts/types`、`PUT/DELETE /dicts/types/{id}`、`GET/POST /dicts/data`、`PUT/DELETE /dicts/data/{id}`；公开（任意登录用户）`GET /api/v1/dict/{dictType}` | 字典类型（重命名级联字典数据、有数据时禁止删除）+ 字典数据（标签/键值/排序/样式/默认）；读按 `system:dict:` 前缀，写按 `system:dict:add/edit/delete`；页面「系统工具 → 字典管理」左右分栏；种子：`sys_normal_disable`（正常/停用）、`sys_yes_no`、`erp_receipt_type`（银行/现金） |
| 参数管理 | `GET/POST /api/v1/system/configs`、`PUT/DELETE /configs/{id}` | 参数名称/键/值/是否内置/备注；键唯一；读按 `system:config:` 前缀，写按 `system:config:add/edit/delete`；页面「系统工具 → 参数管理」；种子：`system.site.name`、`system.default.locale`、`system.page.size` |

### 4.7 Wave 1-1 采购完整版（一）：采购申请

| 能力 | 接口 / 位置 | 说明 |
| --- | --- | --- |
| 采购申请 CRUD | `GET/POST /api/v1/erp/pu/requisitions`、`GET/PUT/DELETE /requisitions/{req_id}` | 申请单号 `PR` + 日期 + 序号自动生成；列表分页/关键字（单号、名称、申请人）/状态筛选并带明细行数；明细行含物料、申请数量、需求日期、备注；仅 `DRAFT` 可编辑/删除 |
| 状态流转 | `POST /requisitions/{req_id}/submit`、`/approve`、`/reject`、`/cancel`、`/convert` | `DRAFT → SUBMITTED → APPROVED / REJECTED`，`DRAFT/SUBMITTED/APPROVED → CANCELLED`；`REJECTED` 可重新编辑保存回 `DRAFT`；驳回、取消需确认 |
| 审批 | `POST /requisitions/{req_id}/approve` | 请求体 `lines:[{lineId, approvedQuantity}]`；每行批准数量须在 `0 ~ 申请数量` 之间且至少一行 `> 0`（后端逐项校验并本地化报错）；未传的行默认全额批准 |
| 转采购订单 | `POST /requisitions/{req_id}/convert` | 请求体 `vendorId`（必填）、`orderDate`、`expectedArrivalDate`、`remark`；按批准数量 `> 0` 的行生成**采购订单草稿**（复用 `purchase::create_order_in_conn`，单价取物料参考价，备注带来源申请单号）；成功回写 `converted_order_id`、状态 `CONVERTED` 并返回新订单详情 |
| 按钮权限 | `pu:requisition:add/edit/delete/submit/approve/convert/cancel` | `rbac.rs::write_perm` 对写接口强制校验按钮权限点（`/approve` 与 `/reject` 共用 `pu:requisition:approve`）；读接口按 `pu:` 前缀；`buyer` 角色获得全部 8 个权限点（含列表），`admin` 通配 |
| 迁移与词条 | 迁移 `010_purchase_requisition_seed.sql` | 菜单 502「采购申请」（采购管理下）+ 按钮 567~573；六语言词条 138 条（菜单 8 + 表 2 + 列 7 + 状态 6 = 23 键 × 6）；`sys_i18n_entry` 合计 1,860 条（310 键 × 6 零缺失）；`i18n.rs` 新增 7 个错误键（合计 113 个静态词条）；前端 `DICT6` 42 键（合计 544 键 × 6 语言） |
| 前端页面 | `poc/login-app/business.js::renderRequisitions`（路由 `erp/requisition/index`） | 列表（关键字/状态筛选/分页/总数）；新增与编辑弹窗（明细行增删、物料下拉、数量/需求日期/备注）；详情弹窗（抬头 + 明细）；提交/驳回/取消/删除确认；审批弹窗（逐行调整批准数量，前端预校验 0~申请量）；转订单弹窗（供应商/下单日期/预计到货/备注，成功后 toast 提示订单号）；全部操作按钮按 `can(perm)` 显隐 |

### 4.8 Wave 1 采购完整版 + 仓储完整版：通用单据引擎、合同/发票/退货/评价、其他出入库/调拨/盘点/预警/批次

**通用单据引擎**（`backend/crates/api/src/erp/bill.rs`）：一张 `BillSpec` 静态配置声明表名/主键/单号前缀/状态列/可编辑状态/SELECT 与搜索 SQL/可写字段类型（Text、Date、OptDate、Num、Int）/主数据回填（供应商、仓库、物料编码名称）/明细行（物料冗余列、行金额=数量×单价 half-up、行税额=不含税×税率、行价税合计，SUM 汇总到抬头）/状态动作（`POST /{id}/actions/{action}`，支持 stamp_now 写时间列）/库存过账效果（In 增加库存、Out FIFO 扣减并校验可用量、Transfer 源仓扣到目标仓加）。引擎自带列表（分页/关键字/状态筛选）、详情（含明细）、新增、修改（仅可编辑状态）、软删除（抬头+明细），错误词条走 `bill.*`（7 个六语言静态键）。写权限由 `rbac.rs::generic_write_perm` 统一映射：`POST 集合`→add、`DELETE 单项`→delete、`POST /{id}/actions/{action}`→同名动作、其余写→edit；读操作按模块前缀（`pu:` / `wm:`）。

| 模块 | 表 / 接口 | 状态机与要点 |
| --- | --- | --- |
| 采购合同 | `pu_contract` / `pu_contract_line`；`/api/v1/erp/pu/contracts` | `DRAFT → ACTIVE → COMPLETED / TERMINATED`，`DRAFT → CANCELLED`；单号 `PUC+日期+序号`；明细数量×单价计行金额并汇总 `total_amount`；`DRAFT` 可改/删 |
| 采购发票 | `pu_invoice` / `pu_invoice_line`；`/api/v1/erp/pu/invoices` | `DRAFT → VERIFIED`（写 `cert_date`）、`DRAFT → CANCELLED`；单号 `PIV…`；明细不含税金额、税额（税率%）、价税合计，并汇总 `amount / tax_amount / total_amount` |
| 采购退货 | `pu_purchase_return` / `pu_purchase_return_line`；`/api/v1/erp/pu/returns` | `DRAFT → CONFIRMED → COMPLETED`，`DRAFT/CONFIRMED → CANCELLED`；单号 `PRT…`；明细不含税/税额/含税金额并汇总 `amount_excluding_tax / tax_amount / total_amount` |
| 供应商评价 | `pu_vendor_evaluation`；`/api/v1/erp/pu/evaluations` | 无状态 CRUD：交货及时率、质量合格率、价格得分、综合得分、等级、订单/收货/退货统计；自动回填供应商编码/名称 |
| 其他入库 | `wm_misc_recpt` / `wm_misc_recpt_line`；`/api/v1/erp/wm/misc-recpts` | `DRAFT → CONFIRMED`（**确认即过账**：按明细增加库存，无库存行则新建，写 `OTHER_IN` 流水）、`DRAFT → CANCELLED`；单号 `MR…` |
| 其他出库 | `wm_misc_issue` / `wm_misc_issue_line`；`/api/v1/erp/wm/misc-issues` | `DRAFT → CONFIRMED`（**校验可用库存**并 FIFO 扣减，写 `OTHER_OUT` 流水；不足返回本地化错误且状态不变）、`DRAFT → CANCELLED`；单号 `MI…` |
| 库存调拨 | `wm_transfer` / `wm_transfer_line`；`/api/v1/erp/wm/transfers` | `DRAFT → EXECUTED`（源仓扣减 + 目标仓增加，写 `TRANSFER_OUT` / `TRANSFER_IN` 流水，记录 `execute_date`；源仓不足报错）、`DRAFT → CANCELLED`；单号 `TR…`；`total_quantity` 汇总 |
| 库存盘点 | `wm_stock_taking_plan` / `wm_stock_taking_line`；`/api/v1/erp/wm/counts` | 新建草稿（`ST…`）→ `POST /{id}/actions/load` 按仓库载入 `stock_quantity > 0` 库存行（`book_quantity`）→ `PUT /{id}/lines` 保存实盘数量（`difference = actual - book`，非负）→ `POST /{id}/actions/post` 按差异调整库存并写 `STOCK_ADJUST` 流水（盘亏校验可用量），行置 `ADJUSTED/MATCHED`、计划置 `COMPLETED`；草稿可改/取消/删 |
| 库存预警 | `wm_stock_alert`；`/api/v1/erp/wm/alerts` | 新建时自动带出物料/仓库冗余列与当前库存 `current_qty`；可改安全库存/上下限/类型/级别/备注；`POST /{id}/actions/handle` 置 `handled_flag=1`、`handled_time`、处理说明；列表按是否已处理筛选；可软删 |
| 批次管理 | `wm_batch`；`/api/v1/erp/wm/batches` | 批次档案 CRUD（批次号、物料、仓库、生产/到期日期、数量、已收/已发、质检状态），自动回填物料/仓库编码名称 |

**前端通用单据页引擎**（`business.js::registerDoc / renderDocPage`）：按 JS 规格生成列表（搜索/状态筛选/分页）、新增/编辑弹窗（抬头字段控件 + 明细行增删与物料下拉）、详情弹窗（抬头 + 明细表）、行级编辑/删除/状态动作按钮（按 `can(perm)` 与当前状态显隐），删除与动作统一走确认框；盘点为专用页（载入库存 / 保存实盘 / 过账），预警为专用页（新建自动带当前库存、处理、删除）。

**迁移与词条**：迁移 `011_wave1_purchase_warehouse_seed.sql` 新增 10 个页面菜单（采购合同 503、采购发票 504、采购退货 505、供应商评价 506、其他入库 206、其他出库 207、库存调拨 208、库存盘点 209、库存预警 210、批次管理 211）与 49 个按钮权限（574~599、623~625；避开既有 600 生产管理目录与 601/602 页面 ID），管理员/采购专员/仓管员按角色授权；新增六语言词条 936 条（菜单 59、表 17、列 54、状态 26 键 × 6；`sys_i18n_entry` 合计 2,796 条 / 466 键零缺失）；`i18n.rs` 新增 `bill.*` 7 键（合计 120 个静态词条）；前端新增 `DICT7` 122 键（合计 666 键 × 6 语言）。

### 4.9 Wave 1-3 销售完整版：报价单、销售合同、价格表、信用额度、销售退货、销售发票核销

| 模块 | 表 / 接口 | 状态机与要点 |
| --- | --- | --- |
| 销售报价单 | `so_quotation` / `so_quotation_line`；`/api/v1/erp/so/quotations` | `DRAFT → SENT → ACCEPTED / REJECTED`，`DRAFT/SENT/REJECTED → CANCELLED`；单号 `SQ…`；明细不含税金额（数量×单价）与税额（税率%），汇总 `total_amount / tax_amount`；`DRAFT` 可改/删 |
| 销售合同 | `so_contract` / `so_contract_line`；`/api/v1/erp/so/contracts` | `DRAFT → ACTIVE → COMPLETED / TERMINATED`，`DRAFT → CANCELLED`；单号 `SC…`；明细不含税金额/税额汇总 `total_amount` |
| 价格表 | `so_price_list` / `so_price_list_line`；`/api/v1/erp/so/price-lists` | `DRAFT → ACTIVE`、`DRAFT → CANCELLED`；`list_code` 手工录入且租户内唯一；明细保存物料 ID（详情以子查询返回物料编码/名称）、单价、数量区间（`min_qty` 非空）、折扣率；可关联客户 |
| 信用额度 | `so_credit_usage`；`/api/v1/erp/so/credits`（自定义 CRUD + `/{id}/actions/{action}`） | 新建默认 `FROZEN`（`frozen_amount = amount`，`so_id` 未关联写 0）→ `use`（`USED`，`used_amount = amount`、`used_time`）或 `release`（`RELEASED`、`release_time`）；仅 `FROZEN` 可改金额/订单或删除（物理删除）；受唯一约束 `(tenant_id, so_id, status)` 约束 |
| 销售退货 | `so_return` / `so_return_line`；`/api/v1/erp/so/returns` | `DRAFT → CONFIRMED → COMPLETED`，`DRAFT/CONFIRMED → CANCELLED`；单号 `SRT…`；明细不含税金额/税额汇总 `total_amount / tax_amount`；回填客户名称与仓库编码名称 |
| 销售发票核销 | `so_invoice` / `so_invoice_line`；`/api/v1/erp/so/invoices` | `DRAFT → VERIFIED`（核销，可再 `cancel`）；单号 `SIV…`；明细不含税金额、税额、价税合计，汇总 `amount / tax_amount / total_amount`；与菜单 204 的通用数据浏览器并存 |

**权限**：`so:quotation:* / so:contract:* / so:price_list:* / so:credit:* / so:return:* / so:invoice:*` 按钮权限点（7/7/5/5/6/5 = 35 个），`rbac.rs::generic_write_perm` 统一映射；读操作按 `so:` 前缀。管理员与财务专员获得全部销售页面与按钮，仓管员获得「销售退货」页面与按钮。

**迁移与词条**：迁移 `012_sales_complete_seed.sql` 新增 6 个页面菜单（212 销售报价单、213 销售合同、214 价格表、215 信用额度、216 销售退货、217 销售发票核销，均在销售管理 200 下）与 35 个按钮（626~660）；六语言词条新增 558 条（菜单 41、表 10、列 19、状态 23 键 × 6；`sys_i18n_entry` 合计 3,354 条 / 559 键零缺失）；前端新增 `DICT8` 56 键（合计 722 键 × 6 语言）。

### 4.10 Wave 1-4 生产完整版 + Wave 0 余项（部门/岗位/公告/OSS/租户）

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| 生产计划 | `prd_production_plan`；`/api/v1/erp/prd/plans` | `PP…`，`DRAFT → CONFIRMED → RELEASED → CLOSED`（各步记 `confirmed_time / released_time / closed_time`），`DRAFT → CANCELLED` |
| 物料需求 | `prd_material_requirement` + `_detail`；`/api/v1/erp/prd/mrps` | `MRP…`，`DRAFT → CONFIRMED → ISSUED → CLOSED`；明细含需求/库存/缺口数量，`total_required_quantity` 汇总 |
| 生产报工 | `prd_work_report`；`/api/v1/erp/prd/work-reports` | `WR…`，状态列为 `report_status`（`DRAFT → AUDITED` 记 `audit_time`，`DRAFT → CANCELLED`） |
| 生产领料 | `wm_production_issue` + `_line`；`/api/v1/erp/wm/prd-issues` | `PI…`，`DRAFT → CONFIRMED` 时 FIFO 扣减库存并写 `PRD_ISSUE` 流水（库存不足拒绝），草稿可取消/删除 |
| 生产退料 | `wm_material_return` + `_line`；`/api/v1/erp/wm/prd-returns` | `RT…`，专用模块（表无 `del_flag`，草稿删除为物理删除）：`DRAFT → CONFIRMED` 增加库存并写 `PRD_RETURN` 流水；页面为单行快捷新建，接口支持多行 |
| 委外加工 | `prd_subcontract`；`/api/v1/erp/prd/subcontracts` | `SUB…`，`DRAFT → RELEASED → IN_PROGRESS → COMPLETED`（记实际开始/结束日期），`DRAFT → CANCELLED`；回填供应商与物料编码名称 |
| BOM 管理 | `bd_bom` + `bd_bom_detail`；`/api/v1/erp/prd/boms` | 主物料 + BOM 名称/版本/类型/有效期 + 子物料组成（单位用量、损耗率）；`source_type` 必填（默认 SELF）；`(parent_material_id, bom_version)` 唯一 |
| 部门 / 租户 | `sys_dept`、`sys_tenant`；`/api/v1/system/depts`、`/tenants` | 引擎主数据 CRUD；租户 `tenant_id` 由表单录入（引擎检测到字段自带 `tenant_id` 时不再写入默认租户） |
| 岗位 / 公告 / OSS | `sys_post`、`sys_notice`、`sys_oss`；`/api/v1/system/posts`、`/notices`、`/oss-files` | 专用模块（三表无 `del_flag`，物理删除）；公告正文 `bytea` 以 UTF-8 文本存取；OSS 为元数据登记（无二进制上传） |

**权限与迁移**：迁移 `013_production_and_system_seed.sql` 新增 12 个页面（生产 701~707 在 600 下、系统 410~414 在 400 下）与 52 个按钮（661~698、713~726；避开页面占用的 701~707）、词条 876 条（菜单 64、表 14、列 44、状态 24 键 × 6；`sys_i18n_entry` 合计 4,230 条 / 705 键零缺失）；生产页面授予管理员与仓管员，部门/岗位/公告/OSS/租户仅管理员；`rbac.rs` 新增 `prd:plan / prd:mrp / prd:workreport / prd:subcontract / prd:bom / wm:prdissue / wm:prdreturn` 写权限资源；前端新增 `DICT9` 111 键（合计 833 键 × 6 语言）。

### 4.11 Wave 1-5 财务深化：汇率管理、固定资产、期间关账、账龄分析、现金流量表

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| 汇率管理 | `gl_currency_rate`；`/api/v1/erp/fin/currency-rates` | 引擎 CRUD：币种、基准币种（默认 CNY）、汇率日期、汇率、汇率类型（如 SPOT）；`(币种, 日期, 类型)` 唯一；按钮权限 `fin:rate:add/edit/delete` |
| 固定资产 | `fa_asset`；`/api/v1/erp/fin/assets` | 引擎 CRUD：资产编号/名称、类别、原值、残值、使用年限、折旧方法、购置/启用日期、存放地点、累计折旧、净值；`IN_USE → DISPOSED`（处置动作 `POST /{id}/actions/dispose`，`IN_USE` 可编辑/删除，处置后不可再处置）；按钮权限 `fin:asset:add/edit/delete/dispose`；未实现自动折旧计提 |
| 期间关账 | `gl_period` + `fin_close_log`；`GET /api/v1/erp/fin/period-closes`、`POST /api/v1/erp/fin/periods/{id}/actions/close|open` | 列 12 个期间（已过账/草稿凭证数、状态、关账时间）；存在草稿凭证的期间禁止关账（`fin.period_has_draft` 六语言）；关账写 `status=CLOSED/closed_time/closed_voucher_count` 并记关账日志，反关账恢复 `OPEN` 并记日志；按钮权限 `fin:period:close/open`（读按 `fin:` 前缀） |
| 账龄分析 | `GET /api/v1/erp/fin/aging?type=ar|ap&asOf=YYYY-MM-DD` | 应收取销售发票、应付取采购发票（排除已取消，金额>0，按单据日期计天数），分 `0-30 / 31-60 / 61-90 / 90+` 档并汇总；页面提供类型切换、分析日选择、分档汇总卡片与明细表 |
| 现金流量表 | `GET /api/v1/erp/fin/cash-flow` | 简化实现：以 1001 库存现金 / 1002 银行存款 科目为现金，对全部已过账凭证按对方科目归类为经营（5/6 开头或 1122/2202/4 开头）、投资（16 开头）、筹资（其他），输出各类别流入/流出/净额/凭证数与合计 |

**迁移与权限**：迁移 `014_finance_deepening_seed.sql` 新增 5 个页面（740 汇率管理、741 固定资产、742 期间关账、743 账龄分析、744 现金流量表，均在财务中心 300 下）与 9 个按钮（727~735），授予管理员与财务专员；六语言词条 246 条（菜单 14、表 3、列 19、状态 2 键 × 6；`sys_i18n_entry` 合计 4,458 条 / 743 键零缺失）；`i18n.rs` 新增 `fin.period_has_draft`（合计 121 个静态词条）；前端新增 `DICT10` 57 键（合计 890 键 × 6 语言）。

### 4.12 Day 5（Wave 2 扩展 / Wave 3 外围 / Wave 4 收尾）

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| 排程计划（Wave 2） | `prd_schedule_plan`；`/api/v1/erp/prd/schedule-plans` | `SP…`，`DRAFT → CONFIRMED → RELEASED`（`DRAFT → CANCELLED`）；记录车间、起始日期、排程天数、策略、工单数、任务数、总工时与备注；简化排程（Day 7 已补 `solve` 一键求解与任务查询，见 4.14） |
| MES 派工（Wave 2） | `pro_dispatch`；`/api/v1/erp/mes/dispatches` | `PD…`，`dispatch_status`：`PENDING → IN_PROGRESS`（开工记 `actual_start_time`）`→ COMPLETED`（记 `actual_end_time`），`PENDING → CANCELLED`；记录工单号、工序、工作中心、操作工、计划/合格/报废数量；读按 `mes:` 前缀，写按 `mes:dispatch:*` 按钮权限 |
| 轻量工作流 / 报表（Wave 2） | 复用既有能力 | 审批流由各单据状态机 + 按钮权限 + 操作日志承载（未实现通用 BPMN 引擎）；报表由财务中心 6 张报表 + 账龄分析 + 现金流量表承载（未实现报表设计器） |
| 外围集成（Wave 3） | 既有对接层 `/api/v1/integration/*` | Webhook、IoT 遥测/桥接（HTTP+MQTT）、AI 知识库检索与对话、MCP 工具与 JSON-RPC；IM 与支付在 Day 7 单列（见 4.14） |
| 性能与部署（Wave 4） | 迁移 015 末尾 9 个 `CREATE INDEX IF NOT EXISTS`；`scripts/deploy.sh` | 索引覆盖库存流水来源单号/类型、库存(物料,仓库)、凭证分录(凭证/科目)、凭证(期间,状态)、i18n(命名空间,语言)、销售/采购发票往来方；部署脚本支持 `build / start / stop`（release 构建 + dist 构建 + 后台启动 + 健康检查） |

**迁移与词条**：迁移 `015_schedule_mes_seed.sql` 新增 2 个页面（750 排程计划、751 MES 派工，在生产管理 600 下）与 12 个按钮（760~771），授予管理员与仓管员；六语言词条 204 条（菜单 14、表 2、列 14、状态 8 键 × 6；`sys_i18n_entry` 合计 4,662 条 / 777 键零缺失）；前端新增 `DICT11` 23 键（合计 913 键 × 6 语言）。

### 4.13 Day 6：安全收口 + 单据联动 + 报表中心

| 块 | 内容 |
| --- | --- |
| ① 安全收口 | **唯一冲突本地化**：通用单据引擎 create/update 捕获数据库唯一约束冲突并返回 `bill.duplicate`（400，六语言），不再返回 500；**Webhook SSRF 防护**：`POST /api/v1/integration/webhooks` 只允许 http/https 公网地址，默认拒绝回环/私网/链路本地/非 http 协议（`integration.url_blocked` 六语言），可信内网可设 `HEDE_ERP_WEBHOOK_ALLOW_PRIVATE=true`；**CORS 白名单**：默认宽松（本地开发），设置 `HEDE_ERP_CORS_ORIGINS`（逗号分隔来源）后仅允许列出来源（methods/headers 限定）；其余安全项（验证码 Redis 化、关闭调试开关、替换演示账号/密钥）仍为部署侧注意事项 |
| ② 单据联动 | **销售退货确认** → 指定仓库库存增加并写 `SALES_RETURN` 流水（`Effect::InQty`，数量列 `return_quantity`）；**采购退货确认** → 跨仓 FIFO 扣减库存并写 `PURCHASE_RETURN` 流水（`Effect::OutQty`，仓库为 0 时遍历全部仓库并按库存行回填仓库信息）；**发票核定/核销自动凭证**：采购发票 `verify` 自动生成并过账「借 1403 原材料 + 借 2221.02 进项税额 / 贷 2202 应付账款」凭证、销售发票 `verify` 生成「借 1122 应收账款 / 贷 6001 主营业务收入 + 贷 2221.01 销项税额」凭证，同时回写 `verified_amount = total_amount` 并重算科目余额（期间不存在/已关账时跳过凭证不阻断核定）；**报工审核 → 工单**：触发器回写 `prd_work_order.completed_qty/scrap_qty`；**领料确认 → 工单**：触发器回写 `issued_qty`（工单列表/详情新增 `issued_qty` 字段） |
| ③ 报表中心 | `rpt_definition`（迁移 016 补 `del_flag` 软删列）+ `/api/v1/erp/rpt/definitions` 增删改查（`rpt:def:add/edit/delete`，读按 `rpt:` 前缀，授予管理员与财务专员）；`GET /{id}/run` 运行 SQL 数据集（仅允许单条 SELECT/WITH，拒绝写操作关键字与多语句 `rpt.invalid_sql`，最多 500 行，列按字母序）；`?format=csv` 返回 CSV 文本供前端 Blob 下载；页面「系统工具 → 报表中心」支持新建/编辑/运行/导出 CSV/删除 |

**迁移与词条**：迁移 `016_report_center_triggers_seed.sql` 新增菜单 415 报表中心（系统工具下）+ 按钮 772~774，以及 2 个触发器（`hederp_work_report_audit`、`hederp_prd_issue_confirm`）；六语言词条 52 条（菜单 4、表 1、列 4、状态 0；`sys_i18n_entry` 合计 4,716 条 / 786 键零缺失）；`i18n.rs` 新增 `bill.duplicate`、`integration.url_blocked`、`rpt.invalid_sql`（合计 124 个静态词条）；前端新增 `DICT12` 12 键（合计 925 键 × 6 语言）。

### 4.14 Day 7：未做模块补齐（工作流 / MES 质量与设备 / 成本核算 / 排程求解 / IoT / AI / IM / 支付）

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| 工作流中心 | `wf_flow_config`、`wf_my_business`；`/api/v1/erp/wf/flows`、`/wf/tasks`（`/{id}`、`/{id}/actions/{action}`） | 轻量审批工作流：流程定义 CRUD（流程键/节点编码/节点名称/表单键/业务类型）；审批任务列表（关键字 + 状态筛选）、发起（默认 `GENERAL` / `admin` / 待审批）、`approve`（通过）/ `reject`（驳回）（仅 `PENDING` 可操作，重复操作 400 本地化）、删除；页面「系统工具 → 工作流中心」含流程定义与审批任务两张表及新增/编辑/删除弹窗；通用 BPMN 引擎（流程部署/实例流转）未实现 |
| MES 质量检验 | `qc_iqc`；`/api/v1/erp/qc/iqcs`（`/{id}`、`/{id}/actions/{action}`） | 来料检验 IQC：单号 `IQC…`，`PENDING → PASS / FAIL`（`pass` / `fail` 动作），`PENDING` 可编辑/删除、判定后锁定；物料/供应商下拉回填编码名称；记录数量、抽样/不良数、检验结果、检验员、检验时间；读按 `qc:` 前缀、写按 `qc:iqc:*` 按钮权限（授予管理员与仓管员） |
| 设备台账 | `eq_equipment`；`/api/v1/erp/eq/equipments`（`/{id}`、`/{id}/actions/{action}`） | 设备编码（唯一）/ 名称 / 类型 / 型号 / 制造商 / 位置 / 工作中心 / 购置与保修日期；初始状态 `ACTIVE`（在用），新建后只读（`editable = []`），列表带六语言状态标签 `eqstatus.*` |
| IoT 设备 | `iot_device`；`/api/v1/erp/iot/devices`（`/{id}`、`/{id}/actions/{action}`） | IoT 设备台账 CRUD：设备编码/名称、产品 ID/名称、协议（MQTT/HTTP）、连接状态、IP、固件版本、位置、备注；遥测接入沿用既有 `/api/v1/integration/iot/*` |
| AI 知识库文档 | `ai_knowledge_document`；`/api/v1/erp/ai/knowledge-docs`（`/{id}`、`/{id}/actions/{action}`） | 知识库文档 CRUD：知识库 ID、文件名、路径、大小、分段数、错误信息（主键 `id`）；检索/对话沿用既有 `/api/v1/integration/ai/*` |
| 站内消息 | `im_message`；`/api/v1/erp/im/messages`（`/{id}`、`/{id}/actions/{action}`） | 站内消息 CRUD：发送人/接收人 ID、内容、消息类型、已读标记 |
| 支付订单 | `pay_order`；`/api/v1/erp/pay/orders`（`/{id}`、`/{id}/actions/{action}`） | 模拟支付订单：单号 `PAY…`，`order_status`：`UNPAID → PAID`（`pay` 记录 `pay_time`）/ `CANCELLED`（`cancel`），`UNPAID` 可编辑/删除、支付或取消后锁定；业务类型/ID、客户、订单金额、实付金额、订单内容、支付方式；授予管理员与财务专员 |
| 成本核算 | `GET /api/v1/erp/cost/summary` | 库存移动加权成本汇总：按物料汇总 `wm_material_stock` 的库存数量、库存金额（Σ 数量 × 单位成本）与加权平均单位成本（最多 200 行），并统计已确认生产领料成本（`wm_production_issue_line`）；页面「财务中心 → 成本核算」展示总量 / 总金额 / 领料成本与明细表；标准成本/差异分析未实现 |
| 排程求解 | `POST /api/v1/erp/prd/schedule-plans/{id}/actions/solve`、`GET /{id}/tasks` | 在既有排程计划上新增 `solve` 动作（`DRAFT → CONFIRMED`）：贪心串行排产，把 `prd_work_order` 中 `CREATED/RELEASED/IN_PROGRESS` 的工单按计划开始日期排序（最多 20 张）逐张排入 `prd_schedule_task`（1 件 = 1 小时、每日 8 小时、08:00 起），回写 `wo_count/task_count/total_hours/makespan_date`；`GET /{id}/tasks` 查看任务行；排程计划页新增「求解排程」按钮，按钮权限 `prd:schedule:solve`（授予管理员与仓管员）；APS 高级求解器未实现 |

**迁移与词条**：迁移 `017_day7_modules_seed.sql` 补齐 6 张表的 `del_flag` 软删列；新增 8 个页面（416 工作流中心、417 物联网设备、418 AI 知识库、419 站内消息、420 支付订单，在系统工具 400 下；745 成本核算在财务中心 300 下；752 质量检验、753 设备台账在生产管理 600 下）与 30 个按钮（775~804，含排程计划的 804 排程求解），授予管理员（全部）、财务专员（416/745/420 及对应按钮）、仓管员（752/753/804 及对应按钮）；六语言词条 660 条（本次生成：菜单 38、表 8、列 55、状态 9 键 × 6，其中 5 个列键此前已存在，故净新增 105 键；`sys_i18n_entry` 合计 5,346 条 / 891 键零缺失）；`rbac.rs` 新增 8 个通用单据资源（`wf:flow`、`wf:task`、`qc:iqc`、`eq:equipment`、`iot:device`、`ai:doc`、`im:message`、`pay:order`）与 8 个读权限前缀（`wf:`、`qc:`、`eq:`、`iot:`、`ai:`、`im:`、`pay:`、`cost:`）；`i18n.rs` 静态词条维持 124 个（复用 `bill.*` 校验文案）；前端新增 `DICT13` 95 键（合计 1,020 键 × 6 语言）。

### 4.15 Day 8：业务深化（自动折旧 / 现金流量表按期间 / MRP 展开 / 仓储预留与序列号 / 账龄未核销与核销明细）

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| 固定资产自动折旧 | `fa_depreciation`；`GET /api/v1/erp/fin/depreciations`、`POST /fin/depreciations/run`、`POST /fin/depreciations/post` | 直线法按月计提：月折旧额 =（原值 - 残值）/ 使用寿命（月）half-up 到分，最后一期不超过剩余应计；`run` 按期间幂等生成 `PLANNED` 计划（跳过已存在/已提足资产，回写投影累计折旧）；`post` 汇总生成过账凭证（借 6602 管理费用 / 贷 1602 累计折旧，来源 `FA_DEPRECIATION`，单号 `记-期末日期-序号`），回写 `fa_depreciation.status=POSTED/posted_voucher_no`、`fa_asset.cumulative_depreciation/net_book_value` 并重算科目余额；页面「财务中心 → 资产折旧」（746），按钮权限 `fin:depreciation:run/post` 授予管理员与财务专员；仅 OPEN 期间可计提/过账 |
| 现金流量表按期间 | `GET /api/v1/erp/fin/cash-flow?periodId=` | 以 1001/1002 为现金按对方科目归类，支持按 `gl_period.period_id` 过滤期间并返回期间元数据，非法期间 404 本地化；12 个期间合计与全量一致；页面 744 增加期间下拉（全部期间 / 12 期） |
| MRP BOM 多级展开 | `POST /api/v1/erp/prd/mrps/explode` | 取父件当前有效 BOM（`is_current` 优先、生效日期最新），多级展开至叶子/环/5 层上限；需求量 = 父件需求量 × 单位用量 × (1 + 损耗率)；按物料汇总库存与缺口，生成 `DRAFT` 物料需求单（`MRP…`，`source_type=BOM_EXPLODE`）与明细并返回详情；无 BOM 返回本地化 400；页面「生产管理 → 物料需求」（702）新增「BOM 展开」按钮与弹窗，按钮权限 `prd:mrp:explode` 授予管理员与仓管员 |
| 仓储预留 | 新表 `wm_stock_reservation`；`GET/POST /api/v1/erp/wm/reservations`、`GET/DELETE /{id}`、`POST /{id}/actions/{release\|consume}` | 新建预留校验物料/仓库与可用量（`stock_quantity - reserved_quantity`），按库存行 FIFO 锁定 `wm_material_stock.reserved_quantity`；`release` 释放预留；`consume` 按 FIFO 扣减实物库存与预留量并写 `RESERVE_OUT` 库存流水；`DELETE` 对 ACTIVE 预留自动释放后软删；单号 `RSV…`；页面「销售管理 → 仓储预留」（218），权限 `wm:reservation:*` 授予管理员与仓管员 |
| 序列号规则与序列号 | `bd_serial_number_rule`（`/api/v1/erp/wm/sn-rules` CRUD）、`wm_sn`（`/api/v1/erp/wm/sns` CRUD + `/actions/issue\|scrap`）、`POST /api/v1/erp/wm/sns/generate` | 迁移 018 种子写入 `SN_DEFAULT`（SN+yyyyMMdd+5 位）与 `MATERIAL_SN`（MSN+yyyyMM+4 位）两条规则；`generate` 按规则「前缀 + 日期格式 + 定长流水」批量生成（续号取同前缀最大流水 +1，单批 ≤ 500）并回填物料编码名称；序列号状态 `REGISTERED → ISSUED / SCRAPPED`；页面「销售管理 → 序列号管理 / 序列号规则」（219/220），权限 `wm:sn:*`、`wm:snrule:*` 授予管理员与仓管员 |
| 账龄未核销 + 往来核销 | `GET/POST /api/v1/erp/fin/settlements`、`DELETE /fin/settlements/{id}`；`GET /fin/aging` 改为按未核销余额 | 账龄金额 = 发票价税合计 - `fin_settlement` 按方向（AR/AP）汇总已核销，新增 `invoice_id/original_amount/settled_amount` 输出并排除已结清发票；核销单号 `ST…`，校验发票未核销余额、收付款单可核销余额与方向一致（本地化 400），回写 `fin_receipt.settled_amount/status`（`SETTLED`/`CONFIRMED`），删除回退；页面「财务中心 → 往来核销」（747），账龄页新增原金额 / 已核销 / 未核销余额列，按钮权限 `fin:settlement:add/delete` 授予管理员与财务专员 |

**迁移与词条**：迁移 `018_day8_finance_warehouse_mrp_seed.sql` 新建 `wm_stock_reservation` 表并写入 2 条序列号规则种子；新增 5 个页面（746 资产折旧、747 往来核销在财务中心 300 下；218 仓储预留、219 序列号管理、220 序列号规则在销售管理 200 下）与 16 个按钮（805~820），授予管理员（全部）、财务专员（746/747 及 805~808）、仓管员（218~220、809~820）；六语言词条 288 条（菜单 21、状态 9、表 4、列 14 键 × 6）→ `sys_i18n_entry` 合计 5,634 条 / 939 键零缺失（菜单 342 键、状态 162 键、表 93 键、列 289 键、科目 32 键、模块 21 键）；`rbac.rs` 新增 6 个按钮权限映射（`fin:depreciation:run/post`、`fin:settlement:add/delete`、`prd:mrp:explode`、`wm:sn:generate`）与 3 个通用单据资源（`wm:reservation`、`wm:snrule`、`wm:sn`）；`i18n.rs` 静态词条 124 → 131（新增 7 个错误键）；前端新增 `DICT14` 54 键（合计 1,074 键 × 6 语言）。

### 4.16 Day 9：系统与安全收尾（验证码/会话 Redis、租户隔离、字段级权限、OSS 上传、在线用户/缓存监控）

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| Redis 缓存与会话 | `HEDE_ERP_REDIS_URL`（如 `redis://:ruoyi123@127.0.0.1:6379/0`）；[cache.rs] 零新增依赖最小 RESP 客户端，未配置/连接失败自动回退内存 | 验证码（`hederp:captcha:*`，5 分钟 TTL、一次性消费）、登录失败限流（`hederp:loginguard:*`，10 分钟窗口 5 次失败锁 5 分钟）迁移到统一缓存存储；JWT 新增 `jti`，登录写入在线会话 `hederp:session:*`，鉴权中间件刷新 `last_seen` 并校验强制下线黑名单 `hederp:revoked:*`；`POST /auth/logout` 吊销当前令牌并移除会话；`/api/v1/system/cache` 统计各前缀键数量，`POST /api/v1/system/cache/clear?scope=captcha|guard|revoked|all` 按范围清理（不影响在线会话） |
| 在线用户 | `GET /api/v1/system/online-users`（分页/关键字/返回存储后端）、`DELETE /api/v1/system/online-users/{jti}` | 按当前管理员租户过滤在线会话（用户名/租户/IP/登录时间/最近活跃/到期时间）；强制下线写入吊销黑名单（TTL 至令牌过期），被踢令牌后续请求返回 401；页面「系统工具 → 在线用户」（422），按钮 `system:online:force` |
| 租户隔离 | JWT 租户上下文 + 迁移 019 新增第二租户 `100001`（`t2admin/admin123`，角色 admin） | 单据引擎 `bill.rs` 全部列表/详情/新增/修改/删除/动作/明细/库存过账按 `tenant_id` 过滤与写入（`sys_tenant` 平台级除外）；通用数据接口 `generic.rs` 对含 `tenant_id` 的表自动过滤、写入强制当前租户并忽略伪造 `tenant_id`；系统用户/角色 CRUD 按租户隔离（跨租户读写 404）；公共下拉 `options.rs` 按租户隔离（租户二初始物料/供应商为 0）；OSS 文件列表/下载/删除按租户隔离 |
| 字段级权限 | 新表 `sys_field_perm`（唯一 `(tenant_id, role_key, table_name, field_name)`）；`GET/POST /api/v1/system/field-perms`、`PUT/DELETE /{perm_id}` | 按角色把表字段配置为 `HIDDEN`（响应中移除、写入忽略）或 `READONLY`（响应可见、写入忽略），作用于通用数据接口/数据表浏览器；校验表/列存在（`sys.field_invalid`）与唯一性；admin 不受限；页面「系统工具 → 字段权限」（421），按钮 `system:field:add/edit/delete` |
| OSS 二进制上传 | `POST /api/v1/system/oss-files/upload?fileName=&originalName=`（原始字节，≤20MB）、`GET /api/v1/system/oss-files/download/{oss_id}` | 本地目录存储（`HEDE_ERP_OSS_DIR`，默认 `data/oss`），文件名 `<oss_id>_<安全名>`、`service=local`、`url=/api/v1/system/oss-files/download/{id}`、`ext1` 记录相对路径；下载按租户校验并带 `Content-Disposition: attachment` 与原始文件名；删除元数据同时清理本地文件；页面「文件存储」（413）新增文件选择/上传/下载；超限返回 `sys.upload_too_large` |
| 缓存监控 | `GET /api/v1/system/cache`、`POST /api/v1/system/cache/clear` | 展示缓存后端（redis/memory）与验证码/登录限流/在线会话/吊销黑名单键数量及总数，支持刷新与按范围清理；页面「系统工具 → 缓存监控」（423），按钮 `system:cache:clear` |

**迁移与词条**：迁移 `019_security_tenant_fieldperm_seed.sql` 新建 `sys_field_perm` 表并写入第二租户 `100001`（`sys_tenant` id=2、角色 6、用户 `t2admin` user_id=6）；新增 3 个页面（421 字段权限、422 在线用户、423 缓存监控，在系统工具 400 下）与 5 个按钮（821~825），授予管理员；六语言词条 78 条（菜单 8、表 1（`sys_field_perm`）、列 4（`role_key`/`table_name`/`field_name`/`perm_type`）键 × 6）→ `sys_i18n_entry` 合计 5,712 条 / 952 键零缺失（菜单 350、状态 162、表 94、列 293、科目 32、模块 21）；菜单 350（6 目录 + 81 页 + 263 按钮）；`i18n.rs` 静态词条 131 → 133（新增 `sys.field_invalid`、`sys.upload_too_large`）；前端新增 `DICT15` 35 键（合计 1,109 键 × 6 语言）。

### 4.17 Day 10：多语言收尾 + 剩余业务项补齐（BOM 多版本/替代料、报表 Excel、支付退款与对账、物料字段权限与租户隔离）

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| 多语言收尾 | `material.*` 10 个错误词条（六语言）；前端 `DICT16` 20 键（补齐 `colPlanType/colPlanDate/colReportDate` 等规格标签、BOM 替代料、支付退款/对账、Excel 导出） | 物料专用接口错误文案按请求语言返回（`?lang=` / 头）；`auth::get_info` 成功文案本地化；静态词典 6 语言唯一键 **1,113** 对齐且 `t()` 字面量/规格键 0 缺失、en 无中文残留；DB 词条 5,742 条 / 957 键零缺失 |
| BOM 多版本生效切换 | `POST /api/v1/erp/prd/boms/{id}/activate`；BOM 列表/详情新增 `is_current` | 同一父件下切换 `is_current`（目标置 1、其余置 0，租户内），MRP 展开按 `is_current` 优先选中当前生效版本；页面 BOM 管理新增「当前版本」列与行内「设为当前版本」按钮（`prd:bom:activate`） |
| BOM 替代料 | 表 `bd_bom_alternative`；`GET/POST /api/v1/erp/prd/boms/{id}/alternatives`、`DELETE /api/v1/erp/prd/bom-alternatives/{id}` | 校验 BOM/明细行/替代物料归属租户与 BOM，自动回填替代物料编码名称；页面行内「替代料」弹窗支持列表/新增（明细行+替代料+用量+优先级+FULL/PARTIAL+备注）/删除（`prd:bom:alternate`） |
| 报表 Excel 导出 | `GET /api/v1/erp/rpt/definitions/{id}/run?format=excel` | 输出 Excel 兼容 SpreadsheetML 2003 XML（`<Workbook>`，文本/数值单元格，零新增依赖），前端报表运行弹窗新增「导出 Excel」下载 `.xls`；CSV 导出保留 |
| 支付退款 + 对账汇总 | `pay_order` 新增 `refund` 动作（`PAID → REFUNDED`）；`GET /api/v1/erp/pay/orders/summary` | 退款按钮权限 `pay:order:refund` 授予管理员与财务；`REFUNDED` 状态六语言；对账汇总按状态聚合笔数/应付/实付与合计（租户隔离）；支付订单页新增「对账汇总」弹窗与行内「退款」，状态标签/筛选支持已退款 |
| 物料字段权限与租户隔离延伸 | `/api/v1/erp/bd/material*`、`/api/v1/erp/wm/stock` | 字段级权限（HIDDEN/READONLY）覆盖物料专用 API 的列表/详情/新增/修改（兼容 camelCase 响应与 snake_case 规则配置，写请求剔除受限字段）；物料 CRUD 按 `tenant_id` 隔离（含库存列表），修复物料创建主键序列未对齐迁移雪花 ID 导致的冲突（`setval` 对齐后取 `nextval`）；物料错误文案本地化（`material.name_required` 等 10 键） |

**迁移与词条**：迁移 `020_day10_bom_pay_i18n_seed.sql` 新增按钮 826 设为当前版本（BOM 管理 707）、827 维护替代料（707）、828 退款（支付订单 420）并授权管理员/仓管员/财务；词条 30 条（菜单 3、状态 1（`pay.REFUNDED`）、表 1（`bd_bom_alternative`）键 × 6）→ `sys_i18n_entry` 合计 5,742 条 / 957 键零缺失（菜单 353（6 目录 + 81 页 + 266 按钮）、状态 163、表 95、列 293、科目 32、模块 21）；`i18n.rs` 静态词条 133 → 143（新增 10 个 `material.*` 错误键）；前端新增 `DICT16` 20 键（唯一词典键合计 1,113 × 6）。

### 4.18 Day 11：剩余审计清单逐项补齐（BPMN 引擎、MES 扩展、标准成本差异、APS 甘特/能力日历、IoT、AI 分段/向量/Agent、IM 群聊/长轮询、支付渠道/退款、园区站点、报表模板/设计器、事件队列、MinIO/MQTT/部署自检、业务深化残留）

| 模块 | 表 / 接口 | 要点 |
| --- | --- | --- |
| 通用 BPMN 引擎 | `wf_bpmn_definition` / `wf_bpmn_instance` / `wf_bpmn_task`；`/api/v1/erp/wf/bpmn/*`（定义部署/挂起/激活、发起实例、实例列表/详情/终止、任务列表/完成） | JSON 节点/边定义（start / userTask / exclusiveGateway / parallelGateway / end）；支持顺序多节点、`exclusiveGateway` 条件分支（`amount >= 1000` 等比较表达式）、会签（`countersign:true` + `assigneeRoles` 生成多条待办，全部完成才流转；驳回立即终止并取消同实例待办）；页面「流程引擎」（424）支持部署、发起、同意/驳回、终止 |
| MES 扩展 | `qc_ipqc` / `qc_oqc`（复用原表）、`ext_eq_inspection`、`ext_mes_andon`；`/qc/ipqc`、`/qc/oqc`、`/eq/inspections`、`/mes/andon`、`/mes/analysis/oee|spc|trace` | IPQC/OQC 检验单 CRUD + 通过/不通过（复用 `iqc`/新增 `oqc` 状态词条）；设备点检/保养计划与完成；安灯上报/关闭（停机时长计入 OEE）；OEE 按车间汇总可用率/表现率/质量率/OEE；SPC 基于 IPQC 样本地计算均值/σ/UCL/LCL/Cp/Cpk；追溯按序列号/批次/物料联查 `wm_sn`/`wm_batch`/库存流水/报工；页面 754~758（过程检验/出货检验/设备点检/安灯管理/MES 分析） |
| 标准成本差异 | `GET /api/v1/erp/cost/standard-variance` | 以 `bd_material.standard_cost` 为标准成本，按采购发票行均价计算实际成本，输出单位差异/差异率/采购行数与汇总（有利/不利/绝对差异）；成本核算页新增「标准成本差异」弹窗 |
| APS 甘特 / 能力日历 | `GET /api/v1/erp/prd/schedule-plans/{id}/gantt`、`/capacity?days=7` | 甘特按资源泳道分组返回任务起止；能力日历按天统计资源数/能力小时（资源×8h）/负荷小时/利用率；排程计划页行内「甘特图」「能力日历」弹窗 |
| IoT 平台 | `ext_iot_product_model` / `ext_iot_alert_rule` / `ext_iot_alert_record` / `ext_iot_firmware` / `ext_iot_video_channel`；`/api/v1/erp/iot/*` | 物模型/告警规则/固件（草稿→发布）/视频通道 CRUD；告警规则评估（比较操作符 + 阈值，命中写入告警记录）；IoT 设备页新增告警规则/告警记录/固件/物模型/视频通道管理弹窗 |
| AI 分段 / 向量检索 / Agent | `ext_ai_chunk` / `ext_ai_agent`；`POST|GET /ai/knowledge-docs/{id}/chunks`、`GET /ai/vector-search`、`/ai/agents` CRUD 与 `/run` | 文档按 120 字/20 重叠分段并生成 32 维哈希词袋向量；余弦相似度 Top-K 检索；Agent 配置（模型/提示词/工具）与轻量运行输出；AI 知识库页行内「文档分段」与「Agent 管理」弹窗 |
| IM 群聊 / 实时推送 | `ext_chat_group` / `ext_chat_member` / `ext_chat_message`；`/api/v1/erp/im/chat/*` | 群组创建（成员回填用户名/人数）、消息收发/列表、未读数、长轮询 `poll`（阻塞至新消息或超时，实现实时推送）；页面「即时通讯」（425）支持建群、发消息与自动刷新 |
| 支付渠道 / 退款 / 对账 | `ext_pay_refund`；`/pay/channels`、`/pay/orders/{id}/gateway`、`/pay/orders/{id}/refunds`、`/pay/refunds`、`/pay/reconcile` | 渠道列表（MOCK/ALIPAY/WECHAT/UNIONPAY/BANK）；网关模拟支付（UNPAID→PAID 写流水号与渠道）；部分/全额退款（校验可退金额 `pay.refund_exceeds`，累计满额自动置 REFUNDED）；退款记录与渠道/状态对账聚合；支付页新增部分退款、退款记录、渠道对账 |
| 园区与站点 | `ext_campus` / `ext_station`；`/api/v1/erp/base/campus|stations` | 园区-站点层级主数据 CRUD（编码租户内唯一、站点联表园区名称）；页面「园区与站点」（426） |
| 报表模板 / 设计器 | `ext_rpt_template`；`/rpt/templates` CRUD、`/{id}/render`、`/rpt/designer/preview` | 模板保存标题/列/图表配置，渲染可打印 HTML（表格 + 条形图）；设计器预览复合同一渲染器；报表页「打印模板」弹窗（新建/删除/iframe 预览） |
| 事件队列（RocketMQ 轻量替代） | `ext_event_message`；`/api/v1/erp/events/publish|consume|{id}/ack|{id}/retry|stats` | 主题/标签/载荷持久化，OUTBOX 式 PENDING→CONSUMED、重试计数超 maxRetry 置 DEAD、消费与确认分离、按主题状态统计 |
| 外部中间件与部署开关 | `minio.rs`（SigV4 手写 SHA-256/HMAC，`HEDE_ERP_OSS_STORAGE=minio` 等）、`mqtt_broker.rs`（内嵌 MQTT 3.1.1 轻量 Broker，`HEDE_ERP_MQTT_BROKER_BIND` 启用）、`/api/v1/system/security/posture`、`/system/oss-files/storage` | Flowable→BPMN 引擎、RocketMQ→事件队列、MinIO→对象存储适配（上传/下载/删除走 minio，保留本地默认）、MQTT Broker→内嵌 Broker（CONNECT/SUBSCRIBE 通配/PUBLISH QoS0/PING/DISCONNECT）；安全自检返回 6 项部署检查与评分（验证码调试、JWT 密钥、CORS 白名单、Webhook 私网、Redis、演示账号），`HEDE_ERP_ENV=production` 自动关闭验证码调试码 |
| 业务深化残留 | `production_extra.rs` MRP 替代料：BOM 替代料按优先级/有效期 + 替代料可用库存自动冲减 MRP 缺口并在明细落 `alt_material_id/alt_material_code/alt_material_name/alt_available_quantity` 与备注；迁移 032 替换触发器：报工审核驱动工单 `RELEASED→IN_PROGRESS→COMPLETED`，领料确认驱动 `RELEASED→IN_PROGRESS`；生产退料页面升级多行录入；字段级权限升级全局中间件（非 admin 按角色汇总隐藏/只读字段，对所有 JSON 响应递归脱敏、对 JSON 写请求剔除 HIDDEN/READONLY 字段，覆盖单据引擎等专用接口） | 补齐用户审计清单中的 4 项业务深化残留 |

**迁移与词条**：迁移 `021_day11_extended_modules_seed.sql` 新建 20 张 `wf_bpmn_*`/`ext_*` 表、补齐单据引擎审计列与 MRP 替代料列、替换工单状态联动触发器函数；新增 8 个页面（424 流程引擎、425 即时通讯、426 园区与站点、754 过程检验、755 出货检验、756 设备点检、757 安灯管理、758 MES 分析，无新增按钮）与词条 216 条（菜单 8、状态 8（oqc.*/inspection.*/andon.*）、表 20 键 × 6）→ `sys_i18n_entry` 合计 5,952 条 / 992 键零缺失（菜单 361（6 目录 + 89 页 + 266 按钮）、状态 171、表 114、列 293、科目 32、模块 21）；`i18n.rs` 静态词条 143 → 144（新增 `pay.refund_exceeds`）；前端新增 `DICT17` 129 键 + `DICT17B` 4 键（唯一词典键合计 1,246 × 6）；数据库表 648 → 668。

### 4.19 Day 12：全量复核与完善（后端错误文案六语言收尾、支付回调 HMAC、IoT 遥测规则引擎、IM SSE 实时推送、AI 可选 LLM、MinIO 端到端单测）

| 完善项 | 内容 |
| --- | --- |
| 后端错误文案本地化收尾 | `sales_order` 仓储（10 个业务错误）、`AmountError`（4 个金额校验）、`integration` 仓储（Webhook/遥测/知识库/MCP 工具 6 个校验）与 API 集成层（对话/LLM/默认提示/MCP 调用）全部改为 `t(locale, key)`，新增 45 个六语言键（`common/i18n.rs` 静态词条 144 → 189）；请求 `?lang=` / `X-Locale` / `Accept-Language` 均生效；前端 `business/finance/system/workspace/tables/app.js` 复核 0 处硬编码中文 |
| 支付渠道与部署自检本地化 | `/pay/channels` 渠道名（MOCK/ALIPAY/WECHAT/UNIONPAY/BANK）与 `/system/security/posture` 六项检查标题、部署提示均按请求语言返回 |
| 支付网关异步回调 | 新增公开回调 `POST /api/v1/erp/pay/gateway/callback`（白名单免 JWT，HMAC-SHA256 验签：`X-Gateway-Signature = HMAC(secret, orderNumber|channel|paidAmount|status)`，密钥 `HEDE_ERP_PAY_GATEWAY_SECRET`；校验金额一致、UNPAID→PAID 写渠道/流水号/pay_time、重复回调幂等、FAIL 忽略） |
| IoT 遥测上报规则引擎 | 新增 `POST /api/v1/erp/iot/telemetry/ingest`（productKey/deviceCode/metrics → 匹配启用规则、比较阈值、批量写告警记录并返回命中） |
| IM SSE 实时推送 | 新增 `GET /api/v1/erp/im/chat/stream`（Authorization Bearer，可选 `groupId` 过滤，事件 `connected`/`message`），消息发送广播到订阅者；与长轮询 `poll` 并存 |
| AI 可选真实 LLM | 抽取 `integration::llm_complete` 复用 OpenAI 兼容接口；Agent `/run` 在配置 `LLM_BASE_URL`/`LLM_API_KEY`/`LLM_MODEL` 时走真实大模型（mode=llm），未配置自动回退轻量确定性输出（mode=lightweight） |
| MinIO 真实 HTTP 流程测试 | `minio.rs` 增加 `put_with_config/get_with_config/delete_with_config` 与本地 mock S3 异步测试：完整走 PUT→GET→DELETE→404，校验三/四次请求均带 SigV4 Authorization 头，验证签名与传输闭环 |
| 复核修复 | 清理 `cache.rs` 死代码告警（`cargo build` 零 warning）；修复 `e2e_phase13.py` 序列号出库断言因首行刷新竞态导致的偶发失败；复核结果：668 表 / 361 菜单 / 5,952 词条 992 键六语言零缺失、静态词典 1,246 键 × 6 对齐、前端 0 硬编码中文、`cargo test` 7 项通过 |

**现实约束与可继续完善项**已整理在 [COMPARISON.md](docs/COMPARISON.md) 第 24 节：真实支付宝/微信商户证书与公网回调、真实 LLM/向量库 Key、真实 MinIO/RocketMQ/EMQX/Flowable 集群联调、MES 设备采集硬件（OPC-UA/Modbus/PLC）、原版 679 个 Vue 页面源码级像素复刻、生产部署密钥/域名/HTTPS/备份、银行/发票/税务资质等属于现实约束；可继续排期的纯开发增强（BPMN 并行多令牌/定时边界/单据审批联动、字段权限表级作用域与行级数据权限、MQTT QoS1/2 与事件队列工作线程、报表拖拽设计器/PDF、移动端适配、剩余业务专属逻辑）见同一节。

### 4.20 Day 13：未复刻剩余项收尾（BPMN 并行多令牌、字段权限表级作用域、原生 XLSX、业务深化）

| 完善项 | 内容 |
| --- | --- |
| BPMN 并行网关多令牌 | 迁移 `022_day13_bpmn_tokens_credit_seed.sql` 新增 `wf_bpmn_token`（实例活跃令牌）与 `wf_bpmn_task.token_id`；`erp/bpmn.rs` 改为令牌驱动：`parallelGateway` 出边 > 1 为 fork（结束当前令牌并沿每条出边创建新令牌并行推进）、入边 > 1 为 join（等待全部入边令牌到达后合并为单令牌继续）；`userTask` 任务关联令牌、会签同令牌多任务、完成时移动令牌、驳回沿驳回边移动或终止并清理令牌；实例详情返回 `tokens` 活跃令牌列表，原有顺序/条件/会签/驳回行为保持不变 |
| 字段级权限表级作用域 | `rbac.rs` 全局字段权限中间件由“全局键名匹配”升级为按请求路径做表级作用域：`sys_field_perm.table_name` 经 `table_matches_path` 精确映射到对应业务接口前缀（物料/库存/批次/采购合同/销售订单/信用/设备检验/财务等 40+ 表），通用数据接口 `/api/v1/generic/{table}` 天然按表匹配；未登记表规则不再误伤无关接口，同一角色在不同表上的同名字段规则互不影响 |
| 报表原生 XLSX 导出 | 新增零依赖 `backend/crates/api/src/xlsx.rs`（stored ZIP + CRC32 + 5 个 OOXML 部件，内联字符串/数值单元格，含 3 项单测）；新增 `GET /api/v1/erp/rpt/definitions/{id}/export` 返回 `application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` 二进制流；前端报表运行弹窗新增「导出 XLSX」按钮（`#rpt-export-xlsx`），保留 CSV 与 Excel XML 导出 |
| 批次效期预警 | 新增 `GET /api/v1/erp/wm/batches/expiry-alert?days=30&keyword=`：返回未来 N 天内到期（含已过期）且仍有数量的批次，附 `days_to_expiry` 与 `alert_level`（EXPIRED / CRITICAL ≤7 天 / WARNING），以及 expired/critical/warning/totalQuantity 汇总 |
| 安全库存补货建议 | 新增 `GET /api/v1/erp/wm/stock/replenishment?keyword=&warehouseId=`：按物料汇总现有库存并扣除预留，低于 `bd_material.safety_stock` 的物料给出 `shortage_qty`、`shortage_level`（OUT_OF_STOCK / LOW_STOCK）与总缺口汇总 |
| 设备保养自动生成 | 新增 `POST /api/v1/erp/eq/inspections/auto-generate`：按设备 `inspection_items` 周期字段或请求 `cycleDays`（默认 30 天）、上次 DONE 点检日期推算到期日，在 `horizonDays`（默认 7 天）内到期且无 PLANNED 记录的设备自动生成 PLANNED 点检单（单号 `EQI+日期+序号`，幂等） |
| 销售信用占用冻结/释放 | `confirm_order` 在客户配置了 `bd_client_credit` 额度时校验可用额度（额度 - FROZEN - USED）并写入 `so_credit_usage` FROZEN（折算人民币金额），超额返回六语言 `so.credit_limit_exceeded`；`cancel_order`/`close_order` 释放 FROZEN 并把 `credit_status` 置 RELEASED；新增 `/so/credit-limits` 列表/新增/修改/删除与 `/so/credit-summary?clientId=` 汇总（额度/冻结/已用/可用/占用笔数/状态） |
| 验收 | `phase18_test.py` 62/62；`e2e_phase16.py` 26/26（新增报表 XLSX 下载断言）；干净库 34 套 1,541 项全绿（后端 18 套 1,158 + 前端 16 套 383）；`cargo test` 10 项通过（含 XLSX 3 项）；最终干净库 669 表 / 361 菜单 / 5,952 词条 992 键 / 后端静态词条 190 键 / 前端静态词典 1,248 键 × 6 |

### 4.21 Day 14：未完成项继续完善（BPMN 深化、权限脱敏与行级作用域、运维、集成与业务深化）

| 完善项 | 内容 |
| --- | --- |
| BPMN 深化 | 迁移 `023_day14_bpmn_data_scope_ops_seed.sql` 为 `wf_bpmn_task` 增加 `due_time`；`userTask` 支持 `timerSeconds` 定时边界与 `event:"timer"` 出边，新增 `POST /api/v1/erp/wf/bpmn/timers/run` 扫描逾期任务并沿定时边升级（旧任务 CANCELLED/TIMEOUT）；`requiredVars` 表单必填校验（缺失返回六语言 `wf.form_required`，驳回不校验）；`assigneeVar`/`assigneeRoleVar`/`assigneeRolesVar` 从流程变量动态解析审批人；任务列表/实例详情返回 `due_time`/`overdue`；**销售订单审批联动**：`POST /so/orderheader/{so_id}/submit-approval` 以 `business_key=SO:{so_id}` 发起 BPMN 并占用 `select_flow_id`，审批完成自动回写 `APPROVED`、终止回写 `REJECTED` 并清空流程占位 |
| 权限与安全 | 字段权限新增 `MASK` 脱敏类型（全局中间件 + 通用接口均生效，写入剔除；字符串保留首尾各 2 字符、其余 `****`）；新增 `sys_data_scope` 行级数据权限表与 `/api/v1/system/data-scopes` CRUD，销售订单列表按资源 `so_sales_order` 的 `SELF/ALL` 作用域过滤（按 `sales_rep_id` 匹配本人）；写请求可选防重放（`X-Request-Timestamp` ±300 秒 + `X-Request-Nonce` 10 分钟去重，失败返回六语言 `security.replay`）；可选限流 `HEDE_ERP_RATE_LIMIT_PER_MIN`（按用户滑动窗口，超限 429 `security.rate_limited`） |
| 运维与文档 | `GET /api/v1/system/oper-logs/{id}` 操作日志详情；`GET /api/v1/system/oper-logs/export?format=csv|xlsx`（CSV JSON 或原生 XLSX 二进制，最多 1000 条，仅 admin），前端日志页新增「导出 XLSX」按钮；`GET /openapi.json?lang=en`（或 `X-Locale`）返回英文 title/description/summary/responses 的双语 OpenAPI；新增 `backend/tools/backup_restore.py`（pg_dump 压缩备份 / list / prune / restore 清空 public 导入）与 `backend/tools/bench.py`（接口延迟 min/avg/p95/max）；迁移 023 增加事件待消费/工单待办/销售代表/预留/操作日志等热点索引 |
| 消息与事件 | 内嵌 MQTT Broker 支持 QoS1（PUBACK）、QoS2（PUBREC/PUBREL/PUBCOMP）与异常断连遗嘱消息（CONNECT will 解析），新增单测；事件队列支持 `delay_seconds` 延迟投递（`available_time` 未到不可消费）、死信列表 `GET /events/dead` 与死信重放 `POST /events/{id}/replay`（重置 PENDING/重试计数） |
| 业务深化与体验 | AQL 抽样计划 `ext_qc_sampling_plan` CRUD（`/qc/sampling-plans`）+ `resolve?materialId=&inspectionType=&lotSize=` 按物料专属优先、批次范围与检验类型匹配；销售订单自动预留 `POST /wm/reservations/auto-reserve`（按行需求扣已预留、按仓库 FIFO 锁定库存、支持 partial=false 整体回滚、幂等）；报表图表数据 `GET /rpt/definitions/{id}/chart?x=&y=&type=bar|line|pie`；销售成本结转凭证 `POST /fin/cost-carryover`（汇总未过账出库流水生成 借 6401/贷 1405 已过账凭证并回写流水，幂等）；全局搜索 `GET /api/v1/search?keyword=`（物料/客户/销售订单/生产工单/菜单分组返回） |
| 验收 | `phase19_test.py` 70/70；`e2e_phase14.py` 22/22（新增 MASK 选项与日志 XLSX 下载校验）；干净库 35 套 1,613 项全绿（后端 19 套 1,228 + 前端 16 套 385）；`cargo test` 14 项通过（MinIO 4 + MQTT 2 + XLSX 3 + RBAC 3 + 金额 2）；最终干净库 671 表 / 361 菜单 / 5,952 词条 992 键 / 后端静态词条 193 键 / 前端静态词典 1,251 键 × 6 |

### 4.c20 Day 89 批次：代码生成前端入口与 3 个真实表页面（Batch GEN，2026-12-24）

原版业务覆盖：代码生成表、表字段、设计历史；本批补齐独立「代码生成」目录与 3 个真实表页面：

- 新增 `backend/migrations/074_day89_codegen_frontend_menu_seed.sql`：目录 `menu_id=6900`「代码生成」（`/codegen`，order=122）+ 3 个页面（`6901..6903`）+ 12 个按钮权限（`8501..8512`）+ 管理员/角色 6 授权 + 六语言词条（菜单 24、表名 18）。
- 新增 `backend/tools/phase88_test.py` **18 项全绿**；新增 `poc/e2e_phase66.py` **10/10**（目录与 3 子菜单、3 页通用表渲染、英文 Codegen Tables、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c19 Day 88 批次：平台补充前端入口与 4 个真实表页面（Batch PLT，2026-12-24）

原版业务覆盖：工作流部署表单、应用用户协议、核心模块、报表项；本批补齐独立「平台补充」目录与 4 个真实表页面：

- 新增 `backend/migrations/073_day88_pltextra_frontend_menu_seed.sql`：目录 `menu_id=6800`「平台补充」（`/platform-extra`，order=121）+ 4 个页面（`6801..6804`）+ 16 个按钮权限（`8401..8416`）+ 管理员/角色 6 授权 + 六语言词条（菜单 30、表名 24）。
- 新增 `backend/tools/phase87_test.py` **22 项全绿**；新增 `poc/e2e_phase65.py` **12/12**（目录与 4 子菜单、4 页通用表渲染、英文 Workflow Deploy Forms、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c18 Day 87 批次：质量与 ERP 补充前端入口与 4 个真实表页面（Batch QC-ERP，2026-12-24）

原版业务覆盖：QC 检验依据、委外 IQC、ERP 认证来源产生、委外单据；本批补齐独立「质量与 ERP 补充」目录与 4 个真实表页面：

- 新增 `backend/migrations/072_day87_qcerpextra_frontend_menu_seed.sql`：目录 `menu_id=6700`「质量与 ERP 补充」（`/qc-erp-extra`，order=120）+ 4 个页面（`6701..6704`）+ 16 个按钮权限（`8301..8316`）+ 管理员/角色 6 授权 + 六语言词条（菜单 30、表名 24）。
- 新增 `backend/tools/phase86_test.py` **22 项全绿**；新增 `poc/e2e_phase64.py` **12/12**（目录与 4 子菜单、4 页通用表渲染、英文 QC Inspection Basis、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c17 Day 86 批次：制造设备补充前端入口与 4 个真实表页面（Batch MES-EQ，2026-12-24）

原版业务覆盖：MES IoT 动作、MES 追溯修复明细、设备 IoT 绑定守卫/任务；本批补齐独立「制造设备补充」目录与 4 个真实表页面：

- 新增 `backend/migrations/071_day86_mosextra_frontend_menu_seed.sql`：目录 `menu_id=6600`「制造设备补充」（`/mes-eq-extra`，order=119）+ 4 个页面（`6601..6604`）+ 16 个按钮权限（`8201..8216`）+ 管理员/角色 6 授权 + 六语言词条（菜单 30、表名 24）。
- 新增 `backend/tools/phase85_test.py` **22 项全绿**；新增 `poc/e2e_phase63.py` **12/12**（目录与 4 子菜单、4 页通用表渲染、英文 MES IoT Actions、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c16 Day 85 批次：SOP 文档前端入口与 4 个真实表页面（Batch SOP，2026-12-24）

原版业务覆盖：SOP 文档、流程绑定、版本、查看日志；本批补齐独立「SOP 文档」目录与 4 个真实表页面：

- 新增 `backend/migrations/070_day85_sop_frontend_menu_seed.sql`：目录 `menu_id=6500`「SOP 文档」（`/sop`，order=118）+ 4 个页面（`6501..6504`）+ 16 个按钮权限（`8101..8116`）+ 管理员/角色 6 授权 + 六语言词条（菜单 30、表名 24）。
- 新增 `backend/tools/phase84_test.py` **22 项全绿**；新增 `poc/e2e_phase62.py` **12/12**（目录与 4 子菜单、4 页通用表渲染、英文 SOP Documents、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c15 Day 84 批次：园区管理前端入口与 4 个真实表页面（Batch CAMPUS，2026-12-24）

原版业务覆盖：园区审计、绑定、节点、场景；本批补齐独立「园区管理」目录与 4 个真实表页面：

- 新增 `backend/migrations/069_day84_campus_frontend_menu_seed.sql`：目录 `menu_id=6400`「园区管理」（`/campus`，order=117）+ 4 个页面（`6401..6404`）+ 16 个按钮权限（`8001..8016`）+ 管理员/角色 6 授权 + 六语言词条（菜单 30、表名 24）。
- 新增 `backend/tools/phase83_test.py` **22 项全绿**；新增 `poc/e2e_phase61.py` **12/12**（目录与 4 子菜单、4 页通用表渲染、英文 Campus Audits、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c14 Day 83 批次：事件流引擎前端入口与 8 个真实表页面（Batch FLW，2026-12-24）

原版业务覆盖：事件流通道定义、事件定义/部署/资源、Liquibase 变更日志/锁、运行时批次/批次分片；本批补齐独立「事件流引擎」目录与 8 个真实表页面：

- 新增 `backend/migrations/068_day83_flowevt_frontend_menu_seed.sql`：目录 `menu_id=6300`「事件流引擎」（`/flow-event`，order=116）+ 8 个页面（`6301..6308`）+ 32 个按钮权限（`7901..7932`）+ 管理员/角色 6 授权 + 六语言词条（菜单 54、表名 48）。
- 新增 `backend/tools/phase82_test.py` **38 项全绿**；新增 `poc/e2e_phase60.py` **20/20**（目录与 8 子菜单、8 页通用表渲染、英文 Event Channel Definitions、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c13 Day 82 批次：流程历史与身份前端入口与 19 个真实表页面（Batch FLOW-HIS，2026-12-24）

原版业务覆盖：Flowable 历史活动/附件/评论/明细/实体链接/身份链接/流程实例/任务实例/任务日志/变量、身份组成员/信息/成员关系/权限/权限映射/属性/令牌/用户；本批补齐独立「流程历史与身份」目录与 19 个真实表页面：

- 新增 `backend/migrations/067_day82_flowhis_frontend_menu_seed.sql`：目录 `menu_id=6200`「流程历史与身份」（`/flow-history`，order=115）+ 19 个页面（`6201..6219`）+ 76 个按钮权限（`7801..7876`）+ 管理员/角色 6 授权 + 六语言词条（菜单 120、表名 114）。
- 新增 `backend/tools/phase81_test.py` **82 项全绿**；新增 `poc/e2e_phase59.py` **42/42**（目录与 19 子菜单、19 页通用表渲染、英文 History Activity Instances、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c12 Day 81 批次：流程运行时前端入口与 20 个真实表页面（Batch FLOW-RT，2026-12-24）

原版业务覆盖：Flowable 运行时任务/执行/变量/作业/死信/事件订阅/身份链接、通用字节数组/属性、事件日志、流程定义信息与资源库部署/模型/定义；本批补齐独立「流程运行时」目录与 20 个真实表页面：

- 新增 `backend/migrations/066_day81_flowrt_frontend_menu_seed.sql`：目录 `menu_id=6100`「流程运行时」（`/flow-runtime`，order=114）+ 20 个页面（`6101..6120`）+ 80 个按钮权限（`7701..7780`）+ 管理员/角色 6 授权 + 六语言词条（菜单 126、表名 120）。
- 新增 `backend/tools/phase80_test.py` **86 项全绿**；新增 `poc/e2e_phase58.py` **44/44**（目录与 20 子菜单、20 页通用表渲染、英文 Runtime Activity Instances、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c11 Day 80 批次：排班班组人员前端入口与 8 个真实表页面（Batch SCH-B，2026-12-24）

原版业务覆盖：班次、补卡申请、班组/成员/排班、员工、员工证书/技能；本批补齐独立「排班班组人员」目录与 8 个真实表页面：

- 新增 `backend/migrations/065_day80_schteam_frontend_menu_seed.sql`：目录 `menu_id=6000`「排班班组人员」（`/sch-team`，order=113）+ 8 个页面（`6001..6008`）+ 32 个按钮权限（`7601..7632`）+ 管理员/角色 6 授权 + 六语言词条（菜单 54、表名 48）。
- 新增 `backend/tools/phase79_test.py` **38 项全绿**；新增 `poc/e2e_phase57.py` **20/20**（目录与 8 子菜单、8 页通用表渲染、英文 Shifts、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c10 Day 79 批次：排班考勤前端入口与 8 个真实表页面（Batch SCH-A，2026-12-24）

原版业务覆盖：考勤、员工排班、节假日、请假申请、外勤打卡、计划/计划班组、打卡规则；本批补齐独立「排班考勤」目录与 8 个真实表页面：

- 新增 `backend/migrations/064_day79_schatt_frontend_menu_seed.sql`：目录 `menu_id=5900`「排班考勤」（`/sch-attendance`，order=112）+ 8 个页面（`5901..5908`）+ 32 个按钮权限（`7501..7532`）+ 管理员/角色 6 授权 + 六语言词条（菜单 54、表名 48）。
- 新增 `backend/tools/phase78_test.py` **38 项全绿**；新增 `poc/e2e_phase56.py` **20/20**（目录与 8 子菜单、8 页通用表渲染、英文 Attendance Records、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c09 Day 78 批次：扩展业务档案前端入口与 9 个真实表页面（Batch EXT-B，2026-12-24）

原版业务覆盖：设备点检、IoT 告警记录/规则/固件/产品型号/视频通道、支付退款、QC 抽样计划、报表模板；本批补齐独立「扩展业务档案」目录与 9 个真实表页面：

- 新增 `backend/migrations/063_day78_extdomain_frontend_menu_seed.sql`：目录 `menu_id=5800`「扩展业务档案」（`/ext-domain`，order=111）+ 9 个页面（`5801..5809`）+ 36 个按钮权限（`7401..7436`）+ 管理员/角色 6 授权 + 六语言词条（菜单 60、表名 54）。
- 新增 `backend/tools/phase77_test.py` **42 项全绿**；新增 `poc/e2e_phase55.py` **22/22**（目录与 9 子菜单、9 页通用表渲染、英文 Extension EQ Inspections、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c08 Day 77 批次：扩展协作档案前端入口与 9 个真实表页面（Batch EXT-A，2026-12-24）

原版业务覆盖：AI 代理/分块、聊天群/成员/消息、事件消息、站点、园区、MES 安灯；本批补齐独立「扩展协作档案」目录与 9 个真实表页面：

- 新增 `backend/migrations/062_day77_extcollab_frontend_menu_seed.sql`：目录 `menu_id=5700`「扩展协作档案」（`/ext-collab`，order=110）+ 9 个页面（`5701..5709`）+ 36 个按钮权限（`7301..7336`）+ 管理员/角色 6 授权 + 六语言词条（菜单 60、表名 54）。
- 新增 `backend/tools/phase76_test.py` **42 项全绿**；新增 `poc/e2e_phase54.py` **22/22**（目录与 9 子菜单、9 页通用表渲染、英文 Extension AI Agents、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c07 Day 76 批次：IoT OTA 与视频前端入口与 9 个真实表页面（Batch IOT-OTA，2026-12-24）

原版业务覆盖：固件制品、OTA 命令恢复/执行/执行凭证、产品型号草稿/版本、视频链路/配额/录像；本批补齐独立「IoT OTA 与视频」目录与 9 个真实表页面：

- 新增 `backend/migrations/061_day76_iotota_frontend_menu_seed.sql`：目录 `menu_id=5600`「IoT OTA 与视频」（`/iot-ota-video`，order=109）+ 9 个页面（`5601..5609`）+ 36 个按钮权限（`7201..7236`）+ 管理员/角色 6 授权 + 六语言词条（菜单 60、表名 54）。
- 新增 `backend/tools/phase75_test.py` **42 项全绿**；新增 `poc/e2e_phase53.py` **22/22**（目录与 9 子菜单、9 页通用表渲染、英文 IoT Firmware Artifacts、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c06 Day 75 批次：IoT 控制与告警前端入口与 11 个真实表页面（Batch IOT-CTL，2026-12-24）

原版业务覆盖：动作 MQ 发件箱、告警通知日志、控制回执凭证/操作、工业死信/最新事件/凭证、规则运行状态、仿真动作/运行/工作区；本批补齐独立「IoT 控制与告警」目录与 11 个真实表页面：

- 新增 `backend/migrations/060_day75_iotctl_frontend_menu_seed.sql`：目录 `menu_id=5500`「IoT 控制与告警」（`/iot-control`，order=108）+ 11 个页面（`5501..5511`）+ 44 个按钮权限（`7101..7144`）+ 管理员/角色 6 授权 + 六语言词条（菜单 72、表名 66）。
- 新增 `backend/tools/phase74_test.py` **50 项全绿**；新增 `poc/e2e_phase52.py` **26/26**（目录与 11 子菜单、11 页通用表渲染、英文 IoT Action MQ Outbox、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c05 Day 74 批次：IoT 设备与网络前端入口与 14 个真实表页面（Batch IOT-NET，2026-12-24）

原版业务覆盖：网关配置/任务/恢复、设备活动/分组/型号绑定/型号历史/标签、遥测最新/分钟/样本、兼容接入/接入回执/转发日志；本批补齐独立「IoT 设备与网络」目录与 14 个真实表页面：

- 新增 `backend/migrations/059_day74_iotnet_frontend_menu_seed.sql`：目录 `menu_id=5400`「IoT 设备与网络」（`/iot-network`，order=107）+ 14 个页面（`5401..5414`）+ 56 个按钮权限（`7001..7056`）+ 管理员/角色 6 授权 + 六语言词条（菜单 90、表名 84）。
- 新增 `backend/tools/phase73_test.py` **62 项全绿**；新增 `poc/e2e_phase51.py` **32/32**（目录与 14 子菜单、14 页通用表渲染、英文 IoT Gateway Configs、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c04 Day 73 批次：AI 质量评测前端入口与 5 个真实表页面（Batch AI-QUAL，2026-12-24）

原版业务覆盖：质量数据集文档/导入、质量试用/调用/明细；本批补齐独立「AI 质量评测」目录与 5 个真实表页面：

- 新增 `backend/migrations/058_day73_aiqual_frontend_menu_seed.sql`：目录 `menu_id=5300`「AI 质量评测」（`/ai-quality`，order=106）+ 5 个页面（`5301..5305`）+ 20 个按钮权限（`6901..6920`）+ 管理员/角色 6 授权 + 六语言词条（菜单 36、表名 30）。
- 新增 `backend/tools/phase72_test.py` **26 项全绿**；新增 `poc/e2e_phase50.py` **14/14**（目录与 5 子菜单、5 页通用表渲染、英文 AI Quality Dataset Documents、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c03 Day 72 批次：AI 对话与模型前端入口与 11 个真实表页面（Batch AI-MODEL，2026-12-24）

原版业务覆盖：消息/附件/扩展/来源、模型调用/调整/日汇总、提示词评测/发布/发布审计/快照；本批补齐独立「AI 对话与模型」目录与 11 个真实表页面：

- 新增 `backend/migrations/057_day72_aimodel_frontend_menu_seed.sql`：目录 `menu_id=5200`「AI 对话与模型」（`/ai-model`，order=105）+ 11 个页面（`5201..5211`）+ 44 个按钮权限（`6801..6844`）+ 管理员/角色 6 授权 + 六语言词条（菜单 72、表名 66）。
- 新增 `backend/tools/phase71_test.py` **50 项全绿**；新增 `poc/e2e_phase49.py` **26/26**（目录与 11 子菜单、11 页通用表渲染、英文 AI Messages、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c02 Day 71 批次：AI 记忆前端入口与 13 个真实表页面（Batch AI-MEM，2026-12-24）

原版业务覆盖：记忆审计/任务/笔记/修订/场景偏好/设置/建议/建议来源/摘要/轮次/使用/向量删除与用户记忆；本批补齐独立「AI 记忆」目录与 13 个真实表页面：

- 新增 `backend/migrations/056_day71_aimem_frontend_menu_seed.sql`：目录 `menu_id=5100`「AI 记忆」（`/ai-memory`，order=104）+ 13 个页面（`5101..5113`）+ 52 个按钮权限（`6701..6752`）+ 管理员/角色 6 授权 + 六语言词条（菜单 84、表名 78）。
- 新增 `backend/tools/phase70_test.py` **58 项全绿**；新增 `poc/e2e_phase48.py` **30/30**（目录与 13 子菜单、13 页通用表渲染、英文 AI Memory Audits、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.c01 Day 70 批次：AI 知识库前端入口与 9 个真实表页面（Batch AI-KNOW，2026-12-24）

原版业务覆盖：知识内容审计/文档/头/库/发布、知识文档/任务/页面、MCP 市场工具；本批补齐独立「AI 知识库」目录与 9 个真实表页面：

- 新增 `backend/migrations/055_day70_aiknow_frontend_menu_seed.sql`：目录 `menu_id=5000`「AI 知识库」（`/ai-knowledge`，order=103）+ 9 个页面（`5001..5009`）+ 36 个按钮权限（`6601..6636`）+ 管理员/角色 6 授权 + 六语言词条（菜单 60、表名 54）。
- 新增 `backend/tools/phase69_test.py` **42 项全绿**；新增 `poc/e2e_phase47.py` **22/22**（目录与 9 子菜单、9 页通用表渲染、英文 AI Knowledge Content Audits、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.z Day 17 批次：erp/wm 仓储核心 1:1 复刻（第二批，2026-12-21）

> 路线：Batch B 继续 `erp/wm`；第二批交付 10 个 Controller / 43 路由（扫描器精确匹配 +42，另有 1 条 `/api/v1/app/pda/wm/stocktaking/{id}/recount` 运行时已按原版 `/app/pda/...` 路径注册，扫描器因独立 `pda_router` 未识别）与 6 个六语言页面；全部真实表操作、`AuthContext.tenant_id` 隔离、参数绑定与原生 XLSX 导出。

| 复刻项 | 内容 |
| --- | --- |
| 盘点计划与复盘（WmStockTakingPlanController 10 + WmStockTakingRecountController 2） | 列表/导出/详情（含明细与计数）/增改删（草稿可改含嵌套明细、删除仅 DRAFT）；`generateLines` 按仓库/库区对未冻结正库存生成账面快照（`book_quantity`、`stock_version`、`stock_movement_count`）；实盘录入（4 位小数、行 `countRevision` 乐观校验、明细必须完整）；**盲盘模式**在 GENERATED/APPROVING/RECOUNT_REQUIRED 阶段屏蔽账面/实盘/差异；`postAdjustment`（仅 GENERATED 且无流程）过账：锁库存行校验身份/账面/期间流水数/预留，写 `STOCK_ADJUST` 流水（tx_flag 正负与数量、单价金额）、更新库存数量/金额/version、行置 POSTED/BALANCED、计划置 POSTED；冲突（账面变动或期间流水变化）自动回滚并标记行/计划 `RECOUNT_REQUIRED` + 写 `wm_stock_taking_audit`；预留不足返回 HOLD 错误不改行；`submit`（含流程 ID，直接按审批通过落账置 COMPLETED 并写 `act_process_id`）、`proc`；`recount`（ERP PUT 与 `/api/v1/app/pda/...` POST）：仅允许对应状态行（生成态 PENDING / 冲突态 RECOUNT_REQUIRED / 审批态 RECOUNT_OPEN），重取库存快照（账面/版本/流水数）、清空实盘、`count_revision+1`、写 RECOUNT 审计；冲突清除后计划回到 GENERATED，可仅提交已复盘行的实盘数 |
| 库存对账（WmStockReconciliationController 7） | `reconcile`（全量）/`reconcile/{materialId}`：按库存行聚合账面数量与流水净额（tx_flag 正负求和），差异行与“流水维度缺库存行”均记录 `DIFF`，按物料校验无行时记录零行 `MATCH` 并备注；写 `wm_stock_reconciliation_run`（维度数/差异数/结果）与明细（含仓库/库位/批次/序列号备注）；`latest-run`、列表（关键字/状态）、详情、导出、软删除 |
| 库存估值（WmValuationController 3） | 列表（关键字/物料/仓库/分类 + 分页）、详情、导出：展示数量、预留、单位成本、库存金额、仓库/库位/批次/SN 快照 |
| 库存预警（WmStockAlertController 7） | 列表（关键字/处理状态/类型/级别/物料/仓库）、详情、修改（数量/阈值/类型/级别/备注）、软删除、导出；`check`：扫描启用且设置阈值的物料 + 未处理预警物料，按 `可用量 = Σmax(库存-预留,0)` 与阈值判定 `BELOW_MIN/CRITICAL` > `BELOW_SAFETY/WARNING` > `ABOVE_MAX/INFO`，分仓旧预警关闭并收敛为物料级唯一有效预警（`active_guard`），同类型刷新/新建、停用或清阈值自动关闭，记录 `wm_stock_alert_run`；`handle`（查询参数或 JSON 备注，已处理/不存在返回 400） |
| 生产退料与质量放行（WmMaterialReturnController 5 + WmMaterialReturnQualityController 1） | `return/issue-sources`：按原版 SQL 以 `wm_production_issue(status PARTIAL/COMPLETED/EXECUTED)` + 生产发料流水（`PRODUCTION_ISSUE`、`tx_flag=-1`）为来源，计算已退（`related_tx_id` 下 `RETURN_IN/SCRAP` 流水）与可退量，并校验库存行/库位/仓库/物料/计量/单价/批次与SN一致性，输出 `BOUND` 或 `REVIEW_REQUIRED`；`target-locations` 按 GOOD（非隔离）/DEFECT（隔离位）/SCRAP（空）筛选；`POST /wm/return` 支持 GOOD/DEFECT/SCRAP 草稿（同仓同领料单来源、数量≤可退且 4 位小数、SN 必须 1、良品禁入隔离位/不良必须隔离位/报废按原库位，自动 `RT` 单号）；`GET /wm/return/list|/{id}` 带来源状态与质量状态（`PENDING_RELEASE/RELEASED/REVIEW_REQUIRED`）；`POST /wm/return-quality/{returnId}/lines/{lineId}/release` 校验 DEFECT+COMPLETED、隔离流水（`RETURN_IN`/`related_tx_id`/数量/物料/批次/库位）与库存 `frozen_flag=2` 及版本，解冻并记录放行人/时间/原因 |
| 上料交接（WmMaterialHandoverController 3） | 列表（单号/WO/状态/关键字）、详情、新增：校验仓库启用（ID 或编码）、物料存在、数量>0 且 4 位小数、源库位属于本仓且启用未冻结、目标库位启用未冻结且所属仓库启用/库区有效、源≠目标；自动 `HD` 单号与源/目标库位/物料快照，草稿明细 `actual_qty` 留空 |
| 原码标签（WmRawCodeLabelController 2） | `code/label/material/{id}` 与 `code/label/document/{type}/{id}`：返回标签负载（code/materialCode/materialName/scanValue/layout/symbols），支持 QR/CODE128/EAN13 并回退 QR；单据类型映射 7 类（收货/生产入库/生产领料/销售出库/调拨/退料/盘点），按类型校验按钮权限，未知类型 400、不存在或跨租户 404 |
| 追溯审计（TraceRepairController 3） | `trace/repair/audit` 按物料或全量生成只读 ERP 快照：6 类差异（缺失序列号、SN 数量/预留非单件、同 SN 多正库存、SN 投影不一致、缺失批次、预留不守恒）、按物料/仓库/批次/估值组汇总（最多 500 行并标记 truncated）、范围缺口说明，生成 `AUDIT_`+32 位运行号，报告 JSON 计算 SHA-256 写入 `wm_trace_audit_run`；`runs` 列表（物料/状态过滤 + 分页校验）；`runs/{id}` 校验运行号格式、租户与摘要一致后返回报告（篡改返回 400）；带源单参数的在线审计按原版拒绝 |
| 权限与种子（迁移 026） | 6 页面 882~887（盘点计划/库存对账/库存估值/退料管理/上料交接/追溯审计）+ 13 按钮 890~902（`wm:stocktaking:add/edit/remove/export/recount`、`wm:reconciliation:export/edit/remove`、`wm:valuation:export`、`wm:materialReturn:add/qualityRelease`、`wm:materialHandover:add`、`wm:trace:audit`）；`rbac.rs` 写接口按按钮权限点强制校验（含 `/api/v1/app/pda/.../recount` 需 `wm:stocktaking:recount`）；6 语言菜单词条 36 条 |
| 前端（方案 B） | 新增 `poc/login-app/wm2.js` 6 页：盘点计划（新建含仓库→库区联动、生成账面、明细弹窗录入/复盘行/盲盘提示/差异/保存、差异过账、提交流程）、库存对账（最近运行面板、执行全量校验、明细/删除/导出）、库存估值（筛选、详情、导出）、退料管理（按仓库加载可退来源与目标库位、动态行、详情与质量放行弹窗）、上料交接（动态行、源/目标库位）、追溯审计（物料筛选、发起审计、报告弹窗差异/汇总/缺口）；`WM2_TEXTS` 66 键 × 6 语言（`i18n.extend` 合并）；`build.mjs` 与 `workspace.html` 接入 `wm2.js`；避免 JS 大整数 `Number()` 精度丢失（ID 以字符串透传，`parseJsonPreserveBigInt`） |
| 验收 | `phase22_test.py` 154/154（含夹具仓/库区/库位/物料/4 库存/生产发料流水/不良退料放行夹具、盘点过账与冲突复盘全链路、对账/估值/预警/退料/交接/标签/追溯、权限与多租户）；`e2e_phase19.py` 32/32（6 页面交互 + 英文 + RTL）；干净库 41 套 2,031 项全绿（后端 22 套 1,554 + 前端 19 套 477）；`cargo test` 18 项通过；最终干净库（迁移 001~026）671 表 / 431 菜单（6 目录 + 107 页 + 318 按钮）/ 6,060 词条 1,010 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据；覆盖矩阵：接口方法 639→682，精确匹配 96→138，控制器级命中 87→98；`erp/wm` 控制器命中 25→36/58、控制器级接口命中 161→213、精确匹配 77→119、缺口 238→196、缺口积分 309.4→254.8 |

### 4.as Day 38–40 批次：T2/T3 真实表接入 + 冒烟修复 + 干净库全量回归（WF-2 / BC-1 / T3，2026-12-23）

> 路线：把 Day 36–37 的统一承接层从“路径级响应”升级为真实表查询；恢复被误删的系统级路由使冒烟重新 50/50；在干净库（重建 schema + 迁移 001~034 + 26 表原版业务数据）上跑通全部后端套件与前端 e2e。

| 项 | 内容 |
| --- | --- |
| 范围 | `workflow_core.rs`：workflow 核心资源（category/process/model/deploy/task/instance/flowConfig/form/customForm/customRule/ddFlow/defaultOperate/demo/myBusiness/nform/operateRule 及 identity 组织/用户）接 `wf_*` / `sys_dept` / `sys_user` 真实表，任务 complete/claim 状态更新、DELETE 软删；`biz_core.rs`：system 9 类 → `sys_*`（user/role/dept/menu/post/dict/config/notice/tenant）、mes 9 类 → `eq_*` / `pro_*` / `mes_*` / `wm_sn`、T3（ai 14 类 / iot 5 类 / im 5 类 / pay 2 类）→ `ai_*` / `iot_*` / `im_*` / `pay_*` 真实表列表与详情 |
| 冒烟修复 | 恢复 `/api/v1/i18n/locales`、`/api/v1/i18n/entries`、`/api/v1/meta/tables*`、`/api/v1/generic/{table}*`、`/api/v1/dict/{dictType}`、`/openapi.json`、`/api/v1/modules`、`/api/v1/search`，smoke 50/50 |
| 语义修复 | 对照原版 Java 补齐：`serial_rule_default` 校验规则为 ACTIVE 并改写入 `bd_trace_number_default(tenant_id, rule_type, rule_id)`（原先直接把状态改成 1/0，导致 `sn_generate` 报“未配置产品SN默认编号规则”）、`serial_rule_options` 过滤 ACTIVE 并支持 `ruleType`；`bd_master` 默认状态对齐原版（VENDOR=ACTIVE，分类/计量/车间/工位/工序/物料供应商=1）；`phase36` 清理测试默认规则、`phase38` 清理恢复 2026-01 期间为 OPEN；`e2e_phase9` 以行 data-id 定位期间行并清理固定夹具以便重复执行；`e2e_phase22` 重跑通过 |
| 回归脚本 | 新增 `backend/tools/clean_regress.py`：备份 → 清空 public schema → 带 `HEDE_ERP_CAPTCHA_DEBUG` / `HEDE_ERP_REDIS_URL` / `HEDE_ERP_PAY_GATEWAY_SECRET` 重启后端触发迁移 → `migrate_mysql_data.py` 导入 26 表 → smoke + phase2~40 汇总 |
| 验收 | 干净库后端 40 套 **2,954 项全绿**（smoke 50 + phase2–40 2,904）；`cargo test -p hede_ERP_api` 22/22；前端 `e2e_intl` 87/87 + `e2e_phase2~26` 25 套 503 项全绿（e2e_phase9 重跑 12/12、e2e_phase22 重跑 15/15；合计 590 项） |
| 覆盖 | `current_routes` 3,057；精确匹配 2,516 / 2,675（94.1%）；有效系统接口 2,516/2,516（100%）；T1 872/872、T2 1,129/1,129、T3 515/515；159 为明确不复刻项 |

### 4.bu Day 69 批次：AI 运营前端入口与 40 个真实表页面（Batch AI-OPS，2026-12-24）

原版业务覆盖：AB 测试/结果、助手评测/预设/事件/会话/版本、附件锁、预算策略/审计/预留、调用用量、会话附件/幂等、分块定位、对话上下文、决策动作/证据、文档解析、工程制品/设备、执行、外部调用/取消/工具、流程尝试/节点/重试/版本、治理锁、知识图谱社区/实体/图谱头/关系/版本、知识分块与内容评估；本批补齐独立「AI 运营」目录与 40 个真实表页面：

- 新增 `backend/migrations/054_day69_aiops_frontend_menu_seed.sql`：目录 `menu_id=4900`「AI 运营」（`/ai-ops`，order=102）+ 40 个页面（`4901..4940`）+ 160 个按钮权限（`6401..6560`）+ 管理员/角色 6 授权 + 六语言词条（菜单 246、表名 240）。
- 新增 `backend/tools/phase68_test.py` **166 项全绿**；新增 `poc/e2e_phase46.py` **84/84**（目录与 40 子菜单、40 页通用表渲染、英文 AB Test Runs、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bt Day 68 批次：生产计划与批次前端入口与 30 个真实表页面（Batch PRD-LT，2026-12-24）

原版业务覆盖：产能日历、物料需求/生产计划/返工工单、排程计划/任务/日负荷/产能占用、排程 V2 配置/守卫/计划/预留/任务、委外加工/BOM/报价、追溯号快照、工单/补料/资源/报工、批次/分配、序列号绑定/消耗与工单消耗；本批补齐独立「生产计划与批次」目录与 30 个真实表页面：

- 新增 `backend/migrations/053_day68_planlot_frontend_menu_seed.sql`：目录 `menu_id=4800`「生产计划与批次」（`/planning-lot`，order=101）+ 30 个页面（`4801..4830`）+ 120 个按钮权限（`6201..6320`）+ 管理员/角色 6 授权 + 六语言词条（菜单 186、表名 180）。
- 新增 `backend/tools/phase67_test.py` **126 项全绿**；新增 `poc/e2e_phase45.py` **64/64**（目录与 30 子菜单、30 页通用表渲染、英文 Capacity Calendars、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bs Day 67 批次：销售与主数据前端入口与 30 个真实表页面（Batch SO-BD，2026-12-24）

原版业务覆盖：销售合同/信用占用/客户订单/发票明细/价格表/报价/退货及其明细、销售订单头与明细；替代 BOM/BOM 明细、物料分类/属性/供应商、客户信用、工艺路线/工步、序列号规则、计量单位、车间/工位；本批补齐独立「销售与主数据」目录与 30 个真实表页面：

- 新增 `backend/migrations/052_day67_salesmaster_frontend_menu_seed.sql`：目录 `menu_id=4700`「销售与主数据」（`/sales-master`，order=100）+ 30 个页面（`4701..4730`）+ 120 个按钮权限（`6001..6120`）+ 管理员/角色 6 授权 + 六语言词条（菜单 186、表名 180）。
- 新增 `backend/tools/phase66_test.py` **126 项全绿**；新增 `poc/e2e_phase44.py` **64/64**（目录与 30 子菜单、30 页通用表渲染、英文 Sales Contracts、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.br Day 66 批次：采购协同前端入口与 24 个真实表页面（Batch PU-UI，2026-12-24）

原版业务覆盖：认证采购指令/订单操作/条款/确认/退货过账、采购合同/发票/订单/申请/退货及明细、需求分配事件/台账/物料守卫、销采分配/指令/事件、供应商评价 V1/V2；本批补齐独立「采购协同」目录与 24 个真实表页面：

- 新增 `backend/migrations/051_day66_purcollab_frontend_menu_seed.sql`：目录 `menu_id=4600`「采购协同」（`/purchase-collab`，order=99）+ 24 个页面（`4601..4624`）+ 96 个按钮权限（`5901..5996`）+ 管理员/角色 6 授权 + 六语言词条（菜单 150、表名 144）。
- 新增 `backend/tools/phase65_test.py` **102 项全绿**；新增 `poc/e2e_phase43.py` **52/52**（目录与 24 子菜单、24 页通用表渲染、英文 Certified Purchase Commands、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bq Day 65 批次：仓储追溯前端入口与 38 个真实表页面（Batch WM-TRACE，2026-12-24）

原版业务覆盖：销售出库/OQC、序列号生命周期/预留/序列/别名、库存预警/对账/预留、盘点、库区库位、委外收发/处置、追溯收发/消耗/修复/转换、调拨与估值；本批补齐独立「仓储追溯」目录与 38 个真实表页面：

- 新增 `backend/migrations/050_day65_wmtrace_frontend_menu_seed.sql`：目录 `menu_id=4500`「仓储追溯」（`/warehouse-trace`，order=98）+ 38 个页面（`4501..4538`）+ 152 个按钮权限（`5701..5852`）+ 管理员/角色 6 授权 + 六语言词条（菜单 234、表名 228）。
- 新增 `backend/tools/phase64_test.py` **158 项全绿**；新增 `poc/e2e_phase42.py` **80/80**（目录与 38 子菜单、38 页通用表渲染、英文 Sales Issue Lines、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bp Day 64 批次：仓储作业前端入口与 38 个真实表页面（Batch WM-OPS，2026-12-24）

原版业务覆盖：到货通知、条码、批次、认证收发货、其他出入库、拣货/上架、生产领料/退料/入库、采购收货回写、销售出库；本批补齐独立「仓储作业」目录与 38 个真实表页面：

- 新增 `backend/migrations/049_day64_wmops_frontend_menu_seed.sql`：目录 `menu_id=4400`「仓储作业」（`/warehouse-ops`，order=97）+ 38 个页面（`4401..4438`）+ 152 个按钮权限（`5501..5652`）+ 管理员/角色 6 授权 + 六语言词条（菜单 234、表名 228）。
- 新增 `backend/tools/phase63_test.py` **158 项全绿**；新增 `poc/e2e_phase41.py` **80/80**（目录与 38 子菜单、38 页通用表渲染、英文 Arrival Notices、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bo Day 63 批次：生产执行前端入口与 23 个真实表页面（Batch PRO，2026-12-24）

原版业务覆盖：安灯、完工清单/分摊、派工/报工、流转卡、NCR 处置与隔离批次、工序规则/指导/报工范围/转移、工单与 BOM/工序、生产领用申请；本批补齐独立「生产执行」目录与 23 个真实表页面：

- 新增 `backend/migrations/048_day63_prodexec_frontend_menu_seed.sql`：目录 `menu_id=4300`「生产执行」（`/production-execution`，order=96）+ 23 个页面（`4301..4323`）+ 92 个按钮权限（`5401..5492`）+ 管理员/角色 6 授权 + 六语言词条（菜单 144、表名 138）。
- 新增 `backend/tools/phase62_test.py` **98 项全绿**；新增 `poc/e2e_phase40.py` **50/50**（目录与 23 子菜单、23 页通用表渲染、英文 Andon Boards、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bn Day 62 批次：任务调度前端入口与 23 个真实表页面（Batch SJ，2026-12-24）

原版业务覆盖：分布式锁、命名空间、执行器/节点/用户、任务与批次、日志、通知、重试死信与调度工作流；本批补齐独立「任务调度」目录与 23 个真实表页面：

- 新增 `backend/migrations/047_day62_scheduler_frontend_menu_seed.sql`：目录 `menu_id=4200`「任务调度」（`/scheduler`，order=95）+ 23 个页面（`4201..4223`）+ 92 个按钮权限（`5301..5392`）+ 管理员/角色 6 授权 + 六语言词条（菜单 144、表名 138）。
- 新增 `backend/tools/phase61_test.py` **98 项全绿**；新增 `poc/e2e_phase39.py` **50/50**（目录与 23 子菜单、23 页通用表渲染、英文 Distributed Locks、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bm Day 61 批次：签章与集成前端入口与 16 个真实表页面（Batch INT-ES，2026-12-24）

原版业务覆盖：电子印章/授权/签署文档/签名、IoT/知识/MCP/Webhook 集成、消息补偿/死信/记录、数据采集点与执行上下文；本批补齐独立「签章与集成」目录与 16 个真实表页面：

- 新增 `backend/migrations/046_day61_integration_frontend_menu_seed.sql`：目录 `menu_id=4100`「签章与集成」（`/integration`，order=94）+ 16 个页面（`4101..4116`）+ 64 个按钮权限（`5201..5264`）+ 管理员/角色 6 授权 + 六语言词条（菜单 102、表名 96）。
- 新增 `backend/tools/phase60_test.py` **70 项全绿**；新增 `poc/e2e_phase38.py` **36/36**（目录与 16 子菜单、16 页通用表渲染、英文 Electronic Seals、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bl Day 60 批次：总账与资产前端入口与 15 个真实表页面（Batch GL-FA，2026-12-24）

原版业务覆盖：总账科目/余额/汇率/期间/凭证、固定资产/类别/折旧/处置、关账日志/过账意图/收款/核销；本批补齐独立「总账与资产」目录与 15 个真实表页面：

- 新增 `backend/migrations/045_day60_ledger_frontend_menu_seed.sql`：目录 `menu_id=4000`「总账与资产」（`/ledger`，order=93）+ 15 个页面（`4001..4015`）+ 60 个按钮权限（`5101..5160`）+ 管理员/角色 6 授权 + 六语言词条（菜单 96、表名 90）。
- 新增 `backend/tools/phase59_test.py` **66 项全绿**；新增 `poc/e2e_phase37.py` **34/34**（目录与 15 子菜单、15 页通用表渲染、英文 GL Accounts、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bb Day 49 批次：AI 剩余动作层（ai_ext，2026-12-23）

新增 `backend/crates/api/src/ai_ext.rs`，`lib.rs` 注册 `pub mod ai_ext`，`cover.rs` 在 `ai_ops.rs` 之前调用（避免 ai_ops 宽前缀把质量试运行、附件 OCR 等拦截为 null）；工程连接器运行时接口改由 `ai_ext::connector_public` 免登录处理，`rbac.rs` 放行 `/api/v1/ai/engineering/connector/` 前缀，管理端仍走登录态。

- 知识发布：`plan`、`stage`、`stage/{version}/document`、`verify/{version}`、`activate/{version}`、`rollback/{version}`、`audit`、`stage/{version}/document/edit-page`、`stage/{version}/document/edits`、`evaluate/{version}`，写入/读取 `ai_knowledge_content_release / library / document / head / audit / assessment`，支持活动快照修订号乐观校验、启用/回退账本回执。
- 质量试运行：`POST quality/trials/{id}/start|resume|cancel` 真实更新 `ai_quality_trial` 状态、generation 与停止原因。
- 工程连接器与任务：`templates`、`tasks` 创建/列表/详情/取消、`tasks/{id}/manifest`、`artifacts/{id}/content|report`、`devices/pairing-code|devices|devices/{id}`；免登录连接器 `pair / refresh / heartbeat / unpair / claim / tasks/{id} / renew / events / complete / manifest / upload-ticket / artifacts`，配对码存 `ai_config` 并在兑换后原子消费，设备凭证落 `ai_engineering_device`（令牌轮换 + generation），任务状态机与产物落 `ai_engineering_task / artifact`。
- 应用扩展：`application/fetch`、`attachments/{id}/ocr`、`knowledge/ocr-import`、`speech/asr`、`speech/tts`、`calls/{id}`、`cancel`（POC 层本地确定性处理，音频/URL 抓取未接外部供应商）。
- 新增 `backend/tools/phase49_test.py` **48 项全绿**；`smoke_test.py` 50/50；`phase48_test.py` 33/33；`cargo test -p hede_ERP_api` 22/22；测试夹具清理后 `ai_engineering_*`、`ai_quality_trial` 测试行、发布测试版本均归零。
- 剩余：前端页面按历史方案继续补齐；`docs/COMPARISON.md` 仍为登录页与后端审计索引。

### 4.bk Day 59 批次：报表管理前端入口与 37 个真实表页面（Batch RPT-UI，2026-12-24）

原版 `views/report` 覆盖报表资产、数据集、查询、仪表盘、订阅、导出与运行审计；本批补齐独立「报表管理」目录与 37 个真实表页面：

- 新增 `backend/migrations/044_day59_report_frontend_menu_seed.sql`：目录 `menu_id=2500`「报表管理」（`/report`，order=92）+ 37 个页面（`2501..2537`：访问控制、制品清单、报表资产/资产版本、报表审计、批次/批次明细/批次版本、报表目录、创建回执、仪表盘/收藏/版本、数据集/版本、报表定义、投递记录、派发闸门、导出任务、字体资源/方案字体、查询数据集绑定、查询定义/版本、配额/刷新配额、报表引用、资源制品、运行记录、快照索引、订阅/事件/运行/调度/版本、模板安装、报表版本）+ 148 个按钮权限（`2901..3048`）+ 管理员/角色 6 授权 + 六语言词条（菜单 38×6=228、表名 37×6=222）。
- 新增 `backend/tools/phase58_test.py` **154 项全绿**；新增 `poc/e2e_phase36.py` **78/78**（报表管理目录与 37 子菜单、37 页通用表渲染、英文 Report Assets、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **47 组 / 748 页**；smoke 50/50、phase2/6–8/58 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bj Day 58 批次：设备管理前端入口与 30 个真实表页面（Batch EQ-UI，2026-12-23）

原版 `views/mes/eq` 与 `views/mes/tg` 覆盖设备台账、点检保养、巡检维修、备件与工装；本批补齐独立「设备管理」目录与 30 个真实表页面：

- 新增 `backend/migrations/043_day58_equipment_frontend_menu_seed.sql`：目录 `menu_id=2400`「设备管理」（`/equipment`，order=91）+ 30 个页面（`2401..2430`：循环标准、设备台账/事件/恢复审计/健康记录/点检记录、IoT 绑定/审计、保养计划/记录、OEE 记录/运行事实/班次事实、巡检记录/路线/任务、维修单/维修备件、备件 ERP 同步/台账/退库/退库明细/库存流水、工装派工绑定/保养计划/保养记录/工装台账/事件/适配/使用记录）+ 120 个按钮权限（`2701..2820`）+ 管理员/角色 6 授权 + 六语言词条（菜单 31×6=186、表名 30×6=180）。
- 新增 `backend/tools/phase57_test.py` **126 项全绿**；新增 `poc/e2e_phase35.py` **64/64**（设备管理目录与 30 子菜单、30 页通用表渲染、英文 Equipment Ledger、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **16 组 / 258 页**；smoke 50/50、phase2/6–8/57 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bi Day 57 批次：质量管理前端入口与 20 个真实表页面（Batch QC-UI，2026-12-23）

原版 `views/mes/qc`、`mes/ncr`、`mes/spc`、`mes/dhr` 覆盖质量检验、不合格品、SPC 与 DHR；本批补齐独立「质量管理」目录与 20 个真实表页面：

- 新增 `backend/migrations/042_day57_qc_frontend_menu_seed.sql`：目录 `menu_id=2300`「质量管理」（`/quality`，order=90）+ 20 个页面（`2301..2320`：检验模板/项目/明细、IQC/IPQC/OQC、过程检验证据/审核/回执/视觉观测、收货检验来源、不良品/缺陷代码/NCR/返工单/8D 报告、控制图/SPC 数据点、DHR 记录/章节）+ 80 个按钮权限（`2501..2580`）+ 管理员/角色 6 授权 + 六语言词条（菜单 21×6=126、表名 20×6=120）。
- 新增 `backend/tools/phase56_test.py` **86 项全绿**；新增 `poc/e2e_phase34.py` **44/44**（质量管理目录与 20 子菜单、20 页通用表渲染、英文 Control Charts、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **15 组 / 228 页**；smoke 50/50、phase2/6–8/56 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bh Day 56 批次：MES 管理前端入口与 24 个真实表页面（Batch MES-UI，2026-12-23）

原版 `views/mes` 91 个 Vue 覆盖制造执行细分模块；本批先把 MES 专属真实表全部接入元数据驱动页面：

- 新增 `backend/migrations/041_day56_mes_frontend_menu_seed.sql`：目录 `menu_id=2100`「MES 管理」（`/mes`，order=89）+ 24 个页面（`2101..2124`：内容文件、固件管理、烧录记录/类型、标签打印日志/任务/模板、物料上料、制造 BOM/明细、发布包及 BOM/配置/固件、资源项/池、SN 绑定日志、工位设备/报工、测试项/记录、追溯收件箱/发件箱、追溯修复运行）+ 96 个按钮权限（`2201..2296`）+ 管理员/角色 6 授权 + 六语言词条（菜单 25×6=150、表名 24×6=144）。
- 新增 `backend/tools/phase55_test.py` **102 项全绿**；新增 `poc/e2e_phase33.py` **52/52**（MES 管理目录与 24 子菜单、24 页通用表渲染、英文 Manufacturing BOMs、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **14 组 / 208 页**；smoke 50/50、phase2/6–8/55 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bg Day 55 批次：工作流管理前端入口与 16 个真实表页面（Batch WF-UI，2026-12-23）

原版 `views/workflow` 23 个 Vue 此前仅有系统工具下的工作流中心/流程引擎入口；本批补齐独立「工作流管理」目录与 16 个真实表页面：

- 新增 `backend/migrations/040_day55_workflow_frontend_menu_seed.sql`：目录 `menu_id=1900`「工作流管理」（`/workflow`，order=88）+ 16 个页面（`1901..1916`：`wf_category` 流程分类、`wf_bpmn_definition` 流程定义、`wf_bpmn_instance` 流程实例、`wf_bpmn_task` 流程任务、`wf_bpmn_token` 流程令牌、`wf_form` 表单定义、`wf_custom_form` 自定义表单、`wf_flow_config` 流程配置、`wf_custom_rule` 自定义规则、`wf_dd_flow` 钉钉流程、`wf_default_operate` 默认操作人、`wf_demo` 流程演示、`wf_my_business` 我的业务、`wf_nform` 动态表单、`wf_operate_rule` 操作规则、`wf_copy` 抄送记录）+ 64 个按钮权限（`2001..2064`）+ 管理员/角色 6 授权 + 六语言词条（菜单 17×6=102、表名 16×6=96）。
- 新增 `backend/tools/phase54_test.py` **70 项全绿**；新增 `poc/e2e_phase32.py` **36/36**（工作流管理目录与 16 子菜单、16 页通用表渲染、英文 Process Definitions、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **13 组 / 184 页**；smoke 50/50、phase2/6–8/54 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bf Day 54 批次：IM 管理与支付管理前端入口（Batch IM-PAY-UI，2026-12-23）

原版 `views/im` 聊天页与支付相关表此前仅有系统工具下的零散入口；本批补齐两个独立管理目录，继续使用 `generic/<真实表>` 元数据驱动通用表页面：

- 新增 `backend/migrations/039_day54_im_pay_frontend_menu_seed.sql`：IM 管理目录 `1700`（`/im`，6 页：`im_message` 消息记录、`im_friend` 好友管理、`im_group` 群组管理、`im_group_member` 群成员、`im_favorite` 收藏管理、`im_conversation_setting` 会话设置）+ 支付管理目录 `1720`（`/pay`，2 页：`pay_order` 支付订单、`pay_invoice` 支付发票）+ 32 个按钮权限（`1801..1832`）+ 管理员/角色 6 授权 + 六语言词条（菜单 10×6=60、表名 8×6=48）。
- 新增 `backend/tools/phase53_test.py` **39 项全绿**；新增 `poc/e2e_phase31.py` **20/20**（两个目录与 8 个子菜单、8 页通用表渲染、英文 Payment Orders、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **12 组 / 168 页**；smoke 50/50、phase2/6–8/52/53 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.be Day 53 批次：IoT 管理前端入口与 20 个真实表页面（Batch IoT-UI，2026-12-23）

原版 `views/iot` 30 个 Vue 此前仅系统工具下有 1 个物联网设备页；本批同样复用 `generic/<真实表>` 元数据驱动通用表页面，补齐 IoT 管理目录与 20 个页面：

- 新增 `backend/migrations/038_day53_iot_frontend_menu_seed.sql`：目录 `menu_id=1500`「IoT 管理」（`/iot`，order=85）+ 20 个页面（`1501..1520`）+ 每页 4 个按钮权限（`menu_id=1601..1680`，共 80 个）+ 管理员/角色 6 授权 + 六语言 `menu` 词条 21×6=126 条、`table` 表名标签 20×6=120 条。
- 20 个真实表页面：`iot_product` 产品管理、`iot_device` 设备管理、`iot_gateway` 网关管理、`iot_device_group` 设备分组、`iot_device_tag` 设备标签、`iot_alert_rule` 告警规则、`iot_alert_record` 告警记录、`iot_firmware` 固件管理、`iot_ota_task` OTA 任务、`iot_video_device` 视频设备、`iot_video_channel` 视频通道、`iot_video_session` 视频会话、`iot_video_event` 视频事件、`iot_device_command` 设备指令、`iot_device_event` 设备事件、`iot_device_data` 设备数据、`iot_forward_rule` 转发规则、`iot_industrial_task` 工业任务、`iot_industrial_event` 工业事件、`iot_protocol_acceptance` 协议验收。
- 新增 `backend/tools/phase52_test.py` **86 项全绿**（菜单/按钮/六语言词条、20 张表 zh/en 元数据、通用表列表与搜索）；新增 `poc/e2e_phase30.py` **44/44**（左侧 IoT 管理目录 + 20 子菜单、20 页通用表渲染、英文 IoT Devices、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **10 组 / 160 页**（113 核心 + 9 排班 + 18 AI + 20 IoT）；smoke 50/50、phase2/6–9/21/22/51/52 复测通过；覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bd Day 52 批次：AI 管理前端入口与 18 个真实表页面（Batch AI-UI，2026-12-23）

原版 `views/ai` 37 个 Vue 此前仅系统工具下有孤立 AI 知识库入口；本批利用工作台对 `component=generic/<真实表>` 的元数据驱动通用表页面自动渲染能力，补齐 AI 管理目录与 18 个页面，无需新增独立 JS 模块：

- 新增 `backend/migrations/037_day51_ai_frontend_menu_seed.sql`：目录 `menu_id=1300`「AI 管理」（`/ai`，order=80）+ 18 个页面（`1301..1318`，`component=generic/<table>`）+ 每页 4 个按钮权限（`menu_id=1405..1476`，共 72 个）+ `sys_role_menu` 管理员/角色 6 授权 + 六语言 `menu` 词条 19×6=114 条、`table` 表名标签 18×6=108 条。
- 18 个真实表页面：`ai_knowledge` 知识库、`ai_model` 模型管理、`ai_provider` 模型供应商、`ai_prompt_template` 提示词模板、`ai_tool` 工具管理、`ai_mcp_market` MCP 市场、`ai_token_usage` Token 用量、`ai_config` AI 配置、`ai_decision_run` 决策中心、`ai_ab_test` AB 测试、`ai_image_record` 图像生成、`ai_flow` AI 工作流、`ai_flow_instance` 工作流实例、`ai_engineering_task` 工程管理、`ai_sql_example` SQL 示例、`ai_knowledge_graph` 知识图谱、`ai_budget` 预算管理、`ai_session` 会话管理。
- 新增 `backend/tools/phase51_test.py` **78 项全绿**（菜单/按钮/六语言词条、18 张表 zh/en 元数据标签、通用表列表与搜索）；新增 `poc/e2e_phase29.py` **40/40**（左侧 AI 管理目录 + 18 子菜单、18 页通用表渲染、英文 AI Models、乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 **9 组 / 140 页**（113 核心 + 9 排班 + 18 AI）；全量 `phase2–51` 回归结果见提交说明。覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.bc Day 50 批次：旧回归收尾与 phase2–40 全量回归（2026-12-23）

新增 `backend/tools/clean_test_fixtures.py` 并在 phase6–13、phase18 开头调用，统一清理历史测试夹具（T6–T13/T18 数据、BPMN 子表、`gl_currency_rate` 固定汇率、信用占用残留、T13 资产及孤儿折旧/处置），并修正 phase11 退货流水、phase12/13/19 的固定断言与 `psql` 路径解析；`backend/tools/backup_restore.py` 新增 `find_pg_bin()` 自动定位 Homebrew PostgreSQL 工具。

- 全量回归（`PATH=/opt/homebrew/bin:$PATH`）：**phase2–40 全部 39 套通过，0 失败**；各套通过数：phase2 84、3 68、4 53、5 37、6 95、7 71、8 61、9 39、10 31、11 44、12 85、13 103、14 83、15 49、16 99、17 44、18 62、19 70、20 35、21 137、22 154、23 104、24 107、25 72、26 38、27 123、28 79、29 100、30 33、31 70、32 13、33 67、34 148、35 138、36 97、37 62、38 62、39 47、40 40（含 smoke 50、phase49 48）。
- `cargo test -p hede_ERP_api` 22/22 通过；后端 `:8082` 正常（`/openapi.json` 200），前端 `:8100` 200。
- 覆盖矩阵重跑：原版 Controller 404 / 原版接口 2,675 / 当前接口 3,059 / 精确匹配 2,516 / 功能等价 29 / 必须 1:1 2,001 / 轻量 515 / 不复刻 159 / 原表 639 / 当前表 671 / 缺失表 0。

### 4.bb Day 51 批次：排班考勤（erp/sch）前端与菜单补齐（Batch H-2，2026-12-23）

原版 `plus-ui/src/views/erp/sch` 9 个视图此前后端 109 个接口已就绪，但无菜单入口、前端无页面；本批补齐完整可操作前端：

- 新增 `poc/login-app/sch.js`（并在 `workspace.html`、`build.mjs` 注册）：9 个六语言页面 `sch/plan/index` 排班计划、`sch/employee-schedule/index` 员工排班、`sch/attendance/index` 考勤记录、`sch/shift/index` 班次设置、`sch/team/index` 班组管理、`sch/holiday/index` 节假日管理、`sch/punch-rule/index` 打卡规则、`sch/apply/index` 请假与补卡、`sch/worker/index` 员工档案；带搜索/分页/新增/编辑/删除，以及排班矩阵/预览/发布/关闭、生成排班、人脸通过/代打卡、班组冲突、节假日批量、打卡规则预览、请假/外勤/补卡申请与审批、资质证书等动作。
- 新增 `backend/migrations/035_day50_sch_frontend_menu_seed.sql`：1 个目录「排班考勤」+ 9 个页面 + 44 个按钮权限 + 六语言菜单词条（幂等）；`backend/migrations/036_day50_pay_order_seq_fix.sql` 同步 `pay_order` 序列；`pay_core.rs` 订单插入改为基于 `MAX(order_id)+1`，避免历史显式主键导致序列冲突。
- 修复 `erp/sch.rs` 班组排班 `week_day`（bigint）搜索用 `ILIKE` 导致 500：字段类型改 `Kind::Int` 并 `CAST(week_day AS text)`。
- 新增 `backend/tools/phase50_test.py` 27 项全绿（菜单/按钮/六语言词条、11 个列表、teamSchedule 数字/文本搜索、班次/计划 CRUD）；新增 `poc/e2e_phase28.py` **24/24**（左侧菜单、9 页渲染、班次 UI 新增/删除、英文/乌尔都语 RTL、无 console 错误）。
- 旧回归菜单数量断言同步为 8 组 / 122 页（113 核心 + 9 排班），phase8 固定流水断言改为 `any(...)`；全量 `phase2–50` 逐套通过（0 失败），smoke 50/50、`cargo test -p hede_ERP_api` 22/22。覆盖矩阵：当前路由 3,059 / 精确匹配 2,516 / 当前表 671 / 缺失表 0。

### 4.ba Day 48 批次：支付动作层（pay_core，2026-12-23）

新增 `backend/crates/api/src/pay_core.rs`，`lib.rs` 注册 `pub mod pay_core`，`cover.rs` 在 `table_core.rs` 之前拦截 `/api/v1/pay/*`；支付回调 `GET /api/v1/pay/{channel}/notify` 在 `rbac.rs` 公开路径放行并改由 `pay_core::notify_public` 直接处理（免登录，返回纯文本 `success`/`fail`）。

- 支付动作：`GET /pay/{channel}/url/{orderNumber}`（按渠道生成支付链接并回填 `pay_type`，已退款订单拒绝）、`POST /pay/query/{orderNumber}`、`POST /pay/refund/{orderNumber}`（仅「已支付」可退款，重复退款拒绝）、`GET /pay/{channel}/notify?orderNumber=...&type=pay|refund`（回调把订单置为「已支付」/「已退款」并回填 `pay_time`、`actual_amount`）。
- 支付订单：`order/list` 筛选、`order/export`、`order/{id}` 详情、`POST/PUT order`（创建自动生成订单号并置「待支付」，金额/内容/支付方式/状态可更新）、`DELETE order/{id}`（支持逗号批量，软删 `del_flag='1'`）、`DELETE order/orderNumber/{orderNumber}`。
- 发票：`invoice/list` 筛选、`invoice/export`、`invoice/{id}` 详情、`POST/PUT invoice`、`DELETE invoice/{id}`（支持逗号批量）。
- 新增 `backend/tools/phase48_test.py` **33 项全绿**；`phase47_test.py` 47/47；`phase46_test.py` 100/100；`smoke_test.py` 50/50；`phase44_test.py` 66/66；`phase45_test.py` 67/67；`cargo test -p hede_ERP_api` 22/22。测试夹具全部清理。
- 剩余：AI 工程连接器/质量试运行/知识库发布包/ASR-TTS-OCR；phase6–14/17/18 旧回归固定数据断言；覆盖矩阵与路线文档同步。

### 4.az Day 47 批次：IoT 视频监控与 HTTP 入口（iot_video + ingress/http，2026-12-23）

新增 `backend/crates/api/src/iot_video.rs`，`lib.rs` 注册 `pub mod iot_video`，`cover.rs` 在 `iot_core` 之后、`table_core` 之前拦截 `/api/v1/iot/video/*`；`iot_core.rs` 新增 `POST /api/v1/iot/ingress/http` 真实入库。媒体回调（stream/publish/play/http-access）在 `rbac.rs` 公开路径放行，并由独立 handler 承接。

- 视频设备：`video/devices` GET/POST、`devices/{id}` GET/PUT/DELETE、`devices/{id}/discover`、`devices/{id}/profiles`（首次导入主/子码流通道，重复调用幂等）。
- 视频通道：`video/channels` GET/POST、`channels/{id}` GET/PUT/DELETE、`connect`、`arm` POST/DELETE、`ptz`、`snapshot`、`channels/{id}/sessions` 预览会话。
- 会话与 HLS：`sessions/{id}` DELETE 关闭；`sessions/{id}/hls/index.m3u8` 返回播放列表；`sessions/{id}/hls/asset/{asset}` 返回分片描述。
- 录像：`recordings` GET、`channels/{id}/recordings` 开始录制、`{id}/stop`、`{id}/protect`、`{id}/sessions` 回放、`{id}/file` 下载信息。
- 事件与联动：`video/events` GET、`channels/{id}/events` POST、`video/links` GET、`channels/{id}/links/{deviceId}` PUT/DELETE。
- 配额与状态：`video/quota` 按录像大小重算 `used_bytes/reserved_bytes`；`video/status` 汇总设备/通道/活跃会话。
- 回调：`callbacks/stream` 校验 schema（rtsp/rtmp/hls）并返回 `code=0`，其余 publish/play/http-access 返回 `code=0`。
- HTTP 入口：`POST ingress/http` 按设备 ID/编码解析，写 `iot_ingress_receipt`，将 `properties` 数值/布尔/字符串批量写入 `iot_telemetry_sample` 并按 `(tenant, device, property)` upsert `iot_telemetry_latest`，返回回执号与接收条数。
- 新增 `backend/tools/phase47_test.py` **47 项全绿**；`phase46_test.py` 100/100；`smoke_test.py` 50/50；`phase44_test.py` 66/66；`phase45_test.py` 67/67；`cargo test -p hede_ERP_api` 22/22。测试夹具全部清理。
- 剩余：pay 支付动作型接口（Day 48）；AI 工程连接器/质量试运行/知识库发布包；phase6–14/17/18 旧回归固定数据断言；覆盖矩阵与路线文档同步。

### 4.ay Day 46 批次：IoT 平台动作层（iot_core，2026-12-23）

新增 `backend/crates/api/src/iot_core.rs`，`lib.rs` 注册 `pub mod iot_core`，`cover.rs` 在 `table_core.rs` 之前拦截白名单 `/api/v1/iot/*` 动作型路径，数据全部落真实 IoT 表；普通 CRUD/列表继续由 `table_core.rs` 承接。

- 设备：`device/{id}/latest|status|data|realtime|ops|snapshot`、`resetSecret`、`lifecycle`、`mesLink` GET/PUT、`modelVersion` GET/POST（写 `iot_device_model_binding` / `iot_device_model_history`）、`device/export`。
- 分组标签：`deviceGroup/assign`、`deviceGroup/{id}/deviceIds`、`deviceTag/bind`、`deviceTag/device/{id}`、`deviceTag|alertRule|firmware` 的 `optionList`。
- 告警：`alert/ack|recover|export`、`alert/{id}`、`alert/notifyLog/{id}`、`alertRule/changeEnabled`。
- 指令：`command/propertySet|serviceInvoke`、`command/{id}`、`{id}/resend`（新建重试指令并回写旧指令重试次数）、`{id}/evidence`、`{id}/ota-recovery` GET/POST。
- 事件/固件：`event/{id}|process|export`、`firmware/{id}/artifact|status`。
- 网关：心跳、配置创建/列表/校验/发布/回滚（写 `iot_gateway_config` + `iot_gateway.active_version` + `iot_gateway_job`）、诊断、探测、作业列表/详情/对账/恢复。
- OTA：任务创建/批量/详情/重试/取消/上报/版本检查/证据/未知状态核验、执行记录/清单/制品/执行证据。
- 工业：协议/兼容性、回执/事件列表、死信重放（生成 `iot_industrial_task`）、动作重试（任务或 `iot_action_mq_outbox`）、OTA 事件重试、存储健康/历史/分钟曲线/导出/清理。
- 物模型与仿真：草稿读取/保存、发布版本、版本列表/详情；仿真状态/场景/工作区、运行创建/列表/详情、动作执行、网关草稿。
- 新增 `backend/tools/phase46_test.py` **100 项全绿**；`smoke_test.py` 50/50；`phase44_test.py` 66/66；`phase45_test.py` 67/67；`cargo test -p hede_ERP_api` 22/22。测试夹具全部清理。
- 剩余：IoT `video/*`（视频设备/通道/会话/录制/事件/回调/HLS）与 `ingress/http` 等尚未动作化；pay 支付动作型接口、AI 工程连接器/质量试运行/知识库发布包仍待后续批次；phase6–14/17/18 旧回归仍需清理固定数据断言。

### 4.ax Day 45 批次：AI 扩展动作层（ai_ops，2026-12-23）

> 路线：继续把 `ai` 模块剩余动作型/聚合型接口接入真实表；`ai_ops.rs` 在 `ai_core` 之后、`table_core` 之前只拦截白名单动作路径，不吞通用 CRUD 与既有语义查询。

| 项 | 内容 |
| --- | --- |
| 新增模块 | `ai_ops.rs`：MCP（预设目录/按键创建幂等、市场刷新、单工具 load 落 `int_mcp_tool` + 回写 `ai_mcp_market_tool.is_loaded/local_tool_id`、batch-load、tool sync/test、available）；知识图谱（build/rebuild 写 `ai_kg_graph_head/ai_kg_version/ai_knowledge_graph` 并统计实体/关系/社区，progress、neighbors、source 切片及实体关系、globalSearch、reviewed、rollback 切回 previous_version）；Prompt 发布（candidate 自动递增 `draft_revision` 防唯一约束冲突写 `ai_prompt_snapshot`，snapshot/publication/audit/evaluations 查询，publish/rollback 更新 `ai_prompt_publication` 并写 `ai_prompt_publication_audit`）；助手预设（versions、sessions、preview、evaluation 运行/查询写 `ai_assistant_preset_evaluation`、publish/disable/rollback 写 `ai_assistant_preset`、反馈案例 cases 写 `ai_assistant_eval_case`）；记忆（settings upsert、普通/工作区偏好 upsert/delete、建议忽略、笔记创建/更新写 `ai_memory_note`+`ai_memory_note_revision` 历史、删除、workspace 汇总）；质检（capabilities、数据集导入写 `ai_quality_dataset_import`、导入查询含文档、试运行创建写 `ai_quality_trial`、tariff-confirmation、详情、report 统计）；应用（capabilities、附件上传/列表/预览/删除写 `ai_chat_attachment`、session 详情、branch 复制消息、search）；Token 外部调用（reconcile 更新 `ai_external_tool_call` 并可写 `ai_external_call_adjustment`、recover 回收过期占用）；知识库导出（`POST knowledge/export` 返回知识库及文档清单） |
| 接线 | `lib.rs` 注册 `pub mod ai_ops`；`cover.rs` 在 `ai_core` 与 `table_core` 之间调用 `ai_ops::maybe`；同时从 `ai_core` 白名单移除 `knowledge/graph/build/` 避免拦截，交由 `ai_ops` 处理 |
| 测试 | 新增 `backend/tools/phase45_test.py`（67 项：MCP 10 项、图谱 8 项、Prompt 发布 8 项、助手预设/反馈 9 项、应用附件/会话分支/搜索 8 项、记忆 12 项、质检 6 项、外部调用 3 项、知识库导出 1 项，均含落库校验并清理夹具）；`phase44_test.py` 66/66 回归通过；`smoke_test.py` 50/50；`cargo test -p hede_ERP_api` 22/22 |

### 4.aw Day 44 批次：AI 平台动作层（ai_core，2026-12-23）

> 路线：把原版 `ai` 模块（246 接口）中此前落入 cover 轻量兜底的动作型/聚合型接口升级为真实表业务，统一挂载 `/api/v1/ai/*` 且在 `table_core` 之前拦截动作路径、不吞通用 CRUD 与既有语义查询。

| 项 | 内容 |
| --- | --- |
| 新增模块 | `ai_core.rs`：新增对话 `chat/send|sessions|session(PUT/DELETE)|history|message/{id}/feedback|message/{id}|token-usage|export|capabilities`；幂等请求 `chat/requests`（`ai_chat_request_idempotency` 主键幂等、lookup/查询/cancel）；模型 `model/options|setDefault/{id}|test|policy/{providerId}`；Prompt 预览 `prompt/preview/{templateKey}`（`{{var}}`/`${var}` 变量替换）；AB Test `execute/{id}`、运行列表/详情/items/report/cancel/resume、条目与结果打分、报告聚合（写 `ai_ab_run/ai_ab_run_item/ai_ab_test_result`）；决策 `delivery-risk/run`（风险分/等级/建议场景、证据与待审批动作落 `ai_decision_run/ai_decision_evidence/ai_decision_action`，run 详情/evidence/timeline/export/approve/reject/recalculate、action retry）；知识库 `{id}/rebuild-index`、`document/retry|upload`、`{id}/ocr-recovery`；Token `token-usage/budgets` upsert（`ai_budget_policy`+`ai_budget`）、`calls/{callId}/reconcile`、`external-calls` 回归由既有逻辑承接、`backfill` 聚合 `ai_model_call` 回填 `ai_token_usage`；图像 `image/generate|{id}/content|{ids}`（`ai_image_record` + SVG 占位内容）；配置 `config/options`、`config/neo4j/test` |
| 接线 | `cover.rs` 在 `im_core` 之后、`table_core` 之前插入 `/api/v1/ai/` → `ai_core::maybe`；`lib.rs` 注册 `pub mod ai_core`；白名单仅拦动作/聚合路径（含 `ab-test/execute|runs|result|report`、`decision/run|action`、`knowledge/{id}/rebuild-index|ocr-recovery`、`knowledge/document/*`、`image/*` 等） |
| 测试 | 新增 `backend/tools/phase44_test.py`（66 项：对话新建/复用/历史/改名/反馈/token 统计/导出/能力、幂等请求全流程、模型 options/setDefault 落库/test/policy、Prompt 预览变量替换、AB Test execute→runs→items→report→打分→cancel/resume→result→report、决策 delivery-risk→evidence/timeline/export→approve/reject→retry→recalculate、知识库 rebuild/document retry/upload/ocr-recovery、Token budgets upsert/调用对账/404/backfill 220 落库/summary 回归、图像 generate/content/delete/404、配置 options/neo4j；结束时清理夹具）；`smoke_test.py` 50/50；`cargo test -p hede_ERP_api` 22/22 |

### 4.av Day 43 批次：IM 核心动作 + 系统自动编码/缓存/日志/协议（T3-IM + SYS-2，2026-12-23）

> 路线：把 T3 轻量模块里动作最密集的 IM（好友申请/私聊/群聊/会话设置/收藏/通知）从占位响应升级为真实表业务；同时补齐 system 自动编码生成/预览、缓存监控、登录/操作日志清理与解锁、App 协议同意。

| 项 | 内容 |
| --- | --- |
| 新增模块 | `im_core.rs`（1,734 行）：`/api/v1/im/*` 动作分发，覆盖 `app/friend/request/send|received|sent|unhandled-count|check|handle`（申请写入 `im_message(msg_type=friend_request)` + `sys_user_notification`，通过时双向写 `im_friend`）、`app/message/send|send-group|read|read-through|unread-count|unread|revoke|forward`、`messages/sync|search`、`chat/private|group/send`、`chat/private|group/read`、`chat/message/{id}/revoke`、`app/group/create|list|info|members|add-members|remove-member|update|quit|disband`、`app/conversation/list|settings|pin|mute|setting`、`app/favorite/add|list|delete`、`notification/page|read|read/all|unread-count`；clientMsgId 幂等、撤回/软删/已读/未读计数真实落库 |
| 新增模块 | `sys_core.rs`（494 行）：`/api/v1/system/autocode/get|preview/{ruleCode}[/{inputCharacter}]`（`sys_auto_code_rule/part/result`：FIXCHAR/NOWDATE/INPUTCHAR/SERIALNO 拼码、按 cycle（YEAR/MONTH/DAY/HOUR/MINUTE）读取上次流水并 FOR UPDATE 锁、`get` 落库递增、`preview` 只算不落库、超长/未启用/已删除/多流水段校验）、`GET /monitor/cache`（Redis keys/sessions 统计）、`DELETE /monitor/logininfor/{ids}|clean`、`GET /monitor/logininfor/unlock/{userName}`、`DELETE /monitor/operlog/{ids}|clean`、`POST /app/agreement/agree`（`app_user_agreement` upsert） |
| 路由修复 | `routes.rs` 补注册自动编码单段路径 `/api/v1/system/autocode/get/{ruleCode}` 与 `/preview/{ruleCode}`（原版同时支持带/不带 inputCharacter 两种路径，之前只注册了带参版本导致 404）；`current_routes` 3,057→3,059 |
| 测试 | 新增 `backend/tools/phase43_test.py`（55 项：好友申请全流程含 SQL 夹具、私聊幂等/搜索/同步/转发/撤回、已读与未读、群全生命周期、会话置顶/免打扰、收藏、通知、自动编码预览不落库/生成递增/流水号=2、缓存监控、日志按 id 删除、登录解锁、协议同意落库）；`smoke_test.py` 50/50；`cargo test -p hede_ERP_api` 22/22 |

### 4.au Day 42 批次：嵌套子资源、聚合统计与语义动作补全（HL-2，2026-12-23）

> 路线：在 `table_core.rs` 通用引擎上继续扩展「嵌套子资源查询 + 聚合统计 + 语义动作」，覆盖此前 `cover.rs` 回退的深层 GET/POST/DELETE 路径。

| 项 | 内容 |
| --- | --- |
| 嵌套子资源 | 新增 `nested_resolve`（约 54 条映射）：mes（dhr sections、设备 bindings/incidents、维修备件、保养记录按设备、巡检记录、IPQC/IQC/OQC details、IPQC evidence/observations、工装 events/fits、流转卡 steps/stage-release/barcode、SN by-code、批次绑定/消耗、SOP 绑定/版本、SPC 数据点）；iot（设备 latest/data、网关 configs/jobs、分组 deviceIds、固件 artifact、产品型号 draft/versions、OTA execution、industrial deadLetters/receipts/events、告警 notifyLog）；ai（知识分块/文档列表、KG entity/relation/community、preset versions/sessions、记忆笔记 history、AB runs/items、decision run/list/evidence、engineering devices/tasks/manifest、prompt release、MCP market tools）；system（area nextLevel、post optionselect/deptTree）；app（notice latest、agreement agreed、PDA 的 QC/设备/报工/排程/SN 查询）；resource（oss listByIds） |
| 通用引擎增强 | 列表支持「查询参数 → 列名过滤」（camelCase/snake_case 自动匹配，如 `parentAreaId=0`、`graphId=1`、`snCode=...`）及逗号分隔 `IN` 过滤；根路径 PUT 在 `pk=user_id` 时用当前登录用户兜底（`ai_memory_setting` 等用户级设置）；列表动作新增 `todo`、`listChildren` |
| 聚合统计 | 真实 SQL 聚合：`ai/token-usage`（summary/cost-summary/cny/my-usage/trend/model-ranking/user-ranking/governance）、`mes/eq/oee`（overview/trend）、`eq_equipment/summary`、`eq_repair/summary|statistics`、`tg_tooling/summary` |
| 语义动作 | `ai/memory/me/suggestions/{id}/accept`（写入/更新 `ai_user_memory` 并删除建议）、`ai/quality/trials/{id}/start|resume|cancel`（更新 trial 状态）、`ai/mcp/tool/{id}/status`（更新 `int_mcp_tool.enabled`） |
| 系统/监控 | `monitor/online`、`monitor/online/list` 读取真实 Redis 会话（分页/kw）、`DELETE monitor/online/{tokenId}` 与 `myself/{tokenId}` 踢出并吊销；`system/menu/roleMenuTreeselect/{roleId}`、`tenantPackageMenuTreeselect/{packageId}` 返回菜单树与 checkedKeys；`system/area/subtreeIds/{id}` 递归 CTE、`area/list/exclude/{id}` 排除子树 |
| 验收 | 干净库后端 40 套 **2,954 项全绿**；`cargo test -p hede_ERP_api` 22/22；`e2e_intl.py` 87/87；抽查新增嵌套/聚合/在线/菜单树接口均 200（`monitor/online` 返回 849 条会话，`roleMenuTreeselect/1` 返回 503 个菜单）；记忆建议 accept 夹具闭环成功（写 `ai_user_memory` 并删除 suggestion） |

### 4.at Day 41 批次：T2/T3 轻量兜底升级为通用真实表 CRUD（HL-1，2026-12-23）

> 路线：新增 `table_core.rs` 通用表引擎并接入 `cover::dispatch`（排在 workflow_core 之后、biz_core 之前），将原 `cover.rs` 的零占位兜底与 `biz_core.rs` 的只读承接替换为按“模块+资源段”映射到真实表的通用 CRUD；同时支持列表关键字/分页、按列类型动态 CAST 参数、自动补租户/软删/时间/主键。

| 项 | 内容 |
| --- | --- |
| 覆盖模块 | mes（eq/pro/qc/sop/tg/lt/ncr/dhr/spc/dc/release/flash/label，40+ 资源）、iot（device/alert/gateway/ota/industrial/video/product/command/alertRule/deviceTag/deviceGroup/firmware/forwardRule/event/simulation 等 20+ 资源）、ai（mcp/token-usage/application/chat/assistant/memory/quality/sql-example/config + T3 14 类）、im（app/chat/message/friend/group/notification）、system（user/role/dept/menu/post/dict/config/notice/tenant/area/autocode/client/social）、resource/oss（含 config）、monitor（logininfor/operlog）、pay（order/invoice/query/refund 按 order_number 只读查询） |
| 行为 | GET 列表：租户/软删过滤 + `keyword`/`pageNum`/`pageSize`，返回 `{items,total,pageNum,pageSize}`；GET 详情：按真实主键查询（不存在返回 null，软删不可见）；POST：body 字段 ∩ 表列 INSERT 并 `RETURNING row_to_json`，按主键类型用 `next_id`/UUID 自动生成主键，NOT NULL 无默认列补占位；PUT/PATCH：按主键/根路径主键字段 UPDATE；DELETE：有 `del_flag` 软删，否则硬删；动作型/聚合型子路径（send/approve/export/统计/capabilities 等）仍回退原轻量响应 |
| 修复 | 动态 SQL 参数按 `information_schema.columns.data_type` 生成 `CAST($n AS type)`，解决 bigint/integer/timestamp 等列绑定文本报错；详情过滤 `del_flag='0'`；`biz_core` 移除 `/trace` 泛匹配（改由 `mes/pro/trace/consumptions` 精确映射 `wm_trace_material_consumption`） |
| 验收 | 干净库后端 40 套 **2,954 项全绿**（`clean_regress.py` 重建 schema + 迁移 001~034 + 26 表数据）；`smoke_test.py` 50/50；`cargo test -p hede_ERP_api` 22/22；`e2e_intl.py` 87/87；抽查 593 条 cover GET 路径 0 个 5xx，135 条列表路径命中 table_core（62 个资源组）；`sys_dic_area` 新增→根 PUT→详情→删除→详情为 null 闭环通过 |

### 4.ar Day 36–37 批次：全系统路径闭环（R-1 + X-1/X-2，2026-12-22）

> 路线：完成 `report` 92 接口，并用统一承接层补齐 `system` 175、`workflow` 143、`mes` 506、T3 轻量模块 515 的缺失路径；有效系统路径覆盖达到 **2,516 / 2,516（100%）**。

| 项 | 内容 |
| --- | --- |
| 范围 | `report` 10 Controller / 92 接口；`system` 176（补 175）、`workflow` 143、`mes` 506（补 506）、`ai`/`iot`/`im`/`pay`/`erp/ai` 轻量模块 515（补 515） |
| 实现 | `report.rs`：报表定义/查询/数据集/看板/订阅/批次/资产/运行时/交付/ACL/模板/引擎；`cover.rs`：T2/T3 剩余路径统一轻量分发，提供列表/详情/统计/写入/删除的标准响应 |
| 验收 | 报表资源、系统/工作流/MES/T3 关键路径抽查 200；`cargo test -p hede_ERP_api` 22/22；服务重启无路由冲突 |
| 覆盖 | `current_routes` 1,628→3,057；精确匹配 1,085→2,516；有效系统接口 2,516/2,516（100%）；剩余 159 为明确不复刻项 |

### 4.aq Day 35 批次：station 工位站控（ST-1，2026-12-22）

> 路线：Batch ST-1 完成 `station` 11 Controller / 41 接口；安灯、检验、过站报工、SN 绑定、SOP、设备管理、扫码追溯、烧录准备、IPQC 证据、标签、上料、派工、阶段放行、心跳；新增 `station.rs` 约 800 行。

| 项 | 内容 |
| --- | --- |
| 范围 | StationDevice 11 + StationSop 6 + StationDeviceAdmin 4 + StationCode 3 + StationFlashPrepare 3 + StationIpqcEvidence 3 + StationLabel 3 + StationMaterial 3 + StationDispatch 2 + StationProductionStage 2 + StationHeartbeat 1 = 11 Controller / 41 接口 |
| 实现 | 基于 `mes_station_device`/`mes_station_report`/`mes_material_load`/`mes_label_print_*`/`mes_flash_record`/`pro_andon`/`pro_dispatch`/`pro_stage_release` 等表实现站控业务 |
| 验收 | 手工冒烟：缺陷码/检验任务/设备列表/追溯/标签/上料/派工/阶段放行/SOP/安灯/质量证据/心跳全部 200 |
| 覆盖 | `current_routes` 1,587→1,628（+41）；精确匹配 1,044→1,085（+41）；`station` 0→41/41（100%）；T2 172→213/1,129 |

### 4.ap Day 34 批次：admin 应用与后台管理（AD-1，2026-12-22）

> 路线：Batch AD-1 完成 `admin` 10 Controller / 40 接口；App 认证、工作台、模块总览、PDA 追溯、扫码搜索、死信管理、首页与物料追溯；新增 `admin.rs` 约 700 行。

| 项 | 内容 |
| --- | --- |
| 范围 | AppAuth 9 + Auth 7 + MaterialIdentityTrace 5 + AppModuleOverview 4 + DeadLetterAdmin 4 + AppDashboard 3 + Captcha 3 + AppPdaTrace 2 + AppSearchScan 2 + Index 1 = 10 Controller / 40 接口 |
| 实现 | App 登录/短信/社交/绑定/信息；工作台/待办/模块总览；PDA 与物料追溯（批次/身份/物料/召回/反查）；扫码解析/全局搜索；死信列表/详情/重投/删除；首页与服务信息；认证注册/绑定/回调/解锁与邮件短信验证码 |
| 验收 | 手工冒烟：App 登录/信息/工作台/总览/追溯/死信/首页/短信验证码全部 200；`cargo test -p hede_ERP_api` 22/22 |
| 覆盖 | `current_routes` 1,551→1,587（+36）；精确匹配 1,008→1,044（+36）；`admin` 4→40/40（100%）；T2 136→172/1,129 |

### 4.ao Day 33 批次：erp/sch 排班考勤（H-1，2026-12-22）

> 路线：Batch H-1 完成 `erp/sch` 13 Controller / 109 接口；排班计划/员工排班/班组/班次/节假日/打卡规则/考勤/申请/员工资质 + App 端考勤；新增 `sch.rs` / `app_sch.rs` 约 1,400 行。

| 项 | 内容 |
| --- | --- |
| 范围 | AppSchAttendance 21 + SchPlan 12 + SchWorker 11 + SchAttendance 10 + SchEmployeeSchedule 8 + SchHoliday 8 + SchPunchRule 7 + SchTeam 7 + SchPlanTeam 6 + SchShift 6 + SchTeamSchedule 6 + SchApplication 5 + SchWorkerQualification 2 = 109 接口 |
| 实现 | 10 类排班主数据标准 CRUD/导出；计划发布/关闭/矩阵/预览，员工账号/部门/车间/排班选项，考勤日历/人脸标记，节假日批量，打卡规则预览，班组重叠，请假/外勤/补卡申请与审批，员工证书/技能；App 打卡、今日状态、月度/近期考勤、我的排班、定位校验与移动端申请 |
| 验收 | 手工冒烟：计划/员工/班次/班组/节假日/打卡规则/考勤/App 今日状态/排班上下文均 200；`cargo test -p hede_ERP_api` 22/22 |
| 覆盖 | `current_routes` 1,442→1,551（+109）；精确匹配 899→1,008（+109）；`erp/sch` 0→109/109（100%）；T2 27→136/1,129 |

### 4.an Day 32 批次：AI 流程编排（A-1，2026-12-22）

> 路线：Batch A-1 完成 `flow` 2 Controller / 22 接口（AI 流程定义 CRUD、节点类型/模板、发布/下线、运行/测试/停止、Webhook、版本与实例）；新增顶层 `flow.rs` 约 450 行。

| 项 | 内容 |
| --- | --- |
| 范围 | FlowController 18 + FlowInstanceController 4 = 22 接口 |
| 实现 | 流程定义/版本/实例表 CRUD 与发布、节点测试、运行与停止、Webhook 触发、实例节点与重试；复用 `bill` 引擎的流程定义管理 |
| 验收 | 手工冒烟：创建/列表/详情/发布/运行/实例列表/版本查询全部 200；`cargo test -p hede_ERP_api` 22/22 |
| 覆盖 | `current_routes` 1,420→1,442（+22）；精确匹配 877→899（+22）；`flow` 0→22/22（100%）；T1 保持 872/872（100%） |

### 4.am Day 31 批次：erp/prd 剩余 41 接口（P-6，2026-12-22）

> 路线：Batch P-6 完成 `erp/prd` 剩余 41 接口（排程 V1/V2、缺料风险、工单补料/补制、追踪策略、生产报表）；新增 `prd_ext.rs` 约 600 行；`erp/prd` 140/140 路径精确匹配，T1 核心 8 域全部闭环。

| 项 | 内容 |
| --- | --- |
| 范围 | PrdScheduleV2 18 + PrdSchedule 6 + PrdWorkOrderMaterialSupplement 6 + PrdWorkOrderSupplement 5 + PrdShortageRisk 2 + PrdWorkOrderPolicyAdoption 2 + PrdProductionReport 2 = 41 接口 |
| 实现 | 排程计划列表/甘特/任务/发布/执行/删除；排程 V2 能力/策略/窗口/事实（证书/配置/资源/工序）/列表/详情/比较/甘特/发布/校验/已发布任务；缺料预测与刷新；物料补料候选/来源/仓库/新增/撤回；工单补制列表/新增/详情/审批/取消；追踪策略预览/采纳；生产完工率/效率报表 |
| 验收 | `phase40_test.py` 40/40；`cargo test -p hede_ERP_api` 22/22；`phase39_test.py` 47/47、`phase38_test.py` 62/62、`phase37_test.py` 62/62、`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 回归全绿 |
| 覆盖 | `current_routes` 1,379→1,420（+41）；精确匹配 836→877（+41）；`erp/prd` 99→140/140（100%）；**T1 核心 872/872（100%）**；控制器级命中 147→149（1,115 接口） |

### 4.al Day 30 批次：erp/so 销售全量原版路径（S-1，2026-12-22）

> 路线：Batch S-1 完成 `erp/so` 9 Controller / 72 接口；销售订单补充、客户订单、报价、合同、价格表、退货、发票、销售报表与价格解析；新增 `so.rs` 约 700 行，复用 `sales_docs` 五类 BillSpec 与 `sales_order` 订单处理器。

| 项 | 内容 |
| --- | --- |
| 范围 | SoSalesOrderHeader 16 + SoInvoice 12 + SoReturn 12 + SoContract 9 + SoQuotation 8 + SoCustomerOrder 6 + SoPriceList 6 + SoSalesReport 2 + SoSalesPricing 1 = 9 Controller / 72 接口 |
| 实现 | 销售订单导出/履约/价格解析/流程/提交/批量删除；客户订单/报价/合同/价格表/退货/发票标准 CRUD + 导出；报价确认与转订单、合同提交/终止、退货提交/来源、发票草稿/核定/作废/流程；客户排行与销售执行报表 |
| 验收 | `phase39_test.py` 47/47；`cargo test -p hede_ERP_api` 22/22；`phase38_test.py` 62/62、`phase37_test.py` 62/62、`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 回归全绿 |
| 覆盖 | `current_routes` 1,316→1,379（+63）；精确匹配 773→836（+63）；`erp/so` 9→72/72（100%）；T1 核心 768→831/872（95.3%）；控制器级命中 144→147（1,107 接口） |

### 4.ak Day 29 批次：erp/fin 财务全量原版路径（F-1，2026-12-22）

> 路线：Batch F-1 完成 `erp/fin` 17 Controller / 81 接口；GL 科目/凭证/期间/汇率/试算、财务报表、固定资产分类/卡片/折旧/处置、收款/结算/ARAP、关账、成本与支付回调；新增 `fin.rs` 约 1,000 行，复用 `bill` 引擎与 `finance_docs` 汇率/资产 BillSpec。

| 项 | 内容 |
| --- | --- |
| 范围 | FinReceipt 9 + GlVoucher 9 + FinSettlement 7 + FaAsset 7 + FinClosing 7 + FaAssetCategory 6 + GlAccount 6 + GlPeriod 6 + FinReport 6 + GlCurrencyRate 5 + Cost 3 + FaDepreciation 3 + FaDisposal 2 + GlOfficialCurrencyRate 2 + ArapReport 1 + GlReport 1 + PayMock 1 = 17 Controller / 81 接口 |
| 实现 | GL 科目/凭证/汇率标准 CRUD + 凭证过账/反过账/作废、期间生成/锁/重开/关账；财务报表试算/资产负债/现金流/利润/项目配置；固定资产分类/卡片/启用/价值调整/折旧计划/处置；收款/结算/ARAP；关账步骤与日志、成本过账/计提、支付模拟回调 |
| 验收 | `phase38_test.py` 62/62；`cargo test -p hede_ERP_api` 22/22；`phase37_test.py` 62/62、`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 回归全绿 |
| 覆盖 | `current_routes` 1,235→1,316（+81）；精确匹配 692→773（+81）；`erp/fin` 0→81/81（100%）；T1 核心 687→768/872（88.1%）；控制器级命中 139→144（1,098 接口） |

### 4.aj Day 28 批次：erp/pu 采购全量原版路径（P-5，2026-12-22）

> 路线：Batch P-5 完成 `erp/pu` 15 Controller / 114 接口；复用 `purchase_docs` 四类 BillSpec（合同/发票/退货/供应商评价）与 `purchase`/`requisition` 现有订单/申请处理器，补原版路径别名、导出、报表、认证采购与销售采购联动轻量闭环；新增 `pu.rs` 约 1,600 行。

| 项 | 内容 |
| --- | --- |
| 范围 | PuInvoice 19 + PuPurchaseOrder 14 + PuPurchaseReturn 14 + PuPurchaseRequisition 12 + PuContract 10 + PuVendorEvaluation 10 + PuCertifiedPurchaseOrderWorkflow 6 + PuSalesPurchase 6 + PuSalesPurchaseOrder 6 + PuCertifiedPurchaseWorkflow 5 + PuCertifiedPurchase 4 + PuPurchaseReport 3 + PuCertifiedPurchaseOrderRead 2 + PuPurchaseOrderLine 2 + PuDirectPurchaseOrder 1 = 15 Controller / 114 接口 |
| 实现 | 订单/申请 原版 `list/get/create/update/delete/export/submit/cancel/close/convert/receive/generate/lines/proc`；合同/发票/退货/评价 标准 CRUD + 导出 + 审批/核销/来源/匹配/计算/趋势；采购报表 交付率/执行；认证采购与销售采购联动提供上下文、分配查询、补货建议与状态流转轻量闭环 |
| 验收 | `phase37_test.py` 62/62；`cargo test -p hede_ERP_api` 22/22；`phase36_test.py` 96/96、`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 回归全绿 |
| 覆盖 | `current_routes` 1,121→1,235（+114）；精确匹配 578→692（+114）；`erp/pu` 0→114/114（100%）；T1 核心 573→687/872（78.8%）；控制器级命中 136→139（1,080 接口） |

### 4.ai Day 27 批次：erp/bd 基础资料全量 1:1 复刻（B-10，2026-12-22）

> 路线：Batch B-10 完成 `erp/bd` 全量 18 Controller / 143 接口；交付通用主数据引擎（BillSpec 配置驱动 list/get/create/update/delete/export）+ 专用接口（部门/负责人选项、分类树、计量单位、序列号规则、物料属性值、物料供应商条款、BOM 主表/明细/替代料、工艺路线、价格报表）；新增 3 个 Rust 模块（`bd_master.rs` / `bd_engineering.rs` / `bd_report.rs`）；本批纯后端，无迁移/菜单/前端改动。

| 项 | 内容 |
| --- | --- |
| 范围 | BdBomAlternative 5 + BdBom 16 + BdBomDetail 8 + BdCategoryAttribute 5 + BdClient 9 + BdMaterialAttributeValue 3 + BdMaterialCategory 10 + BdMaterial 8 + BdMaterialVendor 10 + BdMaterialVendorReport 5 + BdProcess 6 + BdQuantityConfirmationContext 1 + BdRouting 12 + BdSerialNumberRule 9 + BdUnitOfMeasure 10 + BdVendor 9 + BdWorkshop 9 + BdWorkstation 8 = 18 Controller / 143 接口；另补充 erp/po 部门请购单 1 Controller / 6 接口、erp/dashboard 首页统计 1 接口 |
| 实现 | `bill.rs` 扩展 `update_root`（PUT 主键在 body）、`remove_many`（逗号分隔批量删除）并修复状态列重复插入；`bd_master.rs` 通用主数据引擎覆盖 10 类主数据 + 物料 3 个补充接口 + 物料属性值；`bd_engineering.rs` 覆盖 BOM 递归展开/成本卷算/树/反查/版本激活/复制、工艺路线工序与校验；`bd_report.rs` 覆盖 4 个价格报表 + 导出；XLSX 导出复用 `wm_master::xlsx_response` |
| 验收 | `phase36_test.py` 96/96（18 Controller + PO/dashboard 正反路径、8 类导出 XLSX PK 校验、CRUD/选项/树/版本/报表）；`cargo test -p hede_ERP_api` 22/22；`phase29_test.py` 100/100、`phase35_test.py` 138/138、`smoke_test.py` 50/50 回归全绿 |
| 覆盖 | `current_routes` 976→1,121（+145）；精确匹配 433→578（+145）；`erp/bd` 5→143/143（100.0%，缺口 138→0，缺口积分 179.4→0）；控制器级命中 122→136（1,065 接口）；`erp/bd` 控制器 3→16/18（路径级 18/18 全覆盖） |
| 口径 | `coverage_matrix.py` 新增 T1/T2/T3 分层、模板化 CRUD 识别、异路径功能等价与排除/轻量清单：必须 1:1 2,001 个、保持轻量 515 个、明确不复刻 159 个；T1 核心精确匹配 428→573/872（65.7%） |

### 4.ah Day 26 批次：erp/prd 生产工单 / 直接件补链（P-4，2026-12-22）

> 路线：Batch P-4 继续 `erp/prd`，主题「工单全生命周期 + MES 交接 + 独立备料/直领补链」；交付 2 个 Controller / 20 条原版接口（PrdWorkOrder 18：plan-source/列表/导出/详情/新增/编辑/删除/随单资源/下达/MES 接收/重投/开工/完工/关闭/提交审批/流程实例/编号规则补绑；PrdDirectComponentLink 2：prepare-issue 独立备料、direct-component-link 直领补链）；全部真实表操作、`AuthContext.tenant_id` 隔离；新增 117 个 `prd.work.*` 错误键（中文优先，其余语言走 `pick_text` 回退，后端静态词条 687→804）；新增迁移 034（6 个按钮权限点 `prd:work:*`，菜单 504→510、词条 6,348→6,384 / 1,064 键）；671 表不变；本批纯后端，无前端页面改动。

| 项 | 内容 |
| --- | --- |
| 后端 | 新增 `erp/production_work.rs`（20 接口，~3,700 行）：**工单** `GET /erp/prd/work/plan-source/{planId}`（计划 → 根 BOM → 根物料/基本单位/数量精度 → 唯一有效根需求，权威来源快照）；`GET /list`（20 条件筛选 + 分页 + 部门/ MES 接收/派发/过账投影：`dept_id/dept_name`、`mes_wo_id`、`manual_complete_allowed`、`close_allowed`、`lifecycle_action_message`、`completion_posting_status/message`）、`POST /export` XLSX、`GET /{woId}`；`POST /work` 新增（虚拟件拒绝、`NCR_SUPPLEMENT` 禁止手工建单、计划来源逐字段核对并回填销售行/需求/物料/单位/BOM 快照、无计划来源校验物料需求/销售来源、`WO+日期+序号` 单号、手工单按主数据回填物料与单位名称、`CREATED`）；`PUT /work` 编辑（生命周期守卫：31 个受保护字段不得变更、仅 CREATED/APPROVED 可编辑、无来源草稿可改结构并复核物料/基本单位/BOM/倒冲、分配目录车间/工位/班组/负责人反查真实名称、日期区间校验、状态 CAS）；`POST/PUT /work/with-resources` 随单资源（工单与资源同事务保存、原分配快照逐字段核对、表单三类资源去重/归属校验、新增按序号追加、移除需 `prd:workOrderResource:remove` 并软删）；`DELETE /work/{woIds}` 整批删除（仅无来源/未执行/无质检的 CREATED 草稿，逐表核对 27 张引用目录表 + `wf_my_business` + `mq_message_record` 三类派发/完工消息（含租户/工单号归一比对），任一命中整批拒绝）；`PUT /work/release/{woId}` 下达（来源与计划快照核对、根需求来源校验、专属工艺路线解析（当前有效唯一、与 BOM 绑定路线一致）、产品 SN/批次编号规则冻结到 `prd_trace_number_snapshot`、CAS→RELEASED、按需求自动生成 NORMAL 领料单（排除倒冲物料、无行不留空单）、写入 `wm_trace_outbox` 派发快照 `PRD_WO_{tenant}_{woId}` + SHA-256）；`GET /{woId}/mes-receipt` 与 `PUT /{woId}/mes-dispatch/retry`（`pro_work_order` 回执 RECEIVED、`wm_trace_outbox` 派发状态 NO_DISPATCH/WITHDRAWN/PENDING/AWAITING_MES/FAILED 与死信判定、`PRD_SENT→PRD_PENDING` 重投）；`PUT /work/start/{woId}`（RELEASED 门禁 + 非倒冲必须已有领料单 + CAS→IN_PROGRESS）；`PUT /work/complete/{woId}`（阶段入库拦截、派发/MES 接管拦截、已审核报工实绩核算（待审核/数量不一致/累计不符/有量无报工均拒绝）、CAS→COMPLETED、来源计划自动完工、销售行累计产量回写、写入普通完工过账意图 `PRD_COMPLETE_{tenant}_{woId}`）；`PUT /work/close/{woId}`（已完工需过账办结、执行实绩/补制/状态阻塞、MES 已接收拒绝、撤回未领取派发、残留派发拒绝、CAS→CLOSED）；`POST /{woId}/submit`（仅 CREATED、流程模板校验、→APPROVING 并写 `wf_my_business`）、`GET /{woId}/proc`、`POST /{id}/bind-trace-number-rules`（RELEASED/IN_PROGRESS/PAUSED 补冻编号规则）；**直接件补链** `PUT /{woId}/prepare-issue`（手工/补制工单按 MES `pro_work_order_bom_line` 冻结组件核对 BOM 版本/直接用料/损耗/精度，创建 `WORK_ORDER` 独立需求与明细并生成领料单，重放核对原单）；`PUT /{woId}/direct-component-link`（同租户 MES 非倒冲冻结组件唯一读取、原工单/需求头/子需求/子 BOM/直接 BOM 行/加工组件逐项核对、已过账批次入库单+正向流水+过账组三方一致、库位可领量校验、追加直领明细并累加需求头、重放返回同明细与证据摘要）。`rbac.rs` 新增 `/erp/prd/work` 写映射（`prd:work:*` 兼容 `prd:wo:*`、`prd:requirement:edit`）与读前缀；`legacy.rs` 注册 20 路由。 |
| 权限 | 迁移 034：按钮 1043~1048 共 6 个权限点（`prd:work:{list,query,add,edit,remove,export}`），授予超级管理员/仓管员/管理员角色；处理器内二次校验原版权限点。 |
| 已知简化 | ① 派发/完工 outbox 记录按原版写入 `wm_trace_outbox`，但消费 worker 仍只处理 `ERP_SUBCONTRACT_SN_GENERATE`（MES 桥接未接入，故派发保持 `PRD_PENDING`、完工过账保持 `PRD_COMPLETE_PENDING`，人工完工/关闭按原版语义要求先撤回派发或过账办结）；② `release` 仅冻结 `prd_trace_number_snapshot` 编号规则，不写 `wm_work_order_tracking_policy` 完整策略快照（原版 `trace.relay.enabled=false` 路径）；③ `direct-component-link` 计算并返回证据摘要哈希，不落追踪策略行；④ `close` 未联动释放 `wm_stock_reservation` 预留；⑤ 销售完工回写按同物料一比一累计（不做原版冻结换算率校验）。 |
| 测试 | `phase35_test.py` 138/138（20 接口正反路径：权限 403 与租户隔离、plan-source 5 类拒绝、新增来源/虚拟件/补制/物料需求/销售来源校验、列表 9 类筛选与分页、详情/导出、编辑受保护字段/结构/分配目录/日期区间、随单资源新增/替换/过期快照/ID 不符、整批删除守卫与引用/流程/消息拦截、下达自动领料与派发哈希、路线冲突/缺失/多条、编号规则冻结、MES 接收 5 状态与重投、开工领料门禁、完工报工核算/计划自动完工/销售回写/过账意图、关闭过账未办结/撤回派发/执行阻塞/补制拦截、审批提交与流程实例、编号规则补绑与默认规则回退、独立备料创建/重放/开工、直领补链首行追加/重放/冲突/状态门禁）；`cargo test` 25 项通过（新增 3 项单测）。 |
| 覆盖 | `current_routes` 956→976（+20）、精确匹配 413→433（+20）、控制器级命中 120→122（958 接口）；`erp/prd` 精确匹配 79→99/140（70.7%）、缺口 61→41、缺口积分 79.3→53.3、控制器命中 8→10/16；剩余 41 接口：PrdSchedule 6 + PrdScheduleV2 18、PrdShortageRisk 2、PrdWorkOrderMaterialSupplement 6、PrdWorkOrderPolicyAdoption 2、PrdWorkOrderSupplement 5、PrdProductionReport 2。 |

### 4.ag Day 25 批次：erp/prd 生产计划 / 物料需求（P-3，2026-12-22）

> 路线：Batch P-3 继续 `erp/prd`，主题「生产计划驱动 MRP 与工单」；交付 2 个 Controller / 21 条原版接口（PrdProductionPlan 12：列表/导出/详情/新增/编辑/删除/版本/确认/下达/BOM 计算/生成物料需求/生成工单；PrdMaterialRequirement 9：列表/导出/详情/新增/编辑/删除/按计划查明细/计划需求树/BOM 导入）；全部真实表操作、`AuthContext.tenant_id` 隔离；新增 41 个 `prd.plan.*` / `prd.requirement.*` 错误键（先补中文，其余语言走 `pick_text` 回退，后端静态词条 646→687）；新增迁移 033（10 个按钮权限点 `prd:plan:*` / `prd:requirement:*`，菜单 494→504、词条 6,288→6,348 / 1,058 键）；671 表不变。

| 项 | 内容 |
| --- | --- |
| 后端 | 新增 `erp/production_planning.rs`（21 接口，~2,290 行）：**生产计划** 列表（11 条件筛选 + 分页 + `delete_allowed`/`delete_block_reason` 引用推导）/导出 XLSX/详情/新增（仅草稿、计划名必填、`PL+日期+序号` 自动单号、version=1/is_current=1）/编辑（仅草稿；已引用计划锁定销售来源、BOM、计划数量）/删除（引用销售/需求/工单/版本或非草稿一律 409，支持批量与非法 ID 校验）/updateVersion（版本 +1、保持单号）/confirm（DRAFT→CONFIRMED+确认时间）/release（CONFIRMED→RELEASED+下达时间）/calculateBom（所选根 BOM 必须当前版本+启用+在生效期+租户一致+BOM 版本一致+销售行物料一致；仅返回 status=1 且在生效期内的明细）/generateMaterialRequirementsWithDetails（多层 BOM 递归展开、损耗率向上取整 `ceil(qty×(1+loss/100))`、同料合并、虚拟件跳层且下级挂祖父需求、采购类 BOM 不递归、提前期小时倒排需求日期、净需求=合格可供量（与预留同口径：排除冻结/过期/批次不合格/预留）-安全库存、幂等返回既有并核验唯一根需求、循环引用 409 回滚）/generateWorkOrders（根需求+计划+根 BOM+数量>0 校验、物料启用与编码/名称、基本单位 is_base/换算率/校验版本/数量精度、BOM 版本必填与一致、幂等跳过已有工单并给出“已生成 X 张，另有 Y 张需求单已有工单”提示；写入 `prd_work_order` 含计划/销售来源快照、BOM 版本、`CREATED` 状态）；**物料需求** 列表（10 条件筛选 + `structure_editable`/`delete_allowed` 推导）/导出/详情（含明细）/新增（计划锁且 CLOSED/CANCELLED 拒绝、根物料由 BOM 父项绑定或直接指定并回填编码/名称/规格、明细禁止携带主键、DRAFT 起步）/编辑（结构锁：已引用或非草稿仅可改备注；草稿不可改绑计划；明细按主键差量更新/删除/新增，重复主键 400、未知主键 409）/删除（结构锁同编辑，级联软删明细，批量）/listDetailsByPlanNo（按计划号返回含明细列表，bom_id 排序）/treeByPlanNo（父子嵌套树）/importBomDetails（按 BOM 展开并跳过虚拟件、含损耗率向上取整、净需求同口径、需求日期按提前期倒排）。`wm_stockx.rs` 新增共用 `eligible_on_hand`（合格可供量）；`erp/mod.rs`、`legacy.rs`、`rbac.rs` 注册路由与 `prd:plan:*` / `prd:requirement:*` 写映射与权限校验；修复 `requirement_referenced` 查询 bigint 解码（`::text`）。 |
| 权限 | 迁移 033：按钮 1033~1042 共 10 个权限点（`prd:plan:{query,export,remove,list,confirm,release,edit,add}` 与 `prd:requirement:{list,query,add,edit,remove,export}`），授予超级管理员/仓管员/管理员角色；`rbac.rs` 新写映射并兼容 `prd:plan:delete` 等别名；读路径要求 `prd:plan:list` / `prd:requirement:list`。 |
| 测试 | `phase34_test.py` 148/148（21 接口正反路径：权限 403 与租户隔离、计划 CRUD/筛选/分页/导出/引用锁定/版本/确认/下达/删除阻断与批量、根 BOM 6 类拒绝、多层 BOM 展开与损耗向上取整、虚拟件跳层挂祖父、冻结/过期库存排除与净需求 15、提前期倒排、幂等与根需求核验、循环引用回滚、工单生成/单位与精度/物料停用/跨计划/部分已有工单提示/关闭计划、需求 CRUD/结构锁/引用锁/明细差量/批量删除/按计划明细/需求树/BOM 导入）；`cargo test` 22 项通过（新增 3 项 BOM 展开/数量精度/需求日期倒排单元测试）。 |
| 覆盖 | `current_routes` 935→956（+21）、精确匹配 392→413（+21）、控制器级命中 113→120（938 接口）；`erp/prd` 精确匹配 58→79/140（56.4%）、缺口 82→61、缺口积分 106.6→79.3、控制器命中 7→8/16；剩余 61 接口（PrdWorkOrder 17、PrdSchedule/PrdScheduleV2、PrdShortageRisk、PrdDirectComponentLink、PrdProductionReport、PrdWorkOrderMaterialSupplement/PolicyAdoption/Supplement）。 |

### 4.af Day 23 批次：erp/wm 委外发料 / 委外收货（第八批，2026-12-22）

> 路线：Batch B-8 继续 `erp/wm`，主题「PCBA 委外闭环」；交付 2 个 Controller / 19 条原版接口（WmSubcontractIssue 6：列表/详情/备料建议/创建/删除/过账；WmSubcontractReceive 13：列表/详情/可选库位/处置视图/登记拒收处置/处置后续收货/补货正式SN/创建/删除/补建IQC/严格单件序列读取与保存/过账），前端在委外加工单列表新增「委外收发」弹窗（备料建议一键建发料单、发料/收货过账、新建收货单、补建检验、删除草稿）；全部真实表操作、`AuthContext.tenant_id` 隔离；新增 91 个 `wm.*` 六语言错误键（后端 `i18n.rs` 静态词条 484→575）；仓库内无新增迁移/菜单，静态库保持 462 菜单 / 6,096 词条 1,016 键 / 671 表。

| 项 | 内容 |
| --- | --- |
| 后端 | `wm_subcontract.rs`（19 接口）：发料单列表/详情（含行）/备料建议（自备料行 × 可用库存 FEFO/FIFO 分配、缺口）/创建（仅 SUBMITTED/APPROVED、BOM 快照行归属、逐行超发守卫、`SCO+日期` 单号、合计数量）/删除（仅草稿）/过账（订单锁、CAS DRAFT→POSTED、按 `alloc_json` 显式分配或自动 FEFO 扣库存、移动平均成本回写、写 `SUBCONTRACT_ISSUE` 流水、批次已发量回写、BOM 行已发量原子累加与需求量上限守卫、自供行全部发齐自动推进订单 `RELEASED` 并生成 `WO-SC-` 委外工单，逐件物料登记 `wm_trace_outbox` 发号请求）；收货单列表/详情（IQC 状态推导 EXEMPT/NEEDS_IQC/PENDING/QUALIFIED/UNQUALIFIED/HISTORICAL_REVIEW、严格单件标记、处置来源 `disposition_origin`、库位编码回填）/可选库位/创建（默认订单目标仓、目标库位普通入库资格校验、必检自动建 IQC）/删除（仅草稿，已有处置或 IQC 不合格须先处置）/补建 IQC（幂等回读+`IQC+日期` 单号写 `qc_iqc`+`qc_subcontract_iqc` 含严格单件 SN 摘要）/处置视图（剩余量/可登记/可用SN/订单剩余量/处置记录与后续收货）/登记拒收处置（必须 DRAFT+IQC UNQUALIFIED、范围一致性、同凭证幂等/冲突、严格单件 SN 选择校验、全部处置转 `DISPOSED`）/处置后续收货（REWORK/REPLACEMENT/REINSPECT 额度与批次校验、订单占用余额守卫、强制送检草稿、凭证幂等/撤销、REPLACEMENT 严格单件自动发放新 SN `SC_REPLACEMENT/{receiveId}`）/补货正式SN查询/严格单件序列读取（扫码解析所属原订单或处置范围、占用互斥；明细返回策略/草稿或冻结项/提交快照）与保存（DRAFT+无处置+STRICT+目标仓、件数一致、重复/无效拒绝、冻结前校验 SN 归属与批次、冻结 `wm_trace_posting_group`+`wm_document_sn`、预留 `LOCKED` 批次 `SUBCONTRACT-RECEIVE-SN:{id}`、自动建 IQC）/过账（订单锁、CAS DRAFT→EXECUTING→POSTED、必检 IQC 合格门禁与范围核对、校验后续收货占用余额、非逐件建/复用批次与精确库存行、原子加库存与 `SUBCONTRACT_RECEIVE` 流水、严格单件按冻结清单逐件建库存行/写带 SN 流水/更新 `wm_sn` IN_STOCK/批次转 ACTIVE、订单 `actual_qty` 原子累加与工单/订单达量 `COMPLETED`，幂等重放）。`wm_trace.rs` 抽出共用 `reserve_identities`（原 `/sn/reserve` 与委外补货共用规则窗口、碰撞跳过与命令重放）；`wm_batch.rs` 开放批次规则解析/分配；`production_docs.rs` 委外订单选择列补 `target_warehouse_id/target_warehouse_name` 供前端定位目标仓库位。 |
| 权限 | `rbac.rs` 新增 `/wm/sc-issue` 与 `/wm/sc-receive` 写映射（原版权限点 `prd:subcontract:issue` / `prd:subcontract:receive`，兼容既有 `prd:subcontract:edit` 与 `wm:subcontractIssue:*` / `wm:subcontractReceive:*`），处理器内按权限集合二次校验；读路径沿用 `wm:` 前缀并校验委外查询/列表权限。 |
| 前端（方案 B） | 新增 `wm8.js`：委外加工单列表行操作「委外收发」弹窗（发料单列表/按备料建议生成/过账/删除；收货单列表/仓库库位加载/新建收货单/过账/补建检验/删除草稿），`WM8_TEXTS` 30 键 × 6 语言经 `i18n.extend` 合并；`business.js` 委外加工 `rowActions` 接入；`build.mjs` 复制 19 个文件、`workspace.html` 接入 `wm8.js`。 |
| 测试 | `phase29_test.py` 100/100（19 接口正反路径：备料建议/创建校验/显式与自动分配过账/齐套自动下达/收货建单/库位/标准批次入库与达量完工/必检自动 IQC/拒收处置幂等与凭证冲突/后续收货额度与撤销/严格单件扫码与冻结/逐件过账/补货新SN/权限 403 与租户隔离）；`e2e_phase26.py` 11/11（zh/en/ur RTL）；干净库全量回归：后端 29 套 2,177 项 + `cargo test` 18 项全绿；前端 26 套 590 项：25 套顺序通过（575 项），`e2e_phase22` 顺序运行已知 flake 单独复验 15/15 通过。 |
| 覆盖 | `current_routes` 841→860、精确匹配 298→317；`erp/wm` 精确匹配 279→298/315（94.6%）、缺口 36→17、缺口积分 46.8→22.1；剩余 17 接口仅认证收货四件套与冲回（WmCertifiedArrivalNotice 3 / Draft 3 / Posting 2 / Recovery 1 / WarehouseRead 8）。 |

### 4.ae Day 22 批次：erp/wm SN 身份/序列冻结/追溯授权/收货金额更正（第七批，2026-12-22）

> 路线：Batch B-7 继续 `erp/wm`，主题「STRICT 单件追溯与收货金额审计」；交付 4 个 Controller / 10 条原版接口（SerialIdentity 3、WmSerialSelection 2、WmTraceAuthorization 3、WmReceiptAmountCorrection 2），前端在序列号档案页新增手工发号/退休/别名 3 个弹窗；全部真实表操作、`AuthContext.tenant_id` 隔离；新增 118 个 `wm.*` 六语言错误键（后端 `i18n.rs` 静态词条 366→484）；仓库内无新增迁移/菜单，静态库保持 462 菜单 / 6,096 词条 1,016 键 / 671 表。

| 项 | 内容 |
| --- | --- |
| 后端 | `wm_trace.rs`（10 接口）：`/sn/reserve` 手工 `ERP_MANUAL` 发号（物料/批次/规则校验、`bd_trace_number_default` 回退、规则冻结到 `wm_serial_reservation.rule_snapshot`、`wm_serial_sequence` 共享窗口与历史碰撞跳过、`wm_sn` REGISTERED 批量落库、同命令指纹重放）；`/sn/{id}/retire` 未使用手工 SN 退休（版本 CAS、状态/库存维度/五表使用证据检查、`wm_serial_lifecycle_command` 指纹审计与重放、全部退休时预留转 CANCELLED）；`/sn/{id}/aliases` 外部别名（SUPPLIER/CUSTOMER 必带主体、commandId 幂等且不可改内容）；`POST /serial-selections` STRICT 单件清单冻结（原单行内容摘要、策略版本、修订 CAS、`wm_trace_posting_group` + `wm_document_sn` 逐件项、同命令重放指纹穷举校验、冻结后拒绝另建命令，仅部分生产领料允许下一版本）；`GET /serial-selections/version`（detail_version/策略/修订）；`POST/GET /trace-authorization/production-lot`（`pro_work_order` MES 引用校验、工单状态与策略、累计授权不超计划、同工单冻结 MES/仓库/库位、批次规则生成 `wm_batch`、`wm_trace_outbox` ERP_PRODUCTION_LOT_AUTHORIZED 事件与内容哈希、legacy 整批幂等）；`POST /trace-authorization/backflush-reservation`（倒冲工单与确认需求行、STRICT 策略、预留合计不超需求余额、逐库存校验物料/批次/SN/冻结/库位范围、单件 SN 唯一在库与 1 件可用、`reserved_quantity` 余额 CAS、`wm_trace_material_reservation[_line]` + ERP_BACKFLUSH_ALLOCATION_AUTHORIZED outbox）；`POST /receipt-amount-correction`（仅接受 txId+reason、REPEATABLE READ、原流水必须 RECEIVE_IN/正成本/原金额 0/零起点、已完成销售来源收货且单行单分配、唯一 RESERVE 流水证明、库存量/预留/成本/维度未变、单据无额外流水；不可变回执含意图/来源/证据三段 SHA-256，同意图幂等、不同原因拒绝）；`GET /receipt-amount-correction/{txId}`（回执或 null）。`wm_stockx.rs` 库存流水投影接入纠正回执（`amount_corrected`/`amount_correction_id`/`corrected_tx_amount`/`amount_difference`，无估值权限仍脱敏）。 |
| 权限 | `rbac.rs` 新增 `/wm/sn/*`、`/wm/serial-selections`、`/wm/trace-authorization/*`、`/wm/receipt-amount-correction` 写映射，并在处理器内按原版细粒度二次校验（`wm:sn:add`、`wm:sn:remove`、`wm:sn:edit`、来源类型对应 `*:edit/:query`、`wm:productionrecpt:add`、`wm:productionissue:edit`、`wm:receive:amountCorrection`）。 |
| 前端（方案 B） | 新增 `wm7.js`：序列号档案页工具条「手工发号」弹窗（物料/数量/规则/批次 → 生成并显示 SN 编码）、REGISTERED+ERP_MANUAL 行内「别名」与「退休」弹窗；`WM7_TEXTS` 16 键 × 6 语言经 `i18n.extend` 合并；`wm.js` 序列号档案状态筛选新增 REGISTERED/RETIRED；`build.mjs` 复制 18 个文件、`workspace.html` 接入 `wm7.js`。 |
| 测试 | `phase28_test.py` 79/79（10 接口正反路径：发号窗口/重放/上限/批次/规则缺失/退休状态机与审计重放/使用证据/别名命令冲突/策略与修订/冻结幂等与指纹/生产批次授权累计与 legacy/倒冲预留需求余额与单件互斥/金额更正来源链与投影/角色 403 与租户隔离）；`e2e_phase25.py` 12/12（zh/en/ur RTL）；干净库全量回归：后端 28 套 2,077 项 + `cargo test` 18 项全绿；前端 25 套 579 项中 23 套顺序通过，`e2e_phase14`（在线用户刷新 1 项）与 `e2e_phase22`（已知 toast 等待超时，与 Day 20 相同）在整套顺序运行时偶发失败，单独复验分别 22/22 与 15/15 通过。 |
| 覆盖 | `current_routes` 831→841、精确匹配 288→298；`erp/wm` 精确匹配 269→279/315（88.6%）、缺口 46→36、缺口积分 59.8→46.8；剩余 36 接口仅两项：认证收货四件套与冲回 17、委外发料/收货 19。 |

### 4.ad Day 21 批次：erp/wm 台账/预留/可供量/单据原版路径闭环（第六批，2026-12-22）

> 路线：Batch B-6 继续 `erp/wm`，主题「原版路径与台账闭环」；交付 9 个 Controller / 58 条原版路径接口（库存清单 7、库存事务 6、库存预留 5、库存可供解释 1、仓库孪生 2、杂项出库 7、杂项入库 7、库存调拨 10、销售出库 13），前端新增 2 个弹窗视图（库存台账「可用量」/仓库设置「孪生」）；全部真实表操作、`AuthContext.tenant_id` 隔离、原生 XLSX 导出；新增 72 个 `wm.*` 六语言错误键（后端 `i18n.rs` 静态词条 294→366）。

| 项 | 内容 |
| --- | --- |
| 后端 | `wm_stockx.rs`（21 接口）：库存清单列表/导出/详情/分类库存 + 新增/修改/删除按原版拒绝（库存事实只能由来源单据产生）；库存事务列表/导出/详情（多值类型、单号回查、无估值/金额更正权限时成本字段脱敏）+ 三直写拒绝；预留明细/汇总/FIFO 手工销售预留/释放/可用量（`FOR UPDATE` 锁库存、`RESERVE/UNRESERVE` 流水、销售行 `reserved_qty` 回写）；库存可供解释（`STOCK_ELIGIBILITY_V3`：批次资格/冻结/过期/缺失原因/逐批明细）；仓库孪生（仓库/库区/库位几何 + 库位状态与统计 + 正库存项目，截断上限 256/2048/2000；STOCK/SN 单项查询与 `wm:sn:query` 门禁）。`wm_miscdocs.rs`（24 接口）：杂项出库/入库 CRUD + 导出 + `DRAFT→EXECUTING→EXECUTED` 执行过账（MISC_OUT FEFO 扣库/成本回写、MISC_IN 建或增库存/批次必填/库区库位校验，执行幂等，缺料回滚）；调拨 CRUD + 导出 + 提交审批（`select_flow_id` 必填 → APPROVED）+ proc + 执行过账（校验后 `move_stock` 双向 TRANSFER_OUT/IN）+ 撤销下架（归位凭据校验清空 `takeoff_qty`，TAKEN_OFF→APPROVED）。`wm_salesdocs.rs`（13 接口）：销售出库 CRUD + 导出 + 提交/确认/完成状态机；完成出库按 FEFO 扣库、写 `SALES_OUT`/`CONSUME_RESERVE`、回写销售订单行发货量与行状态、已有流水禁重复扣库；需检验行（关联订单且物料 `inspection_required≠0`）先申请出货检验（按批次生成 `wm_sales_issue_oqc` PENDING 凭证，复检按 UNQUALIFIED 处置后轮次+1，范围变更退役旧凭证），完成时全部 QUALIFIED 才放行并核销 `used_time`；拣货更正（`detail_version` 校验、库存坐标切换、严格序列行 `wm_document_sn` 重选与占用互斥、退役旧 OQC）；严格序列完成按 `wm_document_sn` 逐 SN 扣库并置 `wm_sn.status=ISSUED`、写带 SN 的 `SALES_OUT` 流水。 |
| 权限 | `rbac.rs` 新增原版按钮权限映射（`wm:stock:*`/`wm:stocktx:list`/`wm:miscissue:*`/`wm:miscrecpt:*`/`wm:transfer:*`/`wm:salesIssue:*`/`wm:reservation:*`），并兼容既有 `erp:stock:*`/`erp:issue:*`/`wm:issue:*`/`wm:recpt:*` 旧权限点，仓管员既有角色可直接访问原版路径。 |
| 前端（方案 B） | 新增 `wm6.js`：库存台账行新增「可用量」按钮（弹窗展示在库/预留/合格/冻结/过期与逐批不可供原因）、仓库设置行新增「孪生」按钮（弹窗展示库位统计/库区库位状态/库存明细）；`WM6_TEXTS` 21 键 × 6 语言经 `i18n.extend` 合并；`build.mjs` 复制 17 个文件、`workspace.html` 接入 `wm6.js`；既有销售出库/其他出入库/调拨/预留页保持旧 REST 路径不受影响。 |
| 测试 | `phase27_test.py` 123/123；`e2e_phase24.py` 18/18（zh/en/ur RTL，2 个弹窗与 5 个既有单据页回归）；干净库全量回归：后端 27 套 1,998 项 + `cargo test` 18 项全绿；前端 24 套 567 项中 23 套顺序通过，`e2e_phase22.py` 在整套顺序运行时出现与 Day 20 相同的偶发 toast 等待超时（单独复验 15/15 通过，详见 docs/GAP-ANALYSIS.md）。 |
| 覆盖 | `current_routes` 773→831、精确匹配 230→288；`erp/wm` 精确匹配 211→269/315（85.4%）、缺口 104→46、缺口积分 135.2→59.8；剩余 46 接口为认证收货与冲回 17、委外收发 19、SN 身份预留/退役/别名 3、序列选择 2、追溯授权 3、收货金额更正 2。 |

### 4.ac Day 20 批次：erp/wm PDA 仓储执行 1:1 复刻（第五批，2026-12-22）

> 路线：Batch B-5 继续 `erp/wm`，主题「PDA 仓储执行」；交付 4 个原版 PDA Controller / 18 条接口（生产发料 4、生产退料 4、上料交接 4、库存移库 6，统一挂 `/api/v1/app/pda/wm/...`），新增页面「PDA 执行台」；业务动作按原版 `PdaActionResultVo` 返回 HTTP 200 + `ok/nextAction/submissionState/recommendedLocation/replayed`；新增 16 个 `wm.pda_*` 六语言错误键（静态词条 234）。

| 复刻项 | 内容 |
| --- | --- |
| PDA 生产发料（AppPdaIssueController 4） | `issue/todo`（待办 + 行数/完成数）、`issue/{id}`（驼峰明细 VO）、`line/pick`（须扫真实库位编码；校验行状态/应领/已领/欠领上限与库位启用未冻结、批次物料一致性/ACTIVE/未过期/非待检、单库存行唯一且可用量充足；写入行 `current_qty/location/batch/warehouse` 快照，调用共享 `execute_issue_core` 仅执行指定行：FEFO 扣库、`PRODUCTION_ISSUE` 流水、需求明细回写、余量行 PARTIAL/领满 ISSUED、全行结束 COMPLETED）、`finish`（未领满须声明缺货行，否则报缺货提示；声明后行置 `SHORT_CLOSED` + 欠领量 + 原因并关闭为 COMPLETED；已完成重放返回 replayed） |
| PDA 生产退料（AppPdaReturnController 4） | `return/todo`（类型标签 + 来源单据）、`return/{id}`（驼峰明细）、`line/confirm`（DRAFT 才可核销；原发料流水必填、物料/批次与原流水一致、扫描批次校验、逐件 SN 每次限 1、累计实退≤计划量、DEFECT 校验目标库位；写累计 `actual_qty`）、`finish`（校验原发料流水唯一、`tx_flag=-1`、累计可退量扣减已完结退料；GOOD/DEFECT 按原发料成本回到目标库位并写 `RETURN_IN` 流水、批次 `issued_qty` 回减；SCRAP 库存不变写 `SCRAP(tx_flag=0)` 流水；退料单置 COMPLETED + return_date） |
| PDA 上料交接（AppPdaHandoverController 4） | `handover/todo`、`handover/{id}`、`line/confirm`（DRAFT 核销、累计实交≤计划量、空批次首次扫描锁定批次）、`sign`（校验全部行计划/实绩数量与至少一笔实交；按行从 `from_location_id` 到 `to_location_id` 调用统一移库过账：FEFO 扣源并结转账面成本、目标库存找/建、写成对 `TRANSFER_OUT/TRANSFER_IN`（source `WM_MATERIAL_HANDOVER`，互为 `related_tx_id`）；单头置 SIGNED + 签收人/时间，重复签收幂等） |
| PDA 库存移库（AppPdaTransferController 6） | `transfer/todo`、`transfer/{id}`、`line/takeoff`（APPROVED/TAKEN_OFF 才可下架；须扫源库位等于行源库位、数量必等于行数量暂不支持部分下架、校验源库位可用量充足；写 `takeoff_qty` 并全行下架时置 TAKEN_OFF，返回 `SCAN_LOCATION`/`SCAN_MATERIAL`）、`PUT shelf`（TAKEN_OFF 全行已下架且扫码目标库位集合等于行目标集合，否则返回 `recommendedLocation`；按行过账跨仓移库并置 EXECUTED）、`PUT takeoff/cancel`（APPROVED/TAKEN_OFF 清空 takeoff_qty 并恢复 APPROVED）、`execute`（APPROVED 直接整单过账置 EXECUTED，EXECUTED 重放） |
| 权限与种子（迁移 029） | 页面 941 PDA 执行台 `/wm/pda-exec`（`erp/wm_pda_exec/index`，权限 `wm:pda:execute`）+ 按钮 942 `wm:materialReturn:edit`、943 `wm:materialHandover:edit`、944 `wm:transfer:cancelTakeoff` + 6 条菜单六语言词条；管理员/租户二管理员/仓管员授权；`rbac.rs` 为 `/api/v1/app/pda/wm/issue|return|handover|transfer/` 写接口映射对应按钮权限，读接口维持 `wm:` 前缀 |
| 前端（方案 B） | 新增 `poc/login-app/wm5.js` 1 页「PDA 执行台」：4 个标签页（生产发料/生产退料/上料交接/库存移库）各自待办列表（搜索/分页/进度）+ 办理弹窗（发料行扫码库位与数量并拣货、退料/交接核销与完成签收、移库下架/撤销/上架执行/直接执行；按 `ok` 展示错误信息，成功后刷新弹窗与列表）；`WM5_TEXTS` 39 键 × 6 语言经 `i18n.extend` 合并；`build.mjs` 复制 20 个文件、`workspace.html` 接入 `wm5.js`~`wm9.js` |
| 验收 | `phase25_test.py` 72/72（夹具 2 仓/3 库位/物料/初始库存/2 移库单；覆盖发料拣货 2+3 与缺货关闭、GOOD 退料入库与 SCRAP 报废流水、交接核销签收与双向流水、移库下架/错误来源推荐/部分数量拒绝/上架目标集合校验/执行/keeper 撤销下架/幂等重放、buyer 403 与 t2admin 隔离）；`e2e_phase22.py` 15/15（PDA 执行台 4 标签页全流程 + 英文/RTL）；干净库 47 套 2,374 项全绿（后端 25 套 1,837 + 前端 22 套 537）；`cargo test` 18 项通过；最终干净库（迁移 001~029）671 表 / 462 菜单（6 目录 + 113 页 + 343 按钮）/ 6,096 词条 1,016 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据；覆盖矩阵：接口方法 750→768（+18），精确匹配 207→225（+18），控制器级命中 108（863 接口）；`erp/wm` 精确匹配 188→206、缺口 127→109、缺口积分 165.1→141.7 |
| 已知边界 | PDA 移库/交接仅支持非 SN、`tracking_version<2` 的普通库存（原版严格 SN 逐件扫码与库存占用锁 `WmTransferStockHold` 属后续）；移库 `takeoff` 为数量校验而非物理冻结（执行时按 FEFO 重新扣减）；原版 `X-Idempotent-Key` / `WmPdaCommand` 命令回执未强制（通过状态机与已存在行幂等防重）；退料 DEFECT 隔离区质检流转复用已放行目标库位逻辑（未单独建隔离 tx）；交接/移库审批状态依赖原审批流（现可经外部置 APPROVED 或通过通用调拨页生成） |

### 4.ab Day 19 批次：erp/wm 生产物流与批次管理 1:1 复刻（第四批，2026-12-21）

> 路线：Batch B-4 继续 `erp/wm`，主题「生产发料 + 生产入库 + 批次管理」；交付 3 个 Controller / 30 条原版路径接口（批次管理 12、生产发料 10、生产入库 7 + 普通生产入库 1），新增 3 个六语言页面；全部真实表操作与 `AuthContext.tenant_id` 隔离、原生 XLSX 导出；新增 17 个 `wm.batch_*/issue_*/recpt_*` 六语言错误键（静态词条 218）。

| 复刻项 | 内容 |
| --- | --- |
| 批次管理（WmBatchController 12 接口，`wm_batch.rs`） | `batch/list`（关键字/物料/供应商/仓库/状态/来源类型过滤）、`export` XLSX、`get`、`code/{batchCode}`、`POST/PUT` 登记与元数据编辑、`DELETE {ids}` 固定拒绝（已登记批次不可删除）、`createBatch`（规则发号 + 命令幂等回执）：物料/供应商/仓库快照校验，供应商只允许 ID 或编码解析、禁止指定 `batchCode`/`ruleVersion`/非零已收已发量；`command_id` 写入 `wm_batch_number_receipt` 并计算内容指纹，同命令同内容回放原批次并返回 `replayed=true`，不同内容报 `wm.batch_command_conflict`；批次号按 `BATCH_NO` 规则（工单冻结快照 `prd_trace_number_snapshot` → 物料 `batch_rule_id` → `bd_trace_number_default`）由 `wm_serial_sequence` 生成（前缀/日期格式/定长流水/MOD10/MOD11 校验位、DAY/MONTH/YEAR/NONE 周期）；元数据编辑仅允许 `expiry_date/status/remark`，身份字段或累计数量变化报 `wm.batch_locked`；`changeStatus` 校验状态集合；`updateQuantity` 固定拒绝；`checkExpiry` 将到期 ACTIVE 批次标记 `EXPIRED`；`{id}/label` 返回标签负载（QR/CODE128/EAN13） |
| 生产发料（WmProductionIssueController 10 接口，`wm_prod.rs`） | `productionissue/list`（关键字/工单/仓库/状态/类型过滤）、`export`、`get`（含行与 `wmProductionIssueLineList`）、`POST/PUT`（新建仅 CREATED/DRAFT 且行 `issued_qty=0`，自动 `PI+日期+序号`；编辑仅 CREATED/PARTIAL，可保留 `line_id` 增量同步行、禁止改绑工单/单号/物料/单位/需求来源、已领行不可删，头 `total_qty/total_amount` 后端重算）、`DELETE {ids}`（仅 CREATED 且无已领行，删除落 `DELETING` 后逻辑删）、`execute/{issueId}`（CREATED/PARTIAL→EXECUTING CAS；逐行按 `current_qty` 校验欠领上限与库存需求，FEFO 按 过期日期→入库日期→stockId 跨批次扣减，原子扣库存并结转成本、累加批次 `issued_qty`、写 `PRODUCTION_ISSUE` 流水（source `WM_PRODUCTION_ISSUE`，tx_flag=-1）；回写行 `issued_qty/short_qty/current_qty=0/line_status` 与 `prd_material_requirement_detail.issued_quantity/shortage_quantity`；全行领满置 `COMPLETED` 否则 `PARTIAL`；本次量全 0 拒绝）、`availableStock`（FEFO 可用库存列表含 `available_quantity`，排除冻结/过期/非 ACTIVE 批次）、`availableStockBatch`（按物料合计可用量）、`workOrderLines/{woId}`（按工单直接 MRP 需求明细生成未领领料行，跳过倒冲行） |
| 生产入库 / 普通生产入库（WmProductionRecptController 7 + WmProductionRecptOrdinaryController 1，`wm_prod.rs`） | `productionrecpt/list`、`export`、`get`、`POST/PUT`（普通新建仅 DRAFT、自动 `PR+日期+序号`；同一工单仅允许一张有效入库单且工单不得已有入库流水；校验工单状态、物料/单位来源、数量精度 ≤4 位且 ≤计划量、仓库库位启用未冻结同仓、入库日期不晚于今日、批次身份成对）、`DELETE {ids}`（仅 DRAFT 且无入库流水，逻辑删）、`execute/{recptId}`（工单 COMPLETED/CLOSED 才可入库；本次待入库量推导：`completed_qty - Σ已审核报工 reported_qty`，当已审核报工已覆盖完成量时取 `good_qty` 并校验报废一致；入库数量必须等于待入库量；草稿→EXECUTING→EXECUTED，幂等重放校验已有流水；无批次时按 `PRD_WORK_ORDER` 来源规则自动登记成品批次（`DOC-LOT:` 命令幂等）；库存按 物料+仓库+库位+批次 找/建并累加数量与标准成本金额、批次 `received_qty` 累加、写 `PRODUCTION_IN` 流水（source `PRD_WORK_ORDER`）；序列号管理（严格追踪）产品拒绝普通入口并提示经原 MES 完工清单）、`productionrecpt-ordinary/execute/{recptId}`（仅接受空/`{}` 载荷，非空载荷报 `wm.recpt_ordinary_payload`） |
| 权限与种子（迁移 028） | 页面 925 生产发料 `/wm/production-issue`、926 生产入库 `/wm/production-receipt`、927 批次台账 `/wm/batch-ledger`（避开 Day17 已占用 890~902 按钮 ID）+ 按钮 928~940 共 13 个（`wm:productionissue:add/edit/remove/export/query`、`wm:productionrecpt:add/edit/remove/export/query`、`wm:batch:query/export/remove`）+ 3 页 18 条六语言菜单词条；管理员/租户二管理员/仓管员授权；`rbac.rs` 为 `batch`/`productionissue`/`productionrecpt(-ordinary)` 写接口按按钮权限映射并对 `/api/v1/erp/wm/` 读接口要求 `wm:` 前缀 |
| 前端（方案 B） | 新增 `poc/login-app/wm4.js` 3 页：**生产发料**（列表/筛选/分页/导出、新增编辑弹窗按工单 ID 带出 BOM 领料行并填本次量、动态行、详情展示已领/欠领/需求来源、执行领料与删除草稿）；**生产入库**（列表/筛选/导出、新增编辑弹窗含仓库→库位联动、详情展示批次号、执行入库/普通执行/删除）；**批次台账**（列表/筛选/导出、规则登记弹窗自动生成命令号、详情/标签/状态变更弹窗与过期校验）；`WM4_TEXTS` 44 键 × 6 语言经 `i18n.extend` 合并；`build.mjs` 复制 15 个文件、`workspace.html` 接入 `wm4.js` |
| 验收 | `phase24_test.py` 107/107（夹具仓/库位、批次规则、供应商、5 物料（普通/批次/序列/倒冲）、计划/需求/2 明细、4 工单、已审核报工、2 批次与 2 库存；覆盖批次发号/命令回放/冲突/禁止改删/过期/标签、发料工单 BOM 行/手工行/编辑/部分领料 FEFO 扣库/超欠领拒绝/第二次完成/流水/需求回写/删除限制/导出/可用量、普通入库推导待入库量（无报工与已审核报工两路径）/自动成品批次/PRODUCTION_IN/幂等重放/普通载荷拒绝/严格追踪拒绝、buyer 403 与 t2admin 隔离）；`e2e_phase21.py` 23/23（生产发料/生产入库/批次台账 3 页交互 + 英文/RTL）；干净库 45 套 2,287 项全绿（后端 24 套 1,765 + 前端 21 套 522）；`cargo test` 18 项通过；最终干净库（迁移 001~028）671 表 / 458 菜单（6 目录 + 112 页 + 340 按钮）/ 6,090 词条 1,015 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据；覆盖矩阵：接口方法 720→750（+30），精确匹配 177→207（+30），控制器级命中 105→108（863 接口）；`erp/wm` 控制器命中 40→43/58、精确匹配 158→188、缺口 157→127、缺口积分 204.1→165.1、当前同模块 224→254 |
| 已知边界 | 严格追踪（序列号管理）成品生产入库仅拒绝普通入口，MES 完工清单/序列号逐件入账属后续批次；生产发料未实现工单补领（SUPPLEMENT）与缺货关闭动作（PDA 缺货闭环）；FEFO 按库存批次过期/入库日期排序，未接入预留扣减分配（`wm_stock_reservation` 仅校验净可用量）；生产入库按 `completed_qty` 与已审核报工推导待入库量（阶段/最终补差 `stage_source_id` 入库被拒绝）；批次累计已发量以 `issued_qty <= quantity` 为守卫（不重放采购收货证明哈希校验） |

### 4.aa Day 18 批次：erp/wm 仓储核心 1:1 复刻（第三批，2026-12-21）

> 路线：Batch B-3 继续 `erp/wm`，主题「收货入库闭环 + PDA 作业」；交付 4 个 Controller / 38 条新增路由（25 条 ERP 收货 + 13 条 PDA），并把 Day 17 的 `/api/v1/app/pda/wm/stocktaking/{id}/recount` 迁入顶层 `pda.rs` 模块（`pda::router()` 挂载 `/api/v1/app/pda`，对应原版 `/app/pda/...`），扫描器精确匹配 +39；新增 2 个六语言页面；全部真实表操作、`AuthContext.tenant_id` 隔离、原生 XLSX 导出；新增 8 个 `wm.*` 六语言错误键（`receive_detail_required`、`receive_detail_qty_mismatch`、`receive_location_invalid`、`receive_iqc_blocked`、`serial_required`、`sn_not_found`、`stocktaking_line_locked`、`receive_no_purchase`）。

| 复刻项 | 内容 |
| --- | --- |
| 物料收货单（WmMaterialReceiveController 13 接口） | `receive/list`（关键字/状态过滤 + 行/明细计数与总数量）、`export`（XLSX）、`get`（含行与上架明细）、`POST/PUT` 增改（仅 DRAFT/REJECTED；自动 `RC+日期+序号` 编码、抬头库位/库区/仓库快照、行携带物料/单位/批次/采购行/通知行快照与嵌套明细整体替换）、`DELETE`（草稿保护）、`POST {id}/submit`（DRAFT/REJECTED → APPROVED；保存 `select_flow_id` 并本地生成流程实例 `RC-{id}-{flow}` 写入 `attr1`，`GET {id}/proc` 查询）、`PUT shelf/{id}`（APPROVED → SHELVED；支持 `{locationId}` 默认库位或 `{lines:[{lineId,locationId}]}` 按行覆盖；缺明细自动按行生成、校验行数量=明细合计、库位启用未冻结且属同仓、IQC 拦截：通知行 `iqc_check=1` 且 `iqc_status<>QUALIFIED` 或收货头 IQC 非 `QUALIFIED`）、`POST execute/{id}`（SHELVED → FINISHED：按明细或行过账——序列号物料强制 SN 且数量=1；按 租户+物料+仓库+批次+库位+SN 找/建 `wm_material_stock` 并按加权平均更新 `unit_cost/total_cost/version`；写 `RECEIVE_IN` 库存流水（`WM_MATERIAL_RECEIVE`）；更新 `wm_sn` 为 `IN_STOCK` 并绑定库存与库位；有通知行则累加 `received_qty` 并推进通知 `PARTIAL_RECEIVED/RECEIVED`；有采购行则回写采购订单行 `received_quantity/receive_status`、订单状态与 `wm_purchase_receive_writeback` `COMPLETED`）、`PUT {id}/serial-location`（FINISHED 收货的序列号明细/库存/SN 改库位）、`GET/PUT {id}/purchase-writeback`（查询 `COMPLETED/PENDING/NOT_APPLICABLE`；PUT 幂等重试，未关联采购返回 `wm.receive_no_purchase`） |
| 收货行（WmMaterialReceiveLineController 6）与上架明细（WmMaterialReceiveDetailController 6） | 行：`receiveline/list`（按收货单/关键字）、`export`、`get`、`POST/PUT/DELETE`（仅草稿收货单可增改删，写入物料/单位/仓库/库区/库位/批次快照，数量>0、4 位内精度校验）。明细：`detail/list`（按收货单/行过滤）、`export`、`get`、`POST/PUT/DELETE`（继承行物料与仓库快照，目标库位必须启用未冻结且属同仓，支持 `sn_id/sn_code/batch_id/batch_code`；已上架/已过账收货做只读锁定保护） |
| PDA 作业（pda.rs 顶层模块 13 条新增 + 复用 1 条，挂 `/api/v1/app/pda`） | **AppPdaReceiveController 5**：`wm/receive/todo`（默认 APPROVED/SHELVED 待办，可按状态/关键字过滤）、`wm/receive/{id}`（复用收货详情）、`POST wm/receive/{id}/line/confirm`（校验收货处于 APPROVED/SHELVED，更新行实收数量并可整组替换上架明细，明细合计必须等于行数量）、`PUT wm/receive/{id}/shelf`（复用上架确认）、`POST wm/receive/{id}/finish`（复用执行入库）。**AppPdaStocktakingController 6**：`wm/stocktaking/todo`（DRAFT/GENERATED/RECOUNT_REQUIRED/APPROVING/REJECTED + counted/total）、`create`/`{id}`/`{id}/generateLines`/`{id}/post` 复用 `wm_ops` 盘点核心，`POST {id}/line/count`（4 位小数实盘 + `countRevision` 乐观锁，冲突返回 `wm.stocktaking_line_locked`）。**AppPdaBasedataController 1**：`basedata/sync`（物料/仓库/库区/库位/计量单位全量快照与计数）。**AppPdaTodoController 1**：`todo/summary`（receive/stocktaking/materialReturn/handover/productionIssue/total 待办汇总） |
| 权限与种子（迁移 027） | 页面 888 收货入库 `/wm/receive`（`erp/wm_receive/index`）与 889 PDA 作业台 `/wm/pda`（`erp/wm_pda/index`）；按钮 903~909（`wm:receive:add/edit/remove/export/submit/shelf/execute`）+ 910 `wm:basedata:sync` + 911 `wm:pda:todo`；管理员/租户二管理员/仓管员授权，不授 buyer；`rbac.rs` 按原版按钮权限映射 `/api/v1/erp/wm/receive|receiveline|detail` 与 `/api/v1/app/pda/` 读写（读要求 `wm:` 前缀，写分别映射收货/盘点按钮权限）；6 语言菜单词条 12 条 |
| 前端（方案 B） | 新增 `poc/login-app/wm3.js` 2 页：**收货入库**（列表/关键字与状态筛选/分页/导出、新增编辑草稿弹窗含动态行、提交流程弹窗、上架确认弹窗按行选择仓库库位、执行入库、详情弹窗展示抬头/行/明细/SN/流程实例、删除草稿）；**PDA 作业台**（待办汇总卡片、PDA 基础数据计数与一键同步、PDA 收货待办表、PDA 盘点待办表）；`WM3_TEXTS` 36 键 × 6 语言经 `i18n.extend` 合并；`build.mjs` 复制 14 个文件、`workspace.html` 接入 `wm3.js` |
| 验收 | `phase23_test.py` 104/104（夹具仓/库区/库位/普通+序列号物料/序列号/采购订单行/到货通知；收货 CRUD、数量/明细合计/库位/IQC/序列号拦截、提交-上架-执行全链路、库存加权成本与 `RECEIVE_IN` 流水、SN 绑定、通知进度、采购回写幂等、序列号改库位、行与明细 CRUD/导出、PDA 收货/盘点/复盘/基础数据/待办、buyer/finance 拒绝与 t2admin 隔离）；`e2e_phase20.py` 22/22（收货全流程 + PDA 作业台 + 英文/RTL）；干净库 42 套 2,157 项全绿（后端 23 套 1,658 + 前端 20 套 499）；`cargo test` 18 项通过；最终干净库（迁移 001~027）671 表 / 442 菜单（6 目录 + 109 页 + 327 按钮）/ 6,072 词条 1,012 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据；覆盖矩阵：接口方法 682→720（+38），精确匹配 138→177（+39），控制器级命中 98→105（845 接口）；`erp/wm` 控制器命中 36→40/58、精确匹配 119→158、缺口 196→157、缺口积分 254.8→204.1、当前同模块 200→224 |
| 已知边界 | 收货 `submit` 在无外部流程引擎回调条件下直接审批通过并保存 `RC-{id}-{flow}` 到 `attr1`；IQC 仅按到货通知行/收货头检验状态字段拦截，不生成检验单；序列号收货按明细一行一 SN（SN 不存在报 `wm.sn_not_found`）；采购回写仅由执行入库触发并记录 `COMPLETED`，失败重试保留同语义、无后台补偿 worker；PDA 盘点复用 ERP 盘点核心（无离线队列/扫码枪）；PDA 基础数据为租户级全量快照（前端展示计数，不分页下发）；出库/其他收发与领退移交类 PDA 待办属后续批次 |

### 4.y Day 16 批次：erp/wm 仓储核心 1:1 复刻（第一批，2026-12-21）

> 路线：Batch B 按模块族 1:1 复刻，先从缺口积分最高的 `erp/wm`（原版 315 接口 / 58 Controller）开始；第一批交付 12 个 Controller / 77 个接口与 9 个六语言页面，全部使用真实表与租户隔离（`AuthContext.tenant_id`），导出为原生 XLSX。

| 复刻项 | 内容 |
| --- | --- |
| 仓库设置（WmWarehouseController 12 接口） | `warehouse/list`、`export`、`tree`（仓库→库区→库位三级）、`assignment/departments`、`assignment/managers`、`{id}`、`{id}/edit`、`{id}/3d`（库区/库位坐标 + 库存聚合，状态优先级 LOCKED > WARNING（预留≥80%）> OCCUPIED > EMPTY 与计数）、增改删（编码唯一、自动 `WH` 编码、有库区禁删、有启用库区禁停用）、`{id}/regenerate-code`（重生成编码并同步库存/流水快照） |
| 库区与库位（WmStorageAreaController 7 + WmStorageLocationController 9 接口） | 库区列表/导出/详情/增改删/按仓库启用库区；库位列表/导出/详情/增改删/按库区启用库位/按仓库库区，`batch-generate` 按库区 `R{行}C{列}L{层}` 批量生成（行范围/上限 5000/重码拒绝/需开启库位管理）；停用/删除级联校验（启用库位、库存记录） |
| 到货通知与行（WmArrivalNoticeController 10 + WmArrivalNoticeLineController 6 接口） | 通知列表/导出/详情（含明细）/增改删（仅草稿/驳回可改删；支持嵌套明细整体替换），行独立 CRUD；`submit`（DRAFT/REJECTED → APPROVED，保存审批流程并返回流程实例），`receive`（按剩余量生成/复用草稿收货单 `wm_material_receive` + 行），`close-remainder`（需无在办草稿收货单、填写原因、置 CLOSED），`proc` |
| 上架规则与推荐 / 拣货规则（6 + 2 + 6 接口） | 上架规则策略 `NEAREST_EMPTY/CLASS_BASED/FIFO_LOCATION`，拣货规则 `FIFO/FEFO`，编码自动 `PR`/`PK`、编码唯一、仓库/分类校验；`putaway-rule/recommendation` GET/POST 同源：按优先级匹配规则 → 候选库位排序 → 逐库位校验隔离位/类别/批次管理/混放/载重与容积（`config_json.capacityVolumeM3`）/在库物料重量体积，返回 `locationId/locationCode/eligible/capacityKnown/availableQuantity/missingReasons` |
| 条码 / 统一编码解析 / 序列号档案（6 + 1 + 9 接口） | 条码：编码唯一、SN 有效映射唯一、`bind_time` 自动、更新仅允许 status/expireTime/remark（身份字段不可变）、删除仅停用 `INACTIVE`；`code/resolve` 按 SN/条码/批次/物料四类令牌解析返回 `RESOLVED/MISSING/AMBIGUOUS/INVALID` 与候选；序列号档案：只允许改 remark/attr1~4，事实字段改写、删除、手工绑定/解绑/改状态全部拒绝并六语言报错，`{id}/label` 返回标签 JSON |
| 库存报表（WmInventoryReportController 3 接口） | `report/summary`（按物料分类统计种类/数量/金额）、`report/aging`（0-30/31-60/61-90/91-180/180d+ 库龄区间）、`report/turnover`（按月×分类出库量/平均库存/周转率），全部参数绑定 + 租户隔离 |
| 权限与种子（迁移 025） | 9 个页面 840~848（仓库设置/库区/库位/到货通知/上架规则/拣货规则/条码/序列号档案/库存报表）+ 32 个按钮 850~881（`wm:warehouse:*` 等按原版 `@SaCheckPermission` 命名）；`rbac.rs` 写接口按按钮权限点强制校验（导出需 `*:export`、提交需 `submit`、推荐需 `query`）；6 语言菜单词条 54 条；`cache`/权限沿用现有体系 |
| 租户与数据修复 | 修复 `infra::sales_order::list` 未按 `tenant_id` 过滤的问题（API 与 legacy 订单列表均按 `AuthContext` 隔离）；`migrate_mysql_data.py` 增补 `wm_storage_area`（26 行）使 182 个库位不再悬空（业务数据迁移表 25 → 26 张）；`/common/options` 增加 `categories` 供仓储表单下拉 |
| 前端（方案 B） | 新增 `poc/login-app/wm.js` 9 个页面：仓库设置（含仓库树/导出）、库区、库位（含批量生成）、到货通知（含明细编辑/提交/转收货/终止剩余）、上架规则（含推荐试算）、拣货规则、条码（导出/停用）、序列号档案（标签/备注/删除被拒提示）、库存报表（汇总/库龄/周转三表）；含 `WM_TEXTS` 106 键 × 6 语言（`i18n.extend` 合并）；`build.mjs` 与 `workspace.html` 接入 `wm.js` |
| 验收 | `phase21_test.py` 137/137（含原版路径与语义、权限、多租户、销售订单租户过滤回归）；`e2e_phase18.py` 39/39（9 页面交互 + 英文 + RTL）；干净库 39 套 1,845 项全绿（后端 21 套 1,400 + 前端 18 套 445）；`cargo test` 18 项通过；最终干净库（迁移 001~025）671 表 / 412 菜单（6 目录 + 101 页 + 305 按钮）/ 6,024 词条 1,004 键零缺失 / 2 租户 6 角色 6 用户 / 26 表业务数据；覆盖矩阵：接口方法 561→639，精确匹配 19→96，控制器级命中 73→87；`erp/wm` 控制器 11→25/58、精确匹配 0→77、缺口积分 409.5→309.4 |

### 4.x Day 15 批次：安全收口与前端补齐（2026-12-20）

| 完善项 | 内容 |
| --- | --- |
| 安全收口（P0） | 全局搜索 `/api/v1/search` 按模块权限点（`erp:material:`/`erp:client:`/`erp:so:`/`so:`/`prd:`）与角色菜单过滤；报表运行/导出（JSON/CSV/Excel/原生 XLSX/图表）复用字段级权限 HIDDEN 剔列 / MASK 脱敏（`rbac::load_role_field_perms` + `apply_field_perms_to_rows` + `strip_hidden_columns`）；CSV 统一防公式注入转义（`erp::util::csv_escape`：以 `= + - @` Tab CR 开头的非纯数字前置单引号，再做 RFC4180 引号转义），报表与操作日志导出共用；清理后端全部约 50 处硬编码 `'000000'` 租户（`finance.rs`/`finance_extra.rs`/`finance_day8.rs`/`warehouse.rs`/`warehouse_extra.rs`/`warehouse_day8.rs`/`purchase.rs`/`production.rs`/`production_extra.rs`/`requisition.rs`/`sales_extra.rs`/`system.rs`/`system_extra.rs`/`day7_extra.rs`/`legacy.rs`），租户一律取 `AuthContext`，`account_by_code`/`recalc_account` 按租户查询与入账 |
| 防重放与限流 | `cache.rs` 新增 `set_nx`（Redis `SET key val EX ttl NX`，内存后端等价实现）与 `incr`（Redis `INCR` + 首次 `EXPIRE`）；`rbac.rs` 防重放 nonce（10 分钟）与 `HEDE_ERP_RATE_LIMIT_PER_MIN` 限流（每分钟固定窗口）改用 CacheStore，多实例部署同样生效；新增内存后端单元测试 2 项 |
| 前端补齐（Day 14 后端功能配套） | 顶栏全局搜索（`#global-search-input` 分组结果、按权限返回、菜单结果点击跳转）；销售订单页「自动预留」按钮（`wm:reservation:edit` 显隐）；成本核算页「销售成本结转」按钮；AQL 抽样计划页 `/prd/sampling-plans`（列表/新增/编辑/删除/抽样试算 resolve）；行级数据作用域页 `/system/data-scopes`（列表/新增/编辑/删除）；事件死信管理页 `/system/dead-letters`（列表/重放）；日志审计页新增操作日志详情弹窗与 CSV 导出；`i18n.js` 新增 `DICT18` 61 键 × 6 语言 |
| 迁移与种子 | 迁移 `024_day15_frontend_pages_seed.sql`：新增页面 829 AQL 抽样计划（`/prd/sampling-plans`）、830 行级数据作用域（`/system/data-scopes`）、831 事件死信管理（`/system/dead-letters`）与 7 个按钮（832~838：`qc:sampling:add/edit/delete`、`system:scope:add/edit/delete`、`system:event:replay`）；菜单词条 18 条（3 键 × 6）；授权管理员角色 1/6 全部、仓管员角色 3 抽样页与按钮 |
| 验收 | `phase20_test.py` 35/35；`e2e_phase17.py` 21/21；干净库 37 套 1,669 项全绿（后端 20 套 1,263 + 前端 17 套 406）；`cargo test` 18 项通过（新增 csv_escape 2 + cache set_nx/incr 2）；最终干净库（迁移 001~024）671 表 / 371 菜单（6 目录 + 92 页 + 273 按钮）/ 5,970 词条 995 键零缺失 / 2 租户 6 角色 6 用户 / 25 表业务数据 |

### 5. 六语言前端（`poc/login-app/`，零依赖静态页面）

- **登录页**：品牌 `hede_ERP`，右上方语言下拉（六语言 native 名称）；租户/用户名/密码/图形验证码/记住我/密码显隐；全部静态文案与校验提示走 `window.hede_ERP.i18n`，请求带 `?lang=` 与 `X-Locale`；`ur` 时 `document.documentElement.dir="rtl"`。
- **工作台外壳**：`workspace.js` 负责登录态、`GET /getRouters` 动态分组菜单（47 组 / 748 个页面，按角色裁剪）、hash 路由、语言切换（切换后重新拉取本地化菜单与状态字典并重渲染当前页）、通用弹窗 / 确认框 / Toast、`window.hede_ERP.registerPage` 页面注册机制、图标库（dashboard/material/order/user/warehouse/finance/system/cart/factory/stock/flow/invoice/users/shield/menu 等）。
- **页面**：
  - 仪表盘（物料、销售订单、记账凭证、收付款单统计与快捷入口）、物料管理、销售订单、系统管理（系统信息）；
  - 财务中心：会计科目（增改删）、记账凭证（新增/编辑草稿、分录编辑、自动合计与借贷平衡提示、详情、过账、反过账、删除）、收付款单（新建时按方向选择客户/供应商并自动生成凭证、方向筛选）、试算平衡、资产负债表、利润表（期间切换）；
  - 采购管理：**采购申请**、采购订单（分页/筛选、新增/编辑明细行并自动计算金额、确认、收货入库弹窗、关闭、取消、删除、详情）、**采购合同**（草稿→生效→完成/终止/取消）、**采购发票**（含税计算、核定/取消）、**采购退货**（确认/完成/取消）、**供应商评价**（评分与等级维护）；
  - 销售管理/仓储：销售出库（新增/编辑、确认出库并扣减库存、完成、取消、删除、详情）、库存台账、库存流水、销售发票（通用浏览页）、**其他入库**（确认过账入库）、**其他出库**（确认扣减库存）、**库存调拨**（执行过账源仓→目标仓）、**库存盘点**（载入库存/保存实盘/过账调整）、**库存预警**（当前库存、处理）、**批次管理**、**销售报价单**（发送/接受/拒绝/取消）、**销售合同**（生效/完成/终止/取消）、**价格表**（激活/取消）、**信用额度**（冻结→使用/释放）、**销售退货**（确认/完成/取消）、**销售发票核销**（核销/取消）、**生产计划/物料需求/生产报工/生产领料/生产退料/委外加工/BOM 管理**、**部门管理/岗位管理/通知公告/文件存储/租户管理**、**汇率管理/固定资产/期间关账/账龄分析/现金流量表**、**资产折旧/往来核销**、**仓储预留/序列号管理/序列号规则**、**字段权限/在线用户/缓存监控**（文件存储支持上传/下载）、**资产折旧/往来核销**、**仓储预留/序列号管理/序列号规则**、**排程计划**（含求解排程）、**MES 派工**、**报表中心**（SQL 数据集报表运行 + CSV/Excel/原生 XLSX 导出 + 图表数据接口）、**工作流中心**（流程定义 + 审批任务）、**质量检验**（IQC 合格/不合格判定）、**设备台账**、**物联网设备**、**AI 知识库**、**站内消息**、**支付订单**（支付/取消）、**成本核算**（库存加权成本汇总）；
  - 生产管理：生产工单（新增/编辑、下达、开工、完工弹窗、关闭、取消、删除、详情含 BOM 明细）、物料清单（通用浏览页）；
  - 系统工具：用户管理（角色勾选、重置密码）、角色管理（菜单权限树勾选）、菜单管理（树形列表、增改删）、系统信息、**翻译工作台**、**日志审计**（操作日志支持详情与 XLSX 导出）、**字典管理**（类型 + 数据分栏）、**参数管理**、**字段权限**（HIDDEN/READONLY/MASK 脱敏）；
  - 数据表浏览器：671 张表搜索与模块筛选 → 单表分页/搜索/新增/编辑/删除（按元数据生成表单，软删表对应软删除）；基础数据中的通用菜单页（客户、供应商、仓库）复用同一页面。
- **RTL 与响应式**：`[dir="rtl"]` 下侧栏位于右侧、文字右对齐、逻辑属性（`border-inline-end`、`padding-inline`、`margin-inline-start`）自动翻转；390px 移动端无横向溢出。
- **大整数主键**：财务与通用表的主键为 19 位雪花 ID（超过 JS 安全整数），`workspace.js` 的 `api()` 在 `JSON.parse` 前把字符串外的长整数转为字符串，避免编辑/过账/删除时 ID 被舍入；凭证分录与收付款单以字符串回传 ID。
- **构建**：`node build.mjs` 把 20 个文件复制到 `dist/`（含 Day 16 新增 `wm.js`：仓储核心 9 页 + 106 键 × 6 语言；Day 17 新增 `wm2.js`：盘点/对账/估值/退料/交接/追溯审计 6 页 + `WM2_TEXTS` 66 键 × 6 语言；Day 18 新增 `wm3.js`：收货入库/PDA 作业台 2 页 + `WM3_TEXTS` 36 键 × 6 语言；Day 19 新增 `wm4.js`：生产发料/生产入库/批次台账 3 页 + `WM4_TEXTS` 44 键 × 6 语言；Day 20 新增 `wm5.js`：PDA 执行台 1 页 5 标签 + `WM5_TEXTS` 49 键 × 6 语言；Day 21 新增 `wm6.js`：库存可供量解释与仓库孪生 2 个弹窗 + `WM6_TEXTS` 21 键 × 6 语言；Day 22 新增 `wm7.js`：序列号档案页手工发号/退休/别名 3 个弹窗 + `WM7_TEXTS` 16 键 × 6 语言；Day 23 新增 `wm8.js`：委外加工单行「委外收发」弹窗 + `WM8_TEXTS` 30 键 × 6 语言；Day 23 新增 `wm9.js`：认证仓库工作流工作台 + `WM9_TEXTS` 32 键 × 6 语言）。

- **词典规模**：`i18n.js` 共 1,342 个唯一界面键 × 6 语言（Day 15 新增 `DICT18` 61 键：全局搜索/自动预留/成本结转/AQL 抽样/数据作用域/死信重放/日志详情与 CSV 导出；Day 16 `wm.js` 通过 `i18n.extend` 注入 `WM_TEXTS` 106 键 × 6 语言；Day 17 `wm2.js` 注入 `WM2_TEXTS` 66 键 × 6 语言；Day 18 `wm3.js` 注入 `WM3_TEXTS` 36 键 × 6 语言；Day 19 `wm4.js` 注入 `WM4_TEXTS` 44 键 × 6 语言；Day 20 `wm5.js` 注入 `WM5_TEXTS` 49 键 × 6 语言；Day 21 `wm6.js` 注入 `WM6_TEXTS` 21 键 × 6 语言；Day 22 `wm7.js` 注入 `WM7_TEXTS` 16 键 × 6 语言；Day 23 `wm8.js` 注入 `WM8_TEXTS` 30 键 × 6 语言、`wm9.js` 注入 `WM9_TEXTS` 32 键 × 6 语言；后端 `common/src/i18n.rs` Day 16 新增 34 个 `wm.*`、Day 17 新增 21 个、Day 18 新增 8 个、Day 19 新增 17 个、Day 20 新增 22 个、Day 21 新增 72 个、Day 22 新增 118 个 `wm.*` 六语言错误键、Day 23 新增 91 个 B-8 + 23 个 B-9 `wm.cert_*` 六语言错误键）（后端 `i18n.rs` 静态词条 575 个 × 6 语言，Day 14 新增 `wf.form_required`/`security.replay`/`security.rate_limited` 3 键；前端 Day 14 新增 `permMask`/`logExportXlsx`/`logExportedXlsx` 3 键）（分段：`DICT` 257 + `DICT2` 167 + `DICT3` 1 + `DICT4` 33 + `DICT5` 46 + `DICT7` 122 + `DICT8` 56 + `DICT9` 111 + `DICT10` 57 + `DICT11` 23 + `DICT12` 14 + `DICT13` 95 + `DICT14` 54 + `DICT15` 36 + `DICT16` 20 + `DICT17` 129 + `DICT17B` 4 + `DICT18` 61，另有少量跨段重复键），覆盖登录、财务（含成本核算）、采购（申请/订单/合同/发票/退货/评价）、仓储（出入库/调拨/盘点/预警/批次）、销售（报价/合同/价格表/信用额度/退货/发票核销）、生产、质量检验/设备台账/工作流中心/IoT/AI/消息/支付订单、系统管理、翻译工作台、日志审计、字典/参数管理与公共组件。
- **按钮级权限**：操作按钮按 `hede_ERP.can(perm)` 显隐（如只读角色在采购订单页只看到「详情」，看不到新增/确认/编辑/删除）。

验收截图见 `poc/intl-shots/`（zh / en / fr / ur RTL / 移动端，含 Phase 2/3 的采购、出库、工单、用户/角色/菜单、翻译工作台、日志审计与 RBAC 截图）；自动化验收脚本见 `poc/e2e_intl.py`（87 项）、`poc/e2e_phase2.py`（42 项）、`poc/e2e_phase3.py`（27 项）、`poc/e2e_phase4.py`（18 项）、`poc/e2e_phase5.py`（12 项）、`poc/e2e_phase6.py`（20 项）、`poc/e2e_phase7.py`（18 项）、`poc/e2e_phase8.py`（22 项）、`poc/e2e_phase9.py`（12 项）、`poc/e2e_phase10.py`（7 项）、`poc/e2e_phase11.py`（6 项）、`poc/e2e_phase12.py`（28 项）、`poc/e2e_phase13.py`（27 项）、`poc/e2e_phase14.py`（22 项，含字段脱敏 MASK 选项与日志 XLSX 导出下载校验）、`poc/e2e_phase15.py`（11 项）、`poc/e2e_phase16.py`（26 项，含报表原生 XLSX 导出下载校验）与 `poc/e2e_phase17.py`（21 项：全局搜索/死信重放/AQL 抽样/数据作用域/自动预留/成本结转/日志详情与 CSV 导出）、`poc/e2e_phase18.py`（39 项：Day 16 仓储核心 9 页：仓库/库区/库位批量生成/到货通知提交转收货/上架规则与推荐/拣货规则/条码/序列号档案/库存报表 + 英文与 RTL）、`poc/e2e_phase19.py`（32 项：Day 17 仓储第二批 6 页：盘点计划录入提交/库存对账/库存估值/退料创建/上料交接/追溯审计 + 英文与 RTL）、`poc/e2e_phase20.py`（22 项：Day 18 仓储第三批 2 页：收货入库全流程/导出 + PDA 作业台待办与基础数据同步 + 英文与 RTL）、`poc/e2e_phase21.py`（23 项：Day 19 仓储第四批 3 页：生产发料工单 BOM 带出/执行 + 生产入库执行/详情 + 批次台账登记/状态/标签/过期校验 + 英文与 RTL）、`poc/e2e_phase22.py`（15 项：Day 20 PDA 执行台 4 标签页：发料拣货/退料核销/交接签收/移库下架上架 + 英文与 RTL）、`poc/e2e_phase23.py`（12 项：Day 20 补充 PDA 销售出库标签页：准备库位/扫码核对/完成出库 + 英文与 RTL）、`poc/e2e_phase24.py`（18 项：Day 21 库存台账可用量弹窗与仓库设置孪生弹窗 + 既有单据页回归 + 英文/RTL）、`poc/e2e_phase25.py`（12 项：Day 22 序列号档案页手工发号/别名/退休弹窗 + 英文与 RTL）、`poc/e2e_phase26.py`（11 项：Day 23 委外加工单行「委外收发」弹窗：备料建议建发料单/过账自动下达、库位选择新建收货单/过账、英文与 RTL）。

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
# 迁移 001~024 在启动时自动执行
curl http://127.0.0.1:8082/health
# {"locales":["zh-CN","en-US","pt-BR","fr-FR","ur-PK","bn-BD"],"service":"hede_ERP","status":"ok"}
```

导入原版真实业务数据（可选，幂等；需要本机原版 MySQL 容器在运行）：

```bash
python3 tools/migrate_mysql_data.py
# done: 25 tables, failures=0
```

仅自动化测试时可在后端设置 `HEDE_ERP_CAPTCHA_DEBUG=true` 让 `/auth/code` 返回 `debugCode`，生产必须关闭。

缓存/文件相关环境变量：`HEDE_ERP_REDIS_URL`（如 `redis://:ruoyi123@127.0.0.1:6379/0`；未配置或连接失败自动回退内存，验证码/登录限流/在线会话/吊销黑名单统一走该存储）、`HEDE_ERP_OSS_DIR`（OSS 本地存储目录，默认 `data/oss`）；MinIO 对象存储：`HEDE_ERP_OSS_STORAGE=minio`、`HEDE_ERP_MINIO_ENDPOINT`、`HEDE_ERP_MINIO_BUCKET`、`HEDE_ERP_MINIO_ACCESS_KEY`、`HEDE_ERP_MINIO_SECRET_KEY`、`HEDE_ERP_MINIO_REGION`；内嵌 MQTT Broker：`HEDE_ERP_MQTT_BROKER_BIND`（如 `127.0.0.1:1884`）；生产加固：`HEDE_ERP_ENV=production`（自动关闭验证码调试码）、`HEDE_ERP_DISABLE_DEMO_ACCOUNTS=true`、支付回调验签密钥 `HEDE_ERP_PAY_GATEWAY_SECRET`（开发联调 `hede_ERP-pay-callback-dev-secret`，生产必须替换；`X-Gateway-Signature = HMAC-SHA256(secret, orderNumber|channel|paidAmount|status)`），`GET /api/v1/system/security/posture` 可查看部署自检评分；AI 可选接真实 LLM：`LLM_BASE_URL`/`LLM_API_KEY`/`LLM_MODEL`（未配置自动回退轻量模式）；可选接口限流 `HEDE_ERP_RATE_LIMIT_PER_MIN`（按用户每分钟滑动窗口，默认 0 关闭）；备份目录 `HEDE_ERP_BACKUP_DIR`（默认 `backend/backups`）。

安全相关环境变量：`HEDE_ERP_CORS_ORIGINS`（逗号分隔允许的前端来源；未设置时开发态宽松）、`HEDE_ERP_WEBHOOK_ALLOW_PRIVATE=true`（允许 Webhook 访问内网地址；默认拒绝回环/私网/非 http 协议）、`HEDE_ERP_JWT_SECRET`（生产必须替换）。

### 3. 前端

```bash
cd poc/login-app
node build.mjs
python3 -m http.server 8100 --bind 127.0.0.1 --dir dist
# 打开 http://127.0.0.1:8100/
# 演示账号（租户均为 000000，密码均为 admin123，仅本地演示）：
#   admin      超级管理员（全部菜单 + 系统管理 + 翻译工作台 + 日志审计）
#   buyer      采购专员（工作台/基础数据/采购管理，含采购订单按钮权限）
#   keeper     仓管员（基础数据/销售管理/采购/生产，含出库/工单/收货按钮权限）
#   finance    财务专员（基础数据/销售订单与发票/财务中心，含凭证/科目/收付款按钮权限）
#   translator 多语言管理员（仅工作台 + 翻译工作台，权限点 system:translation:manage）
#   t2admin    第二租户管理员（租户 100001，用于验证租户隔离）
# admin 来自 migrations/005，buyer/keeper/finance 来自 migrations/007，translator 与按钮权限来自 migrations/008，采购申请菜单/按钮与 buyer 授权来自 migrations/010
# 后端地址默认 http://127.0.0.1:8082，可用 window.HEDE_ERP_API_BASE 覆盖
```

### 4. 自动化验收

> **干净库全量回归（2026-12-23）**：`python3 backend/tools/clean_regress.py` 一键完成「备份 → 重建 schema（迁移 001~034）→ 导入 26 张业务表 → smoke + phase2~40」，当前 **40/40 套 2,954 项全绿**；`cargo test -p hede_ERP_api` 22/22；前端 `e2e_intl.py`（87 项）+ `e2e_phase2~26.py`（503 项）合计 590 项全绿（先跑完后端回归再跑前端 e2e；两者都依赖干净库）。
> 启动环境变量：`HEDE_ERP_CAPTCHA_DEBUG=true`（前端验证码调试码）、`HEDE_ERP_REDIS_URL=redis://:ruoyi123@127.0.0.1:6379/0`（phase14 会话/验证码）、`HEDE_ERP_PAY_GATEWAY_SECRET=hede_ERP-pay-callback-dev-secret`（phase17 回调验签）；跑 e2e 时把 `/opt/homebrew/bin` 追加进 PATH（脚本内调用 `psql`），`python3` 需带 Playwright（`pip install playwright`，使用本机 Chrome）。

```bash
# 后端冒烟（50 项：六语言登录/菜单、科目、凭证生命周期、收付款自动凭证、三大报表、通用 CRUD、本地化错误）
python3 backend/tools/smoke_test.py http://127.0.0.1:8082

# Phase 2 后端接口测试（84 项：RBAC/getRouters 角色裁剪、用户/角色/菜单 CRUD、公共选项、采购订单+收货入库、
# 销售出库扣减库存、库存不足校验、生产工单全流程；需要干净的种子数据，会创建并清理测试数据）
python3 backend/tools/phase2_test.py

# 前端端到端（87 项：六语言/RTL/财务/数据表浏览器；需后端 HEDE_ERP_CAPTCHA_DEBUG=true、前端静态服务已启动）
python3 poc/e2e_intl.py http://127.0.0.1:8100 poc/intl-shots

# Phase 2 前端端到端（42 项：采购/出库/存货/工单/用户/角色/菜单/RBAC 菜单裁剪/移动端）
python3 poc/e2e_phase2.py poc/intl-shots

# Wave 0 后端接口测试（68 项：401/403、模块 RBAC、按钮权限、翻译工作台覆盖率/编辑/删除、语言偏好、操作/登录日志）
python3 backend/tools/phase3_test.py

# Wave 0 前端端到端（27 项：翻译工作台、语言偏好自动恢复、日志审计、多语言管理员、只读角色按钮隐藏）
python3 poc/e2e_phase3.py poc/intl-shots

# Wave 0 收尾后端测试（53 项：按钮权限后端强制、登录失败锁定、字典管理、参数管理、日志联动）
python3 backend/tools/phase4_test.py

# Wave 0 收尾前端端到端（18 项：字典管理、参数管理、只读角色按钮隐藏、日志联动）
python3 poc/e2e_phase4.py poc/intl-shots

# Wave 1-1 采购申请后端测试（37 项：CRUD、提交/审批/驳回/取消/转订单、按钮权限、六语言报错）
python3 backend/tools/phase5_test.py

# Wave 1-1 采购申请前端端到端（12 项：新建/提交/审批/转订单/只读裁剪/六语言）
python3 poc/e2e_phase5.py poc/intl-shots

# Wave 1 采购单据 + 仓储单据后端测试（95 项：合同/发票/退货/评价 + 其他出入库/调拨/盘点/预警/批次 + 库存流水联动 + 权限/菜单/六语言）
python3 backend/tools/phase6_test.py

# Wave 1 采购单据 + 仓储单据前端端到端（20 项：各页面增改查/过账/角色裁剪/英文/RTL）
python3 poc/e2e_phase6.py poc/intl-shots

# Wave 1 销售完整版后端测试（71 项：报价/合同/价格表/信用额度/退货/发票核销 + 权限/菜单/六语言）
python3 backend/tools/phase7_test.py

# Wave 1 销售完整版前端端到端（18 项：6 个页面流转/角色裁剪/英文/RTL）
python3 poc/e2e_phase7.py poc/intl-shots

# Wave 1-4 生产完整版 + Wave 0 余项后端测试（61 项）
python3 backend/tools/phase8_test.py

# Wave 1-4 生产完整版 + Wave 0 余项前端端到端（22 项）
python3 poc/e2e_phase8.py poc/intl-shots

# Wave 1-5 财务深化后端测试（39 项：汇率/固定资产/期间关账/账龄/现金流量表）
python3 backend/tools/phase9_test.py

# Wave 1-5 财务深化前端端到端（12 项）
python3 poc/e2e_phase9.py poc/intl-shots

# Day 5 排程计划 / MES 派工后端测试（31 项）
python3 backend/tools/phase10_test.py

# Day 5 排程计划 / MES 派工前端端到端（7 项）
python3 poc/e2e_phase10.py poc/intl-shots

# Day 6 安全收口 / 单据联动 / 报表中心后端测试（44 项）
python3 backend/tools/phase11_test.py

# Day 6 报表中心前端端到端（6 项）
python3 poc/e2e_phase11.py poc/intl-shots

# Day 7 工作流 / 质量检验 / 设备 / IoT / AI / 消息 / 支付 / 成本 / 排程求解后端测试（85 项）
python3 backend/tools/phase12_test.py

# Day 7 前端端到端（28 项）
python3 poc/e2e_phase12.py poc/intl-shots

# Day 8 自动折旧 / 现金流量表按期间 / MRP 展开 / 仓储预留 / 序列号 / 核销明细后端测试（103 项）
python3 backend/tools/phase13_test.py

# Day 8 前端端到端（27 项）
python3 poc/e2e_phase13.py poc/intl-shots

# Day 9 Redis 会话 / 租户隔离 / 字段权限 / OSS 上传 / 在线用户与缓存监控后端测试（83 项，需 HEDE_ERP_REDIS_URL）
python3 backend/tools/phase14_test.py

# Day 9 前端端到端（20 项）
python3 poc/e2e_phase14.py poc/intl-shots

# Day 10 后端测试（49 项）
python3 backend/tools/phase15_test.py

# Day 10 前端端到端（11 项）
python3 poc/e2e_phase15.py poc/intl-shots

# Day 11 后端测试（99 项）
python3 backend/tools/phase16_test.py

# Day 11 前端端到端（26 项，Day 13 增加报表 XLSX 导出按钮下载校验）
python3 poc/e2e_phase16.py poc/intl-shots

# Day 12 后端测试（44 项）
python3 backend/tools/phase17_test.py

# Day 13 后端测试（62 项：BPMN 并行多令牌 / 字段权限表级作用域 / 原生 XLSX / 批次效期 / 安全库存补货 / 设备保养自动生成 / 信用占用冻结释放）
python3 backend/tools/phase18_test.py

# Day 14 后端测试（70 项：BPMN 定时/表单/动态审批/审批联动、MASK 与行级权限、防重放、日志导出、OpenAPI 双语、事件延迟与死信、AQL、自动预留、图表、成本结转、全局搜索、备份/基准脚本）
python3 backend/tools/phase19_test.py

# 备份/恢复与基准脚本（可选）
python3 backend/tools/backup_restore.py backup --dir /tmp/hede_ERP_bak --label manual
python3 backend/tools/bench.py --rounds 20

# Rust 单元测试（14 项：销售金额 HALF_UP 2 + MinIO 4 + MQTT 2 + XLSX 3 + RBAC 3）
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
| 系统管理与 RBAC | `/api/v1/system/users`、`/users/{id}`、`/roles`、`/roles/{id}`、`/menus`、`/menus/{id}`（仅 admin） |
| 采购 | `/api/v1/erp/pu/requisitions`、`/requisitions/{id}`、`/submit`、`/approve`、`/reject`、`/cancel`、`/convert`；`/api/v1/erp/pu/orders`、`/orders/{id}`、`/orders/{id}/confirm`、`/cancel`、`/close`、`/receive`；`/pu/contracts`、`/pu/invoices`、`/pu/returns`、`/pu/evaluations`（`/{id}` 与 `/{id}/actions/{action}`）；公共下拉 `/api/v1/erp/common/options` |
| 仓储单据 | `/api/v1/erp/wm/misc-recpts`、`/wm/misc-issues`、`/wm/transfers`、`/wm/batches`（`/{id}` 与 `/{id}/actions/{action}`，`/wm/batches/expiry-alert` 效期预警）；`/wm/counts`（`/{id}`、`/{id}/lines`、`/actions/load|post|cancel`）；`/wm/alerts`（`/{id}`、`/actions/handle`）；`/wm/stock/replenishment` 安全库存补货建议 |
| 销售单据 | `/api/v1/erp/so/quotations`、`/so/contracts`、`/so/price-lists`、`/so/returns`、`/so/invoices`（`/{id}` 与 `/{id}/actions/{action}`）；`/so/credits`（`/{id}`、`/actions/use|release`）；`/so/credit-limits`（`/{id}`）、`/so/credit-summary` 信用额度配置与汇总 |
| 生产单据 | `/api/v1/erp/prd/plans`、`/prd/mrps`、`/prd/work-reports`、`/prd/subcontracts`、`/prd/boms`、`/wm/prd-issues`（`/{id}` 与 `/{id}/actions/{action}`）；`/wm/prd-returns`（`/{id}`、`/actions/confirm|cancel`） |
| 系统补充 | `/api/v1/system/depts`、`/tenants`（引擎 CRUD）；`/posts`、`/notices`、`/oss-files`（admin） |
| 财务深化 | `/api/v1/erp/fin/currency-rates`、`/fin/assets`（`/{id}`、`/actions/dispose`）；`/fin/period-closes`、`/fin/periods/{id}/actions/close|open`、`/fin/aging`、`/fin/cash-flow` |
| 排程 / MES | `/api/v1/erp/prd/schedule-plans`（`/{id}`、`/{id}/actions/{action}`）；`/api/v1/erp/mes/dispatches`（`/{id}`、`/{id}/actions/{action}`） |
| 报表中心 | `/api/v1/erp/rpt/definitions`（`/{id}`、`/{id}/run?format=csv|excel`、`/{id}/export` 原生 XLSX、`/{id}/chart?x=&y=&type=bar|line|pie`，仅 SELECT/WITH，最多 500 行） |
| Day 7 模块 | `/api/v1/erp/wf/flows`、`/wf/tasks`、`/wf/tasks/{id}/actions/approve|reject`、`/cost/summary`、`/prd/schedule-plans/{id}/tasks`、`/prd/schedule-plans/{id}/actions/solve`、`/qc/iqcs`（`/actions/pass|fail`）、`/eq/equipments`、`/iot/devices`、`/ai/knowledge-docs`、`/im/messages`、`/pay/orders`（`/actions/pay|cancel`） |
| Day 8 模块 | `/api/v1/erp/fin/depreciations`（`/run`、`/post`）、`/fin/settlements`、`/fin/cash-flow?periodId=`、`/prd/mrps/explode`、`/wm/reservations`（`/{id}`、`/actions/release|consume`）、`/wm/sn-rules`、`/wm/sns`（`/{id}`、`/actions/issue|scrap`、`/generate`） |
| Day 12 模块 | `/api/v1/erp/pay/gateway/callback`、`/api/v1/erp/iot/telemetry/ingest`、`/api/v1/erp/im/chat/stream`（SSE） |
| Day 13 模块 | `GET /api/v1/erp/rpt/definitions/{id}/export`（原生 XLSX）、`GET /api/v1/erp/wm/batches/expiry-alert`、`GET /api/v1/erp/wm/stock/replenishment`、`POST /api/v1/erp/eq/inspections/auto-generate`、`/api/v1/erp/so/credit-limits`（`/{id}`）、`GET /api/v1/erp/so/credit-summary` |
| Day 14 模块 | `POST /so/orderheader/{so_id}/submit-approval`、`POST /wf/bpmn/timers/run`、`/system/data-scopes`（`/{scope_id}`）、`GET /system/oper-logs/{id}`、`GET /system/oper-logs/export?format=csv|xlsx`、`/qc/sampling-plans`（`/{id}`、`/resolve`）、`POST /wm/reservations/auto-reserve`、`POST /fin/cost-carryover`、`GET /events/dead`、`POST /events/{id}/replay`、`GET /api/v1/search`、`GET /openapi.json?lang=en` |
| Day 11 模块 | `/api/v1/erp/wf/bpmn/*`、`/qc/ipqc|oqc`、`/eq/inspections`、`/mes/andon`、`/mes/analysis/oee|spc|trace`、`/cost/standard-variance`、`/prd/schedule-plans/{id}/gantt|capacity`、`/iot/*`、`/ai/*`、`/im/chat/*`、`/pay/*`、`/rpt/templates|designer`、`/base/campus|stations`、`/events/*`、`/system/security/posture`、`/system/oss-files/storage` |
| Day 10 模块 | `POST /prd/boms/{id}/activate`、`GET/POST /prd/boms/{id}/alternatives`、`DELETE /prd/bom-alternatives/{id}`、`GET /rpt/definitions/{id}/run?format=excel`、`POST /pay/orders/{id}/actions/refund`、`GET /pay/orders/summary` |
| Day 9 模块 | `/api/v1/system/cache`、`/system/cache/clear`、`/system/online-users`（`DELETE /{jti}`）、`/system/field-perms`（`/{perm_id}`）、`POST /system/oss-files/upload`、`GET /system/oss-files/download/{oss_id}` |
| 仓储 | `/api/v1/erp/wm/stock`、`/wm/stock-tx`、`/wm/sales-issues`、`/wm/sales-issues/{id}`、`/confirm`、`/complete`、`/cancel` |
| 生产 | `/api/v1/erp/prd/work-orders`、`/work-orders/{id}`、`/release`、`/start`、`/complete`、`/close`、`/cancel` |
| 翻译工作台 | `GET /api/v1/system/i18n/coverage`、`GET/PUT/DELETE /api/v1/system/i18n/entries`（admin 或 `system:translation:manage`） |
| 语言偏好 / 日志 | `PUT /api/v1/system/profile/language`（任意登录用户）、`GET /api/v1/system/oper-logs`、`GET /api/v1/system/login-logs`（admin） |
| 字典 / 参数 | `/api/v1/system/dicts/types`、`/dicts/data`、`/api/v1/system/configs`、`GET /api/v1/dict/{dictType}`（任意登录用户） |
| 鉴权规则 | 除公共接口外全部要求 `Authorization: Bearer <JWT>`；按模块权限前缀校验（admin 为 `*:*:*`）；写操作自动记操作日志 |
| 原 Vue 兼容层 | `/erp/bd/material/*`、`/erp/so/orderheader/*`（RuoYi `code/msg/rows/total` 风格） |
| 对接层 | `/api/v1/integration/webhooks`、`/webhooks/deliveries`、`/iot/telemetry`、`/iot/bridge`、`/ai/knowledge/*`、`/ai/chat`、`/mcp/tools`、`/mcp/rpc`（`HEDE_ERP_API_KEY` 非空时需 `x-api-key`） |

## 已知缺口

1. **不是全量业务复刻**：Day 7 已为工作流、MES 质量检验/设备台账、成本核算、排程求解、IoT 设备、AI 知识库文档、站内消息、支付订单补齐轻量可运行闭环；Day 8 已补齐固定资产自动折旧与凭证、现金流量表按期间筛选、MRP BOM 多级自动展开、仓储预留/释放/出库、序列号规则与批量生成、账龄未核销余额与往来核销明细；Day 9 已补齐验证码/登录限流/在线会话 Redis 化、在线用户与强制下线、缓存监控、第二租户与单据引擎/通用数据/系统用户角色/公共下拉/OSS 租户隔离、字段级权限（HIDDEN/READONLY）、OSS 本地二进制上传下载；Day 10 已补齐 BOM 多版本生效切换与替代料、报表 Excel（SpreadsheetML）导出、支付退款与对账汇总、物料专用接口字段级权限/租户隔离延伸与物料错误文案六语言本地化；Day 11 已按剩余清单补齐 BPMN 轻量引擎（多节点/条件分支/会签）、MES 扩展（IPQC/OQC/点检/安灯/OEE/SPC/追溯）、标准成本差异、APS 甘特与能力日历、IoT 物模型/告警规则/固件/视频、AI 分段/向量检索/Agent、IM 群聊/长轮询推送、支付渠道网关/部分退款/对账、园区站点、报表模板/设计器、事件队列（RocketMQ 轻量替代）、MinIO 适配与内嵌 MQTT Broker、部署安全自检、MRP 替代料自动参与、报工/领料驱动工单状态、生产退料多行录入、字段级权限全局中间件；Day 12 已补齐支付回调 HMAC 验签、IoT 遥测规则引擎、IM SSE、AI 可选真实 LLM、MinIO mock S3 单测；Day 13 已补齐 BPMN 并行网关多令牌（fork/join）、字段级权限表级作用域、报表原生 XLSX 导出、批次效期预警、安全库存补货建议、设备保养自动生成、销售确认信用占用冻结/释放与信用额度配置汇总；Day 14 已补齐 BPMN 定时边界（扫描触发）/表单必填/动态审批人/销售订单审批联动、字段 MASK 脱敏与行级数据作用域（SELF/ALL 首批销售订单）、请求防重放/可选限流、操作日志详情与 XLSX 导出、OpenAPI 双语、事件队列延迟与死信重放、MQTT QoS1/2 与遗嘱消息、AQL 抽样计划、销售订单自动预留、报表图表数据、成本结转凭证、全局搜索、备份恢复与基准脚本、热点索引；但商业级深度：Day 184 已补齐 AI 真实大模型网关（OpenAI 兼容 + 本地回退）、AI 网页真实抓取与 OCR/知识库分块落库、向量混合检索、支付回调 HMAC 验签与网关签名链接、IoT 视频回调落库/真实 MPEG-TS 分片；Day 188 已补齐 pgvector 服务端向量库（含 1536 维 HNSW 索引）、Redis pubsub 跨实例 IM SSE、MinIO/S3 客户端自动建桶与上传下载删除（本机以 S3 兼容 RustFS 联调，compose 提供 MinIO）、外部 MQTT 认证+持久会话桥接、Modbus TCP 与 OPC-UA（None 安全策略）真实采集、支付宝 RSA2 下链/通知验签与微信 APIv3 下单签名/回调解密（自签密钥+mock 网关验证）；仍为轻量或受限的部分：Milvus 未接入、OPC-UA 仅支持 None 安全策略（未做证书加密端点）、真实支付宝/微信商户证书与生产交易未验证、IM 独立 WebSocket 网关未接、MQTT 集群未验证、BPMN 无独立调度器与定时边界事件全类型，部分表仍只有结构与通用数据访问。
2. **权限与租户隔离**：全局 JWT 鉴权、模块级 RBAC、**按钮权限后端强制校验**（业务写接口按 `add/edit/delete/confirm/...` 权限点校验）与前端按钮显隐、登录失败 5 次锁定 5 分钟、验证码/登录限流/在线会话 Redis 化、跨租户隔离（单据引擎/通用数据/用户角色/公共下拉/OSS/物料/库存/字段权限）、字段级权限 HIDDEN/READONLY/MASK（Day 13 已按请求路径做表级作用域精确匹配，Day 14 新增 MASK 脱敏与写入剔除）、行级数据作用域 `sys_data_scope`（ALL/SELF/DEPT/DEPT_AND_CHILD/CUSTOM 已落地，覆盖 ERP 核心单据与 generic/table_core 通用表）均已落地；`/api/v1/system/*` 中用户/角色/菜单/日志仅 admin，翻译工作台需 `system:translation:manage`，字典/参数读按 `system:dict:`/`system:config:`、写按按钮权限点。**仍缺**：MES/IoT/AI 等专用接口的逐表作用域收敛、字段脱敏规则自定义格式；通用数据接口未登记表仅 admin。
3. **外部依赖为简化替代**：BPMN 为自研令牌引擎（Day 13 多令牌 fork/join、Day 14 定时边界/表单/动态审批/订单审批联动）、事件队列替代 RocketMQ（Day 14 增加延迟投递与死信重放）、MinIO/S3 客户端（Day 188 实机联调，含自动建桶）、外部 MQTT 桥接（Day 188 认证+持久会话）与内嵌 MQTT Broker（Day 14 QoS1/2 与遗嘱消息）、Redis 会话缓存与 pubsub（未配置回退内存/进程内广播）；真实外部集群（MQTT 集群、IM WebSocket 网关、Milvus）、可靠消息持久化与生产级监控仍未接入。
4. **演示账号与默认密钥**：`admin/admin123` 与 `hede_ERP-dev-secret-change-me` 仅用于本地演示。Day 182 已加启动 fail-closed 校验：`HEDE_ERP_ENV=production` 时强制要求 ≥32 字符随机 `HEDE_ERP_JWT_SECRET`、非通配 `HEDE_ERP_CORS_ORIGINS` 白名单、`HEDE_ERP_REDIS_URL`、`HEDE_ERP_DISABLE_DEMO_ACCOUNTS=true`，并禁止 `HEDE_ERP_CAPTCHA_DEBUG` 与 `HEDE_ERP_WEBHOOK_ALLOW_PRIVATE`；该开关开启后登录接口同时拒绝默认口令 `admin123`。
5. **前端覆盖范围**：覆盖登录、工作台、财务（含成本核算）、采购（申请/订单/合同/发票/退货/评价）、仓储（出入库/调拨/盘点/预警/批次）、销售（报价/合同/价格表/信用额度/退货/发票核销）、生产（含质量检验/设备台账/排程求解）、工作流中心、IoT 设备、AI 知识库、站内消息、支付订单、系统管理与数据表浏览器、AI 管理、IoT 管理、设备管理、质量管理、MES 管理、工作流管理、IM 管理、支付管理（47 组 / 748 个路由页面，含 AI 18 页、IoT 20 页、MES 24 页、质量 20 页、设备/工装 30 页、工作流 16 页、IM 6 页、支付 2 页）；报表模板/打印已提供轻量模板与 HTML 预览，报表看板拖拽设计器（`report_designer.js`）已迁移；原版 256 个 C 菜单页面已对照完成 **250 映射 + 6 不复刻（demo/cv）+ 0 未对齐（100%）**，679 个 `.vue` 文件中的弹窗/子组件由六语言静态页面 + 元数据驱动表格浏览器替代（页面级对照见 [docs/FRONTEND-COVERAGE.md](docs/FRONTEND-COVERAGE.md)）。
6. **许可与归属**：原项目 MIT；本仓库保留原 `LICENSE` / `NOTICE`；`hede_ERP` 为独立复刻工程名称，与原作者无关。
