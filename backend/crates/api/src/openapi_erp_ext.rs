//! 工作流/事件/IoT/AI/IM/支付/基础数据/集成/PDA 域 OpenAPI 路径登记（Day 124 / phase125）。
//! 从 `erp/mod.rs` 与 `routes.rs` 实际挂载路由提取，随 `/openapi.json` 输出。

use serde_json::{json, Map, Value};

pub const ERP_EXT_ROUTES: &[(&str, &[&str], &str, &str)] = &[
    ("/api/v1/erp/common/options", &["GET"], "公共接口 · 查询", "Common · Query"),
    ("/api/v1/erp/wf/flows", &["GET", "POST"], "工作流 · 查询", "Workflow · Query"),
    ("/api/v1/erp/wf/flows/{id}", &["PUT", "DELETE"], "工作流 · 修改/操作", "Workflow · Update / action"),
    ("/api/v1/erp/wf/tasks", &["GET", "POST"], "工作流 · 查询", "Workflow · Query"),
    ("/api/v1/erp/wf/tasks/{id}", &["DELETE"], "工作流 · 删除", "Workflow · Delete"),
    ("/api/v1/erp/wf/tasks/{id}/actions/{action}", &["POST"], "工作流 · 动作", "Workflow · Action"),
    ("/api/v1/erp/iot/devices", &["GET", "POST"], "IoT 物联网 · 查询", "IoT · Query"),
    ("/api/v1/erp/iot/devices/{id}", &["GET", "PUT", "DELETE"], "IoT 物联网 · 详情", "IoT · Detail"),
    ("/api/v1/erp/iot/devices/{id}/actions/{action}", &["POST"], "IoT 物联网 · 动作", "IoT · Action"),
    ("/api/v1/erp/ai/knowledge-docs", &["GET", "POST"], "AI 智能 · 查询", "AI · Query"),
    ("/api/v1/erp/ai/knowledge-docs/{id}", &["GET", "PUT", "DELETE"], "AI 智能 · 详情", "AI · Detail"),
    ("/api/v1/erp/ai/knowledge-docs/{id}/actions/{action}", &["POST"], "AI 智能 · 动作", "AI · Action"),
    ("/api/v1/erp/im/messages", &["GET", "POST"], "即时通讯 · 查询", "IM · Query"),
    ("/api/v1/erp/im/messages/{id}", &["GET", "PUT", "DELETE"], "即时通讯 · 详情", "IM · Detail"),
    ("/api/v1/erp/im/messages/{id}/actions/{action}", &["POST"], "即时通讯 · 动作", "IM · Action"),
    ("/api/v1/erp/pay/orders", &["GET", "POST"], "支付 · 查询", "Payment · Query"),
    ("/api/v1/erp/pay/orders/summary", &["GET"], "支付 · 查询", "Payment · Query"),
    ("/api/v1/erp/pay/orders/{id}", &["GET", "PUT", "DELETE"], "支付 · 详情", "Payment · Detail"),
    ("/api/v1/erp/pay/orders/{id}/actions/{action}", &["POST"], "支付 · 动作", "Payment · Action"),
    ("/api/v1/erp/wf/bpmn/definitions", &["GET", "POST"], "工作流 · 查询", "Workflow · Query"),
    ("/api/v1/erp/wf/bpmn/definitions/{id}/actions/{action}", &["POST"], "工作流 · 动作", "Workflow · Action"),
    ("/api/v1/erp/wf/bpmn/instances", &["GET", "POST"], "工作流 · 查询", "Workflow · Query"),
    ("/api/v1/erp/wf/bpmn/instances/{id}", &["GET"], "工作流 · 详情", "Workflow · Detail"),
    ("/api/v1/erp/wf/bpmn/instances/{id}/terminate", &["POST"], "工作流 · 新增/操作", "Workflow · Create / action"),
    ("/api/v1/erp/wf/bpmn/tasks", &["GET"], "工作流 · 查询", "Workflow · Query"),
    ("/api/v1/erp/wf/bpmn/tasks/{id}/actions/complete", &["POST"], "工作流 · 动作", "Workflow · Action"),
    ("/api/v1/erp/wf/bpmn/timers", &["GET"], "工作流 · 查询", "Workflow · Query"),
    ("/api/v1/erp/wf/bpmn/timers/run", &["POST"], "工作流 · 新增/操作", "Workflow · Create / action"),
    ("/api/v1/erp/iot/product-models", &["GET", "POST"], "IoT 物联网 · 查询", "IoT · Query"),
    ("/api/v1/erp/iot/product-models/{id}", &["GET", "PUT", "DELETE"], "IoT 物联网 · 详情", "IoT · Detail"),
    ("/api/v1/erp/iot/product-models/{id}/actions/{action}", &["POST"], "IoT 物联网 · 动作", "IoT · Action"),
    ("/api/v1/erp/iot/alert-rules", &["GET", "POST"], "IoT 物联网 · 查询", "IoT · Query"),
    ("/api/v1/erp/iot/alert-rules/{id}", &["GET", "PUT", "DELETE"], "IoT 物联网 · 详情", "IoT · Detail"),
    ("/api/v1/erp/iot/alert-rules/{id}/actions/{action}", &["POST"], "IoT 物联网 · 动作", "IoT · Action"),
    ("/api/v1/erp/iot/alert-rules/{id}/evaluate", &["POST"], "IoT 物联网 · 新增/操作", "IoT · Create / action"),
    ("/api/v1/erp/iot/alert-records", &["GET"], "IoT 物联网 · 查询", "IoT · Query"),
    ("/api/v1/erp/iot/telemetry/ingest", &["POST"], "IoT 物联网 · 新增/操作", "IoT · Create / action"),
    ("/api/v1/erp/iot/firmwares", &["GET", "POST"], "IoT 物联网 · 查询", "IoT · Query"),
    ("/api/v1/erp/iot/firmwares/{id}", &["GET", "PUT", "DELETE"], "IoT 物联网 · 详情", "IoT · Detail"),
    ("/api/v1/erp/iot/firmwares/{id}/actions/{action}", &["POST"], "IoT 物联网 · 动作", "IoT · Action"),
    ("/api/v1/erp/iot/video-channels", &["GET", "POST"], "IoT 物联网 · 查询", "IoT · Query"),
    ("/api/v1/erp/iot/video-channels/{id}", &["GET", "PUT", "DELETE"], "IoT 物联网 · 详情", "IoT · Detail"),
    ("/api/v1/erp/ai/knowledge-docs/{id}/chunks", &["GET", "POST"], "AI 智能 · 查询", "AI · Query"),
    ("/api/v1/erp/ai/vector-search", &["GET"], "AI 智能 · 查询", "AI · Query"),
    ("/api/v1/erp/ai/agents", &["GET", "POST"], "AI 智能 · 查询", "AI · Query"),
    ("/api/v1/erp/ai/agents/{id}", &["GET", "PUT", "DELETE"], "AI 智能 · 详情", "AI · Detail"),
    ("/api/v1/erp/ai/agents/{id}/run", &["POST"], "AI 智能 · 新增/操作", "AI · Create / action"),
    ("/api/v1/erp/im/chat/groups", &["GET", "POST"], "即时通讯 · 查询", "IM · Query"),
    ("/api/v1/erp/im/chat/groups/{id}/messages", &["GET", "POST"], "即时通讯 · 查询", "IM · Query"),
    ("/api/v1/erp/im/chat/poll", &["GET"], "即时通讯 · 查询", "IM · Query"),
    ("/api/v1/erp/im/chat/unread", &["GET"], "即时通讯 · 查询", "IM · Query"),
    ("/api/v1/erp/im/chat/stream", &["GET"], "即时通讯 · 查询", "IM · Query"),
    ("/api/v1/erp/pay/channels", &["GET"], "支付 · 查询", "Payment · Query"),
    ("/api/v1/erp/pay/reconcile", &["GET"], "支付 · 查询", "Payment · Query"),
    ("/api/v1/erp/pay/refunds", &["GET"], "支付 · 查询", "Payment · Query"),
    ("/api/v1/erp/pay/orders/{id}/gateway", &["POST"], "支付 · 新增/操作", "Payment · Create / action"),
    ("/api/v1/erp/pay/gateway/callback", &["POST"], "支付 · 新增/操作", "Payment · Create / action"),
    ("/api/v1/erp/pay/orders/{id}/refunds", &["POST"], "支付 · 新增/操作", "Payment · Create / action"),
    ("/api/v1/erp/base/campus", &["GET", "POST"], "基础数据 · 查询", "Base data · Query"),
    ("/api/v1/erp/base/campus/{id}", &["DELETE"], "基础数据 · 删除", "Base data · Delete"),
    ("/api/v1/erp/base/stations", &["GET", "POST"], "基础数据 · 查询", "Base data · Query"),
    ("/api/v1/erp/base/stations/{id}", &["DELETE"], "基础数据 · 删除", "Base data · Delete"),
    ("/api/v1/erp/events/handlers", &["GET", "POST"], "事件 · 查询", "Events · Query"),
    ("/api/v1/erp/events/handlers/{id}", &["DELETE"], "事件 · 删除", "Events · Delete"),
    ("/api/v1/erp/events/subscriptions", &["GET", "POST"], "事件 · 查询", "Events · Query"),
    ("/api/v1/erp/events/subscriptions/{id}/toggle", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/subscriptions/{id}", &["DELETE"], "事件 · 删除", "Events · Delete"),
    ("/api/v1/erp/events/deliveries", &["GET"], "事件 · 查询", "Events · Query"),
    ("/api/v1/erp/events/deliveries/stats", &["GET"], "事件 · 查询", "Events · Query"),
    ("/api/v1/erp/events/deliveries/retry-failed", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/deliveries/{id}/replay", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/publish", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/consume", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/dead", &["GET"], "事件 · 查询", "Events · Query"),
    ("/api/v1/erp/events/{id}/ack", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/{id}/retry", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/{id}/replay", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/{id}/compensate", &["POST"], "事件 · 新增/操作", "Events · Create / action"),
    ("/api/v1/erp/events/stats", &["GET"], "事件 · 查询", "Events · Query"),
    ("/api/v1/app/pda/trace", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/trace/manufacturing-sn", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/eq/todo", &["GET"], "PDA 移动端 · 列表", "PDA mobile · List"),
    ("/api/v1/app/pda/mes/eq/{equipmentId}/inspection", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/eq/{equipmentId}/inspection/submit", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/eq/maint/todo", &["GET"], "PDA 移动端 · 列表", "PDA mobile · List"),
    ("/api/v1/app/pda/mes/eq/maint/{planId}", &["GET"], "PDA 移动端 · 详情", "PDA mobile · Detail"),
    ("/api/v1/app/pda/mes/eq/maint/{planId}/execute", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/qc/ipqc/todo", &["GET"], "PDA 移动端 · 列表", "PDA mobile · List"),
    ("/api/v1/app/pda/mes/qc/ipqc/{ipqcId}", &["GET"], "PDA 移动端 · 详情", "PDA mobile · Detail"),
    ("/api/v1/app/pda/mes/qc/ipqc/{ipqcId}/inspect", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/qc/ipqc/{ipqcId}/evidence", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/qc/ipqc/{ipqcId}/evidence/receipts/{commandId}", &["GET"], "PDA 移动端 · 详情", "PDA mobile · Detail"),
    ("/api/v1/app/pda/mes/qc/ipqc/{ipqcId}/inspect/receipts/{commandId}", &["GET"], "PDA 移动端 · 详情", "PDA mobile · Detail"),
    ("/api/v1/app/pda/mes/qc/iqc/todo", &["GET"], "PDA 移动端 · 列表", "PDA mobile · List"),
    ("/api/v1/app/pda/mes/qc/iqc/{iqcId}", &["GET"], "PDA 移动端 · 详情", "PDA mobile · Detail"),
    ("/api/v1/app/pda/mes/qc/iqc/{iqcId}/inspect", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/qc/oqc/todo", &["GET"], "PDA 移动端 · 列表", "PDA mobile · List"),
    ("/api/v1/app/pda/mes/qc/oqc/{oqcId}", &["GET"], "PDA 移动端 · 详情", "PDA mobile · Detail"),
    ("/api/v1/app/pda/mes/qc/oqc/{oqcId}/inspect", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/qc/aql/plan", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/report/todo", &["GET"], "PDA 移动端 · 列表", "PDA mobile · List"),
    ("/api/v1/app/pda/mes/report/{dispatchId}", &["GET"], "PDA 移动端 · 详情", "PDA mobile · Detail"),
    ("/api/v1/app/pda/mes/report/{dispatchId}/tooling", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/report/{dispatchId}/start", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/report/{dispatchId}/complete", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/report/{dispatchId}/preconditions", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/report/{dispatchId}/reports", &["GET", "POST"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/report/{dispatchId}/reports/{reportId}/reverse", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/schedule/tasks", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/sn/query", &["GET"], "PDA 移动端 · 查询", "PDA mobile · Query"),
    ("/api/v1/app/pda/mes/sn/bind", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
    ("/api/v1/app/pda/mes/sn/unbind", &["POST"], "PDA 移动端 · 新增/操作", "PDA mobile · Create / action"),
];

fn query_params() -> Value {
    json!([
        {"name": "page", "in": "query", "schema": {"type": "integer", "default": 1}},
        {"name": "pageSize", "in": "query", "schema": {"type": "integer", "default": 10}},
        {"name": "keyword", "in": "query", "schema": {"type": "string"}}
    ])
}

pub fn erp_ext_paths(en: bool) -> Value {
    let mut paths = Map::new();
    for (full_path, methods, zh, en_summary) in ERP_EXT_ROUTES {
        let lower = full_path.to_ascii_lowercase();
        let is_export = lower.ends_with("/export") || lower.contains("/export/");
        let is_list = lower.ends_with("/list") || lower.ends_with("/todo");
        let mut item = Map::new();
        for method in methods.iter() {
            let method_lower = method.to_ascii_lowercase();
            let base = if en { *en_summary } else { *zh };
            let summary = if method_lower == "get" { base.to_string() } else { format!("{} [{}]", base, method) };
            let is_get = *method == "GET";
            let (code, desc) = if is_export {
                ("200", if en { "Exported file stream" } else { "导出文件流" })
            } else if is_get && is_list {
                ("200", if en { "Paginated result" } else { "分页结果" })
            } else if is_get && full_path.contains('{') {
                ("200", if en { "Detail" } else { "详情" })
            } else if is_get {
                ("200", if en { "Query result" } else { "查询结果" })
            } else {
                ("200", if en { "Operation result" } else { "操作结果" })
            };
            let mut params: Vec<Value> = Vec::new();
            if is_get && is_list {
                if let Some(list) = query_params().as_array() { params.extend(list.iter().cloned()); }
            }
            for part in full_path.split('{').skip(1) {
                if let Some(name) = part.split('}').next() {
                    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                        params.push(json!({"name": name, "in": "path", "required": true, "schema": {"type": "string"}}));
                    }
                }
            }
            let mut op = json!({"summary": summary, "description": summary, "responses": {code: {"description": desc}}});
            if !params.is_empty() { op["parameters"] = Value::Array(params); }
            if !is_export && (*method == "POST" || *method == "PUT" || *method == "PATCH") {
                op["requestBody"] = json!({"required": false, "content": {"application/json": {"schema": {"type": "object"}}}});
            }
            item.insert(method_lower, op);
        }
        paths.insert(full_path.to_string(), Value::Object(item));
    }
    Value::Object(paths)
}
