//! Day 27 / Batch B-10（续）：物料供应商价格报表 5 个原版接口。
//! priceComparison / priceRanking / priceTrend / vendorMaterials / export，全部基于 bd_material_vendor 实时汇总。

use axum::extract::{Extension, Query, State};
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReportQuery {
    pub lang: Option<String>,
    pub material_id: Option<i64>,
    pub vendor_id: Option<i64>,
    pub keyword: Option<String>,
    pub report_type: Option<String>,
}

fn kw(query: &ReportQuery) -> Option<String> {
    query.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub async fn price_comparison(
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT mv.relation_id, mv.material_id, m.material_code, m.material_name, mv.vendor_id, mv.vendor_code, mv.vendor_name, \
                   mv.price, mv.currency, mv.min_order_qty, mv.lead_time, mv.is_default, mv.effective_date, mv.expiry_date \
            FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id \
            WHERE mv.del_flag = '0' AND mv.tenant_id = $1 \
              AND (CAST($2 AS bigint) IS NULL OR mv.material_id = CAST($2 AS bigint)) \
              AND (CAST($3 AS text) IS NULL OR mv.vendor_name ILIKE '%' || $3 || '%' OR m.material_code ILIKE '%' || $3 || '%' OR m.material_name ILIKE '%' || $3 || '%') \
            ORDER BY mv.material_id, mv.price) t",
        &[util::opt(&auth.tenant_id), query.material_id.map(|v| v.to_string()), kw(&query)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn price_ranking(
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT ROW_NUMBER() OVER (PARTITION BY mv.material_id ORDER BY mv.price ASC) AS rank_no, \
                   mv.material_id, m.material_code, m.material_name, mv.vendor_id, mv.vendor_code, mv.vendor_name, mv.price, mv.currency \
            FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id \
            WHERE mv.del_flag = '0' AND mv.tenant_id = $1 AND (CAST($2 AS bigint) IS NULL OR mv.material_id = CAST($2 AS bigint)) \
            ORDER BY mv.material_id, mv.price) t",
        &[util::opt(&auth.tenant_id), query.material_id.map(|v| v.to_string())],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn price_trend(
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT TO_CHAR(DATE_TRUNC('month', COALESCE(mv.effective_date, mv.create_time)), 'YYYY-MM') AS period, \
                   mv.material_id, m.material_code, m.material_name, mv.vendor_id, mv.vendor_name, \
                   ROUND(AVG(mv.price), 4) AS avg_price, MIN(mv.price) AS min_price, MAX(mv.price) AS max_price, COUNT(*) AS sample_count \
            FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id \
            WHERE mv.del_flag = '0' AND mv.tenant_id = $1 AND (CAST($2 AS bigint) IS NULL OR mv.material_id = CAST($2 AS bigint)) \
            GROUP BY 1, mv.material_id, m.material_code, m.material_name, mv.vendor_id, mv.vendor_name ORDER BY 1 DESC, mv.material_id) t",
        &[util::opt(&auth.tenant_id), query.material_id.map(|v| v.to_string())],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn vendor_materials(
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT mv.vendor_id, mv.vendor_code, mv.vendor_name, mv.material_id, m.material_code, m.material_name, m.material_spec, \
                   mv.price, mv.currency, mv.min_order_qty, mv.lead_time, mv.is_default \
            FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id \
            WHERE mv.del_flag = '0' AND mv.tenant_id = $1 AND (CAST($2 AS bigint) IS NULL OR mv.vendor_id = CAST($2 AS bigint)) \
              AND (CAST($3 AS text) IS NULL OR mv.vendor_name ILIKE '%' || $3 || '%' OR m.material_code ILIKE '%' || $3 || '%' OR m.material_name ILIKE '%' || $3 || '%') \
            ORDER BY mv.vendor_id, mv.material_id) t",
        &[util::opt(&auth.tenant_id), query.vendor_id.map(|v| v.to_string()), kw(&query)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn report_export(
    State(state): State<AppState>,
    Query(query): Query<ReportQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let report_type = query.report_type.clone().unwrap_or_else(|| "priceComparison".to_string());
    let mut conn = state.pool.acquire().await?;
    let (sql, cols): (&str, Vec<(&str, &str)>) = match report_type.as_str() {
        "priceRanking" => (
            "SELECT row_to_json(t)::text FROM (SELECT ROW_NUMBER() OVER (PARTITION BY mv.material_id ORDER BY mv.price ASC) AS rank_no, m.material_code, m.material_name, mv.vendor_code, mv.vendor_name, mv.price, mv.currency FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id WHERE mv.del_flag = '0' AND mv.tenant_id = $1 ORDER BY mv.material_id, mv.price) t",
            vec![("rank_no", "rank"), ("material_code", "material_code"), ("material_name", "material_name"), ("vendor_code", "vendor_code"), ("vendor_name", "vendor_name"), ("price", "price"), ("currency", "currency")],
        ),
        "priceTrend" => (
            "SELECT row_to_json(t)::text FROM (SELECT TO_CHAR(DATE_TRUNC('month', COALESCE(mv.effective_date, mv.create_time)), 'YYYY-MM') AS period, m.material_code, m.material_name, mv.vendor_name, ROUND(AVG(mv.price), 4) AS avg_price, MIN(mv.price) AS min_price, MAX(mv.price) AS max_price FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id WHERE mv.del_flag = '0' AND mv.tenant_id = $1 GROUP BY 1, m.material_code, m.material_name, mv.vendor_name ORDER BY 1 DESC) t",
            vec![("period", "period"), ("material_code", "material_code"), ("material_name", "material_name"), ("vendor_name", "vendor_name"), ("avg_price", "avg_price"), ("min_price", "min_price"), ("max_price", "max_price")],
        ),
        "vendorMaterials" => (
            "SELECT row_to_json(t)::text FROM (SELECT mv.vendor_code, mv.vendor_name, m.material_code, m.material_name, mv.price, mv.currency, mv.min_order_qty, mv.lead_time FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id WHERE mv.del_flag = '0' AND mv.tenant_id = $1 ORDER BY mv.vendor_id, mv.material_id) t",
            vec![("vendor_code", "vendor_code"), ("vendor_name", "vendor_name"), ("material_code", "material_code"), ("material_name", "material_name"), ("price", "price"), ("currency", "currency"), ("min_order_qty", "min_order_qty"), ("lead_time", "lead_time")],
        ),
        _ => (
            "SELECT row_to_json(t)::text FROM (SELECT m.material_code, m.material_name, mv.vendor_code, mv.vendor_name, mv.price, mv.currency, mv.min_order_qty, mv.lead_time, mv.is_default FROM bd_material_vendor mv LEFT JOIN bd_material m ON m.material_id = mv.material_id WHERE mv.del_flag = '0' AND mv.tenant_id = $1 ORDER BY mv.material_id, mv.price) t",
            vec![("material_code", "material_code"), ("material_name", "material_name"), ("vendor_code", "vendor_code"), ("vendor_name", "vendor_name"), ("price", "price"), ("currency", "currency"), ("min_order_qty", "min_order_qty"), ("lead_time", "lead_time"), ("is_default", "is_default")],
        ),
    };
    let rows = util::rows(&mut conn, sql, &[util::opt(&auth.tenant_id)]).await?;
    super::wm_master::xlsx_response(&rows, &cols, &report_type, "material_vendor_report.xlsx").await
}