# hede_ERP 原版复刻覆盖矩阵（机器生成）

> 生成时间：2026-12-22 22:25:43　生成命令：`python3 backend/tools/coverage_matrix.py`
> 原版仓库：`/Users/hedeyou/WorkBuddy AI/2026-12-16-20-56-17/nexus-erp`　当前仓库：`/Users/hedeyou/WorkBuddy AI/2026-12-16-20-56-17/hede_ERP`
> 本文件由脚本扫描源码与数据库生成，可随时复跑核对；机器可读明细见 [coverage-matrix.json](coverage-matrix.json)。

## 1. 总量对照

| 维度 | 原版 NexusERP | hede_ERP 现状 | 覆盖率 / 说明 |
| --- | --- | --- | --- |
| Controller | **404 个**（`*Controller.java`） | Rust 按领域模块组织（`backend/crates/api/src/erp/*` 等） | 控制器级对应 **136 / 403**（33.7%，启发式：同 scope 资源名匹配） |
| 后端接口（方法级） | **2675 个**（另有 398 个类级 `@RequestMapping`；合计注解 3073 个，早期口径 3,062 为 grep 含类级/注释的粗计数） | **1121 个方法**（`.route(...)` 链式方法逐个解析） | 精确路径匹配 **578** 个（21.6%）；控制器级覆盖接口 **1065** 个（39.8%） |
| 前端 Vue 文件 | **679 个**（`plus-ui/src/**/*.vue`，其中 `views/` 477 个） | 静态六语言前端 + 动态菜单 **113 个页面**（另有 6 目录 + 391 按钮） | 方案 B：按原版页面清单逐模块重写（不要求 Vue 像素级 1:1） |
| 数据表 | **639 张**（`script/sql/**/*.sql` 去重） | **671 张**（db，不含 `_sqlx_migrations`） | 原版表已建 **639 / 639**（100.0%）；扩展表 **32** 张（国际化/对接/工作流/扩展模块） |
| 国际化 / 基础数据 | 无内置多语言词条表 | `sys_i18n_entry` **6384 条**；迁移至 **V34**；3 租户 / 11 角色 / 12 用户 | 六语言差异化能力 |

> 口径说明：原版接口数按源码注解逐个解析（去注释；一个方法注解若声明多个 HTTP method 分别计数）；当前接口数按 `.route(...)` 注册的 HTTP 方法解析。两边的数字都可以用本脚本复跑核对。

## 2. 分层视图（T1 核心 / T2 中台 / T3 外围）

> 分层目的：避免用全库 2,600+ 接口制造焦虑。T1 必须 1:1；T2 按业务需要推进；T3 保持轻量或明确不复刻。

| 层级 | 覆盖范围 | 原版接口 | 精确匹配 | 精确覆盖率 | 功能等价（异路径） | 模板化 CRUD | 复杂业务缺口 | 处置 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| T1 | ERP 核心主链 | 872 | 573 | 65.7% | 135 | 465 | 98 | 必须 1:1 |
| T2 | 制造 / 中台 / 系统 | 1129 | 5 | 0.4% | 226 | 503 | 449 | 按需推进 |
| T3 | 外围 / 可裁剪 | 674 | 0 | 0.0% | 77 | 225 | 406 | 轻量 / 不复刻 |

- 口径收敛：**必须 1:1 复刻 2001 个**；保持轻量 **515 个**；明确不复刻 **159 个**（原版方法级接口合计 2675 个）。

### 2.1 排除 / 轻量清单

| 模块 | 原版接口 | 层级 | 处置 | 依据 |
| --- | --- | --- | --- | --- |
| `ai` | 246 | T3 | 保持轻量 | AI 能力保留轻量 RAG / Agent |
| `iot` | 180 | T3 | 保持轻量 | IoT 保留 MQTT / 规则 / 台账 |
| `demo` | 75 | T3 | 不复刻 | 示例 / 压测控制器 |
| `im` | 68 | T3 | 保持轻量 | IM 保留消息轻量版 |
| `generator` | 32 | T3 | 不复刻 | Java 代码生成器，Rust 无对应场景 |
| `common` | 25 | T3 | 不复刻 | 电子签章等通用组件，保持轻量 |
| `pay` | 17 | T3 | 保持轻量 | 支付保留订单 / 对账轻量版 |
| `erp/cv` | 14 | T3 | 不复刻 | 人脸 / 视觉演示 |
| `online` | 7 | T3 | 不复刻 | 在线建表演示 |
| `campus` | 6 | T3 | 不复刻 | 园区演示数据 |
| `erp/ai` | 4 | T3 | 保持轻量 | ERP AI 助手保留轻量版 |

## 3. 模块覆盖矩阵（按缺口积分排序）

缺口积分 = 未覆盖接口数 × 业务权重（ERP 核心主链 1.3、MES/系统 1.2、工作流 1.1 等）；排除/轻量模块记 0。

| 优先级 | 层级 | 模块族 | 原版接口 | 精确匹配 | 功能等价 | 控制器对应 | 当前同模块接口 | 状态 | 缺口积分 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | T2 | `mes` | 506 | 0 | 78 | 11/75 | 52 | 部分实现（控制器对应） | 607.2 |
| 2 | T2 | `system` | 176 | 1 | 76 | 13/27 | 75 | 部分实现（控制器对应） | 210.0 |
| 3 | T2 | `workflow` | 143 | 0 | 21 | 1/17 | 18 | 部分实现（控制器对应） | 157.3 |
| 4 | T1 | `erp/pu` | 114 | 0 | 59 | 5/15 | 42 | 部分实现（控制器对应） | 148.2 |
| 5 | T2 | `erp/sch` | 109 | 0 | 0 | 0/13 | 0 | 未实现 | 119.9 |
| 6 | T1 | `erp/fin` | 81 | 0 | 34 | 7/17 | 41 | 部分实现（控制器对应） | 105.3 |
| 7 | T2 | `report` | 92 | 0 | 2 | 1/11 | 15 | 部分实现（控制器对应） | 92.0 |
| 8 | T1 | `erp/so` | 72 | 9 | 42 | 6/9 | 59 | 部分实现（控制器对应） | 81.9 |
| 9 | T1 | `erp/prd` | 140 | 99 | 0 | 10/16 | 300 | 部分实现（控制器对应） | 53.3 |
| 10 | T2 | `admin` | 40 | 4 | 20 | 5/10 | 142 | 部分实现（控制器对应） | 36.0 |
| 11 | T2 | `station` | 41 | 0 | 14 | 3/11 | 6 | 部分实现（控制器对应） | 32.8 |
| 12 | T2 | `flow` | 22 | 0 | 15 | 1/2 | 33 | 部分实现（控制器对应） | 22.0 |
| 13 | T1 | `erp/wm` | 315 | 315 | 0 | 48/58 | 358 | 路径全部匹配 | 0.0 |
| 14 | T3 | `ai` | 246 | 0 | 0 | 0/36 | 15 | 保持轻量（不计入 1:1 缺口） | 0.0 |
| 15 | T3 | `iot` | 180 | 0 | 29 | 5/29 | 32 | 保持轻量（不计入 1:1 缺口） | 0.0 |
| 16 | T1 | `erp/bd` | 143 | 143 | 0 | 16/18 | 300 | 路径全部匹配 | 0.0 |
| 17 | T3 | `demo` | 75 | 0 | 0 | 0/19 | 0 | 排除不复刻（示例 / 压测控制器） | 0.0 |
| 18 | T3 | `im` | 68 | 0 | 14 | 1/4 | 13 | 保持轻量（不计入 1:1 缺口） | 0.0 |
| 19 | T3 | `generator` | 32 | 0 | 29 | 1/1 | 7 | 排除不复刻（Java 代码生成器，Rust 无对应场景） | 0.0 |
| 20 | T3 | `common` | 25 | 0 | 0 | 0/5 | 1 | 排除不复刻（电子签章等通用组件，保持轻量） | 0.0 |
| 21 | T3 | `pay` | 17 | 0 | 5 | 1/3 | 13 | 保持轻量（不计入 1:1 缺口） | 0.0 |
| 22 | T3 | `erp/cv` | 14 | 0 | 0 | 0/2 | 0 | 排除不复刻（人脸 / 视觉演示） | 0.0 |
| 23 | T3 | `online` | 7 | 0 | 0 | 0/1 | 0 | 排除不复刻（在线建表演示） | 0.0 |
| 24 | T3 | `campus` | 6 | 0 | 0 | 0/1 | 6 | 排除不复刻（园区演示数据） | 0.0 |
| 25 | T1 | `erp/po` | 6 | 6 | 0 | 1/1 | 6 | 路径全部匹配 | 0.0 |
| 26 | T3 | `erp/ai` | 4 | 0 | 0 | 0/1 | 0 | 保持轻量（不计入 1:1 缺口） | 0.0 |
| 27 | T1 | `erp/dashboard` | 1 | 1 | 0 | 0/1 | 1 | 路径全部匹配 | 0.0 |

## 4. 缺口最大的模块与未覆盖接口样本

| 模块族 | 未覆盖接口 | 控制器命中 | 未对应 Controller（前 8） | 未覆盖接口样本（method path） |
| --- | --- | --- | --- | --- |
| `mes` | 506 | 11/75 | AppPdaEqController、AppPdaEqMaintController、AppPdaIpqcController、AppPdaIqcController、AppPdaOqcController、AppPdaQcAqlController、AppPdaReportController、AppPdaScheduleV2Controller | `GET /mes/eq/equipment/{equipmentId}/bindings`<br>`POST /mes/eq/equipment/{equipmentId}/bindings`<br>`POST /mes/eq/equipment/{equipmentId}/bindings/{bindingId}/unbind`<br>`GET /mes/eq/equipment/{equipmentId}/incidents` |
| `system` | 175 | 13/27 | AppAgreementController、AppNoticeController、CacheController、SysAutoCodeController、SysAutoCodePartController、SysAutoCodeRuleController、SysClientController、SysConfigController | `POST /app/agreement/agree`<br>`GET /app/agreement/agreed`<br>`GET /app/notice/latest`<br>`GET /monitor/cache` |
| `workflow` | 143 | 1/17 | WfCategoryController、WfCustomFormController、WfCustomRuleController、WfDdFlowController、WfDefaultOperateController、WfDemoController、WfDeployController、WfFlowConfigController | `GET /workflow/category/list`<br>`GET /workflow/category/listAll`<br>`POST /workflow/category/export`<br>`GET /workflow/category/{categoryId}` |
| `erp/pu` | 114 | 5/15 | PuCertifiedPurchaseController、PuCertifiedPurchaseOrderReadController、PuCertifiedPurchaseOrderWorkflowController、PuCertifiedPurchaseWorkflowController、PuContractController、PuDirectPurchaseOrderController、PuInvoiceController、PuPurchaseOrderController | `GET /erp/pu/requisition/certified/context`<br>`POST /erp/pu/requisition/certified`<br>`POST /erp/pu/requisition/certified/mrp`<br>`POST /erp/pu/requisition/certified/low-stock` |
| `erp/sch` | 109 | 0/13 | AppSchAttendanceController、SchApplicationController、SchAttendanceController、SchEmployeeScheduleController、SchHolidayController、SchPlanController、SchPlanTeamController、SchPunchRuleController | `GET /erp/sch/apply/list`<br>`POST /erp/sch/apply/supplement`<br>`POST /erp/sch/apply/leave`<br>`POST /erp/sch/apply/outdoor` |
| `erp/fin` | 81 | 7/17 | ArapReportController、CostController、FaAssetCategoryController、FaAssetController、FaDepreciationController、FaDisposalController、FinClosingController、FinReceiptController | `GET /erp/fin/arap/report/openItems`<br>`GET /erp/fin/arap/receipt/list`<br>`GET /erp/fin/arap/receipt/partner-options`<br>`POST /erp/fin/arap/receipt/export` |
| `report` | 92 | 1/11 | ReportAssetController、ReportBatchController、ReportDashboardController、ReportDatasetVersionController、ReportDefinitionController、ReportDeliveryController、ReportLookupController、ReportQueryController | `GET /report/assets`<br>`POST /report/assets`<br>`GET /report/assets/versions/{id}/file`<br>`GET /report/assets/versions/{id}/metadata` |
| `erp/so` | 63 | 6/9 | SoContractController、SoCustomerOrderController、SoInvoiceController、SoPriceListController、SoQuotationController、SoReturnController、SoSalesOrderHeaderController、SoSalesPricingController | `GET /erp/so/contract/list`<br>`POST /erp/so/contract/export`<br>`GET /erp/so/contract/{id}`<br>`POST /erp/so/contract` |
| `erp/prd` | 41 | 10/16 | PrdProductionReportController、PrdScheduleController、PrdScheduleV2Controller、PrdShortageRiskController、PrdWorkOrderMaterialSupplementController、PrdWorkOrderPolicyAdoptionController、PrdWorkOrderSupplementController | `GET /erp/prd/schedule/list`<br>`GET /erp/prd/schedule/task/{planId}`<br>`GET /erp/prd/schedule/gantt/{planId}`<br>`POST /erp/prd/schedule/run` |
| `admin` | 36 | 5/10 | AppAuthController、AppDashboardController、AppModuleOverviewController、AppPdaTraceController、AppSearchScanController、AuthController、CaptchaController、DeadLetterAdminController | `GET /app/auth/smsCode`<br>`POST /app/auth/login`<br>`POST /app/auth/smsLogin`<br>`POST /app/auth/socialLogin` |
| `station` | 41 | 3/11 | StationCodeController、StationDeviceAdminController、StationDeviceController、StationDispatchController、StationFlashPrepareController、StationHeartbeatController、StationIpqcEvidenceController、StationLabelController | `POST /mes/station/code/resolve`<br>`GET /mes/station/trace`<br>`GET /mes/station/trace/{snCode}`<br>`GET /mes/station-admin/device/list` |
| `flow` | 22 | 1/2 | FlowController、FlowInstanceController | `GET /ai/flow/list`<br>`GET /ai/flow/{flowId}`<br>`GET /ai/flow/node-types`<br>`POST /ai/flow` |
| `ai` | 246 | 0/36 | AiAbRunController、AiAbTestController、AiApplicationController、AiAssistantPresetController、AiCallLedgerController、AiChatController、AiChatRequestController、AiConfigController | `GET /ai/ab-test/capabilities`<br>`POST /ai/ab-test/{definitionId}/runs`<br>`GET /ai/ab-test/runs`<br>`GET /ai/ab-test/runs/{runId}` |
| `iot` | 180 | 5/29 | GatewayController、IotAlertController、IotAlertRuleController、IotDeviceCommandController、IotDeviceController、IotDeviceEventController、IotDeviceGroupController、IotDeviceTagController | `GET /iot/industrial/compatibility`<br>`POST /iot/industrial/compatibility`<br>`GET /iot/alert/list`<br>`POST /iot/alert/export` |
| `demo` | 75 | 0/19 | BoundedQueueController、DelayedQueueController、MailSendController、PriorityQueueController、RedisCacheController、RedisLockController、RedisPubSubController、RedisRateLimiterController | `GET /demo/mail/sendSimpleMessage`<br>`GET /demo/mail/sendMessageWithAttachment`<br>`GET /demo/mail/sendMessageWithAttachments`<br>`GET /demo/cache/test1` |
| `im` | 68 | 1/4 | AppImController、AppLocationController、ImChatController、SysUserNotificationController | `POST /im/app/login`<br>`POST /im/app/logout`<br>`POST /im/app/heartbeat`<br>`GET /im/app/user/info` |

## 5. 数据表覆盖

- 原版表：**639**；当前表：**671**；原版表已建：**639**；缺失：**0**；扩展表：**32**。
- 扩展表清单：`core_module`、`ext_ai_agent`、`ext_ai_chunk`、`ext_campus`、`ext_chat_group`、`ext_chat_member`、`ext_chat_message`、`ext_eq_inspection`、`ext_event_message`、`ext_iot_alert_record`、`ext_iot_alert_rule`、`ext_iot_firmware`、`ext_iot_product_model`、`ext_iot_video_channel`、`ext_mes_andon`、`ext_pay_refund`、`ext_qc_sampling_plan`、`ext_rpt_template`、`ext_station`、`int_iot_telemetry`、`int_knowledge_document`、`int_mcp_tool`、`int_webhook_delivery`、`int_webhook_subscription`、`sys_data_scope`、`sys_field_perm`、`sys_i18n_entry`、`wf_bpmn_definition`、`wf_bpmn_instance`、`wf_bpmn_task`、`wf_bpmn_token`、`wm_stock_reservation`
- 说明：原版 639 张业务表结构已全部覆盖（641 中含 2 个非表噪音已剔除）；所有表均可通过 `/api/v1/generic/{table}` 访问，其中有专用业务逻辑的为部分表。

## 6. 前端页面覆盖（启发式）

- 原版 `plus-ui/src` 共 **679** 个 `.vue`（`views/` 477 个，其余为 components/layout/plugins 等）：

| 原版目录 | .vue 数 |
| --- | --- |
| `components` | 166 |
| `views/erp/wm` | 64 |
| `views/tool/gen` | 32 |
| `views/mes/pro` | 23 |
| `views/erp/prd` | 22 |
| `views/erp/sch` | 22 |
| `views/erp/fin` | 21 |
| `views/erp/pu` | 21 |
| `package` | 19 |
| `views/erp/bd` | 19 |
| `views/mes/eq` | 18 |
| `views/erp/so` | 17 |
| `layout` | 16 |
| `views/ai/flow` | 12 |
| `views/im/chat` | 10 |
| `views/workflow/work` | 10 |
| `views/mes/tg` | 8 |
| `views/system/user` | 8 |
| `views/mes/flash` | 7 |
| `views/mes/qc` | 7 |
| `views/ai/config` | 6 |
| `views/iot/ota` | 6 |
| `views/mes/ncr` | 6 |
| `views/mes/dc` | 5 |

- 当前 `sys_menu` 页面 113 个（六语言动态菜单，方案 B 静态页），按菜单 path 首段分布：`/wm` 33、`/system` 28、`/prd` 19、`/fin` 14、`/so` 8、`/pu` 6、`/bd` 4、`/index` 1

## 7. 下一批执行建议（由矩阵自动排序）

| 批次 | 范围 | 依据 |
| --- | --- | --- |
| Batch A（安全/质量收口） | 已完成（Day 15）：搜索权限过滤、导出 HIDDEN/MASK 与 CSV 注入、租户硬编码清理、nonce/限流 Redis 化、Day 14 新功能 7 个前端页 | 不新增路由但消除 P0/P1 风险；后续每批继续滚动复查 |
| Batch B（ERP 主链 1:1） | `erp/pu`（缺 114）、`erp/sch`（缺 109）、`erp/fin`（缺 81）、`erp/so`（缺 63）、`erp/prd`（缺 41）、`erp/wm`（缺 0） | 缺口积分最高的 ERP 核心域 |
| Batch C（外围模块） | `mes`（缺 506）、`system`（缺 175）、`workflow`（缺 143）、`report`（缺 92）、`admin`（缺 36）、`station`（缺 41） | 非 ERP 模块缺口排序 |
| Batch D（前端方案 B） | 按第 6 节页面清单，逐模块补齐当前 113 页之外的页面 | 页面覆盖矩阵 |

