//! 生产工单（prd_work_order）：分页查询、详情（含 BOM 明细）、创建/修改/删除草稿、
//! 下达（RELEASED）、开工（IN_PROGRESS）、完工（COMPLETED）、关闭（CLOSED）、取消（CANCELLED）。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::{self, AuthContext};
use crate::routes::AppState;

use super::util::{self, ListQuery};

const WO_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT w.wo_id, w.wo_no, w.material_id, w.material_code, w.material_name, w.material_spec, \
           w.planned_qty, w.completed_qty, w.scrap_qty, COALESCE(w.issued_qty, 0) AS issued_qty, w.unit_name, w.wo_status, w.workshop_name, \
           w.plan_start_date, w.plan_end_date, w.actual_start_date, w.actual_end_date, \
           w.bom_id, w.bom_name, w.bom_version, w.source_no, w.priority, w.remark, w.create_time \
    FROM prd_work_order w WHERE w.del_flag = '0' \
      AND (CAST($1 AS text) IS NULL OR w.wo_id = CAST(CAST($1 AS text) AS bigint)) \
      AND (CAST($2 AS text) IS NULL OR w.wo_status = $2) \
      AND (CAST($3 AS text) IS NULL OR w.wo_no ILIKE '%' || $3 || '%' OR w.material_code ILIKE '%' || $3 || '%' OR w.material_name ILIKE '%' || $3 || '%' OR w.workshop_name ILIKE '%' || $3 || '%') \
      AND (CAST($6 AS bigint[]) IS NULL OR w.create_by = ANY(CAST($6 AS bigint[])) OR (CAST($7 AS bigint[]) IS NOT NULL AND w.create_dept = ANY(CAST($7 AS bigint[])))) \
    ORDER BY w.plan_start_date DESC NULLS LAST, w.wo_no DESC \
    LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t";

const BOM_LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT d.detail_id, d.child_material_id, COALESCE(m.material_code, '') AS material_code, \
           COALESCE(m.material_name, '') AS material_name, m.material_spec, u.uom_name AS unit, \
           d.quantity_per_parent, d.loss_rate, d.supply_type \
    FROM bd_bom_detail d LEFT JOIN bd_material m ON m.material_id = d.child_material_id \
    LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
    WHERE d.bom_id = CAST($1 AS bigint) AND d.del_flag = '0' \
    ORDER BY d.sort_order NULLS LAST, d.detail_id) t";

async fn detail(conn: &mut PgConnection, locale: Locale, wo_id: i64) -> Result<Value, ApiError> {
    let mut wo = util::one(
        conn,
        WO_SELECT,
        &[util::opt(wo_id), None, None, util::opt(1), util::opt(0), None, None],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "prd.wo_not_found"))?;
    let bom_lines = match wo.get("bom_id").and_then(util::value_as_i64) {
        Some(bom_id) => util::rows(conn, BOM_LINE_SELECT, &[util::opt(bom_id)]).await?,
        None => Vec::new(),
    };
    wo["bom_lines"] = Value::Array(bom_lines);
    Ok(wo)
}

async fn status_of(conn: &mut PgConnection, locale: Locale, wo_id: i64) -> Result<String, ApiError> {
    util::scalar(
        conn,
        "SELECT wo_status::text FROM prd_work_order WHERE wo_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(wo_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "prd.wo_not_found"))
}

struct WoInput {
    material_id: i64,
    material_code: Option<String>,
    material_name: Option<String>,
    material_spec: Option<String>,
    unit_name: Option<String>,
    planned_qty: i128,
    plan_start: Option<String>,
    plan_end: Option<String>,
    workshop: Option<String>,
    bom: Option<Value>,
    remark: String,
}

async fn parse_input(conn: &mut PgConnection, locale: Locale, body: &Value) -> Result<WoInput, ApiError> {
    let material_id = body
        .get("materialId")
        .and_then(util::value_as_i64)
        .ok_or_else(|| util::bad(locale, "prd.material_required"))?;
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
                u.uom_name AS unit \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.material_id = CAST($1 AS bigint) AND m.del_flag = '0') t",
        &[util::opt(material_id)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "prd.material_not_found"))?;
    let planned_qty = body.get("plannedQty").and_then(util::parse_qty).unwrap_or(0);
    if planned_qty <= 0 {
        return Err(util::bad(locale, "prd.qty_invalid"));
    }
    let plan_start = util::optional_date(locale, body.get("planStartDate").and_then(Value::as_str))?;
    let plan_end = util::optional_date(locale, body.get("planEndDate").and_then(Value::as_str))?;
    let workshop = body
        .get("workshopName")
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let remark = body
        .get("remark")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let bom = match body.get("bomId").and_then(util::value_as_i64) {
        Some(bom_id) => Some(
            util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT bom_id, bom_name, bom_version FROM bd_bom \
                 WHERE bom_id = CAST($1 AS bigint) AND del_flag = '0') t",
                &[util::opt(bom_id)],
            )
            .await?
            .unwrap_or(Value::Null),
        ),
        None => util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT bom_id, bom_name, bom_version FROM bd_bom \
             WHERE parent_material_id = CAST($1 AS bigint) AND del_flag = '0' \
             ORDER BY is_current DESC NULLS LAST, bom_id DESC LIMIT 1) t",
            &[util::opt(material_id)],
        )
        .await?,
    };
    Ok(WoInput {
        material_id,
        material_code: material.get("material_code").and_then(Value::as_str).map(str::to_string),
        material_name: material.get("material_name").and_then(Value::as_str).map(str::to_string),
        material_spec: material.get("material_spec").and_then(Value::as_str).map(str::to_string),
        unit_name: material.get("unit").and_then(Value::as_str).map(str::to_string),
        planned_qty,
        plan_start,
        plan_end,
        workshop,
        bom,
        remark,
    })
}


pub(crate) async fn check_wo_scope(state: &AppState, auth: &AuthContext, locale: Locale, wo_id: i64) -> Result<(), ApiError> {
    let mut conn = state.pool.acquire().await?;
    super::bill::ensure_table_scoped_access(
        &mut conn, &state.pool, locale, "prd_work_order", "wo_id", wo_id,
        &auth.tenant_id, auth, "prd_work_order", "create_by", "create_dept",
    ).await
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let _ = locale;
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    // Day 103：生产工单行级数据权限（资源 prd_work_order，归属 create_by / create_dept）
    let (user_filter, dept_filter) = rbac::scoped_owners(&state.pool, &auth, "prd_work_order").await;
    let (user_filter, dept_filter) = (rbac::ids_literal(user_filter), rbac::ids_literal(dept_filter));
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM prd_work_order w WHERE w.del_flag = '0' \
         AND (CAST($1 AS text) IS NULL OR w.wo_status = $1) \
         AND (CAST($2 AS text) IS NULL OR w.wo_no ILIKE '%' || $2 || '%' OR w.material_code ILIKE '%' || $2 || '%' OR w.material_name ILIKE '%' || $2 || '%' OR w.workshop_name ILIKE '%' || $2 || '%') \
         AND (CAST($3 AS bigint[]) IS NULL OR w.create_by = ANY(CAST($3 AS bigint[])) OR (CAST($4 AS bigint[]) IS NOT NULL AND w.create_dept = ANY(CAST($4 AS bigint[]))))",
        &[status.clone(), kw.clone(), user_filter.clone(), dept_filter.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let items = util::rows(
        &mut conn,
        WO_SELECT,
        &[None, status, kw, util::opt(page_size), util::opt((page - 1) * page_size), user_filter, dept_filter],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_wo_scope(&state, &auth, locale, wo_id).await?;
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(detail(&mut conn, locale, wo_id).await?)))
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let input = parse_input(conn, locale, &body).await?;
    let wo_id = util::next_id(conn, "prd_work_order", "wo_id").await?;
    let date_for_no = input
        .plan_start
        .clone()
        .unwrap_or_else(|| chrono::Utc::now().format("%Y-%m-%d").to_string());
    let prefix = format!("SCGD{}", date_for_no.replace('-', ""));
    let wo_no = util::next_doc_no(conn, "prd_work_order", "wo_no", &prefix).await?;
    let bom = input.bom.as_ref().filter(|value| !value.is_null());
    util::exec(
        conn,
        "INSERT INTO prd_work_order \
         (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, \
          planned_qty, completed_qty, scrap_qty, unit_name, plan_start_date, plan_end_date, wo_status, \
          workshop_name, bom_id, bom_name, bom_version, priority, remark, create_dept, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $16, $2, CAST($3 AS bigint), $4, $5, $6, CAST($7 AS numeric), 0, 0, $8, \
          CAST($9 AS timestamptz), CAST($10 AS timestamptz), 'CREATED', $11, CAST($12 AS bigint), $13, $14, 0, $15, \
          COALESCE((SELECT dept_id FROM sys_user WHERE user_id = CAST($17 AS bigint)), 103), CAST($17 AS bigint), now(), now(), '0')",
        &[
            util::opt(wo_id),
            util::opt(&wo_no),
            util::opt(input.material_id),
            input.material_code,
            input.material_name,
            input.material_spec,
            util::opt(util::format_scaled(input.planned_qty, 6)),
            input.unit_name,
            input.plan_start,
            input.plan_end,
            input.workshop,
            bom.and_then(|value| value.get("bom_id")).and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
            bom.and_then(|value| value.get("bom_name")).and_then(Value::as_str).map(str::to_string),
            bom.and_then(|value| value.get("bom_version")).and_then(Value::as_str).map(str::to_string),
            util::opt(input.remark),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let result = detail(conn, locale, wo_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_wo_scope(&state, &auth, locale, wo_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, wo_id).await?;
    if status != "CREATED" && status != "RELEASED" {
        return Err(util::bad(locale, "prd.wo_locked"));
    }
    let done = util::scalar(
        conn,
        "SELECT (COALESCE(completed_qty, 0) + COALESCE(scrap_qty, 0))::text FROM prd_work_order WHERE wo_id = CAST($1 AS bigint)",
        &[util::opt(wo_id)],
    )
    .await?
    .and_then(|text| util::parse_scaled(&text, 6))
    .unwrap_or(0);
    let input = parse_input(conn, locale, &body).await?;
    if input.planned_qty < done {
        return Err(util::bad(locale, "prd.qty_invalid"));
    }
    let bom = input.bom.as_ref().filter(|value| !value.is_null());
    util::exec(
        conn,
        "UPDATE prd_work_order SET material_id = CAST($2 AS bigint), material_code = $3, material_name = $4, material_spec = $5, \
         planned_qty = CAST($6 AS numeric), unit_name = $7, plan_start_date = CAST($8 AS timestamptz), plan_end_date = CAST($9 AS timestamptz), \
         workshop_name = $10, bom_id = CAST($11 AS bigint), bom_name = $12, bom_version = $13, remark = $14, update_time = now() \
         WHERE wo_id = CAST($1 AS bigint)",
        &[
            util::opt(wo_id),
            util::opt(input.material_id),
            input.material_code,
            input.material_name,
            input.material_spec,
            util::opt(util::format_scaled(input.planned_qty, 6)),
            input.unit_name,
            input.plan_start,
            input.plan_end,
            input.workshop,
            bom.and_then(|value| value.get("bom_id")).and_then(util::value_as_i64).map(util::opt).unwrap_or(None),
            bom.and_then(|value| value.get("bom_name")).and_then(Value::as_str).map(str::to_string),
            bom.and_then(|value| value.get("bom_version")).and_then(Value::as_str).map(str::to_string),
            util::opt(input.remark),
        ],
    )
    .await?;
    let result = detail(conn, locale, wo_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_wo_scope(&state, &auth, locale, wo_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, wo_id).await?;
    if status != "CREATED" {
        return Err(util::bad(locale, "prd.wo_locked"));
    }
    util::exec(
        conn,
        "UPDATE prd_work_order SET del_flag = '1', update_time = now() WHERE wo_id = CAST($1 AS bigint)",
        &[util::opt(wo_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

async fn transition(
    state: &AppState,
    auth: &AuthContext,
    locale: Locale,
    wo_id: i64,
    from: &[&str],
    to: &str,
) -> Result<Value, ApiError> {
    check_wo_scope(state, auth, locale, wo_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, wo_id).await?;
    if !from.contains(&status.as_str()) {
        return Err(util::bad(locale, "prd.invalid_status"));
    }
    util::exec(
        conn,
        "UPDATE prd_work_order SET wo_status = $2, update_time = now() WHERE wo_id = CAST($1 AS bigint)",
        &[util::opt(wo_id), util::opt(to)],
    )
    .await?;
    let result = detail(conn, locale, wo_id).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn release(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = transition(&state, &auth, locale, wo_id, &["CREATED"], "RELEASED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn start(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_wo_scope(&state, &auth, locale, wo_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, wo_id).await?;
    if status != "RELEASED" {
        return Err(util::bad(locale, "prd.invalid_status"));
    }
    util::exec(
        conn,
        "UPDATE prd_work_order SET wo_status = 'IN_PROGRESS', actual_start_date = COALESCE(actual_start_date, now()), update_time = now() \
         WHERE wo_id = CAST($1 AS bigint)",
        &[util::opt(wo_id)],
    )
    .await?;
    let result = detail(conn, locale, wo_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    check_wo_scope(&state, &auth, locale, wo_id).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = status_of(conn, locale, wo_id).await?;
    if status != "RELEASED" && status != "IN_PROGRESS" {
        return Err(util::bad(locale, "prd.invalid_status"));
    }
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT planned_qty::text AS planned_qty, COALESCE(completed_qty, 0)::text AS completed_qty \
         FROM prd_work_order WHERE wo_id = CAST($1 AS bigint)) t",
        &[util::opt(wo_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "prd.wo_not_found"))?;
    let planned = row
        .get("planned_qty")
        .and_then(Value::as_str)
        .and_then(|text| util::parse_scaled(text, 6))
        .unwrap_or(0);
    let completed = match body.get("completedQty").filter(|value| !value.is_null()) {
        Some(value) => util::parse_qty(value).ok_or_else(|| util::bad(locale, "prd.qty_invalid"))?,
        None => planned,
    };
    let scrap = match body.get("scrapQty").filter(|value| !value.is_null()) {
        Some(value) => util::parse_qty(value).ok_or_else(|| util::bad(locale, "prd.qty_invalid"))?,
        None => 0,
    };
    if completed < 0 || scrap < 0 || completed + scrap > planned || planned <= 0 {
        return Err(util::bad(locale, "prd.qty_invalid"));
    }
    util::exec(
        conn,
        "UPDATE prd_work_order SET completed_qty = CAST($2 AS numeric), scrap_qty = CAST($3 AS numeric), \
         actual_start_date = COALESCE(actual_start_date, now()), actual_end_date = now(), wo_status = 'COMPLETED', update_time = now() \
         WHERE wo_id = CAST($1 AS bigint)",
        &[
            util::opt(wo_id),
            util::opt(util::format_scaled(completed, 6)),
            util::opt(util::format_scaled(scrap, 6)),
        ],
    )
    .await?;
    let result = detail(conn, locale, wo_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn close(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = transition(&state, &auth, locale, wo_id, &["COMPLETED"], "CLOSED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(wo_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let result = transition(&state, &auth, locale, wo_id, &["CREATED"], "CANCELLED").await?;
    Ok(Json(ApiEnvelope::ok(result)))
}
