use axum::Json;
use serde_json::{json, Value};

pub async fn openapi() -> Json<Value> {
    Json(json!({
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
                    "summary": "物料分页列表",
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
                    "summary": "销售订单分页列表",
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
                "post": {"summary": "新增销售订单（草稿）", "responses": {"201": {"description": "已创建"}}},
                "put": {"summary": "修改销售订单（仅草稿/驳回）", "responses": {"200": {"description": "已更新"}}}
            },
            "/api/v1/erp/so/orderheader/{soId}": {
                "get": {"summary": "销售订单详情（表头+行）", "responses": {"200": {"description": "详情"}}}
            },
            "/api/v1/erp/so/orderheader/confirm/{soId}": {"put": {"summary": "确认销售订单", "responses": {"200": {"description": "已确认"}}}},
            "/api/v1/erp/so/orderheader/cancel/{soId}": {"put": {"summary": "取消销售订单", "responses": {"200": {"description": "已取消"}}}},
            "/api/v1/erp/so/orderheader/close/{soId}": {"put": {"summary": "关闭销售订单", "responses": {"200": {"description": "已关闭"}}}},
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
            "/erp/so/orderheader/list": {"get": {"summary": "原 Vue 兼容：销售订单列表（rows/total）", "responses": {"200": {"description": "RuoYi 风格响应"}}}}
        }
    }))
}
