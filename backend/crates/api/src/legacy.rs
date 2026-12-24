//! 原 Vue 前端的兼容层：路径与原 Spring Controller 对齐（/erp/...），
//! 响应改为 RuoYi 风格的 {code,msg,data} 与 {code,msg,rows,total}。

use axum::extract::{Extension, Path, Query, State};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::AppError;
use hede_ERP_domain::erp::{
    MaterialCreate, MaterialUpdate, SalesOrderCreate, SalesOrderUpdate,
};
use hede_ERP_infra::repositories::{material, sales_order};
use serde::Serialize;
use serde_json::{json, Value};

use crate::erp::material::MaterialListQuery;
use crate::erp::production_exec;
use crate::erp::production_planning;
use crate::erp::production_subcontract;
use crate::erp::production_work;
use crate::erp::wm_certified;
use crate::erp::page_params;
use crate::erp::sales_order::{ActionQuery, OrderListQuery};
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn ok<T: Serialize>(data: T) -> Json<Value> {
    Json(json!({"code": 200, "msg": "操作成功", "data": data}))
}

fn table<T: Serialize>(rows: Vec<T>, total: i64) -> Json<Value> {
    Json(json!({"code": 200, "msg": "查询成功", "rows": rows, "total": total}))
}

fn fail(err: AppError) -> Json<Value> {
    Json(json!({"code": 500, "msg": err.to_string()}))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/bd/material/list", get(material_list))
        .route(
            "/bd/material/{material_id}",
            get(material_get).delete(material_remove),
        )
        .route("/bd/material", post(material_add).put(material_edit))
        .route("/so/orderheader/list", get(order_list))
        .route("/so/orderheader/listLine/{so_no}", get(order_list_lines))
        .route(
            "/so/orderheader/listLineById/{line_id}",
            get(order_get_line),
        )
        .route("/so/orderheader/confirm/{so_id}", put(order_confirm))
        .route("/so/orderheader/cancel/{so_id}", put(order_cancel))
        .route("/so/orderheader/close/{so_id}", put(order_close))
        .route("/so/orderheader/{so_id}", get(order_get))
        .route("/so/orderheader", post(order_add).put(order_edit))
        // Day 23 / Batch B-9：认证到货 / 收货（原版 5 个 WmCertified*Controller，17 接口）
        .route("/wm/arrivalnotice/certified", post(wm_certified::arrival_certified_create))
        .route("/wm/arrivalnotice/certified/workflow-context", get(wm_certified::arrival_workflow_context))
        .route("/wm/arrivalnotice/certified/purchase-orders", get(wm_certified::arrival_inbound_orders))
        .route("/wm/arrivalnotice/certified/order/{id}/workflow-detail", get(wm_certified::arrival_order_workflow_detail))
        .route("/wm/arrivalnotice/certified/{id}/workflow-detail", get(wm_certified::arrival_document_workflow_detail))
        .route("/wm/arrivalnotice/certified/{id}/submit", post(wm_certified::arrival_certified_submit))
        .route("/wm/arrivalnotice/certified/{id}/synchronize", post(wm_certified::arrival_certified_synchronize))
        .route("/wm/receive/certified/workflow-context", get(wm_certified::receive_workflow_context))
        .route("/wm/receive/certified/purchase-orders", get(wm_certified::receive_inbound_orders))
        .route("/wm/receive/certified/order/{id}/workflow-detail", get(wm_certified::receive_order_workflow_detail))
        .route("/wm/receive/certified/recovery/{receive_id}", get(wm_certified::receive_certified_recovery))
        .route("/wm/receive/certified/draft", post(wm_certified::receive_certified_draft))
        .route("/wm/receive/certified/shelf/{receive_id}", post(wm_certified::receive_certified_shelf))
        .route("/wm/receive/certified/execute/{receive_id}", post(wm_certified::receive_certified_execute))
        .route("/wm/receive/certified/{id}/workflow-detail", get(wm_certified::receive_document_workflow_detail))
        .route("/wm/receive/certified/{id}/shelf-data", post(wm_certified::receive_certified_shelf_data))
        .route("/wm/receive/certified/{id}/submit", post(wm_certified::receive_certified_submit))
        // Day 24 / Batch P-1：委外订单原版路径（PrdSubcontractController 25 接口）
        .route("/prd/subcontract/list", get(production_subcontract::list))
        .route("/prd/subcontract/export", post(production_subcontract::export))
        .route("/prd/subcontract/docs", get(production_subcontract::docs))
        .route("/prd/subcontract/doc", post(production_subcontract::save_doc))
        .route("/prd/subcontract/doc/{id}", delete(production_subcontract::delete_docs))
        .route("/prd/subcontract/quote", post(production_subcontract::save_quote))
        .route("/prd/subcontract/quote/select/{id}", put(production_subcontract::select_quote))
        .route("/prd/subcontract/quote/{id}", delete(production_subcontract::delete_quotes))
        .route("/prd/subcontract/quotes/{id}", get(production_subcontract::quotes))
        .route("/prd/subcontract/material-info/{id}", get(production_subcontract::material_info))
        .route("/prd/subcontract/bom-lines/{id}", get(production_subcontract::bom_lines))
        .route("/prd/subcontract/generate-snapshot/{id}", put(production_subcontract::generate_snapshot))
        .route("/prd/subcontract/release/{id}", put(production_subcontract::release))
        .route("/prd/subcontract/start/{id}", put(production_subcontract::start))
        .route("/prd/subcontract/complete/{id}", put(production_subcontract::complete))
        .route("/prd/subcontract/close/{id}", put(production_subcontract::close))
        .route("/prd/subcontract/issue/{id}", put(production_subcontract::start))
        .route("/prd/subcontract/receive/{id}", put(production_subcontract::receive))
        .route("/prd/subcontract/logs/{id}", get(production_subcontract::logs))
        .route("/prd/subcontract/submit/{id}", post(production_subcontract::submit))
        .route("/prd/subcontract/{id}/approval", get(production_subcontract::approval))
        .route(
            "/prd/subcontract",
            post(production_subcontract::add).put(production_subcontract::edit),
        )
        .route("/prd/subcontract/{id}", delete(production_subcontract::remove).get(production_subcontract::get))
        // Day 24 / Batch P-2：生产报工 / 工单资源 / 产能日历 / 返工订单（4 Controller / 33 接口）
        .route("/prd/report/list", get(production_exec::report_list))
        .route("/prd/report/export", post(production_exec::report_export))
        .route("/prd/report", post(production_exec::report_add).put(production_exec::report_edit))
        .route("/prd/report/{id}", get(production_exec::report_get).delete(production_exec::report_remove))
        .route("/prd/workOrderResource/list", get(production_exec::resource_list))
        .route("/prd/workOrderResource/export", post(production_exec::resource_export))
        .route("/prd/workOrderResource/wo/{wo_id}", get(production_exec::resource_by_wo))
        .route("/prd/workOrderResource/wo/{wo_id}/type/{resource_type}", get(production_exec::resource_by_wo_type))
        .route("/prd/workOrderResource/batch/{wo_id}", post(production_exec::resource_batch))
        .route(
            "/prd/workOrderResource",
            post(production_exec::resource_add).put(production_exec::resource_edit),
        )
        .route(
            "/prd/workOrderResource/{id}",
            get(production_exec::resource_get).delete(production_exec::resource_remove),
        )
        .route("/prd/capacityCalendar/list", get(production_exec::capacity_list))
        .route("/prd/capacityCalendar/export", post(production_exec::capacity_export))
        .route("/prd/capacityCalendar/generate", post(production_exec::capacity_generate))
        .route("/prd/capacityCalendar/available", get(production_exec::capacity_available))
        .route(
            "/prd/capacityCalendar",
            post(production_exec::capacity_add).put(production_exec::capacity_edit),
        )
        .route(
            "/prd/capacityCalendar/{id}",
            get(production_exec::capacity_get).delete(production_exec::capacity_remove),
        )
        .route("/prd/rework/list", get(production_exec::rework_list))
        .route("/prd/rework/export", post(production_exec::rework_export))
        .route("/prd/rework/start/{id}", put(production_exec::rework_start))
        .route("/prd/rework/complete/{id}", put(production_exec::rework_complete))
        .route("/prd/rework/issue/{id}", put(production_exec::rework_issue))
        .route("/prd/rework/receive/{id}", put(production_exec::rework_receive))
        .route("/prd/rework", post(production_exec::rework_add).put(production_exec::rework_edit))
        .route("/prd/rework/{id}", get(production_exec::rework_get).delete(production_exec::rework_remove))
        // Day 25 / Batch P-3：生产计划 / 物料需求（2 Controller / 21 接口）
        .route("/prd/plan/list", get(production_planning::plan_list))
        .route("/prd/plan/export", post(production_planning::plan_export))
        .route("/prd/plan/updateVersion", put(production_planning::plan_update_version))
        .route("/prd/plan/confirm/{id}", put(production_planning::plan_confirm))
        .route("/prd/plan/release/{id}", put(production_planning::plan_release))
        .route("/prd/plan/calculateBom/{id}", get(production_planning::plan_calculate_bom))
        .route(
            "/prd/plan/generateMaterialRequirementsWithDetails/{id}",
            post(production_planning::plan_generate_material_requirements),
        )
        .route("/prd/plan/generateWorkOrders/{id}", post(production_planning::plan_generate_work_orders))
        .route("/prd/plan", post(production_planning::plan_add).put(production_planning::plan_edit))
        .route(
            "/prd/plan/{id}",
            get(production_planning::plan_get).delete(production_planning::plan_remove),
        )
        .route("/prd/requirement/list", get(production_planning::requirement_list))
        .route("/prd/requirement/export", post(production_planning::requirement_export))
        .route(
            "/prd/requirement/listDetailsByPlanNo/{plan_no}",
            get(production_planning::requirement_list_details_by_plan_no),
        )
        .route(
            "/prd/requirement/treeByPlanNo/{plan_no}",
            get(production_planning::requirement_tree_by_plan_no),
        )
        .route("/prd/requirement/importBomDetails", get(production_planning::requirement_import_bom_details))
        .route(
            "/prd/requirement",
            post(production_planning::requirement_add).put(production_planning::requirement_edit),
        )
        .route(
            "/prd/requirement/{id}",
            get(production_planning::requirement_get).delete(production_planning::requirement_remove),
        )
        // Day 26 / Batch P-4：生产工单 / 直接件补链（PrdWorkOrderController 18 + PrdDirectComponentLinkController 2）
        .route("/prd/work/plan-source/{planId}", get(production_work::plan_source))
        .route("/prd/work/list", get(production_work::work_list))
        .route("/prd/work/export", post(production_work::work_export))
        .route(
            "/prd/work/with-resources",
            post(production_work::work_add_with_resources).put(production_work::work_edit_with_resources),
        )
        .route("/prd/work/release/{woId}", put(production_work::work_release))
        .route("/prd/work/start/{woId}", put(production_work::work_start))
        .route("/prd/work/complete/{woId}", put(production_work::work_complete))
        .route("/prd/work/close/{woId}", put(production_work::work_close))
        .route("/prd/work/{woId}/mes-receipt", get(production_work::work_mes_receipt))
        .route("/prd/work/{woId}/mes-dispatch/retry", put(production_work::work_mes_retry))
        .route("/prd/work/{woId}/submit", post(production_work::work_submit))
        .route("/prd/work/{woId}/proc", get(production_work::work_proc))
        .route("/prd/work/{woId}/prepare-issue", put(production_work::work_prepare_issue))
        .route("/prd/work/{woId}/direct-component-link", put(production_work::work_direct_component_link))
        .route("/prd/work/{woId}/bind-trace-number-rules", post(production_work::work_bind_trace_number_rules))
        .route("/prd/work", post(production_work::work_add).put(production_work::work_edit))
        .route(
            "/prd/work/{woId}",
            get(production_work::work_get).delete(production_work::work_remove),
        )
}

async fn material_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<MaterialListQuery>,
) -> Json<Value> {
    let (page, page_size) = page_params(query.page, query.page_size);
    // Day 15：租户取当前登录用户上下文，不再硬编码 "000000"
    match material::list(&state.pool, query.keyword, query.status, page, page_size, &auth.tenant_id).await {
        Ok((items, total)) => table(items, total),
        Err(err) => fail(AppError::from(err)),
    }
}

async fn material_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(material_id): Path<i64>,
) -> Json<Value> {
    match material::get(&state.pool, material_id, &auth.tenant_id).await {
        Ok(Some(item)) => ok(item),
        Ok(None) => fail(AppError::NotFound(t(Locale::Zh, "material.not_found").to_string())),
        Err(err) => fail(AppError::from(err)),
    }
}

async fn material_add(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(payload): Json<MaterialCreate>,
) -> Json<Value> {
    match material::create(&state.pool, payload, &auth.tenant_id, Locale::Zh).await {
        Ok(item) => ok(item),
        Err(err) => fail(err),
    }
}

async fn material_edit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(payload): Json<MaterialUpdate>,
) -> Json<Value> {
    match material::update(&state.pool, payload, &auth.tenant_id, Locale::Zh).await {
        Ok(item) => ok(item),
        Err(err) => fail(err),
    }
}

async fn material_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(ids): Path<String>,
) -> Json<Value> {
    let parsed: Result<Vec<i64>, _> = ids
        .split(',')
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().parse::<i64>())
        .collect();
    match parsed {
        Ok(ids) if !ids.is_empty() => match material::soft_delete(&state.pool, &ids, &auth.tenant_id).await {
            Ok(deleted) => ok(json!({"deleted": deleted})),
            Err(err) => fail(AppError::from(err)),
        },
        _ => fail(AppError::BadRequest(t(Locale::Zh, "material.id_invalid").to_string())),
    }
}

async fn order_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<OrderListQuery>,
) -> Json<Value> {
    let (page, page_size) = page_params(query.page, query.page_size);
    match sales_order::list(
        &state.pool,
        &auth.tenant_id,
        query.keyword,
        query.status,
        None,
        None,
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => table(items, total),
        Err(err) => fail(AppError::from(err)),
    }
}

async fn order_get(State(state): State<AppState>, Path(so_id): Path<i64>) -> Json<Value> {
    match sales_order::detail(&state.pool, so_id, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_add(
    State(state): State<AppState>,
    Json(payload): Json<SalesOrderCreate>,
) -> Json<Value> {
    match sales_order::create_order(&state.pool, payload, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_edit(
    State(state): State<AppState>,
    Json(payload): Json<SalesOrderUpdate>,
) -> Json<Value> {
    match sales_order::update_order(&state.pool, payload, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_confirm(State(state): State<AppState>, Path(so_id): Path<i64>) -> Json<Value> {
    match sales_order::confirm_order(&state.pool, so_id, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_cancel(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> Json<Value> {
    match sales_order::cancel_order(&state.pool, so_id, query.reason, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_close(
    State(state): State<AppState>,
    Path(so_id): Path<i64>,
    Query(query): Query<ActionQuery>,
) -> Json<Value> {
    match sales_order::close_order(&state.pool, so_id, query.reason, Locale::Zh).await {
        Ok(detail) => ok(detail),
        Err(err) => fail(err),
    }
}

async fn order_list_lines(
    State(state): State<AppState>,
    Path(so_no): Path<String>,
) -> Json<Value> {
    match sales_order::list_lines_by_so_no(&state.pool, &so_no, Locale::Zh).await {
        Ok(lines) => ok(lines),
        Err(err) => fail(err),
    }
}

async fn order_get_line(
    State(state): State<AppState>,
    Path(line_id): Path<i64>,
) -> Json<Value> {
    match sales_order::get_line(&state.pool, line_id).await {
        Ok(Some(line)) => ok(line),
        Ok(None) => fail(AppError::NotFound(t(Locale::Zh, "so.not_found").to_string())),
        Err(err) => fail(AppError::from(err)),
    }
}
