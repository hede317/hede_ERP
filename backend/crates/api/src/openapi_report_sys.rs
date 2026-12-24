//! 报表与系统域 OpenAPI 路径登记（Day 118 / phase119）。
//! 覆盖 /api/v1/report/*（报表中心 80 路径 / 94 操作）、
//! /api/v1/system/*（system 模块 + 原 Vue 兼容系统管理接口）与 /api/v1/monitor/*（系统监控），
//! 路由清单从实际挂载路由提取，统一补充路径参数、列表查询参数、请求体与中英文摘要，随 `/openapi.json` 输出。

use serde_json::{json, Map, Value};

/// 报表中心（/api/v1/report/*）
pub const REPORT_ROUTES: &[(&str, &[&str], &str, &str)] = &[
    ("/api/v1/report/acl/{type}/{id}", &["GET", "PUT"], "报表 · 权限控制 · 详情", "Report · ACL · Detail"),
    ("/api/v1/report/assets", &["GET", "POST"], "报表 · 资产 · 列表", "Report · Assets · List"),
    ("/api/v1/report/assets/versions/{id}/file", &["GET"], "报表 · 资产 · 文件下载", "Report · Assets · Download file"),
    ("/api/v1/report/assets/versions/{id}/metadata", &["GET"], "报表 · 资产 · 元数据", "Report · Assets · Metadata"),
    ("/api/v1/report/assets/{id}/state", &["POST"], "报表 · 资产 · 状态变更", "Report · Assets · State change"),
    ("/api/v1/report/audit", &["GET"], "报表 · 审计 · 列表", "Report · Audit · List"),
    ("/api/v1/report/batches", &["GET", "POST"], "报表 · 批量任务 · 列表", "Report · Batches · List"),
    ("/api/v1/report/batches/{id}/items", &["GET"], "报表 · 批量任务 · 明细", "Report · Batches · Items"),
    ("/api/v1/report/batches/{id}/pdf", &["GET"], "报表 · 批量任务 · PDF 导出", "Report · Batches · PDF export"),
    ("/api/v1/report/batches/{id}/start", &["POST"], "报表 · 批量任务 · 启动", "Report · Batches · Start"),
    ("/api/v1/report/batches/{id}/state", &["POST"], "报表 · 批量任务 · 状态变更", "Report · Batches · State change"),
    ("/api/v1/report/bootstrap", &["POST"], "报表 · 初始化 · 新增/操作", "Report · Bootstrap · Create / action"),
    ("/api/v1/report/catalogs", &["GET", "POST"], "报表 · 目录 · 列表", "Report · Catalogs · List"),
    ("/api/v1/report/dashboards", &["GET", "POST"], "报表 · 看板 · 列表", "Report · Dashboards · List"),
    ("/api/v1/report/dashboards/favorites", &["GET"], "报表 · 看板 · 收藏列表", "Report · Dashboards · Favorites"),
    ("/api/v1/report/dashboards/sources/{versionId}", &["GET"], "报表 · 看板 · 详情", "Report · Dashboards · Detail"),
    ("/api/v1/report/dashboards/{id}", &["DELETE", "GET", "PUT"], "报表 · 看板 · 详情", "Report · Dashboards · Detail"),
    ("/api/v1/report/dashboards/{id}/favorite", &["PUT"], "报表 · 看板 · 收藏", "Report · Dashboards · Favorite"),
    ("/api/v1/report/dashboards/{id}/publish", &["POST"], "报表 · 看板 · 发布", "Report · Dashboards · Publish"),
    ("/api/v1/report/dashboards/{id}/published", &["GET"], "报表 · 看板 · 已发布版本", "Report · Dashboards · Published"),
    ("/api/v1/report/dashboards/{id}/render", &["POST"], "报表 · 看板 · 渲染", "Report · Dashboards · Render"),
    ("/api/v1/report/dashboards/{id}/state", &["POST"], "报表 · 看板 · 状态变更", "Report · Dashboards · State change"),
    ("/api/v1/report/dashboards/{id}/versions", &["GET"], "报表 · 看板 · 版本列表", "Report · Dashboards · Versions"),
    ("/api/v1/report/datasets", &["GET", "POST"], "报表 · 数据集 · 列表", "Report · Datasets · List"),
    ("/api/v1/report/datasets/providers", &["GET"], "报表 · 数据集 · 提供方", "Report · Datasets · Providers"),
    ("/api/v1/report/datasets/versions/{id}", &["GET"], "报表 · 数据集 · 详情", "Report · Datasets · Detail"),
    ("/api/v1/report/datasets/versions/{id}/diff", &["GET"], "报表 · 数据集 · 版本差异", "Report · Datasets · Diff"),
    ("/api/v1/report/datasets/{id}/sample", &["POST"], "报表 · 数据集 · 抽样", "Report · Datasets · Sample"),
    ("/api/v1/report/datasets/{id}/state", &["PUT"], "报表 · 数据集 · 状态变更", "Report · Datasets · State change"),
    ("/api/v1/report/definitions", &["GET", "POST"], "报表 · 报表定义 · 列表", "Report · Report definitions · List"),
    ("/api/v1/report/definitions/preview", &["POST"], "报表 · 报表定义 · 预览", "Report · Report definitions · Preview"),
    ("/api/v1/report/definitions/validate", &["POST"], "报表 · 报表定义 · 校验", "Report · Report definitions · Validate"),
    ("/api/v1/report/definitions/{id}", &["GET", "PUT"], "报表 · 报表定义 · 详情", "Report · Report definitions · Detail"),
    ("/api/v1/report/definitions/{id}/publish", &["POST"], "报表 · 报表定义 · 发布", "Report · Report definitions · Publish"),
    ("/api/v1/report/definitions/{id}/published", &["GET"], "报表 · 报表定义 · 已发布版本", "Report · Report definitions · Published"),
    ("/api/v1/report/definitions/{id}/rollback", &["POST"], "报表 · 报表定义 · 回滚", "Report · Report definitions · Rollback"),
    ("/api/v1/report/definitions/{id}/state", &["PUT"], "报表 · 报表定义 · 状态变更", "Report · Report definitions · State change"),
    ("/api/v1/report/definitions/{id}/state-impact", &["GET"], "报表 · 报表定义 · 状态影响", "Report · Report definitions · State impact"),
    ("/api/v1/report/definitions/{id}/versions", &["GET"], "报表 · 报表定义 · 版本列表", "Report · Report definitions · Versions"),
    ("/api/v1/report/deliveries", &["GET"], "报表 · 交付 · 列表", "Report · Deliveries · List"),
    ("/api/v1/report/deliveries/{id}/claim", &["POST"], "报表 · 交付 · 认领", "Report · Deliveries · Claim"),
    ("/api/v1/report/engines", &["GET"], "报表 · 引擎 · 列表", "Report · Engines · List"),
    ("/api/v1/report/lookups/{version}", &["GET"], "报表 · 查找 · 详情", "Report · Lookups · Detail"),
    ("/api/v1/report/lookups/{version}/{parameter}", &["GET"], "报表 · 查找 · 详情", "Report · Lookups · Detail"),
    ("/api/v1/report/lookups/{version}/{parameter}/selected", &["GET"], "报表 · 查找 · selected", "Report · Lookups · Selected"),
    ("/api/v1/report/queries", &["GET", "POST"], "报表 · 查询定义 · 列表", "Report · Queries · List"),
    ("/api/v1/report/queries/catalog", &["GET"], "报表 · 查询定义 · 目录", "Report · Queries · Catalog"),
    ("/api/v1/report/queries/preview", &["POST"], "报表 · 查询定义 · 预览", "Report · Queries · Preview"),
    ("/api/v1/report/queries/{id}", &["GET", "PUT"], "报表 · 查询定义 · 详情", "Report · Queries · Detail"),
    ("/api/v1/report/queries/{id}/publish", &["POST"], "报表 · 查询定义 · 发布", "Report · Queries · Publish"),
    ("/api/v1/report/queries/{id}/state", &["POST"], "报表 · 查询定义 · 状态变更", "Report · Queries · State change"),
    ("/api/v1/report/queries/{id}/versions", &["GET"], "报表 · 查询定义 · 版本列表", "Report · Queries · Versions"),
    ("/api/v1/report/runtime/exports", &["GET"], "报表 · 运行时 · exports", "Report · Runtime · Exports"),
    ("/api/v1/report/runtime/exports/{id}", &["GET"], "报表 · 运行时 · 详情", "Report · Runtime · Detail"),
    ("/api/v1/report/runtime/exports/{id}/cancel", &["POST"], "报表 · 运行时 · 取消", "Report · Runtime · Cancel"),
    ("/api/v1/report/runtime/exports/{id}/file", &["GET"], "报表 · 运行时 · 文件下载", "Report · Runtime · Download file"),
    ("/api/v1/report/runtime/exports/{id}/retry", &["POST"], "报表 · 运行时 · 重试", "Report · Runtime · Retry"),
    ("/api/v1/report/runtime/runs", &["POST"], "报表 · 运行时 · runs", "Report · Runtime · Runs"),
    ("/api/v1/report/runtime/runs/{id}", &["GET"], "报表 · 运行时 · 详情", "Report · Runtime · Detail"),
    ("/api/v1/report/runtime/runs/{id}/contract", &["GET"], "报表 · 运行时 · 结果契约", "Report · Runtime · Contract"),
    ("/api/v1/report/runtime/runs/{id}/drill", &["GET"], "报表 · 运行时 · 下钻", "Report · Runtime · Drill"),
    ("/api/v1/report/runtime/runs/{id}/exports", &["POST"], "报表 · 运行时 · exports", "Report · Runtime · Exports"),
    ("/api/v1/report/runtime/runs/{id}/layout", &["GET"], "报表 · 运行时 · 布局", "Report · Runtime · Layout"),
    ("/api/v1/report/runtime/runs/{id}/page", &["GET"], "报表 · 运行时 · 分页数据", "Report · Runtime · Page"),
    ("/api/v1/report/runtime/runs/{id}/pivot", &["GET"], "报表 · 运行时 · 透视", "Report · Runtime · Pivot"),
    ("/api/v1/report/runtime/templates", &["GET"], "报表 · 运行时 · templates", "Report · Runtime · Templates"),
    ("/api/v1/report/subscriptions", &["GET", "POST"], "报表 · 订阅 · 列表", "Report · Subscriptions · List"),
    ("/api/v1/report/subscriptions/capabilities", &["GET"], "报表 · 订阅 · capabilities", "Report · Subscriptions · Capabilities"),
    ("/api/v1/report/subscriptions/executions/{id}/cancel", &["POST"], "报表 · 订阅 · 取消", "Report · Subscriptions · Cancel"),
    ("/api/v1/report/subscriptions/executions/{id}/retry", &["POST"], "报表 · 订阅 · 重试", "Report · Subscriptions · Retry"),
    ("/api/v1/report/subscriptions/sources/{version}", &["GET"], "报表 · 订阅 · 详情", "Report · Subscriptions · Detail"),
    ("/api/v1/report/subscriptions/{id}", &["GET", "PUT"], "报表 · 订阅 · 详情", "Report · Subscriptions · Detail"),
    ("/api/v1/report/subscriptions/{id}/executions", &["GET"], "报表 · 订阅 · 执行记录", "Report · Subscriptions · Executions"),
    ("/api/v1/report/subscriptions/{id}/publish", &["POST"], "报表 · 订阅 · 发布", "Report · Subscriptions · Publish"),
    ("/api/v1/report/subscriptions/{id}/run", &["POST"], "报表 · 订阅 · 执行", "Report · Subscriptions · Run"),
    ("/api/v1/report/subscriptions/{id}/schedule", &["GET"], "报表 · 订阅 · 调度", "Report · Subscriptions · Schedule"),
    ("/api/v1/report/subscriptions/{id}/state", &["POST"], "报表 · 订阅 · 状态变更", "Report · Subscriptions · State change"),
    ("/api/v1/report/templates/import", &["POST"], "报表 · 模板 · 导入", "Report · Templates · Import"),
    ("/api/v1/report/templates/{id}/copy", &["POST"], "报表 · 模板 · 复制", "Report · Templates · Copy"),
    ("/api/v1/report/templates/{id}/package", &["GET"], "报表 · 模板 · 套餐", "Report · Templates · Packages"),
];

/// 系统管理 + 监控（/api/v1/system/*、/api/v1/monitor/*）
pub const SYSTEM_ROUTES: &[(&str, &[&str], &str, &str)] = &[
    ("/api/v1/monitor/cache", &["GET"], "系统监控 · 缓存 · 列表", "System monitor · Cache · List"),
    ("/api/v1/monitor/dead-letter/list", &["GET"], "系统监控 · 死信队列 · 列表", "System monitor · Dead letter queue · List"),
    ("/api/v1/monitor/dead-letter/redeliver/{id}", &["POST"], "系统监控 · 死信队列 · 新增/操作", "System monitor · Dead letter queue · Create / action"),
    ("/api/v1/monitor/dead-letter/{id}", &["DELETE", "GET"], "系统监控 · 死信队列 · 详情", "System monitor · Dead letter queue · Detail"),
    ("/api/v1/monitor/logininfor/clean", &["DELETE"], "系统监控 · 登录日志 · 清理", "System monitor · Login logs · Clean"),
    ("/api/v1/monitor/logininfor/export", &["POST"], "系统监控 · 登录日志 · 导出", "System monitor · Login logs · Export"),
    ("/api/v1/monitor/logininfor/list", &["GET"], "系统监控 · 登录日志 · 列表", "System monitor · Login logs · List"),
    ("/api/v1/monitor/logininfor/unlock/{userName}", &["GET"], "系统监控 · 登录日志 · 详情", "System monitor · Login logs · Detail"),
    ("/api/v1/monitor/logininfor/{infoIds}", &["DELETE"], "系统监控 · 登录日志 · 删除", "System monitor · Login logs · Delete"),
    ("/api/v1/monitor/online", &["GET"], "系统监控 · 在线用户 · 列表", "System monitor · Online users · List"),
    ("/api/v1/monitor/online/list", &["GET"], "系统监控 · 在线用户 · 列表", "System monitor · Online users · List"),
    ("/api/v1/monitor/online/myself/{tokenId}", &["DELETE"], "系统监控 · 在线用户 · 删除", "System monitor · Online users · Delete"),
    ("/api/v1/monitor/online/{tokenId}", &["DELETE"], "系统监控 · 在线用户 · 删除", "System monitor · Online users · Delete"),
    ("/api/v1/monitor/operlog/clean", &["DELETE"], "系统监控 · 操作日志 · 清理", "System monitor · Operation logs · Clean"),
    ("/api/v1/monitor/operlog/export", &["POST"], "系统监控 · 操作日志 · 导出", "System monitor · Operation logs · Export"),
    ("/api/v1/monitor/operlog/list", &["GET"], "系统监控 · 操作日志 · 列表", "System monitor · Operation logs · List"),
    ("/api/v1/monitor/operlog/{operIds}", &["DELETE"], "系统监控 · 操作日志 · 删除", "System monitor · Operation logs · Delete"),
    ("/api/v1/system/area", &["POST", "PUT"], "系统 · 行政区划 · 新增/操作", "System · Administrative areas · Create / action"),
    ("/api/v1/system/area/export", &["POST"], "系统 · 行政区划 · 导出", "System · Administrative areas · Export"),
    ("/api/v1/system/area/list", &["GET"], "系统 · 行政区划 · 列表", "System · Administrative areas · List"),
    ("/api/v1/system/area/list/exclude/{areaId}", &["GET"], "系统 · 行政区划 · 详情", "System · Administrative areas · Detail"),
    ("/api/v1/system/area/listChildren", &["GET"], "系统 · 行政区划 · 下级列表", "System · Administrative areas · Children"),
    ("/api/v1/system/area/nextLevel/{parentAreaId}", &["GET"], "系统 · 行政区划 · 详情", "System · Administrative areas · Detail"),
    ("/api/v1/system/area/provinces", &["GET"], "系统 · 行政区划 · 省份", "System · Administrative areas · Provinces"),
    ("/api/v1/system/area/subtreeIds/{areaId}", &["GET"], "系统 · 行政区划 · 详情", "System · Administrative areas · Detail"),
    ("/api/v1/system/area/{pkid}", &["DELETE", "GET"], "系统 · 行政区划 · 详情", "System · Administrative areas · Detail"),
    ("/api/v1/system/autocode/get/{ruleCode}", &["GET"], "系统 · 编码规则 · 详情", "System · Auto code rules · Detail"),
    ("/api/v1/system/autocode/get/{ruleCode}/{inputCharacter}", &["GET"], "系统 · 编码规则 · 详情", "System · Auto code rules · Detail"),
    ("/api/v1/system/autocode/part", &["POST", "PUT"], "系统 · 编码规则编码段 · 编码段", "System · Auto code parts · Code part"),
    ("/api/v1/system/autocode/part/list", &["GET"], "系统 · 编码规则编码段 · 列表", "System · Auto code parts · List"),
    ("/api/v1/system/autocode/part/{partId}", &["DELETE", "GET"], "系统 · 编码规则编码段 · 详情", "System · Auto code parts · Detail"),
    ("/api/v1/system/autocode/preview/{ruleCode}", &["GET"], "系统 · 编码规则 · 详情", "System · Auto code rules · Detail"),
    ("/api/v1/system/autocode/preview/{ruleCode}/{inputCharacter}", &["GET"], "系统 · 编码规则 · 详情", "System · Auto code rules · Detail"),
    ("/api/v1/system/autocode/rule", &["POST", "PUT"], "系统 · 编码规则定义 · 编码规则", "System · Auto code rules · Code rule"),
    ("/api/v1/system/autocode/rule/list", &["GET"], "系统 · 编码规则定义 · 列表", "System · Auto code rules · List"),
    ("/api/v1/system/autocode/rule/{ruleId}", &["DELETE", "GET"], "系统 · 编码规则定义 · 详情", "System · Auto code rules · Detail"),
    ("/api/v1/system/cache", &["GET"], "系统 · 缓存 · 列表", "System · Cache · List"),
    ("/api/v1/system/cache/clear", &["POST"], "系统 · 缓存 · 清空", "System · Cache · Clear"),
    ("/api/v1/system/client", &["POST", "PUT"], "系统 · 客户端管理 · 新增/操作", "System · Client management · Create / action"),
    ("/api/v1/system/client/changeStatus", &["PUT"], "系统 · 客户端管理 · 状态变更", "System · Client management · Change status"),
    ("/api/v1/system/client/export", &["POST"], "系统 · 客户端管理 · 导出", "System · Client management · Export"),
    ("/api/v1/system/client/list", &["GET"], "系统 · 客户端管理 · 列表", "System · Client management · List"),
    ("/api/v1/system/client/{id}", &["DELETE", "GET"], "系统 · 客户端管理 · 详情", "System · Client management · Detail"),
    ("/api/v1/system/config", &["POST", "PUT"], "系统 · 参数配置 · 新增/操作", "System · Config management · Create / action"),
    ("/api/v1/system/config/configKey/{configKey}", &["GET"], "系统 · 参数配置 · 详情", "System · Config management · Detail"),
    ("/api/v1/system/config/export", &["POST"], "系统 · 参数配置 · 导出", "System · Config management · Export"),
    ("/api/v1/system/config/list", &["GET"], "系统 · 参数配置 · 列表", "System · Config management · List"),
    ("/api/v1/system/config/refreshCache", &["DELETE"], "系统 · 参数配置 · 刷新缓存", "System · Config management · Refresh cache"),
    ("/api/v1/system/config/updateByKey", &["PUT"], "系统 · 参数配置 · 按键更新", "System · Config management · Update by key"),
    ("/api/v1/system/config/{configId}", &["DELETE", "GET"], "系统 · 参数配置 · 详情", "System · Config management · Detail"),
    ("/api/v1/system/configs", &["GET", "POST"], "系统 · 参数配置 · 列表", "System · Configs · List"),
    ("/api/v1/system/configs/{config_id}", &["DELETE", "PUT"], "系统 · 参数配置 · 删除", "System · Configs · Delete"),
    ("/api/v1/system/data-scopes", &["GET", "POST"], "系统 · 数据权限 · 列表", "System · Data scopes · List"),
    ("/api/v1/system/data-scopes/{scope_id}", &["DELETE", "PUT"], "系统 · 数据权限 · 删除", "System · Data scopes · Delete"),
    ("/api/v1/system/dept", &["POST", "PUT"], "系统 · 部门管理 · 新增/操作", "System · Department management · Create / action"),
    ("/api/v1/system/dept/list", &["GET"], "系统 · 部门管理 · 列表", "System · Department management · List"),
    ("/api/v1/system/dept/optionselect", &["GET"], "系统 · 部门管理 · 选项", "System · Department management · Options"),
    ("/api/v1/system/dept/parent-options", &["GET"], "系统 · 部门管理 · 列表", "System · Department management · List"),
    ("/api/v1/system/dept/{deptId}", &["DELETE", "GET"], "系统 · 部门管理 · 详情", "System · Department management · Detail"),
    ("/api/v1/system/dept/{deptId}/move-impact", &["GET"], "系统 · 部门管理 · 移动影响", "System · Department management · Move impact"),
    ("/api/v1/system/depts", &["GET", "POST"], "系统 · 部门 · 列表", "System · Departments · List"),
    ("/api/v1/system/depts/{id}", &["DELETE", "GET", "PUT"], "系统 · 部门 · 详情", "System · Departments · Detail"),
    ("/api/v1/system/dict/data", &["POST", "PUT"], "系统 · 字典数据 · 数据", "System · Dictionary data · Data"),
    ("/api/v1/system/dict/data/export", &["POST"], "系统 · 字典数据 · 导出", "System · Dictionary data · Export"),
    ("/api/v1/system/dict/data/list", &["GET"], "系统 · 字典数据 · 列表", "System · Dictionary data · List"),
    ("/api/v1/system/dict/data/type/{dictType}", &["GET"], "系统 · 字典数据 · 详情", "System · Dictionary data · Detail"),
    ("/api/v1/system/dict/data/{dictCode}", &["DELETE", "GET"], "系统 · 字典数据 · 详情", "System · Dictionary data · Detail"),
    ("/api/v1/system/dict/type", &["POST", "PUT"], "系统 · 字典类型 · 类型", "System · Dictionary types · Types"),
    ("/api/v1/system/dict/type/export", &["POST"], "系统 · 字典类型 · 导出", "System · Dictionary types · Export"),
    ("/api/v1/system/dict/type/list", &["GET"], "系统 · 字典类型 · 列表", "System · Dictionary types · List"),
    ("/api/v1/system/dict/type/optionselect", &["GET"], "系统 · 字典类型 · 选项", "System · Dictionary types · Options"),
    ("/api/v1/system/dict/type/refreshCache", &["DELETE"], "系统 · 字典类型 · 刷新缓存", "System · Dictionary types · Refresh cache"),
    ("/api/v1/system/dict/type/{dictId}", &["DELETE", "GET"], "系统 · 字典类型 · 详情", "System · Dictionary types · Detail"),
    ("/api/v1/system/dicts/data", &["GET", "POST"], "系统 · 字典 · 数据", "System · Dictionaries · Data"),
    ("/api/v1/system/dicts/data/{dict_code}", &["DELETE", "PUT"], "系统 · 字典 · 删除", "System · Dictionaries · Delete"),
    ("/api/v1/system/dicts/types", &["GET", "POST"], "系统 · 字典 · 列表", "System · Dictionaries · List"),
    ("/api/v1/system/dicts/types/{dict_id}", &["DELETE", "PUT"], "系统 · 字典 · 删除", "System · Dictionaries · Delete"),
    ("/api/v1/system/field-perms", &["GET", "POST"], "系统 · 字段权限 · 列表", "System · Field permissions · List"),
    ("/api/v1/system/field-perms/{perm_id}", &["DELETE", "PUT"], "系统 · 字段权限 · 删除", "System · Field permissions · Delete"),
    ("/api/v1/system/login-logs", &["GET"], "系统 · 登录日志 · 列表", "System · Login logs · List"),
    ("/api/v1/system/menu", &["POST", "PUT"], "系统 · 菜单管理 · 新增/操作", "System · Menu management · Create / action"),
    ("/api/v1/system/menu/cascade/{menuIds}", &["DELETE"], "系统 · 菜单管理 · 删除", "System · Menu management · Delete"),
    ("/api/v1/system/menu/getRouters", &["GET"], "系统 · 菜单管理 · 列表", "System · Menu management · List"),
    ("/api/v1/system/menu/list", &["GET"], "系统 · 菜单管理 · 列表", "System · Menu management · List"),
    ("/api/v1/system/menu/roleMenuTreeselect/{roleId}", &["GET"], "系统 · 菜单管理 · 详情", "System · Menu management · Detail"),
    ("/api/v1/system/menu/tenantPackageMenuTreeselect/{packageId}", &["GET"], "系统 · 菜单管理 · 详情", "System · Menu management · Detail"),
    ("/api/v1/system/menu/treeselect", &["GET"], "系统 · 菜单管理 · 树选择", "System · Menu management · Tree select"),
    ("/api/v1/system/menu/{menuId}", &["DELETE", "GET"], "系统 · 菜单管理 · 详情", "System · Menu management · Detail"),
    ("/api/v1/system/menus", &["GET", "POST"], "系统 · 菜单 · 列表", "System · Menus · List"),
    ("/api/v1/system/menus/{menu_id}", &["DELETE", "PUT"], "系统 · 菜单 · 删除", "System · Menus · Delete"),
    ("/api/v1/system/notice", &["POST", "PUT"], "系统 · 通知公告 · 新增/操作", "System · Notices · Create / action"),
    ("/api/v1/system/notice/list", &["GET"], "系统 · 通知公告 · 列表", "System · Notices · List"),
    ("/api/v1/system/notice/{noticeId}", &["DELETE", "GET"], "系统 · 通知公告 · 详情", "System · Notices · Detail"),
    ("/api/v1/system/notices", &["GET", "POST"], "系统 · 通知公告 · 列表", "System · Notices · List"),
    ("/api/v1/system/notices/{notice_id}", &["DELETE", "GET", "PUT"], "系统 · 通知公告 · 详情", "System · Notices · Detail"),
    ("/api/v1/system/online-users", &["GET"], "系统 · 在线用户 · 列表", "System · Online users · List"),
    ("/api/v1/system/online-users/{jti}", &["DELETE"], "系统 · 在线用户 · 删除", "System · Online users · Delete"),
    ("/api/v1/system/oper-logs", &["GET"], "系统 · 操作日志 · 列表", "System · Operation logs · List"),
    ("/api/v1/system/oper-logs/export", &["GET"], "系统 · 操作日志 · 导出", "System · Operation logs · Export"),
    ("/api/v1/system/oper-logs/{oper_id}", &["GET"], "系统 · 操作日志 · 详情", "System · Operation logs · Detail"),
    ("/api/v1/system/oss-files", &["GET", "POST"], "系统 · 文件存储 · 列表", "System · OSS files · List"),
    ("/api/v1/system/oss-files/download/{oss_id}", &["GET"], "系统 · 文件存储 · 详情", "System · OSS files · Detail"),
    ("/api/v1/system/oss-files/storage", &["GET"], "系统 · 文件存储 · 存储信息", "System · OSS files · Storage info"),
    ("/api/v1/system/oss-files/upload", &["POST"], "系统 · 文件存储 · 上传", "System · OSS files · Upload"),
    ("/api/v1/system/oss-files/{oss_id}", &["DELETE"], "系统 · 文件存储 · 删除", "System · OSS files · Delete"),
    ("/api/v1/system/post", &["POST", "PUT"], "系统 · 岗位管理 · 新增/操作", "System · Post management · Create / action"),
    ("/api/v1/system/post/deptTree", &["GET"], "系统 · 岗位管理 · 部门树", "System · Post management · Dept tree"),
    ("/api/v1/system/post/export", &["POST"], "系统 · 岗位管理 · 导出", "System · Post management · Export"),
    ("/api/v1/system/post/list", &["GET"], "系统 · 岗位管理 · 列表", "System · Post management · List"),
    ("/api/v1/system/post/optionselect", &["GET"], "系统 · 岗位管理 · 选项", "System · Post management · Options"),
    ("/api/v1/system/post/{postId}", &["DELETE", "GET"], "系统 · 岗位管理 · 详情", "System · Post management · Detail"),
    ("/api/v1/system/posts", &["GET", "POST"], "系统 · 岗位 · 列表", "System · Posts · List"),
    ("/api/v1/system/posts/{post_id}", &["DELETE", "PUT"], "系统 · 岗位 · 删除", "System · Posts · Delete"),
    ("/api/v1/system/profile/language", &["PUT"], "系统 · 个人中心 · 语言设置", "System · Profile · Language"),
    ("/api/v1/system/role", &["POST", "PUT"], "系统 · 角色管理 · 新增/操作", "System · Role management · Create / action"),
    ("/api/v1/system/role/authUser/allocatedList", &["GET"], "系统 · 角色用户授权 · 已分配列表", "System · Role user assignment · Allocated list"),
    ("/api/v1/system/role/authUser/cancel", &["PUT"], "系统 · 角色用户授权 · 取消", "System · Role user assignment · Cancel"),
    ("/api/v1/system/role/authUser/cancelAll", &["PUT"], "系统 · 角色用户授权 · 批量取消", "System · Role user assignment · Cancel all"),
    ("/api/v1/system/role/authUser/selectAll", &["PUT"], "系统 · 角色用户授权 · 批量选择", "System · Role user assignment · Select all"),
    ("/api/v1/system/role/authUser/unallocatedList", &["GET"], "系统 · 角色用户授权 · 未分配列表", "System · Role user assignment · Unallocated list"),
    ("/api/v1/system/role/changeStatus", &["PUT"], "系统 · 角色管理 · 状态变更", "System · Role management · Change status"),
    ("/api/v1/system/role/dataScope", &["PUT"], "系统 · 角色管理 · 数据权限", "System · Role management · Data scope"),
    ("/api/v1/system/role/deptTree/{roleId}", &["GET"], "系统 · 角色管理 · 详情", "System · Role management · Detail"),
    ("/api/v1/system/role/export", &["POST"], "系统 · 角色管理 · 导出", "System · Role management · Export"),
    ("/api/v1/system/role/list", &["GET"], "系统 · 角色管理 · 列表", "System · Role management · List"),
    ("/api/v1/system/role/menuTree", &["GET"], "系统 · 角色管理 · 菜单树", "System · Role management · Menu tree"),
    ("/api/v1/system/role/menuTree/{roleId}", &["GET"], "系统 · 角色管理 · 详情", "System · Role management · Detail"),
    ("/api/v1/system/role/optionselect", &["GET"], "系统 · 角色管理 · 选项", "System · Role management · Options"),
    ("/api/v1/system/role/{roleId}", &["DELETE", "GET"], "系统 · 角色管理 · 详情", "System · Role management · Detail"),
    ("/api/v1/system/roles", &["GET", "POST"], "系统 · 角色 · 列表", "System · Roles · List"),
    ("/api/v1/system/roles/{role_id}", &["DELETE", "PUT"], "系统 · 角色 · 删除", "System · Roles · Delete"),
    ("/api/v1/system/runtime/attestation", &["GET"], "系统 · 运行时证明 · 列表", "System · Runtime attestation · List"),
    ("/api/v1/system/security/posture", &["GET"], "系统 · 安全态势 · 安全态势", "System · Security posture · Security posture"),
    ("/api/v1/system/social/list", &["GET"], "系统 · 社会化登录 · 列表", "System · Social login · List"),
    ("/api/v1/system/tenant", &["POST", "PUT"], "系统 · 租户管理 · 新增/操作", "System · Tenant management · Create / action"),
    ("/api/v1/system/tenant/changeStatus", &["PUT"], "系统 · 租户管理 · 状态变更", "System · Tenant management · Change status"),
    ("/api/v1/system/tenant/dynamic/clear", &["GET"], "系统 · 租户管理 · 清空", "System · Tenant management · Clear"),
    ("/api/v1/system/tenant/dynamic/{tenantId}", &["GET"], "系统 · 租户管理 · 详情", "System · Tenant management · Detail"),
    ("/api/v1/system/tenant/export", &["POST"], "系统 · 租户管理 · 导出", "System · Tenant management · Export"),
    ("/api/v1/system/tenant/list", &["GET"], "系统 · 租户管理 · 列表", "System · Tenant management · List"),
    ("/api/v1/system/tenant/package", &["POST", "PUT"], "系统 · 租户套餐 · 套餐", "System · Tenant packages · Packages"),
    ("/api/v1/system/tenant/package/changeStatus", &["PUT"], "系统 · 租户套餐 · 状态变更", "System · Tenant packages · Change status"),
    ("/api/v1/system/tenant/package/export", &["POST"], "系统 · 租户套餐 · 导出", "System · Tenant packages · Export"),
    ("/api/v1/system/tenant/package/list", &["GET"], "系统 · 租户套餐 · 列表", "System · Tenant packages · List"),
    ("/api/v1/system/tenant/package/selectList", &["GET"], "系统 · 租户套餐 · 列表", "System · Tenant packages · List"),
    ("/api/v1/system/tenant/package/{packageId}", &["DELETE", "GET"], "系统 · 租户套餐 · 详情", "System · Tenant packages · Detail"),
    ("/api/v1/system/tenant/syncTenantConfig", &["GET"], "系统 · 租户管理 · 同步租户配置", "System · Tenant management · Sync tenant config"),
    ("/api/v1/system/tenant/syncTenantDict", &["GET"], "系统 · 租户管理 · 同步租户字典", "System · Tenant management · Sync tenant dict"),
    ("/api/v1/system/tenant/syncTenantPackage", &["GET"], "系统 · 租户管理 · 同步租户套餐", "System · Tenant management · Sync tenant package"),
    ("/api/v1/system/tenant/{id}", &["DELETE", "GET"], "系统 · 租户管理 · 详情", "System · Tenant management · Detail"),
    ("/api/v1/system/tenants", &["GET", "POST"], "系统 · 租户 · 列表", "System · Tenants · List"),
    ("/api/v1/system/tenants/{id}", &["DELETE", "GET", "PUT"], "系统 · 租户 · 详情", "System · Tenants · Detail"),
    ("/api/v1/system/user", &["GET", "POST", "PUT"], "系统 · 用户管理 · 列表", "System · User management · List"),
    ("/api/v1/system/user/assignablePosts", &["GET"], "系统 · 用户管理 · 可分配岗位", "System · User management · Assignable posts"),
    ("/api/v1/system/user/authRole", &["PUT"], "系统 · 用户管理 · 角色授权", "System · User management · Assign role"),
    ("/api/v1/system/user/authRole/{userId}", &["GET"], "系统 · 用户管理 · 详情", "System · User management · Detail"),
    ("/api/v1/system/user/changeStatus", &["PUT"], "系统 · 用户管理 · 状态变更", "System · User management · Change status"),
    ("/api/v1/system/user/creationRoles", &["GET"], "系统 · 用户管理 · 可创建角色", "System · User management · Creation roles"),
    ("/api/v1/system/user/deptTree", &["GET"], "系统 · 用户管理 · 部门树", "System · User management · Dept tree"),
    ("/api/v1/system/user/export", &["POST"], "系统 · 用户管理 · 导出", "System · User management · Export"),
    ("/api/v1/system/user/importData", &["POST"], "系统 · 用户管理 · 导入数据", "System · User management · Import data"),
    ("/api/v1/system/user/importTemplate", &["POST"], "系统 · 用户管理 · 导入模板", "System · User management · Import template"),
    ("/api/v1/system/user/list", &["GET"], "系统 · 用户管理 · 列表", "System · User management · List"),
    ("/api/v1/system/user/list/dept/{deptId}", &["GET"], "系统 · 用户管理 · 详情", "System · User management · Detail"),
    ("/api/v1/system/user/optionselect", &["GET"], "系统 · 用户管理 · 选项", "System · User management · Options"),
    ("/api/v1/system/user/profile", &["GET", "PUT"], "系统 · 用户管理 · 个人中心", "System · User management · Profile"),
    ("/api/v1/system/user/profile/avatar", &["POST"], "系统 · 用户管理 · 头像", "System · User management · Avatar"),
    ("/api/v1/system/user/profile/updatePwd", &["PUT"], "系统 · 用户管理 · 修改密码", "System · User management · Change password"),
    ("/api/v1/system/user/resetPwd", &["PUT"], "系统 · 用户管理 · 重置密码", "System · User management · Reset password"),
    ("/api/v1/system/user/transfer", &["PUT"], "系统 · 用户管理 · 调岗", "System · User management · Transfer"),
    ("/api/v1/system/user/{userIds}", &["DELETE"], "系统 · 用户管理 · 删除", "System · User management · Delete"),
    ("/api/v1/system/users", &["GET", "POST"], "系统 · 用户 · 列表", "System · Users · List"),
    ("/api/v1/system/users/{user_id}", &["DELETE", "PUT"], "系统 · 用户 · 删除", "System · Users · Delete"),
];

fn query_params() -> Value {
    json!([
        {"name": "page", "in": "query", "schema": {"type": "integer", "default": 1}},
        {"name": "pageSize", "in": "query", "schema": {"type": "integer", "default": 20}},
        {"name": "keyword", "in": "query", "schema": {"type": "string"}}
    ])
}

/// 生成报表 + 系统/监控域 OpenAPI 路径对象；en=true 输出英文摘要与响应描述。
pub fn report_sys_paths(en: bool) -> Value {
    let mut paths = Map::new();
    for (full_path, methods, zh, en_summary) in REPORT_ROUTES.iter().chain(SYSTEM_ROUTES.iter()) {
        let lower = full_path.to_ascii_lowercase();
        let is_export = lower.ends_with("/export")
            || lower.ends_with("/file")
            || lower.ends_with("/download")
            || lower.contains("/download/");
        let is_list = lower.ends_with("/list");
        let mut item = Map::new();
        for method in methods.iter() {
            let method_lower = method.to_ascii_lowercase();
            let summary = if en { *en_summary } else { *zh };
            let is_get = *method == "GET";
            let (code, desc) = if is_export {
                ("200", if en { "Exported file stream" } else { "导出文件流" })
            } else if is_get && is_list {
                ("200", if en { "Paginated result" } else { "分页结果" })
            } else if is_get && full_path.contains('{') {
                ("200", if en { "Detail" } else { "详情" })
            } else if is_get {
                ("200", if en { "List" } else { "列表" })
            } else {
                ("200", if en { "Operation result" } else { "操作结果" })
            };
            let mut params: Vec<Value> = Vec::new();
            if is_get && is_list {
                if let Some(list) = query_params().as_array() {
                    params.extend(list.iter().cloned());
                }
            }
            for part in full_path.split('{').skip(1) {
                if let Some(name) = part.split('}').next() {
                    params.push(json!({
                        "name": name,
                        "in": "path",
                        "required": true,
                        "schema": {"type": "string"}
                    }));
                }
            }
            let mut op = json!({
                "summary": summary,
                "description": summary,
                "responses": {code: {"description": desc}}
            });
            if !params.is_empty() {
                op["parameters"] = Value::Array(params);
            }
            if !is_export && (*method == "POST" || *method == "PUT" || *method == "PATCH") {
                op["requestBody"] = json!({
                    "required": false,
                    "content": {"application/json": {"schema": {"type": "object"}}}
                });
            }
            item.insert(method_lower, op);
        }
        paths.insert(full_path.to_string(), Value::Object(item));
    }
    Value::Object(paths)
}
