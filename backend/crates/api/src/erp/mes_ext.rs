//! Day 11：MES 扩展（IPQC / OQC / 设备点检 / 安灯 / OEE / SPC / 追溯）、标准成本差异、APS 甘特与能力日历。

use std::collections::{BTreeMap, HashMap};

use axum::extract::{Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::bill_api;
use crate::error::ApiResult;
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{Action, BillSpec, Effect, Field, Kind, Lookup};
use super::util::{self, ListQuery};

fn parse_f64(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn param(params: &HashMap<String, String>, key: &str) -> Option<String> {
    params.get(key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

// ==================== IPQC（过程检验） ====================
static IPQC_FIELDS: &[Field] = &[
    Field { col: "mes_wo_id", kind: Kind::Int, required: true },
    Field { col: "wo_no", kind: Kind::Text, required: false },
    Field { col: "material_id", kind: Kind::Int, required: true },
    Field { col: "process_name", kind: Kind::Text, required: false },
    Field { col: "inspection_qty", kind: Kind::Num, required: false },
    Field { col: "sample_qty", kind: Kind::Num, required: false },
    Field { col: "defect_qty", kind: Kind::Num, required: false },
    Field { col: "inspector_name", kind: Kind::Text, required: false },
    Field { col: "sampling_plan_id", kind: Kind::Int, required: false },
    Field { col: "sampling_plan_code", kind: Kind::Text, required: false },
    Field { col: "aql", kind: Kind::Text, required: false },
    Field { col: "accept_qty", kind: Kind::Num, required: false },
    Field { col: "reject_qty", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static IPQC_LOOKUPS: &[Lookup] = &[Lookup { fk: "material_id", code_col: "material_code", name_col: "material_name", source: "material" }];
static IPQC_ACTIONS: &[Action] = &[
    Action { name: "pass", from: &["PENDING"], to: "PASS", effect: Effect::None, stamp_now: &["inspect_time"] },
    Action { name: "fail", from: &["PENDING"], to: "FAIL", effect: Effect::None, stamp_now: &["inspect_time"] },
];
static IPQC: BillSpec = BillSpec {
    table: "qc_ipqc",
    pk: "ipqc_id",
    no_col: "ipqc_no",
    no_letter: "IPQC",
    status_col: "status",
    initial_status: "PENDING",
    editable: &["PENDING"],
    select: "ipqc_id, ipqc_no, mes_wo_id, wo_no, material_id, material_code, material_name, process_name, inspection_qty, sample_qty, defect_qty, defect_rate, inspect_result, inspector_name, inspect_time, status, sampling_plan_id, sampling_plan_code, aql, accept_qty, reject_qty, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR ipqc_no ILIKE '%' || $1 || '%' OR COALESCE(wo_no, '') ILIKE '%' || $1 || '%' OR COALESCE(material_code, '') ILIKE '%' || $1 || '%' OR COALESCE(material_name, '') ILIKE '%' || $1 || '%' OR COALESCE(process_name, '') ILIKE '%' || $1 || '%')",
    lookups: IPQC_LOOKUPS,
    fields: IPQC_FIELDS,
    lines: None,
    sums: &[],
    actions: IPQC_ACTIONS,
};

// ==================== OQC（出货检验） ====================
static OQC_FIELDS: &[Field] = &[
    Field { col: "so_id", kind: Kind::Int, required: false },
    Field { col: "material_id", kind: Kind::Int, required: true },
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "sample_qty", kind: Kind::Num, required: false },
    Field { col: "defect_qty", kind: Kind::Num, required: false },
    Field { col: "inspector_name", kind: Kind::Text, required: false },
    Field { col: "sampling_plan_id", kind: Kind::Int, required: false },
    Field { col: "sampling_plan_code", kind: Kind::Text, required: false },
    Field { col: "aql", kind: Kind::Text, required: false },
    Field { col: "accept_qty", kind: Kind::Num, required: false },
    Field { col: "reject_qty", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static OQC_LOOKUPS: &[Lookup] = &[Lookup { fk: "material_id", code_col: "material_code", name_col: "material_name", source: "material" }];
static OQC_ACTIONS: &[Action] = &[
    Action { name: "pass", from: &["PENDING"], to: "PASS", effect: Effect::None, stamp_now: &["inspect_time"] },
    Action { name: "fail", from: &["PENDING"], to: "FAIL", effect: Effect::None, stamp_now: &["inspect_time"] },
];
static OQC: BillSpec = BillSpec {
    table: "qc_oqc",
    pk: "oqc_id",
    no_col: "oqc_no",
    no_letter: "OQC",
    status_col: "status",
    initial_status: "PENDING",
    editable: &["PENDING"],
    select: "oqc_id, oqc_no, so_id, material_id, material_code, material_name, quantity, sample_qty, defect_qty, inspect_result, inspector_name, inspect_time, status, sampling_plan_id, sampling_plan_code, aql, accept_qty, reject_qty, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR oqc_no ILIKE '%' || $1 || '%' OR COALESCE(material_code, '') ILIKE '%' || $1 || '%' OR COALESCE(material_name, '') ILIKE '%' || $1 || '%' OR COALESCE(inspector_name, '') ILIKE '%' || $1 || '%')",
    lookups: OQC_LOOKUPS,
    fields: OQC_FIELDS,
    lines: None,
    sums: &[],
    actions: OQC_ACTIONS,
};

// ==================== 设备点检 / 保养 ====================
static EQ_INSPECTION_FIELDS: &[Field] = &[
    Field { col: "equipment_code", kind: Kind::Text, required: false },
    Field { col: "equipment_name", kind: Kind::Text, required: false },
    Field { col: "inspection_type", kind: Kind::Text, required: true },
    Field { col: "plan_date", kind: Kind::OptDate, required: false },
    Field { col: "inspector_name", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static EQ_INSPECTION_ACTIONS: &[Action] = &[
    Action { name: "complete", from: &["PLANNED"], to: "DONE", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["PLANNED"], to: "OVERDUE", effect: Effect::None, stamp_now: &[] },
];
static EQ_INSPECTION: BillSpec = BillSpec {
    table: "ext_eq_inspection",
    pk: "inspection_id",
    no_col: "inspection_no",
    no_letter: "EQI",
    status_col: "status",
    initial_status: "PLANNED",
    editable: &["PLANNED"],
    select: "inspection_id, inspection_no, equipment_code, equipment_name, inspection_type, plan_date, inspector_name, result, remark, status, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR inspection_no ILIKE '%' || $1 || '%' OR COALESCE(equipment_code, '') ILIKE '%' || $1 || '%' OR COALESCE(equipment_name, '') ILIKE '%' || $1 || '%' OR inspection_type ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: EQ_INSPECTION_FIELDS,
    lines: None,
    sums: &[],
    actions: EQ_INSPECTION_ACTIONS,
};

// ==================== 安灯 ====================
static ANDON_FIELDS: &[Field] = &[
    Field { col: "workshop_name", kind: Kind::Text, required: false },
    Field { col: "equipment_name", kind: Kind::Text, required: false },
    Field { col: "andon_type", kind: Kind::Text, required: true },
    Field { col: "priority", kind: Kind::Text, required: false },
    Field { col: "description", kind: Kind::Text, required: false },
    Field { col: "reported_by", kind: Kind::Text, required: false },
];
static ANDON_ACTIONS: &[Action] = &[Action { name: "close", from: &["OPEN"], to: "CLOSED", effect: Effect::None, stamp_now: &["end_time"] }];
static ANDON: BillSpec = BillSpec {
    table: "ext_mes_andon",
    pk: "andon_id",
    no_col: "andon_no",
    no_letter: "AND",
    status_col: "status",
    initial_status: "OPEN",
    editable: &["OPEN"],
    select: "andon_id, andon_no, workshop_name, equipment_name, andon_type, priority, description, reported_by, start_time, end_time, duration_minutes, status, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR andon_no ILIKE '%' || $1 || '%' OR COALESCE(workshop_name, '') ILIKE '%' || $1 || '%' OR COALESCE(equipment_name, '') ILIKE '%' || $1 || '%' OR COALESCE(description, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: ANDON_FIELDS,
    lines: None,
    sums: &[],
    actions: ANDON_ACTIONS,
};

crate::scoped_bill_api!(IPQC, ipqc_list, ipqc_get, ipqc_create, ipqc_update, ipqc_remove, ipqc_action, "qc_ipqc", "create_by");
crate::scoped_bill_api!(OQC, oqc_list, oqc_get, oqc_create, oqc_update, oqc_remove, oqc_action, "qc_oqc", "create_by");
bill_api!(
    EQ_INSPECTION,
    eqinspection_list,
    eqinspection_get,
    eqinspection_create,
    eqinspection_update,
    eqinspection_remove,
    eqinspection_action
);
bill_api!(ANDON, andon_list, andon_get, andon_create, andon_update, andon_remove, andon_action);

// ==================== Day 14：AQL 抽样计划 ====================
static SAMPLING_FIELDS: &[Field] = &[
    Field { col: "plan_name", kind: Kind::Text, required: true },
    Field { col: "material_id", kind: Kind::Int, required: false },
    Field { col: "inspection_type", kind: Kind::Text, required: false },
    Field { col: "aql", kind: Kind::Text, required: false },
    Field { col: "lot_min", kind: Kind::Num, required: false },
    Field { col: "lot_max", kind: Kind::Num, required: false },
    Field { col: "sample_size", kind: Kind::Num, required: true },
    Field { col: "accept_qty", kind: Kind::Num, required: true },
    Field { col: "reject_qty", kind: Kind::Num, required: true },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SAMPLING_LOOKUPS: &[Lookup] = &[Lookup { fk: "material_id", code_col: "material_code", name_col: "material_name", source: "material" }];
static SAMPLING: BillSpec = BillSpec {
    table: "ext_qc_sampling_plan",
    pk: "plan_id",
    no_col: "plan_code",
    no_letter: "AQL",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &["ACTIVE"],
    select: "plan_id, plan_code, plan_name, material_id, material_code, material_name, inspection_type, aql, lot_min, lot_max, sample_size, accept_qty, reject_qty, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR plan_code ILIKE '%' || $1 || '%' OR plan_name ILIKE '%' || $1 || '%' OR COALESCE(material_code, '') ILIKE '%' || $1 || '%' OR COALESCE(material_name, '') ILIKE '%' || $1 || '%' OR COALESCE(aql, '') ILIKE '%' || $1 || '%')",
    lookups: SAMPLING_LOOKUPS,
    fields: SAMPLING_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};
bill_api!(SAMPLING, sampling_list, sampling_get, sampling_create, sampling_update, sampling_remove, sampling_action);

/// Day 101：AQL 抽样计划匹配公共逻辑（`/qc/sampling-plans/resolve` 与 IQC 创建自动带入共用）：
/// 优先物料专属计划、其次通用计划（material_id 为空）；再按 lot_min 降序取最近区间。
pub(crate) async fn resolve_sampling_plan(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    material_id: Option<i64>,
    inspection_type: Option<&str>,
    lot_size: f64,
) -> Result<Option<Value>, sqlx::Error> {
    let inspection_type = inspection_type
        .map(|value| value.trim().to_uppercase())
        .filter(|value| !value.is_empty());
    let lot_size = lot_size.max(0.0);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT plan_id, plan_code, plan_name, material_id, material_code, material_name, \
            inspection_type, aql, lot_min, lot_max, sample_size, accept_qty, reject_qty, status, remark \
         FROM ext_qc_sampling_plan WHERE tenant_id = $1 AND del_flag = '0' AND status = 'ACTIVE' \
           AND (CAST($2 AS text) IS NULL OR inspection_type = 'ALL' OR inspection_type = $2) \
           AND (material_id IS NULL OR material_id = CAST($3 AS bigint)) \
           AND COALESCE(lot_min, 0) <= CAST($4 AS numeric) \
           AND (lot_max IS NULL OR lot_max >= CAST($4 AS numeric)) \
         ORDER BY CASE WHEN CAST($3 AS bigint) IS NOT NULL AND material_id = CAST($3 AS bigint) THEN 0 \
                       WHEN material_id IS NULL THEN 1 ELSE 2 END, \
                  COALESCE(lot_min, 0) DESC, plan_id DESC LIMIT 1) t",
        &[
            util::opt(tenant_id),
            inspection_type.as_deref().map(|v| v.to_string()),
            material_id.map(|value| value.to_string()),
            util::opt(format!("{lot_size:.4}")),
        ],
    )
    .await?;
    let mut plan = rows.into_iter().next();
    if let Some(p) = plan.as_mut() {
        if let Some(obj) = p.as_object_mut() {
            obj.insert("lotSize".to_string(), json!(lot_size));
        }
    }
    Ok(plan)
}

/// AQL 抽样计划匹配：GET /api/v1/erp/qc/sampling-plans/resolve?materialId=&inspectionType=&lotSize=
pub async fn sampling_resolve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let material_id = params
        .get("materialId")
        .or_else(|| params.get("material_id"))
        .and_then(|value| value.trim().parse::<i64>().ok());
    let inspection_type = params.get("inspectionType").or_else(|| params.get("inspection_type")).cloned();
    let lot_size = params
        .get("lotSize")
        .or_else(|| params.get("lot_size"))
        .and_then(|value| value.trim().parse::<f64>().ok())
        .unwrap_or(0.0)
        .max(0.0);
    let mut conn = state.pool.acquire().await?;
    let Some(plan) = resolve_sampling_plan(&mut conn, &auth.tenant_id, material_id, inspection_type.as_deref(), lot_size).await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    Ok(Json(ApiEnvelope::ok(plan)))
}


// ==================== Day 111：AQL 抽样计划联动 IPQC / OQC ====================

/// 是否显式关闭 AQL 自动匹配（`autoAql=false` / `auto_aql=false`）。
pub(crate) fn aql_auto_disabled(body: &Value) -> bool {
    match body.get("autoAql").or_else(|| body.get("auto_aql")) {
        Some(Value::Bool(false)) => true,
        Some(Value::String(text)) => matches!(text.trim(), "false" | "0" | "no"),
        Some(Value::Number(number)) => number.as_i64() == Some(0),
        _ => false,
    }
}

/// 请求体是否已显式提供有效 sampleQty（非空且非 0）。
pub(crate) fn aql_has_sample(body: &Value) -> bool {
    body.get("sampleQty")
        .or_else(|| body.get("sample_qty"))
        .is_some_and(|value| !value.is_null() && !matches!(value, Value::String(s) if s.trim().is_empty() || s.trim() == "0"))
}

/// 把匹配到的抽样方案字段写入创建请求体（sampleQty/acceptQty/rejectQty/samplingPlanId/samplingPlanCode/aql）。
pub(crate) fn apply_sampling_plan_to_body(body: &mut Value, plan: &Value) {
    if let Some(obj) = body.as_object_mut() {
        let pairs = [
            ("sample_size", "sampleQty"),
            ("accept_qty", "acceptQty"),
            ("reject_qty", "rejectQty"),
            ("plan_id", "samplingPlanId"),
            ("plan_code", "samplingPlanCode"),
            ("aql", "aql"),
        ];
        for (src, dst) in pairs {
            if let Some(value) = plan.get(src) {
                if !value.is_null() {
                    obj.insert(dst.to_string(), value.clone());
                }
            }
        }
    }
}

fn body_number(body: &Value, camel: &str, snake: &str) -> Option<f64> {
    let value = body.get(camel).or_else(|| body.get(snake))?;
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn body_string(body: &Value, camel: &str, snake: &str) -> Option<String> {
    match body.get(camel).or_else(|| body.get(snake)) {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_string()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// Day 111：IPQC 创建（AQL 抽样联动）——未显式提供 sampleQty 且未关闭 autoAql 时，
/// 按 materialId + inspectionQty(批量) 匹配 IPQC/ALL 的 ACTIVE 抽样方案，自动带入 sampleQty/acceptQty/rejectQty/samplingPlanId/samplingPlanCode/aql。
pub async fn ipqc_create_auto(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    if !aql_auto_disabled(&body) && !aql_has_sample(&body) {
        let material_id = body_string(&body, "materialId", "material_id").and_then(|v| v.parse::<i64>().ok());
        let lot_size = body_number(&body, "inspectionQty", "inspection_qty")
            .or_else(|| body_number(&body, "quantity", "lotSize"))
            .unwrap_or(0.0)
            .max(0.0);
        if let Some(material_id) = material_id {
            let mut conn = state.pool.acquire().await?;
            if let Some(plan) = resolve_sampling_plan(&mut conn, &auth.tenant_id, Some(material_id), Some("IPQC"), lot_size).await? {
                apply_sampling_plan_to_body(&mut body, &plan);
            }
        }
    }
    super::bill::create_scoped(State(state), headers, Query(query), body, &IPQC, &auth.tenant_id, &auth, "create_by").await
}

/// Day 111：OQC 创建（AQL 抽样联动）——未显式提供 sampleQty 且未关闭 autoAql 时，
/// 按 materialId + quantity(批量) 匹配 OQC/ALL 的 ACTIVE 抽样方案，自动带入抽样字段。
pub async fn oqc_create_auto(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    if !aql_auto_disabled(&body) && !aql_has_sample(&body) {
        let material_id = body_string(&body, "materialId", "material_id").and_then(|v| v.parse::<i64>().ok());
        let lot_size = body_number(&body, "quantity", "lotSize").unwrap_or(0.0).max(0.0);
        if let Some(material_id) = material_id {
            let mut conn = state.pool.acquire().await?;
            if let Some(plan) = resolve_sampling_plan(&mut conn, &auth.tenant_id, Some(material_id), Some("OQC"), lot_size).await? {
                apply_sampling_plan_to_body(&mut body, &plan);
            }
        }
    }
    super::bill::create_scoped(State(state), headers, Query(query), body, &OQC, &auth.tenant_id, &auth, "create_by").await
}

/// Day 111：IPQC AQL 判定（POST /api/v1/erp/qc/ipqc/{id}/judge）。
/// 仅 PENDING 可判定；defect <= accept_qty → PASS，否则 FAIL；缺少抽样阈值返回 qc.aql_basis_missing；
/// 同步写入 defect_qty、defect_rate（defect/sample 保留 4 位）、inspect_result、inspector_name、inspect_time。
pub async fn ipqc_judge(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    super::bill::ensure_scoped_access(conn, &state.pool, locale, &IPQC, id, &auth.tenant_id, &auth, "qc_ipqc", "create_by", "create_dept").await?;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT ipqc_id, status, sample_qty::text AS sample_qty, defect_qty::text AS defect_qty, \
            accept_qty::text AS accept_qty, reject_qty::text AS reject_qty FROM qc_ipqc \
         WHERE ipqc_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) != Some("PENDING") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let sample = parse_f64(row.get("sample_qty"));
    let accept = parse_f64(row.get("accept_qty"));
    let reject = parse_f64(row.get("reject_qty"));
    if row.get("sample_qty").map(|v| v.is_null()).unwrap_or(true) || row.get("accept_qty").map(|v| v.is_null()).unwrap_or(true) {
        return Err(util::bad(locale, "qc.aql_basis_missing"));
    }
    let defect = match body.get("defectQty").or_else(|| body.get("defect_qty")) {
        Some(value) if !value.is_null() => match value {
            Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
            Value::String(text) => text.trim().parse::<f64>().unwrap_or(f64::NAN),
            _ => f64::NAN,
        },
        _ => parse_f64(row.get("defect_qty")),
    };
    if !defect.is_finite() || defect < 0.0 || defect > sample {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let verdict = if defect <= accept { "PASS" } else { "FAIL" };
    let inspector = body_string(&body, "inspectorName", "inspector_name");
    util::exec(
        conn,
        "UPDATE qc_ipqc SET status = $2, defect_qty = CAST($3 AS numeric), \
             defect_rate = CASE WHEN COALESCE(sample_qty, 0) > 0 THEN ROUND(CAST($3 AS numeric) / sample_qty, 4) ELSE 0 END, \
             inspect_result = $4, inspector_name = COALESCE($5, inspector_name, 'AQL-AUTO'), inspect_time = now(), update_time = now() \
         WHERE ipqc_id = CAST($1 AS bigint) AND tenant_id = $6",
        &[
            util::opt(id),
            util::opt(verdict),
            util::opt(format!("{defect:.6}")),
            util::opt(verdict),
            inspector,
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let _ = reject;
    let updated = super::bill::detail(conn, locale, &IPQC, id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(updated)))
}

/// Day 111：OQC AQL 判定（POST /api/v1/erp/qc/oqc/{id}/judge）。
/// 仅 PENDING 可判定；defect <= accept_qty → PASS，否则 FAIL；写入 defect_qty、inspect_result、inspector_name、inspect_time。
pub async fn oqc_judge(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    super::bill::ensure_scoped_access(conn, &state.pool, locale, &OQC, id, &auth.tenant_id, &auth, "qc_oqc", "create_by", "create_dept").await?;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT oqc_id, status, sample_qty::text AS sample_qty, defect_qty::text AS defect_qty, \
            accept_qty::text AS accept_qty, reject_qty::text AS reject_qty FROM qc_oqc \
         WHERE oqc_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) != Some("PENDING") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let sample = parse_f64(row.get("sample_qty"));
    let accept = parse_f64(row.get("accept_qty"));
    let reject = parse_f64(row.get("reject_qty"));
    if row.get("sample_qty").map(|v| v.is_null()).unwrap_or(true) || row.get("accept_qty").map(|v| v.is_null()).unwrap_or(true) {
        return Err(util::bad(locale, "qc.aql_basis_missing"));
    }
    let defect = match body.get("defectQty").or_else(|| body.get("defect_qty")) {
        Some(value) if !value.is_null() => match value {
            Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
            Value::String(text) => text.trim().parse::<f64>().unwrap_or(f64::NAN),
            _ => f64::NAN,
        },
        _ => parse_f64(row.get("defect_qty")),
    };
    if !defect.is_finite() || defect < 0.0 || defect > sample {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let verdict = if defect <= accept { "PASS" } else { "FAIL" };
    let inspector = body_string(&body, "inspectorName", "inspector_name");
    util::exec(
        conn,
        "UPDATE qc_oqc SET status = $2, defect_qty = CAST($3 AS numeric), inspect_result = $4, \
             inspector_name = COALESCE($5, inspector_name, 'AQL-AUTO'), inspect_time = now(), update_time = now() \
         WHERE oqc_id = CAST($1 AS bigint) AND tenant_id = $6",
        &[
            util::opt(id),
            util::opt(verdict),
            util::opt(format!("{defect:.6}")),
            util::opt(verdict),
            inspector,
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let _ = reject;
    let updated = super::bill::detail(conn, locale, &OQC, id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(updated)))
}

// ==================== OEE ====================
pub async fn mes_oee(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            WITH wo AS ( \
              SELECT COALESCE(NULLIF(workshop_name, ''), 'DEFAULT') AS workshop_name, COUNT(*) AS wo_count, \
                     COALESCE(SUM(COALESCE(planned_qty, 0)), 0) AS planned_qty, \
                     COALESCE(SUM(COALESCE(completed_qty, 0)), 0) AS completed_qty, \
                     COALESCE(SUM(COALESCE(scrap_qty, 0)), 0) AS scrap_qty \
              FROM prd_work_order WHERE del_flag = '0' AND tenant_id = $1 GROUP BY 1 \
            ), dt AS ( \
              SELECT COALESCE(NULLIF(workshop_name, ''), 'DEFAULT') AS workshop_name, \
                     COALESCE(SUM(GREATEST(EXTRACT(EPOCH FROM (COALESCE(end_time, now()) - COALESCE(start_time, now()))) / 60.0, 0)), 0) AS down_min \
              FROM ext_mes_andon WHERE del_flag = '0' AND tenant_id = $1 GROUP BY 1 \
            ) \
            SELECT w.workshop_name, w.wo_count, w.planned_qty::text AS planned_qty, w.completed_qty::text AS completed_qty, \
                   w.scrap_qty::text AS scrap_qty, COALESCE(d.down_min, 0)::text AS down_min, \
                   ROUND(LEAST(1, GREATEST(0, 1 - COALESCE(d.down_min, 0) / GREATEST(w.wo_count * 480.0, 1)))::numeric, 4)::text AS availability, \
                   ROUND(LEAST(1, w.completed_qty / GREATEST(w.planned_qty, 1))::numeric, 4)::text AS performance, \
                   ROUND(LEAST(1, w.completed_qty / GREATEST(w.completed_qty + w.scrap_qty, 1))::numeric, 4)::text AS quality, \
                   ROUND((LEAST(1, GREATEST(0, 1 - COALESCE(d.down_min, 0) / GREATEST(w.wo_count * 480.0, 1))) \
                          * LEAST(1, w.completed_qty / GREATEST(w.planned_qty, 1)) \
                          * LEAST(1, w.completed_qty / GREATEST(w.completed_qty + w.scrap_qty, 1)))::numeric, 4)::text AS oee \
            FROM wo w LEFT JOIN dt d ON d.workshop_name = w.workshop_name ORDER BY w.workshop_name) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut total_wo = 0.0;
    let mut total_down = 0.0;
    let mut total_planned = 0.0;
    let mut total_completed = 0.0;
    let mut total_scrap = 0.0;
    for row in &rows {
        total_wo += parse_f64(row.get("wo_count"));
        total_down += parse_f64(row.get("down_min"));
        total_planned += parse_f64(row.get("planned_qty"));
        total_completed += parse_f64(row.get("completed_qty"));
        total_scrap += parse_f64(row.get("scrap_qty"));
    }
    let availability = if total_wo > 0.0 { (1.0 - total_down / (total_wo * 480.0)).clamp(0.0, 1.0) } else { 0.0 };
    let performance = if total_planned > 0.0 { (total_completed / total_planned).clamp(0.0, 1.0) } else { 0.0 };
    let quality = if total_completed + total_scrap > 0.0 { (total_completed / (total_completed + total_scrap)).clamp(0.0, 1.0) } else { 0.0 };
    let round4 = |value: f64| (value * 10000.0).round() / 10000.0;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": rows,
        "overall": {
            "availability": round4(availability),
            "performance": round4(performance),
            "quality": round4(quality),
            "oee": round4(availability * performance * quality),
            "workOrders": total_wo as i64,
            "plannedQty": total_planned,
            "completedQty": total_completed,
            "scrapQty": total_scrap,
            "downtimeMinutes": total_down,
        }
    }))))
}

// ==================== SPC ====================
pub async fn mes_spc(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let limit = param(&params, "limit").and_then(|v| v.parse::<i64>().ok()).unwrap_or(30).clamp(2, 200);
    let usl = param(&params, "usl").and_then(|v| v.parse::<f64>().ok()).unwrap_or(5.0);
    let lsl = param(&params, "lsl").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT ipqc_no, sample_qty::text AS sample_qty, defect_qty::text AS defect_qty \
             FROM qc_ipqc WHERE del_flag = '0' AND tenant_id = $1 AND COALESCE(sample_qty, 0) > 0 ORDER BY ipqc_id DESC LIMIT {limit}) t"
        ),
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut points: Vec<Value> = Vec::new();
    let mut rates: Vec<f64> = Vec::new();
    for row in &rows {
        let sample = parse_f64(row.get("sample_qty"));
        let defect = parse_f64(row.get("defect_qty"));
        let rate = if sample > 0.0 { (defect / sample * 100.0 * 10000.0).round() / 10000.0 } else { 0.0 };
        rates.push(rate);
        points.push(json!({
            "ipqc_no": row.get("ipqc_no"),
            "sample_qty": sample,
            "defect_qty": defect,
            "defect_rate": rate,
        }));
    }
    let n = rates.len() as f64;
    let mean = if n > 0.0 { rates.iter().sum::<f64>() / n } else { 0.0 };
    let variance = if n > 0.0 { rates.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / n } else { 0.0 };
    let sigma = variance.sqrt();
    let (ucl, lcl) = (mean + 3.0 * sigma, (mean - 3.0 * sigma).max(0.0));
    let cp = if sigma > 0.0 { (usl - lsl) / (6.0 * sigma) } else { 0.0 };
    let cpk = if sigma > 0.0 { ((usl - mean).min(mean - lsl)) / (3.0 * sigma) } else { 0.0 };
    let round4 = |value: f64| (value * 10000.0).round() / 10000.0;
    Ok(Json(ApiEnvelope::ok(json!({
        "sampleCount": rates.len(),
        "mean": round4(mean),
        "sigma": round4(sigma),
        "ucl": round4(ucl),
        "lcl": round4(lcl),
        "usl": usl,
        "lsl": lsl,
        "cp": round4(cp),
        "cpk": round4(cpk),
        "points": points,
    }))))
}

// ==================== 追溯 ====================
pub async fn mes_trace(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let batch_code = param(&params, "batchCode");
    let sn_code = param(&params, "snCode");
    let material_code = param(&params, "materialCode");
    let mut conn = state.pool.acquire().await?;
    let serials = if let Some(sn) = &sn_code {
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, material_code, material_name, batch_code, warehouse_name, status, source_doc_no, create_time \
             FROM wm_sn WHERE del_flag = '0' AND tenant_id = $1 AND sn_code ILIKE '%' || $2 || '%' ORDER BY sn_id DESC LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(sn)],
        )
        .await?
    } else if let Some(batch) = &batch_code {
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, material_code, material_name, batch_code, warehouse_name, status, source_doc_no, create_time \
             FROM wm_sn WHERE del_flag = '0' AND tenant_id = $1 AND batch_code ILIKE '%' || $2 || '%' ORDER BY sn_id DESC LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(batch)],
        )
        .await?
    } else {
        Vec::new()
    };
    let batches = if batch_code.is_some() || material_code.is_some() {
        let batch = batch_code.clone().or_else(|| material_code.clone());
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, material_id, material_code, material_name, status, quantity, received_qty, issued_qty, warehouse_name, production_date, expiry_date \
             FROM wm_batch WHERE del_flag = '0' AND tenant_id = $1 AND (batch_code ILIKE '%' || $2 || '%' OR COALESCE(material_code, '') ILIKE '%' || $2 || '%') ORDER BY batch_id DESC LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(batch.unwrap_or_default())],
        )
        .await?
    } else {
        Vec::new()
    };
    let stock_tx = if batch_code.is_some() || sn_code.is_some() || material_code.is_some() {
        let key = batch_code
            .clone()
            .or_else(|| sn_code.clone())
            .or_else(|| material_code.clone())
            .unwrap_or_default();
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT tx_id, tx_type, tx_flag, material_code, material_name, batch_code, sn_code, warehouse_name, \
                   source_doc_type, source_doc_code, tx_quantity, before_quantity, after_quantity, tx_date \
             FROM wm_material_stock_tx WHERE del_flag = '0' AND tenant_id = $1 \
               AND (COALESCE(batch_code, '') ILIKE '%' || $2 || '%' OR COALESCE(sn_code, '') ILIKE '%' || $2 || '%' OR COALESCE(material_code, '') ILIKE '%' || $2 || '%') \
             ORDER BY tx_id DESC LIMIT 50) t",
            &[util::opt(&auth.tenant_id), util::opt(&key)],
        )
        .await?
    } else {
        Vec::new()
    };
    let work_reports = if let Some(code) = &material_code {
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT report_id, report_no, wo_no, wo_name, material_code, material_name, process_name, worker_name, good_qty, scrap_qty, report_date, report_status \
             FROM prd_work_report WHERE del_flag = '0' AND tenant_id = $1 AND COALESCE(material_code, '') = $2 ORDER BY report_id DESC LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(code)],
        )
        .await?
    } else {
        Vec::new()
    };
    Ok(Json(ApiEnvelope::ok(json!({
        "query": {"batchCode": batch_code, "snCode": sn_code, "materialCode": material_code},
        "serials": serials,
        "batches": batches,
        "stockTx": stock_tx,
        "workReports": work_reports,
    }))))
}

// ==================== 标准成本差异分析 ====================
pub async fn cost_standard_variance(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT m.material_id, m.material_code, m.material_name, \
                   COALESCE(m.standard_cost, 0)::text AS standard_cost, \
                   COALESCE(AVG(l.unit_price), COALESCE(m.standard_cost, 0))::text AS actual_cost, \
                   (COALESCE(AVG(l.unit_price), COALESCE(m.standard_cost, 0)) - COALESCE(m.standard_cost, 0))::text AS variance_unit, \
                   CASE WHEN COALESCE(m.standard_cost, 0) > 0 \
                        THEN ROUND((COALESCE(AVG(l.unit_price), COALESCE(m.standard_cost, 0)) - m.standard_cost) / m.standard_cost * 100, 2) \
                        ELSE 0 END::text AS variance_rate, \
                   COUNT(l.line_id) AS purchase_lines, COALESCE(SUM(l.quantity), 0)::text AS purchase_qty \
            FROM bd_material m \
            LEFT JOIN pu_invoice_line l ON l.material_id = m.material_id AND l.del_flag = '0' AND l.tenant_id = m.tenant_id \
            WHERE m.del_flag = '0' AND m.tenant_id = $1 AND COALESCE(m.standard_cost, 0) > 0 \
            GROUP BY m.material_id, m.material_code, m.material_name, m.standard_cost \
            ORDER BY ABS(CASE WHEN m.standard_cost > 0 THEN COALESCE(AVG(l.unit_price), m.standard_cost) - m.standard_cost ELSE 0 END) DESC, m.material_code NULLS LAST \
            LIMIT 100) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut total_variance_abs = 0.0;
    let mut favorable = 0i64;
    let mut unfavorable = 0i64;
    for item in &items {
        let variance = parse_f64(item.get("variance_unit"));
        total_variance_abs += variance.abs();
        if variance > 0.0 {
            unfavorable += 1;
        } else if variance < 0.0 {
            favorable += 1;
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "summary": {
            "materialCount": items.len(),
            "favorableCount": favorable,
            "unfavorableCount": unfavorable,
            "totalAbsVariance": (total_variance_abs * 100.0).round() / 100.0,
        }
    }))))
}

// ==================== APS 甘特 / 能力日历 ====================
async fn schedule_plan_row(
    conn: &mut sqlx::PgConnection,
    locale: hede_ERP_common::i18n::Locale,
    plan_id: i64,
    tenant: &str,
) -> Result<Value, crate::error::ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT plan_id, plan_no, plan_name, start_date, horizon_days, strategy, workshop_name, status, remark \
         FROM prd_schedule_plan WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(plan_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn schedule_gantt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(plan_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let plan = schedule_plan_row(&mut conn, locale, plan_id, &auth.tenant_id).await?;
    let tasks = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT task_id, plan_id, wo_id, wo_no, material_code, material_name, process_name, \
               resource_type, resource_name, setup_hours, process_hours, start_time, end_time, duration_days, seq_num \
         FROM prd_schedule_task WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' \
         ORDER BY start_time NULLS LAST, task_id) t",
        &[util::opt(plan_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut lanes_map: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for task in &tasks {
        let lane = task
            .get("resource_name")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .unwrap_or("DEFAULT")
            .to_string();
        lanes_map.entry(lane).or_default().push(task.clone());
    }
    let lanes: Vec<Value> = lanes_map
        .into_iter()
        .map(|(resource_name, lane_tasks)| json!({"resource_name": resource_name, "tasks": lane_tasks}))
        .collect();
    Ok(Json(ApiEnvelope::ok(json!({
        "plan": plan,
        "tasks": tasks,
        "lanes": lanes,
        "taskCount": tasks.len(),
    }))))
}

pub async fn schedule_capacity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(plan_id): Path<i64>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let days = param(&params, "days").and_then(|v| v.parse::<i64>().ok()).unwrap_or(7).clamp(1, 31);
    let mut conn = state.pool.acquire().await?;
    let plan = schedule_plan_row(&mut conn, locale, plan_id, &auth.tenant_id).await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT COALESCE(resource_name, 'DEFAULT') AS resource_name, \
               start_time::date::text AS day, \
               COALESCE(SUM(COALESCE(setup_hours, 0) + COALESCE(process_hours, 0)), 0)::text AS hours \
         FROM prd_schedule_task WHERE plan_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND start_time IS NOT NULL \
         GROUP BY 1, 2) t",
        &[util::opt(plan_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut load_by_day: BTreeMap<String, f64> = BTreeMap::new();
    let mut resources_by_day: BTreeMap<String, std::collections::HashSet<String>> = BTreeMap::new();
    let mut all_resources: std::collections::HashSet<String> = std::collections::HashSet::new();
    for row in &rows {
        let day = row.get("day").and_then(Value::as_str).unwrap_or("").to_string();
        let resource = row.get("resource_name").and_then(Value::as_str).unwrap_or("DEFAULT").to_string();
        *load_by_day.entry(day.clone()).or_insert(0.0) += parse_f64(row.get("hours"));
        resources_by_day.entry(day).or_default().insert(resource.clone());
        all_resources.insert(resource);
    }
    let today = chrono::Utc::now().date_naive();
    let mut items = Vec::new();
    for offset in 0..days {
        let day = (today + chrono::Duration::days(offset)).format("%Y-%m-%d").to_string();
        let load = *load_by_day.get(&day).unwrap_or(&0.0);
        let resources = resources_by_day.get(&day).map(|s| s.len()).unwrap_or(0).max(1);
        let capacity = resources as f64 * 8.0;
        let utilization = if capacity > 0.0 { (load / capacity * 100.0).round() / 100.0 } else { 0.0 };
        items.push(json!({
            "date": day,
            "resources": resources,
            "capacity_hours": capacity,
            "load_hours": (load * 100.0).round() / 100.0,
            "utilization": utilization,
        }));
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "plan": plan,
        "days": days,
        "resourceCount": all_resources.len().max(1),
        "items": items,
        "taskDays": load_by_day.keys().cloned().collect::<Vec<_>>(),
    }))))
}

// ---------------------------------------------------------------------------
// Day 13：设备保养计划自动生成
// ---------------------------------------------------------------------------

fn parse_date_prefix(text: &str) -> Option<chrono::NaiveDate> {
    let prefix: String = text.chars().take(10).collect();
    chrono::NaiveDate::parse_from_str(&prefix, "%Y-%m-%d").ok()
}

fn body_i64(value: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(raw) = value.get(*key) {
            if let Some(number) = raw.as_i64() {
                return Some(number);
            }
            if let Some(text) = raw.as_str() {
                if let Ok(parsed) = text.trim().parse::<i64>() {
                    return Some(parsed);
                }
            }
        }
    }
    None
}

/// 设备保养/点检自动生成：POST /api/v1/erp/eq/inspections/auto-generate
/// 依据设备 `inspection_items` 周期（或请求体 cycleDays，默认 30 天）与上次完成日期推算下次到期日，
/// 在 horizonDays（默认 7 天）内到期且尚无 PLANNED 记录的设备自动生成 PLANNED 点检单（幂等）。
pub async fn eqinspection_auto_generate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let horizon_days = body_i64(&body, &["horizonDays", "horizon_days"]).unwrap_or(7).clamp(0, 365);
    let cycle_override = body_i64(&body, &["cycleDays", "cycle_days"]).filter(|value| *value > 0);
    let inspection_type = body
        .get("inspectionType")
        .or_else(|| body.get("inspection_type"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("ROUTINE")
        .to_string();
    let today = chrono::Utc::now().date_naive();
    let horizon = today + chrono::Duration::days(horizon_days);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let equipments = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT e.equipment_id, e.equipment_code, e.equipment_name, e.status, \
            e.inspection_items::text AS inspection_items, e.last_inspection::text AS last_inspection, \
            (SELECT MAX(i.plan_date) FROM ext_eq_inspection i WHERE i.equipment_id = e.equipment_id AND i.tenant_id = e.tenant_id \
               AND i.del_flag = '0' AND i.status = 'DONE')::text AS last_done_date, \
            EXISTS (SELECT 1 FROM ext_eq_inspection i WHERE i.equipment_id = e.equipment_id AND i.tenant_id = e.tenant_id \
               AND i.del_flag = '0' AND i.status = 'PLANNED') AS has_planned \
         FROM eq_equipment e WHERE e.tenant_id = $1 AND e.del_flag = '0' \
           AND COALESCE(e.status, 'ACTIVE') NOT IN ('SCRAPPED', 'RETIRED') \
         ORDER BY e.equipment_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let mut created: Vec<Value> = Vec::new();
    let mut skipped = 0i64;
    for equipment in &equipments {
        if equipment.get("has_planned").and_then(Value::as_bool).unwrap_or(false) {
            skipped += 1;
            continue;
        }
        let equipment_id = equipment.get("equipment_id").and_then(util::value_as_i64).unwrap_or(0);
        let equipment_code = equipment.get("equipment_code").and_then(Value::as_str).unwrap_or("").to_string();
        let equipment_name = equipment.get("equipment_name").and_then(Value::as_str).unwrap_or("").to_string();
        // 周期优先级：请求体 cycleDays > 设备 inspection_items 中的周期字段 > 默认 30 天
        let mut cycle_days = cycle_override;
        if cycle_days.is_none() {
            if let Some(text) = equipment.get("inspection_items").and_then(Value::as_str) {
                if let Ok(parsed) = serde_json::from_str::<Value>(text) {
                    for key in ["cycleDays", "cycle_days", "intervalDays", "interval_days"] {
                        if let Some(value) = parsed.get(key).and_then(|item| {
                            item.as_i64()
                                .or_else(|| item.as_str().and_then(|text| text.trim().parse::<i64>().ok()))
                        }) {
                            if value > 0 {
                                cycle_days = Some(value);
                                break;
                            }
                        }
                    }
                }
            }
        }
        let cycle = cycle_days.unwrap_or(30).clamp(1, 3650);
        let mut last_done = equipment
            .get("last_done_date")
            .and_then(Value::as_str)
            .and_then(parse_date_prefix);
        if last_done.is_none() {
            if let Some(text) = equipment.get("last_inspection").and_then(Value::as_str) {
                if let Ok(parsed) = serde_json::from_str::<Value>(text) {
                    for key in ["date", "lastDate", "last_date", "doneDate", "done_date"] {
                        if let Some(value) = parsed.get(key).and_then(Value::as_str).and_then(parse_date_prefix) {
                            last_done = Some(value);
                            break;
                        }
                    }
                }
            }
        }
        let due = last_done.map(|date| date + chrono::Duration::days(cycle)).unwrap_or(today);
        if due > horizon {
            skipped += 1;
            continue;
        }
        let inspection_id = util::next_id(conn, "ext_eq_inspection", "inspection_id").await?;
        let prefix = format!("EQI{}", chrono::Utc::now().format("%Y%m%d"));
        let inspection_no = util::next_doc_no(conn, "ext_eq_inspection", "inspection_no", &prefix).await?;
        let plan_date = due.format("%Y-%m-%d").to_string();
        let items_json = equipment
            .get("inspection_items")
            .and_then(Value::as_str)
            .unwrap_or("[]")
            .to_string();
        util::exec(
            conn,
            "INSERT INTO ext_eq_inspection (inspection_id, inspection_no, tenant_id, equipment_id, equipment_code, equipment_name, \
                inspection_type, plan_date, items_json, remark, status, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS date), $9, $10, 'PLANNED', CAST($11 AS bigint), now(), now(), '0')",
            &[
                util::opt(inspection_id),
                util::opt(&inspection_no),
                util::opt(&auth.tenant_id),
                util::opt(equipment_id),
                util::opt(&equipment_code),
                util::opt(&equipment_name),
                util::opt(&inspection_type),
                util::opt(&plan_date),
                util::opt(&items_json),
                util::opt("AUTO"),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        created.push(json!({
            "inspection_id": inspection_id,
            "inspection_no": inspection_no,
            "equipment_id": equipment_id,
            "equipment_code": equipment_code,
            "equipment_name": equipment_name,
            "inspection_type": inspection_type,
            "plan_date": plan_date,
            "due_date": plan_date,
            "cycle_days": cycle,
        }));
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "generated": created.len(),
        "skipped": skipped,
        "horizonDays": horizon_days,
        "items": created,
    }))))
}

#[allow(dead_code)]
fn _keep_status(_: StatusCode) {}
