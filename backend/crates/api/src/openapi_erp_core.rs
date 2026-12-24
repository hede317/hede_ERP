//! 生产/排程/MES/质检/设备/成本域 OpenAPI 路径登记（Day 123 / phase124）。
//! 从 `erp/mod.rs` 实际挂载路由提取，随 `/openapi.json` 输出；英文模式使用独立英文摘要与描述。

use serde_json::{json, Map, Value};

pub const ERP_CORE_ROUTES: &[(&str, &[&str], &str, &str)] = &[
    ("/api/v1/erp/sch/plan/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/plan/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/plan/{planId}/close", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/plan/{planId}/freeze-future", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/plan/{planId}/matrix", &["GET", "PUT"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/plan/{planId}/preview", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/plan/{planId}/publish", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/plan/{planId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/plan", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/worker/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/worker/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/worker/assignment/accounts", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/worker/assignment/departments", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/worker/assignment/workshops", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/worker/built-user-ids", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/worker/roster-options", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/worker/{workerId}/certificates", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/worker/{workerId}/qualifications", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/worker/{workerId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/worker", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/attendance/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/attendance/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/attendance/calendar", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/attendance/face-photo/{ossId}", &["GET"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/attendance/{attendanceId}/face/mark-pass", &["PUT"], "排班考勤 · 修改/操作", "Scheduling & attendance · Update / action"),
    ("/api/v1/erp/sch/attendance/{attendanceId}/face/mark-proxy", &["PUT"], "排班考勤 · 修改/操作", "Scheduling & attendance · Update / action"),
    ("/api/v1/erp/sch/attendance/{attendanceId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/attendance", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/employeeSchedule/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/employeeSchedule/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/employeeSchedule/calendar", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/employeeSchedule/generate", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/employeeSchedule/{scheduleId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/employeeSchedule", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/holiday/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/holiday/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/holiday/batch", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/holiday/batch-preview", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/holiday/{holidayId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/holiday", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/punchRule/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/punchRule/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/punchRule/preview", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/punchRule/{ruleId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/punchRule", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/team/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/team/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/team/{teamId}/overlap", &["GET"], "排班考勤 · 查询", "Scheduling & attendance · Query"),
    ("/api/v1/erp/sch/team/{teamId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/team", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/planteam/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/planteam/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/planteam/{recordId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/planteam", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/shift/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/shift/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/shift/{shiftId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/shift", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/teamSchedule/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/teamSchedule/export", &["POST"], "排班考勤 · 导出", "Scheduling & attendance · Export"),
    ("/api/v1/erp/sch/teamSchedule/{teamScheduleId}", &["GET", "DELETE"], "排班考勤 · 详情", "Scheduling & attendance · Detail"),
    ("/api/v1/erp/sch/teamSchedule", &["POST", "PUT"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/apply/leave", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/apply/list", &["GET"], "排班考勤 · 列表", "Scheduling & attendance · List"),
    ("/api/v1/erp/sch/apply/outdoor", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/apply/supplement", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/sch/apply/{type}/{id}/retry", &["POST"], "排班考勤 · 新增/操作", "Scheduling & attendance · Create / action"),
    ("/api/v1/erp/prd/schedule/list", &["GET"], "生产制造 · 列表", "Production · List"),
    ("/api/v1/erp/prd/schedule/gantt/{planId}", &["GET"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/schedule/task/{planId}", &["GET"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/schedule/publish/{planId}", &["PUT"], "生产制造 · 修改/操作", "Production · Update / action"),
    ("/api/v1/erp/prd/schedule/run", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/schedule/{planIds}", &["DELETE"], "生产制造 · 删除", "Production · Delete"),
    ("/api/v1/erp/prd/schedule/v2/capabilities", &["GET", "PUT"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/facts/certificates", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/facts/config", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/facts/resources", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/facts/steps", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/list", &["GET"], "生产制造 · 列表", "Production · List"),
    ("/api/v1/erp/prd/schedule/v2/policies", &["GET", "PUT"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/published/tasks", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/run", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/schedule/v2/windows", &["GET", "PUT"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/{id}/compare", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/{id}/gantt", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule/v2/{id}/publish", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/schedule/v2/{id}/validate", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/schedule/v2/{id}", &["GET"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/shortage/predict", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/shortage/predict/refresh", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work/{woId}/material-supplements/candidates", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work/{woId}/material-supplements/return-sources", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work/{woId}/material-supplements/warehouses", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work/{woId}/material-supplements/{supplementId}/withdraw", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work/{woId}/material-supplements", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work/{woId}/supplements/{requestId}/approve", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work/{woId}/supplements/{requestId}/cancel", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work/{woId}/supplements/{requestId}", &["GET"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/work/{woId}/supplements", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work/tracking-policy/adopt", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work/tracking-policy/preview/{woId}", &["GET"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/report/completionRate", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/report/efficiency", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/cost/summary", &["GET"], "成本管理 · 查询", "Cost · Query"),
    ("/api/v1/erp/prd/schedule-plans/{id}/tasks", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/qc/iqcs", &["GET", "POST"], "质量管理 · 查询", "Quality · Query"),
    ("/api/v1/erp/qc/iqcs/{id}/judge", &["POST"], "质量管理 · 新增/操作", "Quality · Create / action"),
    ("/api/v1/erp/qc/iqcs/{id}", &["GET", "PUT", "DELETE"], "质量管理 · 详情", "Quality · Detail"),
    ("/api/v1/erp/qc/iqcs/{id}/actions/{action}", &["POST"], "质量管理 · 动作", "Quality · Action"),
    ("/api/v1/erp/eq/equipments", &["GET", "POST"], "设备管理 · 查询", "Equipment · Query"),
    ("/api/v1/erp/eq/equipments/{id}", &["GET", "PUT", "DELETE"], "设备管理 · 详情", "Equipment · Detail"),
    ("/api/v1/erp/eq/equipments/{id}/actions/{action}", &["POST"], "设备管理 · 动作", "Equipment · Action"),
    ("/api/v1/erp/prd/schedule-plans", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule-plans/{id}", &["GET", "PUT", "DELETE"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/schedule-plans/{id}/actions/{action}", &["POST"], "生产制造 · 动作", "Production · Action"),
    ("/api/v1/erp/qc/ipqc", &["GET", "POST"], "质量管理 · 查询", "Quality · Query"),
    ("/api/v1/erp/qc/ipqc/{id}/judge", &["POST"], "质量管理 · 新增/操作", "Quality · Create / action"),
    ("/api/v1/erp/qc/ipqc/{id}", &["GET", "PUT", "DELETE"], "质量管理 · 详情", "Quality · Detail"),
    ("/api/v1/erp/qc/ipqc/{id}/actions/{action}", &["POST"], "质量管理 · 动作", "Quality · Action"),
    ("/api/v1/erp/qc/sampling-plans", &["GET", "POST"], "质量管理 · 查询", "Quality · Query"),
    ("/api/v1/erp/qc/sampling-plans/resolve", &["GET"], "质量管理 · 查询", "Quality · Query"),
    ("/api/v1/erp/qc/sampling-plans/{id}", &["GET", "PUT", "DELETE"], "质量管理 · 详情", "Quality · Detail"),
    ("/api/v1/erp/qc/oqc", &["GET", "POST"], "质量管理 · 查询", "Quality · Query"),
    ("/api/v1/erp/qc/oqc/{id}/judge", &["POST"], "质量管理 · 新增/操作", "Quality · Create / action"),
    ("/api/v1/erp/qc/oqc/{id}", &["GET", "PUT", "DELETE"], "质量管理 · 详情", "Quality · Detail"),
    ("/api/v1/erp/qc/oqc/{id}/actions/{action}", &["POST"], "质量管理 · 动作", "Quality · Action"),
    ("/api/v1/erp/eq/inspections", &["GET", "POST"], "设备管理 · 查询", "Equipment · Query"),
    ("/api/v1/erp/eq/inspections/auto-generate", &["POST"], "设备管理 · 新增/操作", "Equipment · Create / action"),
    ("/api/v1/erp/eq/inspections/{id}", &["GET", "PUT", "DELETE"], "设备管理 · 详情", "Equipment · Detail"),
    ("/api/v1/erp/eq/inspections/{id}/actions/{action}", &["POST"], "设备管理 · 动作", "Equipment · Action"),
    ("/api/v1/erp/mes/andon", &["GET", "POST"], "MES 制造执行 · 查询", "MES · Query"),
    ("/api/v1/erp/mes/andon/{id}", &["GET", "PUT", "DELETE"], "MES 制造执行 · 详情", "MES · Detail"),
    ("/api/v1/erp/mes/andon/{id}/actions/{action}", &["POST"], "MES 制造执行 · 动作", "MES · Action"),
    ("/api/v1/erp/mes/analysis/oee", &["GET"], "MES 制造执行 · 查询", "MES · Query"),
    ("/api/v1/erp/mes/analysis/spc", &["GET"], "MES 制造执行 · 查询", "MES · Query"),
    ("/api/v1/erp/mes/analysis/trace", &["GET"], "MES 制造执行 · 查询", "MES · Query"),
    ("/api/v1/erp/cost/standard-variance", &["GET"], "成本管理 · 查询", "Cost · Query"),
    ("/api/v1/erp/prd/schedule-plans/{id}/gantt", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/schedule-plans/{id}/capacity", &["GET"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/mes/dispatches", &["GET", "POST"], "MES 制造执行 · 查询", "MES · Query"),
    ("/api/v1/erp/mes/dispatches/{id}", &["GET", "PUT", "DELETE"], "MES 制造执行 · 详情", "MES · Detail"),
    ("/api/v1/erp/mes/dispatches/{id}/actions/{action}", &["POST"], "MES 制造执行 · 动作", "MES · Action"),
    ("/api/v1/erp/prd/plans", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/plans/{id}", &["GET", "PUT", "DELETE"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/plans/{id}/actions/{action}", &["POST"], "生产制造 · 动作", "Production · Action"),
    ("/api/v1/erp/prd/mrps", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/mrps/explode", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/mrps/{id}", &["GET", "PUT", "DELETE"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/mrps/{id}/actions/{action}", &["POST"], "生产制造 · 动作", "Production · Action"),
    ("/api/v1/erp/prd/work-reports", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work-reports/{id}", &["GET", "PUT", "DELETE"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/work-reports/{id}/actions/{action}", &["POST"], "生产制造 · 动作", "Production · Action"),
    ("/api/v1/erp/prd/subcontracts", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/subcontracts/{id}", &["GET", "PUT", "DELETE"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/subcontracts/{id}/actions/{action}", &["POST"], "生产制造 · 动作", "Production · Action"),
    ("/api/v1/erp/prd/boms", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/boms/{id}", &["GET", "PUT", "DELETE"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/boms/{id}/activate", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/boms/{id}/alternatives", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/bom-alternatives/{id}", &["DELETE"], "生产制造 · 删除", "Production · Delete"),
    ("/api/v1/erp/prd/work-orders", &["GET", "POST"], "生产制造 · 查询", "Production · Query"),
    ("/api/v1/erp/prd/work-orders/{wo_id}", &["GET", "PUT", "DELETE"], "生产制造 · 详情", "Production · Detail"),
    ("/api/v1/erp/prd/work-orders/{wo_id}/release", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work-orders/{wo_id}/start", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work-orders/{wo_id}/complete", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work-orders/{wo_id}/close", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
    ("/api/v1/erp/prd/work-orders/{wo_id}/cancel", &["POST"], "生产制造 · 新增/操作", "Production · Create / action"),
];

fn query_params() -> Value {
    json!([
        {"name": "page", "in": "query", "schema": {"type": "integer", "default": 1}},
        {"name": "pageSize", "in": "query", "schema": {"type": "integer", "default": 10}},
        {"name": "keyword", "in": "query", "schema": {"type": "string"}}
    ])
}

pub fn erp_core_paths(en: bool) -> Value {
    let mut paths = Map::new();
    for (full_path, methods, zh, en_summary) in ERP_CORE_ROUTES {
        let lower = full_path.to_ascii_lowercase();
        let is_export = lower.ends_with("/export") || lower.contains("/export/");
        let is_list = lower.ends_with("/list");
        let mut item = Map::new();
        for method in methods.iter() {
            let method_lower = method.to_ascii_lowercase();
            let base = if en { *en_summary } else { *zh };
            let summary = if method_lower == "get" { base.to_string() } else if base.contains(" · ") {
                format!("{} [{}]", base, method)
            } else { base.to_string() };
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
            if !params.is_empty() { op["parameters"] = Value::Array(params); }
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
