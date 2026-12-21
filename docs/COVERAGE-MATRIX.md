# hede_ERP 原版复刻覆盖矩阵（机器生成）

> 生成时间：2026-12-21 20:24:41　生成命令：`python3 backend/tools/coverage_matrix.py`
> 原版仓库：`/Users/hedeyou/WorkBuddy AI/2026-12-16-20-56-17/nexus-erp`　当前仓库：`/Users/hedeyou/WorkBuddy AI/2026-12-16-20-56-17/hede_ERP`
> 本文件由脚本扫描源码与数据库生成，可随时复跑核对；机器可读明细见 [coverage-matrix.json](coverage-matrix.json)。

## 1. 总量对照

| 维度 | 原版 NexusERP | hede_ERP 现状 | 覆盖率 / 说明 |
| --- | --- | --- | --- |
| Controller | **404 个**（`*Controller.java`） | Rust 按领域模块组织（`backend/crates/api/src/erp/*` 等） | 控制器级对应 **98 / 403**（24.3%，启发式：同 scope 资源名匹配） |
| 后端接口（方法级） | **2675 个**（另有 398 个类级 `@RequestMapping`；合计注解 3073 个，早期口径 3,062 为 grep 含类级/注释的粗计数） | **682 个方法**（`.route(...)` 链式方法逐个解析） | 精确路径匹配 **138** 个（5.2%）；控制器级覆盖接口 **806** 个（30.1%） |
| 前端 Vue 文件 | **679 个**（`plus-ui/src/**/*.vue`，其中 `views/` 477 个） | 静态六语言前端 + 动态菜单 **107 个页面**（另有 6 目录 + 318 按钮） | 方案 B：按原版页面清单逐模块重写（不要求 Vue 像素级 1:1） |
| 数据表 | **639 张**（`script/sql/**/*.sql` 去重） | **671 张**（db，不含 `_sqlx_migrations`） | 原版表已建 **639 / 639**（100.0%）；扩展表 **32** 张（国际化/对接/工作流/扩展模块） |
| 国际化 / 基础数据 | 无内置多语言词条表 | `sys_i18n_entry` **6060 条**；迁移至 **V26**；2 租户 / 6 角色 / 6 用户 | 六语言差异化能力 |

> 口径说明：原版接口数按源码注解逐个解析（去注释；一个方法注解若声明多个 HTTP method 分别计数）；当前接口数按 `.route(...)` 注册的 HTTP 方法解析。两边的数字都可以用本脚本复跑核对。

## 2. 模块覆盖矩阵（按缺口积分排序）

缺口积分 = 未覆盖接口数 × 业务权重（ERP 核心主链 1.3、MES/系统 1.2、工作流 1.1 等）。

| 优先级 | 模块族 | 原版接口 | 精确匹配 | 控制器对应 | 当前同模块接口 | 状态 | 缺口积分 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `mes` | 506 | 0 | 11/75 | 52 | 部分实现（控制器对应） | 607.2 |
| 2 | `erp/wm` | 315 | 119 | 36/58 | 200 | 部分实现（控制器对应） | 254.8 |
| 3 | `ai` | 246 | 0 | 0/36 | 15 | 同模块已起步（资源未对上） | 246.0 |
| 4 | `system` | 176 | 1 | 13/27 | 75 | 部分实现（控制器对应） | 210.0 |
| 5 | `erp/prd` | 140 | 0 | 2/16 | 63 | 部分实现（控制器对应） | 182.0 |
| 6 | `iot` | 180 | 0 | 5/29 | 32 | 部分实现（控制器对应） | 180.0 |
| 7 | `erp/bd` | 143 | 5 | 2/18 | 63 | 部分实现（控制器对应） | 179.4 |
| 8 | `workflow` | 143 | 0 | 1/17 | 18 | 部分实现（控制器对应） | 157.3 |
| 9 | `erp/pu` | 114 | 0 | 5/15 | 42 | 部分实现（控制器对应） | 148.2 |
| 10 | `erp/sch` | 109 | 0 | 0/13 | 0 | 未实现 | 119.9 |
| 11 | `erp/fin` | 81 | 0 | 7/17 | 41 | 部分实现（控制器对应） | 105.3 |
| 12 | `report` | 92 | 0 | 1/11 | 15 | 部分实现（控制器对应） | 92.0 |
| 13 | `erp/so` | 72 | 9 | 6/9 | 59 | 部分实现（控制器对应） | 81.9 |
| 14 | `im` | 68 | 0 | 1/4 | 13 | 部分实现（控制器对应） | 54.4 |
| 15 | `admin` | 40 | 4 | 2/10 | 105 | 部分实现（控制器对应） | 36.0 |
| 16 | `station` | 41 | 0 | 3/11 | 6 | 部分实现（控制器对应） | 32.8 |
| 17 | `demo` | 75 | 0 | 0/19 | 0 | 未实现 | 22.5 |
| 18 | `flow` | 22 | 0 | 1/2 | 33 | 部分实现（控制器对应） | 22.0 |
| 19 | `generator` | 32 | 0 | 1/1 | 7 | 部分实现（控制器对应） | 16.0 |
| 20 | `pay` | 17 | 0 | 1/3 | 13 | 部分实现（控制器对应） | 15.3 |
| 21 | `common` | 25 | 0 | 0/5 | 1 | 同模块已起步（资源未对上） | 12.5 |
| 22 | `erp/cv` | 14 | 0 | 0/2 | 0 | 未实现 | 9.8 |
| 23 | `erp/po` | 6 | 0 | 0/1 | 0 | 未实现 | 6.0 |
| 24 | `online` | 7 | 0 | 0/1 | 0 | 未实现 | 4.9 |
| 25 | `campus` | 6 | 0 | 0/1 | 6 | 同模块已起步（资源未对上） | 4.2 |
| 26 | `erp/ai` | 4 | 0 | 0/1 | 0 | 未实现 | 3.6 |
| 27 | `erp/dashboard` | 1 | 0 | 0/1 | 0 | 未实现 | 0.6 |

## 3. 缺口最大的模块与未覆盖接口样本

| 模块族 | 未覆盖接口 | 控制器命中 | 未对应 Controller（前 8） | 未覆盖接口样本（method path） |
| --- | --- | --- | --- | --- |
| `mes` | 506 | 11/75 | AppPdaEqController、AppPdaEqMaintController、AppPdaQcAqlController、AppPdaReportController、AppPdaScheduleV2Controller、AppPdaSnController、BusinessLabelPrintController、DcCollectionPointController | `GET /mes/eq/equipment/{equipmentId}/bindings`<br>`POST /mes/eq/equipment/{equipmentId}/bindings`<br>`POST /mes/eq/equipment/{equipmentId}/bindings/{bindingId}/unbind`<br>`GET /mes/eq/equipment/{equipmentId}/incidents` |
| `erp/wm` | 196 | 36/58 | AppPdaBasedataController、AppPdaIssueController、AppPdaReceiveController、AppPdaTodoController、TraceRepairController、WmCertifiedArrivalNoticeController、WmCertifiedReceiptDraftController、WmCertifiedReceiptPostingController | `POST /erp/wm/sn/reserve`<br>`POST /erp/wm/sn/{identityId}/retire`<br>`POST /erp/wm/sn/{identityId}/aliases`<br>`GET /erp/wm/batch/list` |
| `ai` | 246 | 0/36 | AiAbRunController、AiAbTestController、AiApplicationController、AiAssistantPresetController、AiCallLedgerController、AiChatController、AiChatRequestController、AiConfigController | `GET /ai/ab-test/capabilities`<br>`POST /ai/ab-test/{definitionId}/runs`<br>`GET /ai/ab-test/runs`<br>`GET /ai/ab-test/runs/{runId}` |
| `system` | 175 | 13/27 | AppAgreementController、SysAutoCodeController、SysAutoCodePartController、SysAutoCodeRuleController、SysClientController、SysDicAreaController、SysDictDataController、SysDictTypeController | `POST /app/agreement/agree`<br>`GET /app/agreement/agreed`<br>`GET /app/notice/latest`<br>`GET /monitor/cache` |
| `erp/prd` | 140 | 2/16 | PrdCapacityCalendarController、PrdDirectComponentLinkController、PrdMaterialRequirementController、PrdProductionReportController、PrdReworkOrderController、PrdScheduleController、PrdScheduleV2Controller、PrdShortageRiskController | `GET /erp/prd/capacityCalendar/list`<br>`POST /erp/prd/capacityCalendar/export`<br>`GET /erp/prd/capacityCalendar/{calendarId}`<br>`POST /erp/prd/capacityCalendar` |
| `iot` | 180 | 5/29 | GatewayController、IotAlertController、IotDeviceCommandController、IotDeviceEventController、IotDeviceGroupController、IotDeviceTagController、IotForwardRuleController、IotHttpIngressController | `GET /iot/industrial/compatibility`<br>`POST /iot/industrial/compatibility`<br>`GET /iot/alert/list`<br>`POST /iot/alert/export` |
| `erp/bd` | 138 | 2/18 | BdBomAlternativeController、BdBomDetailController、BdCategoryAttributeController、BdClientController、BdMaterialAttributeValueController、BdMaterialCategoryController、BdMaterialVendorController、BdMaterialVendorReportController | `GET /erp/bd/bom/alternative/list/{detailId}`<br>`GET /erp/bd/bom/alternative/bom/{bomId}`<br>`POST /erp/bd/bom/alternative/batch`<br>`DELETE /erp/bd/bom/alternative/{ids}` |
| `workflow` | 143 | 1/17 | WfCategoryController、WfCustomFormController、WfCustomRuleController、WfDdFlowController、WfDefaultOperateController、WfDemoController、WfDeployController、WfFlowConfigController | `GET /workflow/category/list`<br>`GET /workflow/category/listAll`<br>`POST /workflow/category/export`<br>`GET /workflow/category/{categoryId}` |
| `erp/pu` | 114 | 5/15 | PuCertifiedPurchaseController、PuCertifiedPurchaseOrderReadController、PuCertifiedPurchaseOrderWorkflowController、PuCertifiedPurchaseWorkflowController、PuDirectPurchaseOrderController、PuPurchaseOrderLineController、PuPurchaseReportController、PuSalesPurchaseController | `GET /erp/pu/requisition/certified/context`<br>`POST /erp/pu/requisition/certified`<br>`POST /erp/pu/requisition/certified/mrp`<br>`POST /erp/pu/requisition/certified/low-stock` |
| `erp/sch` | 109 | 0/13 | AppSchAttendanceController、SchApplicationController、SchAttendanceController、SchEmployeeScheduleController、SchHolidayController、SchPlanController、SchPlanTeamController、SchPunchRuleController | `GET /erp/sch/apply/list`<br>`POST /erp/sch/apply/supplement`<br>`POST /erp/sch/apply/leave`<br>`POST /erp/sch/apply/outdoor` |
| `erp/fin` | 81 | 7/17 | ArapReportController、CostController、FaAssetCategoryController、FaDisposalController、FinClosingController、FinReportController、GlCurrencyRateController、GlOfficialCurrencyRateController | `GET /erp/fin/arap/report/openItems`<br>`GET /erp/fin/arap/receipt/list`<br>`GET /erp/fin/arap/receipt/partner-options`<br>`POST /erp/fin/arap/receipt/export` |
| `report` | 92 | 1/11 | ReportAssetController、ReportBatchController、ReportDashboardController、ReportDatasetVersionController、ReportDefinitionController、ReportDeliveryController、ReportLookupController、ReportQueryController | `GET /report/assets`<br>`POST /report/assets`<br>`GET /report/assets/versions/{id}/file`<br>`GET /report/assets/versions/{id}/metadata` |
| `erp/so` | 63 | 6/9 | SoCustomerOrderController、SoSalesPricingController、SoSalesReportController | `GET /erp/so/contract/list`<br>`POST /erp/so/contract/export`<br>`GET /erp/so/contract/{id}`<br>`POST /erp/so/contract` |
| `im` | 68 | 1/4 | AppImController、AppLocationController、SysUserNotificationController | `POST /im/app/login`<br>`POST /im/app/logout`<br>`POST /im/app/heartbeat`<br>`GET /im/app/user/info` |
| `admin` | 36 | 2/10 | AppDashboardController、AppModuleOverviewController、AppPdaTraceController、AppSearchScanController、CaptchaController、DeadLetterAdminController、IndexController、MaterialIdentityTraceController | `GET /app/auth/smsCode`<br>`POST /app/auth/login`<br>`POST /app/auth/smsLogin`<br>`POST /app/auth/socialLogin` |
| `station` | 41 | 3/11 | StationDeviceAdminController、StationDispatchController、StationFlashPrepareController、StationIpqcEvidenceController、StationLabelController、StationMaterialController、StationProductionStageController、StationSopController | `POST /mes/station/code/resolve`<br>`GET /mes/station/trace`<br>`GET /mes/station/trace/{snCode}`<br>`GET /mes/station-admin/device/list` |
| `demo` | 75 | 0/19 | BoundedQueueController、DelayedQueueController、MailSendController、PriorityQueueController、RedisCacheController、RedisLockController、RedisPubSubController、RedisRateLimiterController | `GET /demo/mail/sendSimpleMessage`<br>`GET /demo/mail/sendMessageWithAttachment`<br>`GET /demo/mail/sendMessageWithAttachments`<br>`GET /demo/cache/test1` |
| `flow` | 22 | 1/2 | FlowInstanceController | `GET /ai/flow/list`<br>`GET /ai/flow/{flowId}`<br>`GET /ai/flow/node-types`<br>`POST /ai/flow` |

## 4. 数据表覆盖

- 原版表：**639**；当前表：**671**；原版表已建：**639**；缺失：**0**；扩展表：**32**。
- 扩展表清单：`core_module`、`ext_ai_agent`、`ext_ai_chunk`、`ext_campus`、`ext_chat_group`、`ext_chat_member`、`ext_chat_message`、`ext_eq_inspection`、`ext_event_message`、`ext_iot_alert_record`、`ext_iot_alert_rule`、`ext_iot_firmware`、`ext_iot_product_model`、`ext_iot_video_channel`、`ext_mes_andon`、`ext_pay_refund`、`ext_qc_sampling_plan`、`ext_rpt_template`、`ext_station`、`int_iot_telemetry`、`int_knowledge_document`、`int_mcp_tool`、`int_webhook_delivery`、`int_webhook_subscription`、`sys_data_scope`、`sys_field_perm`、`sys_i18n_entry`、`wf_bpmn_definition`、`wf_bpmn_instance`、`wf_bpmn_task`、`wf_bpmn_token`、`wm_stock_reservation`
- 说明：原版 639 张业务表结构已全部覆盖（641 中含 2 个非表噪音已剔除）；所有表均可通过 `/api/v1/generic/{table}` 访问，其中有专用业务逻辑的为部分表。

## 5. 前端页面覆盖（启发式）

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

- 当前 `sys_menu` 页面 107 个（六语言动态菜单，方案 B 静态页），按菜单 path 首段分布：`/system` 28、`/wm` 27、`/prd` 19、`/fin` 14、`/so` 8、`/pu` 6、`/bd` 4、`/index` 1

## 6. 下一批执行建议（由矩阵自动排序）

| 批次 | 范围 | 依据 |
| --- | --- | --- |
| Batch A（安全/质量收口） | 已完成（Day 15）：搜索权限过滤、导出 HIDDEN/MASK 与 CSV 注入、租户硬编码清理、nonce/限流 Redis 化、Day 14 新功能 7 个前端页 | 不新增路由但消除 P0/P1 风险；后续每批继续滚动复查 |
| Batch B（ERP 主链 1:1） | `erp/wm`（缺 196）、`erp/prd`（缺 140）、`erp/bd`（缺 138）、`erp/pu`（缺 114）、`erp/sch`（缺 109）、`erp/fin`（缺 81） | 缺口积分最高的 ERP 核心域 |
| Batch C（外围模块） | `mes`（缺 506）、`ai`（缺 246）、`system`（缺 175）、`iot`（缺 180）、`workflow`（缺 143）、`report`（缺 92） | 非 ERP 模块缺口排序 |
| Batch D（前端方案 B） | 按第 5 节页面清单，逐模块补齐当前 89 页之外的页面 | 页面覆盖矩阵 |

