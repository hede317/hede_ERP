use std::collections::HashMap;

use axum::extract::Query;
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use serde_json::{json, Value};

use crate::locale;

const EN_DESCRIPTION: &str =
    "Rust + PostgreSQL migration API. Business endpoints under /api/v1/erp, legacy Vue-compatible endpoints under /erp, integration endpoints under /api/v1/integration.";

const EN_SUMMARIES: &[(&str, &str)] = &[
    ("健康检查", "Health check"),
    ("OpenAPI 文档", "OpenAPI document"),
    ("已登记模块", "Registered modules"),
    ("物料分页列表", "Material paginated list"),
    ("新增物料", "Create material"),
    ("修改物料", "Update material"),
    ("物料详情", "Material detail"),
    ("批量软删除物料（逗号分隔 ID）", "Batch soft-delete materials (comma-separated IDs)"),
    ("销售订单分页列表", "Sales order paginated list"),
    ("新增销售订单（草稿）", "Create sales order (draft)"),
    ("修改销售订单（仅草稿/驳回）", "Update sales order (draft/rejected only)"),
    ("销售订单详情（表头+行）", "Sales order detail (header + lines)"),
    ("确认销售订单", "Confirm sales order"),
    ("取消销售订单", "Cancel sales order"),
    ("关闭销售订单", "Close sales order"),
    ("Webhook 订阅列表", "Webhook subscription list"),
    ("创建 Webhook 订阅", "Create webhook subscription"),
    ("Webhook 投递记录", "Webhook delivery records"),
    ("遥测查询", "Telemetry query"),
    ("HTTP 写入遥测", "HTTP telemetry ingest"),
    ("MQTT 桥接配置", "MQTT bridge config"),
    ("知识库文档列表", "Knowledge document list"),
    ("新增知识库文档", "Create knowledge document"),
    ("知识库检索", "Knowledge search"),
    ("AI 对话（OpenAI 兼容接口 + 知识库上下文）", "AI chat (OpenAI-compatible API + knowledge context)"),
    ("MCP 工具列表", "MCP tool list"),
    ("注册 MCP 工具", "Register MCP tool"),
    ("MCP JSON-RPC 入口（initialize / tools/list / tools/call）", "MCP JSON-RPC endpoint (initialize / tools/list / tools/call)"),
    ("原 Vue 兼容：物料列表（rows/total）", "Legacy Vue compat: material list (rows/total)"),
    ("原 Vue 兼容：销售订单列表（rows/total）", "Legacy Vue compat: sales order list (rows/total)"),
    ("委外发料单创建", "Create subcontract issue note"),
    ("委外发料单列表", "Subcontract issue note list"),
    ("委外发料单过账", "Post subcontract issue note"),
    ("委外收货单创建", "Create subcontract receive note"),
    ("委外收货单列表", "Subcontract receive note list"),
    ("拒收处置视图", "Rejection disposition view"),
    ("登记拒收处置", "Record rejection disposition"),
    ("认证到货通知创建", "Create certified arrival notice"),
    ("认证收货草稿创建", "Create certified receive draft"),
    ("认证收货过账", "Execute certified receipt posting"),
    ("认证收货恢复视图", "Certified receipt recovery view"),
    ("委外订单列表", "Subcontract order list"),
    ("委外订单新增/编辑", "Create or update subcontract order"),
    ("委外订单导出", "Export subcontract orders"),
    ("委外订单下达", "Release subcontract order"),
    ("委外订单 BOM 快照", "Generate subcontract BOM snapshot"),
    ("委外订单报价列表", "List subcontract quotes"),
    ("委外订单选定报价", "Select subcontract quote"),
    ("生产报工列表", "Work report list"),
    ("生产报工新增/编辑/审核", "Create, edit or approve work report"),
    ("生产报工导出", "Export work reports"),
    ("工单资源分配列表", "Work order resource list"),
    ("工单资源分配新增/编辑", "Create or edit work order resource"),
    ("工单资源批量替换", "Replace work order resources"),
    ("产能日历列表", "Capacity calendar list"),
    ("产能日历新增/编辑", "Create or edit capacity calendar"),
    ("产能日历按排班生成", "Generate capacity calendar from schedule"),
    ("返工订单列表", "Rework order list"),
    ("返工订单新增/编辑", "Create or edit rework order"),
    ("返工订单开工", "Start rework order"),
    ("返工订单出库", "Issue stock for rework order"),
    ("返工订单入库", "Receive stock for rework order"),
];


/// B-8/B-9/P-1 新增端点的 OpenAPI 摘要（独立构造避免单个 json! 字面量展开层级过深）。
fn extended_paths() -> Value {
    json!({
        "/api/v1/erp/wm/sc-issue": {"post": {"summary": "委外发料单创建", "responses": {"200": {"description": "发料单ID"}}}},
        "/api/v1/erp/wm/sc-issue/list/{subcontractId}": {"get": {"summary": "委外发料单列表", "responses": {"200": {"description": "列表"}}}},
        "/api/v1/erp/wm/sc-issue/post/{issueId}": {"put": {"summary": "委外发料单过账", "responses": {"200": {"description": "过账结果"}}}},
        "/api/v1/erp/wm/sc-receive": {"post": {"summary": "委外收货单创建", "responses": {"200": {"description": "收货单ID"}}}},
        "/api/v1/erp/wm/sc-receive/list/{subcontractId}": {"get": {"summary": "委外收货单列表", "responses": {"200": {"description": "列表"}}}},
        "/api/v1/erp/wm/sc-receive/{receiveId}/dispositions": {
            "get": {"summary": "拒收处置视图", "responses": {"200": {"description": "处置视图"}}},
            "post": {"summary": "登记拒收处置", "responses": {"200": {"description": "处置结果"}}}
        },
        "/erp/wm/arrivalnotice/certified": {"post": {"summary": "认证到货通知创建", "responses": {"200": {"description": "通知结果"}}}},
        "/erp/wm/receive/certified/draft": {"post": {"summary": "认证收货草稿创建", "responses": {"200": {"description": "收货结果"}}}},
        "/erp/wm/receive/certified/execute/{receiveId}": {"post": {"summary": "认证收货过账", "responses": {"200": {"description": "过账结果"}}}},
        "/erp/wm/receive/certified/recovery/{receiveId}": {"get": {"summary": "认证收货恢复视图", "responses": {"200": {"description": "恢复视图"}}}},
        "/erp/prd/subcontract": {
            "post": {"summary": "委外订单新增/编辑", "responses": {"200": {"description": "订单详情"}}},
            "put": {"summary": "委外订单新增/编辑", "responses": {"200": {"description": "操作结果"}}}
        },
        "/erp/prd/subcontract/list": {"get": {"summary": "委外订单列表", "responses": {"200": {"description": "RuoYi 风格分页"}}}},
        "/erp/prd/subcontract/export": {"post": {"summary": "委外订单导出", "responses": {"200": {"description": "XLSX 文件流"}}}},
        "/erp/prd/subcontract/release/{id}": {"put": {"summary": "委外订单下达", "responses": {"200": {"description": "操作结果"}}}},
        "/erp/prd/subcontract/generate-snapshot/{id}": {"put": {"summary": "委外订单 BOM 快照", "responses": {"200": {"description": "快照行数"}}}},
        "/erp/prd/subcontract/quotes/{id}": {"get": {"summary": "委外订单报价列表", "responses": {"200": {"description": "报价列表"}}}},
        "/erp/prd/subcontract/quote/select/{id}": {"put": {"summary": "委外订单选定报价", "responses": {"200": {"description": "操作结果"}}}},
        "/erp/prd/report/list": {"get": {"summary": "生产报工列表", "responses": {"200": {"description": "RuoYi 风格分页"}}}},
        "/erp/prd/report": {
            "post": {"summary": "生产报工新增/编辑/审核", "responses": {"200": {"description": "操作结果"}}},
            "put": {"summary": "生产报工新增/编辑/审核", "responses": {"200": {"description": "操作结果"}}}
        },
        "/erp/prd/report/{id}": {
            "get": {"summary": "生产报工详情", "responses": {"200": {"description": "详情"}}},
            "delete": {"summary": "生产报工删除", "responses": {"200": {"description": "删除数量"}}}
        },
        "/erp/prd/report/export": {"post": {"summary": "生产报工导出", "responses": {"200": {"description": "XLSX 文件流"}}}},
        "/erp/prd/workOrderResource/list": {"get": {"summary": "工单资源分配列表", "responses": {"200": {"description": "RuoYi 风格分页"}}}},
        "/erp/prd/workOrderResource": {
            "post": {"summary": "工单资源分配新增/编辑", "responses": {"200": {"description": "资源ID"}}},
            "put": {"summary": "工单资源分配新增/编辑", "responses": {"200": {"description": "操作结果"}}}
        },
        "/erp/prd/workOrderResource/batch/{woId}": {"post": {"summary": "工单资源批量替换", "responses": {"200": {"description": "操作结果"}}}},
        "/erp/prd/capacityCalendar/list": {"get": {"summary": "产能日历列表", "responses": {"200": {"description": "RuoYi 风格分页"}}}},
        "/erp/prd/capacityCalendar": {
            "post": {"summary": "产能日历新增/编辑", "responses": {"200": {"description": "操作结果"}}},
            "put": {"summary": "产能日历新增/编辑", "responses": {"200": {"description": "操作结果"}}}
        },
        "/erp/prd/capacityCalendar/generate": {"post": {"summary": "产能日历按排班生成", "responses": {"200": {"description": "生成数量"}}}},
        "/erp/prd/capacityCalendar/available": {"get": {"summary": "可用产能日历", "responses": {"200": {"description": "列表"}}}},
        "/erp/prd/rework/list": {"get": {"summary": "返工订单列表", "responses": {"200": {"description": "RuoYi 风格分页"}}}},
        "/erp/prd/rework": {
            "post": {"summary": "返工订单新增/编辑", "responses": {"200": {"description": "返工单详情"}}},
            "put": {"summary": "返工订单新增/编辑", "responses": {"200": {"description": "操作结果"}}}
        },
        "/erp/prd/rework/start/{id}": {"put": {"summary": "返工订单开工", "responses": {"200": {"description": "操作结果"}}}},
        "/erp/prd/rework/issue/{id}": {"put": {"summary": "返工订单出库", "responses": {"200": {"description": "操作结果"}}}},
        "/erp/prd/rework/receive/{id}": {"put": {"summary": "返工订单入库", "responses": {"200": {"description": "操作结果"}}}}
    })
}

pub async fn openapi(headers: HeaderMap, Query(params): Query<HashMap<String, String>>) -> Json<Value> {
    let loc = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let mut doc = json!({
        "openapi": "3.0.3",
        "info": {
            "title": "hede_ERP Rust API",
            "version": "0.1.0",
            "description": "Rust + PostgreSQL 迁移版接口。业务接口在 /api/v1/erp，原 Vue 兼容接口在 /erp，对接层在 /api/v1/integration。"
        },
        "servers": [{"url": "/"}],
        "components": {
            "securitySchemes": {
                "ApiKeyAuth": {"type": "apiKey", "in": "header", "name": "x-api-key"}
            },
            "schemas": {
                "ApiEnvelope": {
                    "type": "object",
                    "properties": {
                        "ok": {"type": "boolean"},
                        "data": {},
                        "error": {"type": "string", "nullable": true}
                    }
                },
                "PageData": {
                    "type": "object",
                    "properties": {
                        "items": {"type": "array", "items": {}},
                        "total": {"type": "integer"},
                        "page": {"type": "integer"},
                        "page_size": {"type": "integer"}
                    }
                }
            }
        },
        "paths": {
            "/health": {"get": {"summary": "健康检查", "responses": {"200": {"description": "ok"}}}},
            "/openapi.json": {"get": {"summary": "OpenAPI 文档", "responses": {"200": {"description": "ok"}}}},
            "/api/v1/modules": {"get": {"summary": "已登记模块", "responses": {"200": {"description": "ok"}}}},
            "/api/v1/erp/bd/material/list": {
                "get": {
                    "summary": "物料分页列表", "description": "物料分页列表",
                    "parameters": [
                        {"name": "keyword", "in": "query", "schema": {"type": "string"}},
                        {"name": "status", "in": "query", "schema": {"type": "integer"}},
                        {"name": "page", "in": "query", "schema": {"type": "integer", "default": 1}},
                        {"name": "pageSize", "in": "query", "schema": {"type": "integer", "default": 20}}
                    ],
                    "responses": {"200": {"description": "分页结果"}}
                }
            },
            "/api/v1/erp/bd/material": {
                "post": {"summary": "新增物料", "responses": {"201": {"description": "已创建"}}},
                "put": {"summary": "修改物料", "responses": {"200": {"description": "已更新"}}}
            },
            "/api/v1/erp/bd/material/{materialId}": {
                "get": {"summary": "物料详情", "responses": {"200": {"description": "详情"}}},
                "delete": {"summary": "批量软删除物料（逗号分隔 ID）", "responses": {"200": {"description": "删除数量"}}}
            },
            "/api/v1/erp/so/orderheader/list": {
                "get": {
                    "summary": "销售订单分页列表", "description": "销售订单分页列表",
                    "parameters": [
                        {"name": "keyword", "in": "query", "schema": {"type": "string"}},
                        {"name": "status", "in": "query", "schema": {"type": "string"}},
                        {"name": "page", "in": "query", "schema": {"type": "integer"}},
                        {"name": "pageSize", "in": "query", "schema": {"type": "integer"}}
                    ],
                    "responses": {"200": {"description": "分页结果"}}
                }
            },
            "/api/v1/erp/so/orderheader": {
                "post": {"summary": "新增销售订单（草稿）", "description": "新增销售订单（草稿）", "requestBody": {"required": false, "content": {"application/json": {"schema": {"type": "object"}}}}, "responses": {"201": {"description": "已创建"}}},
                "put": {"summary": "修改销售订单（仅草稿/驳回）", "description": "修改销售订单（仅草稿/驳回）", "requestBody": {"required": false, "content": {"application/json": {"schema": {"type": "object"}}}}, "responses": {"200": {"description": "已更新"}}}
            },
            "/api/v1/erp/so/orderheader/{soId}": {
                "get": {"summary": "销售订单详情（表头+行）", "description": "销售订单详情（表头+行）", "parameters": [{"name": "soId", "in": "path", "required": true, "schema": {"type": "integer", "format": "int64"}}], "responses": {"200": {"description": "详情"}}}
            },
            "/api/v1/erp/so/orderheader/confirm/{soId}": {"put": {"summary": "确认销售订单", "description": "确认销售订单", "parameters": [{"name": "soId", "in": "path", "required": true, "schema": {"type": "integer", "format": "int64"}}], "requestBody": {"required": false, "content": {"application/json": {"schema": {"type": "object"}}}}, "responses": {"200": {"description": "已确认"}}}},
            "/api/v1/erp/so/orderheader/cancel/{soId}": {"put": {"summary": "取消销售订单", "description": "取消销售订单", "parameters": [{"name": "soId", "in": "path", "required": true, "schema": {"type": "integer", "format": "int64"}}], "requestBody": {"required": false, "content": {"application/json": {"schema": {"type": "object"}}}}, "responses": {"200": {"description": "已取消"}}}},
            "/api/v1/erp/so/orderheader/close/{soId}": {"put": {"summary": "关闭销售订单", "description": "关闭销售订单", "parameters": [{"name": "soId", "in": "path", "required": true, "schema": {"type": "integer", "format": "int64"}}], "requestBody": {"required": false, "content": {"application/json": {"schema": {"type": "object"}}}}, "responses": {"200": {"description": "已关闭"}}}},
            "/api/v1/integration/webhooks": {
                "get": {"summary": "Webhook 订阅列表", "responses": {"200": {"description": "列表"}}},
                "post": {"summary": "创建 Webhook 订阅", "responses": {"201": {"description": "已创建"}}}
            },
            "/api/v1/integration/webhooks/deliveries": {"get": {"summary": "Webhook 投递记录", "responses": {"200": {"description": "列表"}}}},
            "/api/v1/integration/iot/telemetry": {
                "get": {"summary": "遥测查询", "responses": {"200": {"description": "列表"}}},
                "post": {"summary": "HTTP 写入遥测", "responses": {"201": {"description": "已写入"}}}
            },
            "/api/v1/integration/iot/bridge": {"get": {"summary": "MQTT 桥接配置", "responses": {"200": {"description": "配置"}}}},
            "/api/v1/integration/ai/knowledge/documents": {
                "get": {"summary": "知识库文档列表", "responses": {"200": {"description": "列表"}}},
                "post": {"summary": "新增知识库文档", "responses": {"201": {"description": "已创建"}}}
            },
            "/api/v1/integration/ai/knowledge/search": {"get": {"summary": "知识库检索", "responses": {"200": {"description": "命中文档"}}}},
            "/api/v1/integration/ai/chat": {"post": {"summary": "AI 对话（OpenAI 兼容接口 + 知识库上下文）", "responses": {"200": {"description": "回答"}, "503": {"description": "LLM 未配置"}}}},
            "/api/v1/integration/mcp/tools": {
                "get": {"summary": "MCP 工具列表", "responses": {"200": {"description": "列表"}}},
                "post": {"summary": "注册 MCP 工具", "responses": {"201": {"description": "已创建"}}}
            },
            "/api/v1/integration/mcp/rpc": {"post": {"summary": "MCP JSON-RPC 入口（initialize / tools/list / tools/call）", "responses": {"200": {"description": "JSON-RPC 响应"}}}},
            "/erp/bd/material/list": {"get": {"summary": "原 Vue 兼容：物料列表（rows/total）", "responses": {"200": {"description": "RuoYi 风格响应"}}}},
            "/erp/so/orderheader/list": {"get": {"summary": "原 Vue 兼容：销售订单列表（rows/total）", "description": "原 Vue 兼容：销售订单列表（rows/total）", "responses": {"200": {"description": "RuoYi 风格响应"}}}}
        }
    });
    if let Some(paths) = doc.get_mut("paths").and_then(Value::as_object_mut) {
        for source in [extended_paths(), crate::openapi_sales::sales_paths()] {
            if let Some(extra) = source.as_object() {
                for (path, item) in extra {
                    paths.insert(path.clone(), item.clone());
                }
            }
        }
    }
    if matches!(loc, Locale::En) {
        if let Some(info) = doc.get_mut("info").and_then(Value::as_object_mut) {
            info.insert("description".to_string(), json!(EN_DESCRIPTION));
        }
        if let Some(paths) = doc.get_mut("paths").and_then(Value::as_object_mut) {
            for (_, item) in paths.iter_mut() {
                let Some(ops) = item.as_object_mut() else { continue; };
                for (_, op) in ops.iter_mut() {
                    if let Some(summary) = op.get("summary").and_then(Value::as_str).map(str::to_string) {
                        if let Some((_, english)) = EN_SUMMARIES
                            .iter()
                            .chain(crate::openapi_sales::SALES_EN_SUMMARIES.iter())
                            .find(|(zh, _)| *zh == summary)
                        {
                            op["summary"] = json!(english);
                            if op.get("description").and_then(Value::as_str) == Some(summary.as_str()) {
                                op["description"] = json!(english);
                            }
                        }
                    }
                    if let Some(responses) = op.get_mut("responses").and_then(Value::as_object_mut) {
                        for (_, response) in responses.iter_mut() {
                            if let Some(desc) = response.get("description").and_then(Value::as_str) {
                                let english = match desc {
                                    "分页结果" => "Paginated result",
                                    "已创建" => "Created",
                                    "已更新" => "Updated",
                                    "详情" => "Detail",
                                    "删除数量" => "Deleted count",
                                    "列表" => "List",
                                    "配置" => "Config",
                                    "已写入" => "Ingested",
                                    "命中" => "Matched",
                                    "回答" => "Answer",
                                    "JSON-RPC 响应" => "JSON-RPC response",
                                    "RuoYi 风格响应" => "RuoYi-style response",
                                    "已确认" => "Confirmed",
                                    "已取消" => "Cancelled",
                                    "已关闭" => "Closed",
                                    other => crate::openapi_sales::SALES_EN_RESPONSES
                                        .iter()
                                        .find(|(zh, _)| *zh == other)
                                        .map(|(_, en)| *en)
                                        .unwrap_or(other),
                                };
                                response["description"] = json!(english);
                            }
                        }
                    }
                }
            }
        }
    }
    Json(doc)
}
