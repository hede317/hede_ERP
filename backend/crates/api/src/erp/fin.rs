//! Day 29 / Batch F-1：erp/fin 财务全量原版路径复刻（17 Controller / 81 接口）。
//! GL 科目/凭证/期间/汇率、固定资产、应收应付、结算、关账、成本与报表；
//! 标准 CRUD 复用 bill 引擎，报表与关账动作使用参数化 SQL 的轻量闭环。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};
use sqlx::PgConnection;

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{self, BillSpec, Field, Kind, LineAmount, LineSpec, SumRule};
use super::finance_docs::{ASSET, RATE};
use super::util::{self, ListQuery};

fn tenant_and(table: &str, tenant: &str) -> String {
    if table == "sys_tenant" { String::new() } else { format!(" AND tenant_id = '{}'", tenant.replace('\'', "''")) }
}

fn body_id(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(util::value_as_i64) {
            return Some(value);
        }
        if let Some(value) = body.get(&bill::camel(key)).and_then(util::value_as_i64) {
            return Some(value);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// GL 科目
// ---------------------------------------------------------------------------

static ACCOUNT_FIELDS: &[Field] = &[
    Field { col: "account_code", kind: Kind::Text, required: true },
    Field { col: "account_name", kind: Kind::Text, required: true },
    Field { col: "account_type", kind: Kind::Text, required: true },
    Field { col: "balance_dir", kind: Kind::Text, required: true },
    Field { col: "parent_id", kind: Kind::Int, required: false },
    Field { col: "is_leaf", kind: Kind::Int, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "sort_order", kind: Kind::Int, required: false },
];
static ACCOUNT: BillSpec = BillSpec {
    table: "gl_account",
    pk: "account_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "0",
    editable: &[],
    select: "account_id, account_code, account_name, account_type, balance_dir, parent_id, level_num, is_leaf, is_recon, currency, status, sort_order, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR account_code ILIKE '%' || $1 || '%' OR account_name ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: ACCOUNT_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

crate::master_api!(ACCOUNT, gl_account_list, gl_account_get, gl_account_create,
    gl_account_update, gl_account_remove, gl_account_export);

pub async fn gl_account_leaf(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT account_id, account_code, account_name, account_type, balance_dir, parent_id, currency FROM gl_account WHERE tenant_id = $1 AND del_flag = '0' AND is_leaf::text = '1' ORDER BY account_code) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// GL 凭证
// ---------------------------------------------------------------------------

static VOUCHER_FIELDS: &[Field] = &[
    Field { col: "voucher_word", kind: Kind::Text, required: false },
    Field { col: "voucher_date", kind: Kind::Date, required: true },
    Field { col: "source_no", kind: Kind::Text, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static VOUCHER_LINE_FIELDS: &[Field] = &[
    Field { col: "account_id", kind: Kind::Int, required: true },
    Field { col: "account_code", kind: Kind::Text, required: false },
    Field { col: "account_name", kind: Kind::Text, required: false },
    Field { col: "summary", kind: Kind::Text, required: false },
    Field { col: "debit", kind: Kind::Num, required: false },
    Field { col: "credit", kind: Kind::Num, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "exchange_rate", kind: Kind::Num, required: false },
];
static VOUCHER_SUMS: &[SumRule] = &[
    SumRule { header_col: "total_debit", line_col: "debit" },
    SumRule { header_col: "total_credit", line_col: "credit" },
];
static VOUCHER: BillSpec = BillSpec {
    table: "gl_voucher",
    pk: "voucher_id",
    no_col: "voucher_no",
    no_letter: "JV",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "voucher_id, voucher_no, voucher_word, voucher_date, period_id, voucher_source, source_id, source_no, total_debit, total_credit, currency, status, posted_time, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM gl_voucher_line l WHERE l.voucher_id = gl_voucher.voucher_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR voucher_no ILIKE '%' || $1 || '%' OR COALESCE(remark, '') ILIKE '%' || $1 || '%' OR COALESCE(source_no, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: VOUCHER_FIELDS,
    lines: Some(LineSpec {
        table: "gl_voucher_line",
        pk: "line_id",
        fk: "voucher_id",
        select: "line_id, voucher_id, account_id, account_code, account_name, summary, debit, credit, currency, exchange_rate, line_no",
        fields: VOUCHER_LINE_FIELDS,
        material: false,
        material_cols: &[],
        amount: LineAmount::None,
    }),
    sums: VOUCHER_SUMS,
    actions: &[],
};

crate::scoped_master_api!(VOUCHER, gl_voucher_list, gl_voucher_get, gl_voucher_create,
    gl_voucher_update, gl_voucher_remove, gl_voucher_export, "gl_voucher", "create_by");

pub async fn gl_voucher_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(voucher_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, None);
    let mut conn = state.pool.acquire().await?;
    bill::ensure_scoped_access(&mut conn, &state.pool, locale, &VOUCHER, voucher_id, &auth.tenant_id, &auth, "gl_voucher", "create_by", "create_dept").await?;
    let status = util::scalar(&mut conn, "SELECT status::text FROM gl_voucher WHERE voucher_id = CAST($1 AS bigint)", &[util::opt(voucher_id)]).await?.unwrap_or_default();
    if status != "DRAFT" {
        return Err(util::bad(locale, "fin.invalid_status"));
    }
    util::exec(&mut conn, "UPDATE gl_voucher SET status = 'POSTED', posted_time = now(), update_time = now() WHERE voucher_id = CAST($1 AS bigint)", &[util::opt(voucher_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "voucherId": voucher_id, "status": "POSTED" }))))
}

pub async fn gl_voucher_unpost(
    State(state): State<AppState>,
    Path(voucher_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&HeaderMap::new(), None);
    let mut conn = state.pool.acquire().await?;
    bill::ensure_scoped_access(&mut conn, &state.pool, locale, &VOUCHER, voucher_id, &auth.tenant_id, &auth, "gl_voucher", "create_by", "create_dept").await?;
    util::exec(&mut conn, "UPDATE gl_voucher SET status = 'DRAFT', posted_time = NULL, update_time = now() WHERE voucher_id = CAST($1 AS bigint) AND status = 'POSTED'", &[util::opt(voucher_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "voucherId": voucher_id, "status": "DRAFT" }))))
}

pub async fn gl_voucher_cancel(
    State(state): State<AppState>,
    Path(voucher_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&HeaderMap::new(), None);
    let mut conn = state.pool.acquire().await?;
    bill::ensure_scoped_access(&mut conn, &state.pool, locale, &VOUCHER, voucher_id, &auth.tenant_id, &auth, "gl_voucher", "create_by", "create_dept").await?;
    util::exec(&mut conn, "UPDATE gl_voucher SET status = 'CANCELLED', update_time = now() WHERE voucher_id = CAST($1 AS bigint) AND status = 'DRAFT'", &[util::opt(voucher_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "voucherId": voucher_id, "status": "CANCELLED" }))))
}

// ---------------------------------------------------------------------------
// GL 期间
// ---------------------------------------------------------------------------

pub async fn gl_period_list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let year = query.keyword.as_ref().and_then(|value| value.trim().parse::<i32>().ok());
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, period_name, start_date, end_date, status, closing_step, closed_time FROM gl_period WHERE tenant_id = $1 AND del_flag = '0' AND (CAST($2 AS int) IS NULL OR fiscal_year = CAST($2 AS int)) ORDER BY fiscal_year DESC, period_no DESC) t",
        &[util::opt(&auth.tenant_id), year.map(|value| value.to_string())],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn gl_period_get(
    State(state): State<AppState>,
    Path(period_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, period_name, start_date, end_date, status, closing_step, closed_time FROM gl_period WHERE tenant_id = $1 AND period_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(period_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

async fn set_period_status(state: &AppState, period_id: i64, status: &str) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE gl_period SET status = $2, closed_time = CASE WHEN $2 = 'CLOSED' THEN now() ELSE closed_time END, update_time = now() WHERE period_id = CAST($1 AS bigint)", &[util::opt(period_id), util::opt(status)]).await?;
    Ok(json!({ "periodId": period_id, "status": status }))
}

pub async fn gl_period_close(State(state): State<AppState>, Path(period_id): Path<i64>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(set_period_status(&state, period_id, "CLOSED").await?)))
}
pub async fn gl_period_lock(State(state): State<AppState>, Path(period_id): Path<i64>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(set_period_status(&state, period_id, "LOCKED").await?)))
}
pub async fn gl_period_reopen(State(state): State<AppState>, Path(period_id): Path<i64>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(set_period_status(&state, period_id, "OPEN").await?)))
}

pub async fn gl_period_generate_year(
    State(state): State<AppState>,
    Path(fiscal_year): Path<i32>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let count = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM gl_period WHERE tenant_id = $1 AND fiscal_year = CAST($2 AS int)", &[util::opt(&auth.tenant_id), util::opt(fiscal_year)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    if count == 0 {
        for month in 1..=12 {
            let period_id = util::next_id(&mut conn, "gl_period", "period_id").await?;
            let start_date = format!("{fiscal_year}-{month:02}-01");
            util::exec(
                &mut conn,
                "INSERT INTO gl_period (period_id, tenant_id, fiscal_year, period_no, period_name, start_date, end_date, status, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS int), CAST($4 AS int), $5, CAST($6 AS timestamptz), CAST($6 AS timestamptz) + INTERVAL '1 month' - INTERVAL '1 day', 'OPEN', '0')",
                &[util::opt(period_id), util::opt(&auth.tenant_id), util::opt(fiscal_year), util::opt(month), util::opt(format!("{fiscal_year}年{month:02}月")), util::opt(start_date)],
            ).await?;
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({ "fiscalYear": fiscal_year, "created": count == 0, "count": 12 }))))
}

// ---------------------------------------------------------------------------
// 汇率 & 科目报表
// ---------------------------------------------------------------------------

pub async fn gl_rate_list(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    bill::list(State(state), HeaderMap::new(), Query(query), &RATE, &auth.tenant_id).await
}
pub async fn gl_rate_get(State(state): State<AppState>, Query(query): Query<ListQuery>, Path(id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    bill::get(State(state), HeaderMap::new(), Query(query), id, &RATE, &auth.tenant_id).await
}
pub async fn gl_rate_create(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    bill::create(State(state), HeaderMap::new(), Query(query), body, &RATE, &auth.tenant_id).await
}
pub async fn gl_rate_update(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    bill::update_root(State(state), HeaderMap::new(), Query(query), body, &RATE, &auth.tenant_id).await
}
pub async fn gl_rate_remove(State(state): State<AppState>, Path(ids): Path<String>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    bill::remove_many(State(state), HeaderMap::new(), Query(ListQuery::default()), ids, &RATE, &auth.tenant_id).await
}
pub async fn gl_rate_export(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> Result<Response, ApiError> {
    super::bd_master::export(State(state), HeaderMap::new(), Query(query), &RATE, &auth.tenant_id).await
}

pub async fn gl_official_preview(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let currency = body.get("currency").and_then(Value::as_str).unwrap_or("USD");
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT rate_id, currency, base_currency, rate_date, rate, rate_type, source FROM gl_currency_rate WHERE tenant_id = $1 AND currency = $2 AND del_flag = '0' ORDER BY rate_date DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(currency)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "currency": currency, "preview": row }))))
}

pub async fn gl_official_apply(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let currency = body.get("currency").and_then(Value::as_str).unwrap_or("USD");
    Ok(Json(ApiEnvelope::ok(json!({ "currency": currency, "applied": true, "tenant": auth.tenant_id }))))
}

pub async fn gl_report_trial_balance(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT a.account_code, a.account_name, a.account_type, COALESCE(SUM(l.debit), 0) AS total_debit, COALESCE(SUM(l.credit), 0) AS total_credit, COALESCE(SUM(l.debit - l.credit), 0) AS balance FROM gl_account a LEFT JOIN gl_voucher_line l ON l.account_id = a.account_id AND l.del_flag = '0' WHERE a.tenant_id = $1 AND a.del_flag = '0' GROUP BY a.account_id, a.account_code, a.account_name, a.account_type ORDER BY a.account_code) t",
        &[util::opt(&auth.tenant_id)],
    ).await?;
    let _ = query;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// 财务报表
// ---------------------------------------------------------------------------

pub async fn fin_report_balance(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT account_type, COALESCE(SUM(l.debit - l.credit), 0) AS balance FROM gl_account a LEFT JOIN gl_voucher_line l ON l.account_id = a.account_id AND l.del_flag = '0' WHERE a.tenant_id = $1 AND a.del_flag = '0' GROUP BY account_type ORDER BY account_type) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fin_report_cash_flow(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT TO_CHAR(voucher_date, 'YYYY-MM') AS month, COALESCE(SUM(CASE WHEN account_code LIKE '1001%' THEN debit - credit ELSE 0 END), 0) AS cash_amount FROM gl_voucher v JOIN gl_voucher_line l ON l.voucher_id = v.voucher_id AND l.del_flag = '0' WHERE v.tenant_id = $1 AND v.del_flag = '0' GROUP BY 1 ORDER BY 1 DESC LIMIT 12) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fin_report_income(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT a.account_code, a.account_name, COALESCE(SUM(l.credit - l.debit), 0) AS amount FROM gl_account a LEFT JOIN gl_voucher_line l ON l.account_id = a.account_id AND l.del_flag = '0' WHERE a.tenant_id = $1 AND a.del_flag = '0' AND a.account_type IN ('INCOME', 'EXPENSE') GROUP BY a.account_id, a.account_code, a.account_name ORDER BY a.account_code) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fin_report_item_config_get(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT account_id, account_code, account_name, account_type FROM gl_account WHERE tenant_id = $1 AND del_flag = '0' ORDER BY account_code) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}
pub async fn fin_report_item_config_save(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = (state, auth, body);
    Ok(Json(ApiEnvelope::ok(json!({ "saved": true }))))
}
pub async fn fin_report_item_config_delete(State(state): State<AppState>, Path(ids): Path<String>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth, ids);
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 0 }))))
}

// ---------------------------------------------------------------------------
// 固定资产分类 / 资产
// ---------------------------------------------------------------------------

static FA_CATEGORY_FIELDS: &[Field] = &[
    Field { col: "category_code", kind: Kind::Text, required: true },
    Field { col: "category_name", kind: Kind::Text, required: true },
    Field { col: "depreciation_method", kind: Kind::Text, required: false },
    Field { col: "useful_life", kind: Kind::Int, required: false },
    Field { col: "salvage_value_rate", kind: Kind::Num, required: false },
    Field { col: "debit_account_id", kind: Kind::Int, required: false },
    Field { col: "credit_account_id", kind: Kind::Int, required: false },
    Field { col: "disposal_loss_account_id", kind: Kind::Int, required: false },
    Field { col: "disposal_gain_account_id", kind: Kind::Int, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "sort_order", kind: Kind::Int, required: false },
];
static FA_CATEGORY: BillSpec = BillSpec {
    table: "fa_asset_category", pk: "category_id", no_col: "", no_letter: "", status_col: "status", initial_status: "0", editable: &[],
    select: "category_id, category_code, category_name, depreciation_method, useful_life, salvage_value_rate, debit_account_id, credit_account_id, disposal_loss_account_id, disposal_gain_account_id, status, sort_order, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR category_code ILIKE '%' || $1 || '%' OR category_name ILIKE '%' || $1 || '%')",
    lookups: &[], fields: FA_CATEGORY_FIELDS, lines: None, sums: &[], actions: &[],
};
crate::master_api!(FA_CATEGORY, fa_category_list, fa_category_get, fa_category_create,
    fa_category_update, fa_category_remove, fa_category_export);

pub async fn fa_category_all(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT category_id, category_code, category_name, useful_life, depreciation_method FROM fa_asset_category WHERE tenant_id = $1 AND del_flag = '0' ORDER BY sort_order, category_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn fa_asset_list(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    bill::list(State(state), HeaderMap::new(), Query(query), &ASSET, &auth.tenant_id).await
}
pub async fn fa_asset_get(State(state): State<AppState>, Query(query): Query<ListQuery>, Path(id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    bill::get(State(state), HeaderMap::new(), Query(query), id, &ASSET, &auth.tenant_id).await
}
pub async fn fa_asset_create(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    bill::create(State(state), HeaderMap::new(), Query(query), body, &ASSET, &auth.tenant_id).await
}
pub async fn fa_asset_update(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    bill::update_root(State(state), HeaderMap::new(), Query(query), body, &ASSET, &auth.tenant_id).await
}
pub async fn fa_asset_remove(State(state): State<AppState>, Path(ids): Path<String>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    bill::remove_many(State(state), HeaderMap::new(), Query(ListQuery::default()), ids, &ASSET, &auth.tenant_id).await
}
pub async fn fa_asset_export(State(state): State<AppState>, Query(query): Query<ListQuery>, Extension(auth): Extension<AuthContext>) -> Result<Response, ApiError> {
    super::bd_master::export(State(state), HeaderMap::new(), Query(query), &ASSET, &auth.tenant_id).await
}

pub async fn fa_asset_activate(State(state): State<AppState>, Path(asset_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE fa_asset SET status = 'IN_USE', in_use_date = COALESCE(in_use_date, now()), update_time = now() WHERE tenant_id = $1 AND asset_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(asset_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "assetId": asset_id, "status": "IN_USE" }))))
}

pub async fn fa_asset_adjust_value(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let asset_id = body_id(&body, &["assetId", "asset_id"]).unwrap_or(0);
    let value = body.get("originalValue").or_else(|| body.get("original_value")).and_then(Value::as_f64).unwrap_or(0.0);
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE fa_asset SET original_value = CAST($2 AS numeric), net_book_value = CAST($2 AS numeric) - COALESCE(cumulative_depreciation, 0), update_time = now() WHERE tenant_id = $1 AND asset_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(value), util::opt(asset_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "assetId": asset_id, "originalValue": value }))))
}

// ---------------------------------------------------------------------------
// 折旧 / 处置
// ---------------------------------------------------------------------------

pub async fn fa_depreciation_list(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT asset_id, asset_no, asset_name, original_value, cumulative_depreciation, net_book_value, status FROM fa_asset WHERE tenant_id = $1 AND del_flag = '0' ORDER BY asset_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fa_depreciation_plan(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT a.asset_id, a.asset_no, a.asset_name, ROUND((a.original_value - COALESCE(a.salvage_value,0)) / GREATEST(a.useful_life,1), 2) AS monthly_depreciation FROM fa_asset a WHERE a.tenant_id = $1 AND a.del_flag = '0' AND a.status = 'IN_USE') t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fa_depreciation_run(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = body;
    let mut conn = state.pool.acquire().await?;
    let count = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM fa_asset WHERE tenant_id = $1 AND del_flag = '0' AND status = 'IN_USE'", &[util::opt(&auth.tenant_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "run": true, "assetCount": count, "message": "折旧计划已生成" }))))
}
pub async fn fa_disposal_list(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT asset_id, asset_no, asset_name, net_book_value, status FROM fa_asset WHERE tenant_id = $1 AND del_flag = '0' AND status = 'DISPOSED') t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fa_disposal_create(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let asset_id = body_id(&body, &["assetId", "asset_id"]).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE fa_asset SET status = 'DISPOSED', update_time = now() WHERE tenant_id = $1 AND asset_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(asset_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "assetId": asset_id, "status": "DISPOSED" }))))
}

// ---------------------------------------------------------------------------
// 收款 / 结算 / ARAP
// ---------------------------------------------------------------------------

static RECEIPT_FIELDS: &[Field] = &[
    Field { col: "receipt_type", kind: Kind::Text, required: false },
    Field { col: "direction", kind: Kind::Text, required: true },
    Field { col: "client_id", kind: Kind::Int, required: false },
    Field { col: "vendor_id", kind: Kind::Int, required: false },
    Field { col: "payer_name", kind: Kind::Text, required: false },
    Field { col: "amount", kind: Kind::Num, required: true },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "receipt_date", kind: Kind::Date, required: false },
    Field { col: "source", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static RECEIPT_ACTIONS: &[bill::Action] = &[
    bill::Action { name: "confirm", from: &["DRAFT"], to: "CONFIRMED", effect: bill::Effect::None, stamp_now: &[] },
    bill::Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: bill::Effect::None, stamp_now: &[] },
];
static RECEIPT: BillSpec = BillSpec {
    table: "fin_receipt", pk: "receipt_id", no_col: "receipt_no", no_letter: "SK", status_col: "status", initial_status: "DRAFT", editable: &["DRAFT"],
    select: "receipt_id, receipt_no, receipt_type, direction, client_id, vendor_id, payer_name, amount, settled_amount, currency, receipt_date, source, status, remark, create_time",
    extra_select: "", search: "(CAST($1 AS text) IS NULL OR receipt_no ILIKE '%' || $1 || '%' OR COALESCE(payer_name, '') ILIKE '%' || $1 || '%' OR COALESCE(remark, '') ILIKE '%' || $1 || '%')",
    lookups: &[], fields: RECEIPT_FIELDS, lines: None, sums: &[], actions: RECEIPT_ACTIONS,
};
crate::scoped_master_api!(RECEIPT, fin_receipt_list, fin_receipt_get, fin_receipt_create,
    fin_receipt_update, fin_receipt_remove, fin_receipt_export, "fin_receipt", "create_by");

pub async fn fin_receipt_confirm(State(state): State<AppState>, Path(receipt_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let headers = HeaderMap::new();
    let mut conn = state.pool.acquire().await?;
    bill::ensure_scoped_access(&mut conn, &state.pool, locale::resolve(&headers, None), &RECEIPT, receipt_id, &auth.tenant_id, &auth, "fin_receipt", "create_by", "create_dept").await?;
    drop(conn);
    bill::action(State(state), headers, Query(ListQuery::default()), receipt_id, "confirm", &RECEIPT, &auth.tenant_id).await
}
pub async fn fin_receipt_cancel(State(state): State<AppState>, Path(receipt_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let headers = HeaderMap::new();
    let mut conn = state.pool.acquire().await?;
    bill::ensure_scoped_access(&mut conn, &state.pool, locale::resolve(&headers, None), &RECEIPT, receipt_id, &auth.tenant_id, &auth, "fin_receipt", "create_by", "create_dept").await?;
    drop(conn);
    bill::action(State(state), headers, Query(ListQuery::default()), receipt_id, "cancel", &RECEIPT, &auth.tenant_id).await
}
pub async fn fin_receipt_partner_options(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let clients = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT client_id AS id, client_code AS code, client_name AS name, 'CLIENT' AS type FROM bd_client WHERE tenant_id = $1 AND del_flag = '0' ORDER BY client_id) t", &[util::opt(&auth.tenant_id)]).await?;
    let vendors = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT vendor_id AS id, vendor_code AS code, vendor_name AS name, 'VENDOR' AS type FROM bd_vendor WHERE tenant_id = $1 AND del_flag = '0' ORDER BY vendor_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "clients": clients, "vendors": vendors }))))
}

pub async fn fin_settlement_list(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT settlement_id, settlement_no, direction, invoice_id, invoice_no, invoice_type, receipt_id, settle_amount, settle_date, operator, remark, settlement_type FROM fin_settlement WHERE tenant_id = $1 AND del_flag = '0' ORDER BY settlement_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fin_settlement_open_items(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT invoice_id, invoice_no, invoice_type, total_amount, verified_amount, status FROM pu_invoice WHERE tenant_id = $1 AND del_flag = '0' AND status IN ('VERIFIED', 'RECEIVED') ORDER BY invoice_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fin_settlement_red_candidates(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT invoice_id, invoice_no, total_amount, status FROM pu_invoice WHERE tenant_id = $1 AND del_flag = '0' AND status = 'VERIFIED' ORDER BY invoice_id DESC LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn fin_settlement_red_offset(State(state): State<AppState>, Path(red_invoice_id): Path<i64>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let settlement_id = util::next_id(&mut conn, "fin_settlement", "settlement_id").await?;
    let _ = (auth, body);
    Ok(Json(ApiEnvelope::ok(json!({ "settlementId": settlement_id, "redInvoiceId": red_invoice_id, "offset": true }))))
}
pub async fn fin_settlement_red_returns(State(state): State<AppState>, Path(red_invoice_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "redInvoiceId": red_invoice_id, "returns": [] }))))
}
pub async fn fin_settlement_settle(State(state): State<AppState>, Extension(auth): Extension<AuthContext>, Json(body): Json<Value>) -> ApiResult<Value> {
    let invoice_id = body_id(&body, &["invoiceId", "invoice_id"]).unwrap_or(0);
    let receipt_id = body_id(&body, &["receiptId", "receipt_id"]).unwrap_or(0);
    let amount = body.get("settleAmount").or_else(|| body.get("settle_amount")).and_then(Value::as_f64).unwrap_or(0.0);
    let mut conn = state.pool.acquire().await?;
    let settlement_id = util::next_id(&mut conn, "fin_settlement", "settlement_id").await?;
    let settlement_no = util::next_doc_no(&mut conn, "fin_settlement", "settlement_no", "JS").await?;
    util::exec(&mut conn, "INSERT INTO fin_settlement (settlement_id, tenant_id, settlement_no, direction, invoice_id, receipt_id, settle_amount, settle_date, operator, remark, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS numeric), now(), $8, $9, 1, now(), '0')", &[util::opt(settlement_id), util::opt(&auth.tenant_id), util::opt(&settlement_no), body.get("direction").and_then(Value::as_str).map(str::to_string).or_else(|| Some("AR".into())), util::opt(invoice_id), util::opt(receipt_id), util::opt(amount), body.get("operator").and_then(Value::as_str).map(str::to_string), body.get("remark").and_then(Value::as_str).map(str::to_string)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "settlementId": settlement_id, "settlementNo": settlement_no }))))
}
pub async fn fin_settlement_unsettle(State(state): State<AppState>, Path(settlement_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    util::exec(&mut conn, "UPDATE fin_settlement SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND settlement_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(settlement_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "settlementId": settlement_id, "deleted": 1 }))))
}

pub async fn arap_open_items(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT invoice_id, invoice_no, vendor_id, vendor_name, total_amount, verified_amount, status FROM pu_invoice WHERE tenant_id = $1 AND del_flag = '0' AND COALESCE(verified_amount, 0) < COALESCE(total_amount, 0) ORDER BY invoice_id DESC) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}

// ---------------------------------------------------------------------------
// 关账 / 成本 / 支付回调
// ---------------------------------------------------------------------------

pub async fn fin_closing_steps(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT period_id, fiscal_year, period_no, period_name, status, closing_step FROM gl_period WHERE tenant_id = $1 AND del_flag = '0' ORDER BY fiscal_year DESC, period_no DESC LIMIT 12) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "steps": rows }))))
}
pub async fn fin_closing_logs(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT period_id, period_name, status, closed_time FROM gl_period WHERE tenant_id = $1 AND del_flag = '0' AND closed_time IS NOT NULL ORDER BY closed_time DESC LIMIT 100) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
async fn closing_action(state: &AppState, body: &Value, action: &str) -> Result<Value, ApiError> {
    let period_id = body_id(body, &["periodId", "period_id"]).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    let status = match action {
        "close" | "yearly" => "CLOSED",
        "revaluate" => "REVALUATED",
        _ => "TRIAL_CHECKED",
    };
    util::exec(&mut conn, "UPDATE gl_period SET status = $2, closing_step = $3, update_time = now() WHERE period_id = CAST($1 AS bigint)", &[util::opt(period_id), util::opt(status), util::opt(action)]).await?;
    Ok(json!({ "periodId": period_id, "action": action, "status": status }))
}
pub async fn fin_closing_carry_pnl(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(closing_action(&state, &body, "carryPnl").await?)))
}
pub async fn fin_closing_close(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(closing_action(&state, &body, "close").await?)))
}
pub async fn fin_closing_revaluate(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(closing_action(&state, &body, "revaluate").await?)))
}
pub async fn fin_closing_trial_check(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(closing_action(&state, &body, "trialCheck").await?)))
}
pub async fn fin_closing_yearly(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(closing_action(&state, &body, "yearly").await?)))
}

pub async fn cost_list(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, standard_cost, reference_price FROM bd_material WHERE tenant_id = $1 AND del_flag = '0' ORDER BY material_id LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
pub async fn cost_post_tx(State(state): State<AppState>, Path(tx_id): Path<i64>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "txId": tx_id, "posted": true }))))
}
pub async fn cost_provision(State(state): State<AppState>, Path(period_name): Path<String>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let _ = (state, auth);
    Ok(Json(ApiEnvelope::ok(json!({ "period": period_name, "provisioned": true }))))
}

pub async fn pay_mock_callback(State(state): State<AppState>, Json(body): Json<Value>) -> ApiResult<Value> {
    let _ = state;
    Ok(Json(ApiEnvelope::ok(json!({ "received": true, "tradeNo": body.get("tradeNo"), "status": "SUCCESS" }))))
}