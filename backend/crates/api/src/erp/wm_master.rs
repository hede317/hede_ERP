//! Day 16 / Batch B-1：erp/wm 仓储核心模块 1:1 补齐（原版 12 个 Controller、77 个接口）：
//! 仓库设置（warehouse）、库区（storagearea）、库位（storagelocation，含批量生成）、
//! 到货通知及行（arrivalnotice / arrivalnoticeline，含提交/转收货/终止剩余承诺/流程实例）、
//! 上架规则与上架推荐（putawayrule / putaway-rule recommendation）、拣货规则（pickingrule）、
//! 条码（barcode）、统一编码解析（code resolve）、序列号档案（sn）、库存报表（report summary/aging/turnover）。
//! 所有 SQL 均参数绑定并显式按 AuthContext.tenant_id 隔离；导出为原生 XLSX。

use std::collections::{HashMap, HashSet};

use axum::body::{Body, Bytes};
use axum::extract::{Extension, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;
use crate::xlsx::{self, Cell};

use super::bill::camel;
use super::util;

// ---------------------------------------------------------------------------
// 查询参数与通用辅助
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WmQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    pub page_num: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    #[serde(alias = "warehouse_id")]
    pub warehouse_id: Option<i64>,
    #[serde(alias = "area_id")]
    pub area_id: Option<i64>,
    #[serde(alias = "material_id")]
    pub material_id: Option<i64>,
    #[serde(alias = "category_id")]
    pub category_id: Option<i64>,
    #[serde(alias = "notice_id")]
    pub notice_id: Option<i64>,
    #[serde(alias = "enable_flag")]
    pub enable_flag: Option<i64>,
    #[serde(alias = "batch_id")]
    pub batch_id: Option<i64>,
    #[serde(alias = "stock_id")]
    pub stock_id: Option<i64>,
    #[serde(alias = "sn_id")]
    pub sn_id: Option<i64>,
    #[serde(alias = "barcode_code")]
    pub barcode_code: Option<String>,
    #[serde(alias = "primary_object_type")]
    pub primary_object_type: Option<String>,
    pub quantity: Option<String>,
    #[serde(alias = "days_threshold")]
    pub days_threshold: Option<i32>,
    pub months: Option<i32>,
    #[serde(alias = "category_code")]
    pub category_code: Option<String>,
    #[serde(alias = "dept_id")]
    pub dept_id: Option<i64>,
    pub name: Option<String>,
    #[serde(alias = "select_flow_id")]
    pub select_flow_id: Option<i64>,
    pub layout: Option<String>,
}

impl WmQuery {
    pub(crate) fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
    pub(crate) fn kw(&self) -> Option<String> {
        self.keyword
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
    pub(crate) fn st(&self) -> Option<String> {
        self.status
            .as_ref()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
    pub(crate) fn flag_str(&self) -> Option<String> {
        self.enable_flag.map(|v| v.to_string())
    }
}

pub(crate) fn txt(body: &Value, key: &str) -> Option<String> {
    for raw in [body.get(camel(key)), body.get(key)].into_iter().flatten() {
        match raw {
            Value::String(s) => {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
            Value::Number(n) => return Some(n.to_string()),
            _ => {}
        }
    }
    None
}

pub(crate) fn int_of(body: &Value, key: &str) -> Option<i64> {
    txt(body, key).and_then(|v| v.parse::<i64>().ok())
}

pub(crate) fn raw_value<'a>(body: &'a Value, key: &str) -> Option<&'a Value> {
    body.get(camel(key)).or_else(|| body.get(key))
}

pub(crate) fn merge_obj(body: &Value, current: &Value, keys: &[&str]) -> Value {
    let mut map = serde_json::Map::new();
    for key in keys {
        if let Some(v) = raw_value(body, key) {
            map.insert((*key).to_string(), v.clone());
        } else if let Some(v) = current.get(*key) {
            map.insert((*key).to_string(), v.clone());
        }
    }
    Value::Object(map)
}

pub(crate) fn num_text(raw: Option<String>) -> Option<String> {
    raw.and_then(|text| util::parse_scaled(&text, 6).map(|v| util::format_scaled(v, 6)))
}

pub(crate) fn parse_ids(raw: &str, locale: Locale) -> Result<Vec<i64>, ApiError> {
    let ids: Vec<i64> = raw
        .split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect();
    if ids.is_empty() {
        return Err(util::bad(locale, "sys.bad_request"));
    }
    Ok(ids)
}

pub(crate) fn page_json(items: Vec<Value>, total: i64, page: i64, size: i64) -> Value {
    json!({"items": items, "total": total, "page": page, "page_size": size})
}

pub(crate) async fn json_array(
    conn: &mut PgConnection,
    sql: &str,
    binds: &[Option<String>],
) -> Result<Vec<Value>, ApiError> {
    let text = util::scalar(conn, sql, binds)
        .await?
        .unwrap_or_else(|| "[]".to_string());
    let value: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!([]));
    Ok(value.as_array().cloned().unwrap_or_default())
}

pub(crate) async fn fetch_detail(
    conn: &mut PgConnection,
    sql: &str,
    tenant: &str,
    id: i64,
    locale: Locale,
    not_found_key: &str,
) -> Result<Value, ApiError> {
    util::one(conn, sql, &[util::opt(tenant), util::opt(id)])
        .await?
        .ok_or_else(|| util::not_found(locale, not_found_key))
}

pub(crate) async fn xlsx_response(
    rows: &[Value],
    cols: &[(&str, &str)],
    sheet: &str,
    filename: &str,
) -> Result<Response, ApiError> {
    let columns: Vec<String> = cols.iter().map(|(_, label)| (*label).to_string()).collect();
    let mut sheet_rows: Vec<Vec<Cell>> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut cells: Vec<Cell> = Vec::with_capacity(cols.len());
        for (key, _) in cols {
            match row.get(*key) {
                Some(Value::Number(number)) => cells.push(Cell::Number(number.to_string())),
                Some(Value::Null) | None => cells.push(Cell::Empty),
                Some(Value::String(text)) => cells.push(Cell::Text(text.clone())),
                Some(other) => cells.push(Cell::Text(other.to_string())),
            }
        }
        sheet_rows.push(cells);
    }
    let bytes = xlsx::build_workbook(sheet, &columns, &sheet_rows);
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    );
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        response.headers_mut().insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

pub(crate) fn parse_optional_json(raw: &Bytes) -> Value {
    if raw.is_empty() {
        return json!({});
    }
    serde_json::from_slice::<Value>(raw).unwrap_or_else(|_| json!({}))
}

// ---------------------------------------------------------------------------
// A. 仓库设置 WmWarehouseController
// ---------------------------------------------------------------------------

const WH_FILTER: &str = "w.del_flag = '0' AND w.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR w.warehouse_code ILIKE '%' || $2 || '%' OR w.warehouse_name ILIKE '%' || $2 || '%' \
         OR COALESCE(w.location, '') ILIKE '%' || $2 || '%' OR COALESCE(w.manager, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR w.status::text = $3)";

const WH_COLS: &str = "w.warehouse_id, w.warehouse_code, w.warehouse_name, w.location, w.area, w.manager, w.manager_id, \
    w.remark, w.status, w.province_area_id, w.city_area_id, w.district_area_id, w.street_id, w.address_lat, w.address_lng, \
    w.dept_id, w.dept_name, w.create_time, \
    (SELECT COUNT(*)::int FROM wm_storage_area a WHERE a.warehouse_id = w.warehouse_id AND a.del_flag = '0') AS area_count";

const WH_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT w.warehouse_id, w.warehouse_code, w.warehouse_name, w.location, w.area, w.manager, w.manager_id, w.remark, w.status, w.province_area_id, w.city_area_id, w.district_area_id, w.street_id, w.address_lat, w.address_lng, w.dept_id, w.dept_name, w.create_time, (SELECT COUNT(*)::int FROM wm_storage_area a WHERE a.warehouse_id = w.warehouse_id AND a.del_flag = '0') AS area_count FROM wm_warehouse w WHERE w.del_flag = '0' AND w.tenant_id = $1 AND w.warehouse_id = CAST($2 AS bigint)) t";

async fn wh_code_exists(
    conn: &mut PgConnection,
    tenant: &str,
    code: &str,
    exclude: Option<i64>,
) -> Result<bool, sqlx::Error> {
    let cnt = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_warehouse WHERE del_flag = '0' AND tenant_id = $1 AND warehouse_code = $2 AND (CAST($3 AS bigint) IS NULL OR warehouse_id <> CAST($3 AS bigint))",
        &[util::opt(tenant), util::opt(code), exclude.map(|v| v.to_string())],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    Ok(cnt != "0")
}

/// 校验并返回仓库 16 个写入字段：[code, name, location, area, manager, manager_id, dept_id, dept_name, province, city, district, street, lat, lng, status, remark]
async fn warehouse_fields(
    conn: &mut PgConnection,
    tenant: &str,
    locale: Locale,
    body: &Value,
    exclude_id: Option<i64>,
) -> Result<Vec<Option<String>>, ApiError> {
    let name = txt(body, "warehouse_name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let code = txt(body, "warehouse_code").ok_or_else(|| util::bad(locale, "bill.required"))?;
    if wh_code_exists(conn, tenant, &code, exclude_id).await? {
        return Err(util::bad_msg(locale, "wm.code_exists", &code));
    }
    let mut dept_name = txt(body, "dept_name");
    if let Some(dept_id) = int_of(body, "dept_id") {
        let found = util::scalar(
            conn,
            "SELECT dept_name FROM sys_dept WHERE dept_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(dept_id), util::opt(tenant)],
        )
        .await?;
        match found {
            Some(value) => dept_name = Some(value),
            None => return Err(util::bad(locale, "bill.lookup_invalid")),
        }
    }
    let mut manager = txt(body, "manager");
    if let Some(manager_id) = int_of(body, "manager_id") {
        let found = util::scalar(
            conn,
            "SELECT COALESCE(NULLIF(nick_name, ''), user_name) FROM sys_user WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(manager_id), util::opt(tenant)],
        )
        .await?;
        match found {
            Some(value) => manager = Some(value),
            None => return Err(util::bad(locale, "bill.lookup_invalid")),
        }
    }
    let status = int_of(body, "status").unwrap_or(1);
    let area = num_text(txt(body, "area"));
    Ok(vec![
        Some(code),
        Some(name),
        txt(body, "location"),
        area,
        manager,
        int_of(body, "manager_id").map(|v| v.to_string()),
        int_of(body, "dept_id").map(|v| v.to_string()),
        dept_name,
        int_of(body, "province_area_id").map(|v| v.to_string()),
        int_of(body, "city_area_id").map(|v| v.to_string()),
        int_of(body, "district_area_id").map(|v| v.to_string()),
        int_of(body, "street_id").map(|v| v.to_string()),
        txt(body, "address_lat"),
        txt(body, "address_lng"),
        Some(status.to_string()),
        txt(body, "remark"),
    ])
}

pub async fn warehouse_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_warehouse w WHERE {WH_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), st.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {WH_COLS} FROM wm_warehouse w WHERE {WH_FILTER} ORDER BY w.warehouse_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            st,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn warehouse_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {WH_COLS} FROM wm_warehouse w WHERE {WH_FILTER} ORDER BY w.warehouse_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id), kw, st]).await?;
    let cols = [
        ("warehouse_code", "warehouse_code"),
        ("warehouse_name", "warehouse_name"),
        ("location", "location"),
        ("manager", "manager"),
        ("status", "status"),
        ("area_count", "area_count"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "warehouses", "warehouses.xlsx").await
}

pub async fn warehouse_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, WH_DETAIL, &auth.tenant_id, id, loc, "wm.warehouse_not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn warehouse_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut body = body;
    if txt(&body, "warehouse_code").is_none() {
        let code = util::next_doc_no(conn, "wm_warehouse", "warehouse_code", "WH").await?;
        body["warehouse_code"] = json!(code);
    }
    let f = warehouse_fields(conn, &auth.tenant_id, loc, &body, None).await?;
    let id = util::next_id(conn, "wm_warehouse", "warehouse_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_warehouse (warehouse_id, warehouse_code, warehouse_name, location, area, manager, manager_id, dept_id, dept_name, province_area_id, city_area_id, district_area_id, street_id, address_lat, address_lng, status, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS numeric), $6, CAST($7 AS bigint), CAST($8 AS bigint), $9, CAST($10 AS bigint), CAST($11 AS bigint), CAST($12 AS bigint), CAST($13 AS bigint), $14, $15, CAST($16 AS integer), $17, $18, CAST($19 AS bigint), now(), '0')",
        &[
            util::opt(id),
            f[0].clone(),
            f[1].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            f[11].clone(),
            f[12].clone(),
            f[13].clone(),
            f[14].clone(),
            f[15].clone(),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, WH_DETAIL, &auth.tenant_id, id, loc, "wm.warehouse_not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn warehouse_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let id = int_of(&body, "warehouse_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, WH_DETAIL, &auth.tenant_id, id, loc, "wm.warehouse_not_found").await?;
    let merged = merge_obj(
        &body,
        &current,
        &[
            "warehouse_code", "warehouse_name", "location", "area", "manager", "manager_id", "dept_id", "dept_name",
            "province_area_id", "city_area_id", "district_area_id", "street_id", "address_lat", "address_lng",
            "status", "remark",
        ],
    );
    let f = warehouse_fields(conn, &auth.tenant_id, loc, &merged, Some(id)).await?;
    if f[14].as_deref() != Some("1") {
        let enabled = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_storage_area WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND enable_flag = 1 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if enabled != "0" {
            return Err(util::bad(loc, "wm.warehouse_has_enabled_area"));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_warehouse SET warehouse_code = $3, warehouse_name = $4, location = $5, area = CAST($6 AS numeric), manager = $7, manager_id = CAST($8 AS bigint), dept_id = CAST($9 AS bigint), dept_name = $10, province_area_id = CAST($11 AS bigint), city_area_id = CAST($12 AS bigint), district_area_id = CAST($13 AS bigint), street_id = CAST($14 AS bigint), address_lat = $15, address_lng = $16, status = CAST($17 AS integer), remark = $18, update_by = CAST($19 AS bigint), update_time = now() WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            f[0].clone(),
            f[1].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            f[11].clone(),
            f[12].clone(),
            f[13].clone(),
            f[14].clone(),
            f[15].clone(),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, WH_DETAIL, &auth.tenant_id, id, loc, "wm.warehouse_not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn warehouse_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        let areas = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_storage_area WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if areas != "0" {
            return Err(util::bad(loc, "wm.warehouse_has_area"));
        }
    }
    let mut deleted = 0u64;
    for id in &ids {
        deleted += util::exec(
            conn,
            "UPDATE wm_warehouse SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn warehouse_regenerate_code(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(warehouse_id): Path<i64>,
    body: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let _ = fetch_detail(conn, WH_DETAIL, &auth.tenant_id, warehouse_id, loc, "wm.warehouse_not_found").await?;
    let new_code = util::next_doc_no(conn, "wm_warehouse", "warehouse_code", "WH").await?;
    let reason = parse_optional_json(&body);
    util::exec(
        conn,
        "UPDATE wm_warehouse SET warehouse_code = $3, remark = COALESCE(NULLIF($4, ''), remark), update_by = CAST($5 AS bigint), update_time = now() WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[
            util::opt(warehouse_id),
            util::opt(&auth.tenant_id),
            util::opt(&new_code),
            txt(&reason, "reason"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE wm_material_stock SET warehouse_code = $1 WHERE warehouse_id = CAST($2 AS bigint) AND tenant_id = $3",
        &[util::opt(&new_code), util::opt(warehouse_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE wm_material_stock_tx SET warehouse_code = $1 WHERE warehouse_id = CAST($2 AS bigint) AND tenant_id = $3",
        &[util::opt(&new_code), util::opt(warehouse_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"warehouse_code": new_code}))))
}

pub async fn warehouse_departments(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = json_array(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT dept_id AS \"deptId\", dept_name AS \"deptName\" FROM sys_dept WHERE del_flag = '0' AND status = '0' AND tenant_id = $1 ORDER BY order_num NULLS LAST, dept_id LIMIT 200) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn warehouse_managers(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let dept_id = q.dept_id.ok_or_else(|| util::bad(Locale::Zh, "sys.bad_request"))?;
    let name = q.name.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "del_flag = '0' AND status = '0' AND tenant_id = $1 AND dept_id = CAST($2 AS bigint) \
        AND (CAST($3 AS text) IS NULL OR user_name ILIKE '%' || $3 || '%' OR COALESCE(nick_name, '') ILIKE '%' || $3 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM sys_user WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), util::opt(dept_id), name.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let rows = json_array(
        &mut conn,
        &format!(
            "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT user_id AS \"userId\", user_name AS \"userName\", COALESCE(nick_name, user_name) AS \"nickName\" FROM sys_user WHERE {FILTER} ORDER BY user_id LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"
        ),
        &[
            util::opt(&auth.tenant_id),
            util::opt(dept_id),
            name,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(rows, total, page, size))))
}

pub async fn warehouse_tree(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let tenant = util::opt(&auth.tenant_id);
    let mut warehouses = json_array(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, status, (SELECT COUNT(*)::int FROM wm_storage_area a WHERE a.warehouse_id = w.warehouse_id AND a.del_flag = '0') AS area_count FROM wm_warehouse w WHERE w.del_flag = '0' AND w.tenant_id = $1 ORDER BY w.warehouse_id) t",
        &[tenant.clone()],
    )
    .await?;
    let areas = json_array(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT area_id, area_code, area_name, warehouse_id, enable_flag, frozen_flag, location_flag FROM wm_storage_area WHERE del_flag = '0' AND tenant_id = $1 ORDER BY area_id) t",
        &[tenant.clone()],
    )
    .await?;
    let locations = json_array(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT location_id, location_code, location_name, area_id, warehouse_id, enable_flag, frozen_flag, row_num, col, layer FROM wm_storage_location WHERE del_flag = '0' AND tenant_id = $1 ORDER BY location_id) t",
        &[tenant],
    )
    .await?;
    let mut loc_by_area: HashMap<i64, Vec<Value>> = HashMap::new();
    for loc in locations {
        if let Some(area_id) = loc.get("area_id").and_then(Value::as_i64) {
            loc_by_area.entry(area_id).or_default().push(loc);
        }
    }
    let mut area_by_wh: HashMap<i64, Vec<Value>> = HashMap::new();
    for mut area in areas {
        if let Some(area_id) = area.get("area_id").and_then(Value::as_i64) {
            let children = loc_by_area.remove(&area_id).unwrap_or_default();
            area["children"] = json!(children);
        }
        if let Some(wh_id) = area.get("warehouse_id").and_then(Value::as_i64) {
            area_by_wh.entry(wh_id).or_default().push(area);
        }
    }
    for wh in warehouses.iter_mut() {
        if let Some(wh_id) = wh.get("warehouse_id").and_then(Value::as_i64) {
            let children = area_by_wh.remove(&wh_id).unwrap_or_default();
            wh["children"] = json!(children);
        }
    }
    Ok(Json(ApiEnvelope::ok(json!(warehouses))))
}

pub async fn warehouse_3d(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let wh_sql = "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, location, area, manager, status FROM wm_warehouse WHERE del_flag = '0' AND tenant_id = $1 AND warehouse_id = CAST($2 AS bigint)) t";
    let mut warehouse = util::one(&mut conn, wh_sql, &[util::opt(&auth.tenant_id), util::opt(id)])
        .await?
        .ok_or_else(|| util::not_found(loc, "wm.warehouse_not_found"))?;

    let areas_sql = "SELECT row_to_json(t)::text FROM (SELECT area_id, area_code, area_name, layout_type, \
        pos_x::float8 AS pos_x, pos_y::float8 AS pos_y, pos_z::float8 AS pos_z, area_width::float8 AS area_width, \
        area_length::float8 AS area_length, area_height::float8 AS area_height, rotation_x::float8 AS rotation_x, \
        rotation_y::float8 AS rotation_y, rotation_z::float8 AS rotation_z, color, opacity::float8 AS opacity, \
        model_type, model_url, show_walls, show_label, grid_visible, config_json \
        FROM wm_storage_area WHERE warehouse_id = CAST($2 AS bigint) AND tenant_id = $1 AND del_flag = '0' ORDER BY area_id) t";
    let areas = util::rows(&mut conn, areas_sql, &[util::opt(&auth.tenant_id), util::opt(id)]).await?;

    let locs_sql = "SELECT row_to_json(t)::text FROM (SELECT location_id, location_code, location_name, area_id, warehouse_id, \
        category_id, enable_flag, frozen_flag, location_type, rack_id, layer, col, row_num, \
        pos_x::float8 AS pos_x, pos_y::float8 AS pos_y, pos_z::float8 AS pos_z, width::float8 AS width, height::float8 AS height, \
        location_depth::float8 AS location_depth, rotation_x::float8 AS rotation_x, rotation_y::float8 AS rotation_y, \
        rotation_z::float8 AS rotation_z, color_empty, color_occupied, color_locked, color_warning, opacity::float8 AS opacity, \
        show_border, border_color, border_width::float8 AS border_width, show_label, label_position, label_size \
        FROM wm_storage_location WHERE warehouse_id = CAST($2 AS bigint) AND tenant_id = $1 AND del_flag = '0' ORDER BY location_id) t";
    let locations = util::rows(&mut conn, locs_sql, &[util::opt(&auth.tenant_id), util::opt(id)]).await?;

    let agg_sql = "SELECT row_to_json(t)::text FROM (SELECT location_id, COUNT(*)::int AS stock_count, \
        COALESCE(SUM(stock_quantity), 0)::float8 AS stock_quantity, COALESCE(SUM(reserved_quantity), 0)::float8 AS reserved_quantity, \
        MAX(COALESCE(frozen_flag, 0))::int AS frozen_flag \
        FROM wm_material_stock WHERE warehouse_id = CAST($2 AS bigint) AND tenant_id = $1 AND del_flag = '0' AND location_id IS NOT NULL \
        GROUP BY location_id) t";
    let stocks = util::rows(&mut conn, agg_sql, &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    let mut stock_map: HashMap<i64, Value> = HashMap::new();
    for stock in stocks {
        if let Some(lid) = stock.get("location_id").and_then(Value::as_i64) {
            stock_map.insert(lid, stock);
        }
    }

    let mut total = 0i64;
    let mut occupied = 0i64;
    let mut empty = 0i64;
    let mut locked = 0i64;
    let mut warning = 0i64;
    let mut loc_by_area: HashMap<i64, Vec<Value>> = HashMap::new();
    for mut location in locations {
        total += 1;
        let lid = location.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        let frozen = location.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0) == 1;
        let agg = stock_map.get(&lid).cloned();
        let (stock_count, stock_qty, reserved_qty, agg_frozen) = match &agg {
            Some(a) => (
                a.get("stock_count").and_then(Value::as_i64).unwrap_or(0),
                a.get("stock_quantity").and_then(Value::as_f64).unwrap_or(0.0),
                a.get("reserved_quantity").and_then(Value::as_f64).unwrap_or(0.0),
                a.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0) == 1,
            ),
            None => (0, 0.0, 0.0, false),
        };
        let (status, sc, sq, rq) = if stock_count == 0 || stock_qty <= 0.0 {
            ("EMPTY", 0i64, 0.0f64, 0.0f64)
        } else if frozen || agg_frozen {
            ("LOCKED", stock_count, stock_qty, reserved_qty)
        } else if reserved_qty > 0.0 && reserved_qty / stock_qty >= 0.8 {
            ("WARNING", stock_count, stock_qty, reserved_qty)
        } else {
            ("OCCUPIED", stock_count, stock_qty, reserved_qty)
        };
        match status {
            "EMPTY" => empty += 1,
            "LOCKED" => locked += 1,
            "WARNING" => warning += 1,
            _ => occupied += 1,
        }
        location["status"] = json!(status);
        location["stock_count"] = json!(sc);
        location["stock_quantity"] = json!(sq);
        location["reserved_quantity"] = json!(rq);
        if let Some(area_id) = location.get("area_id").and_then(Value::as_i64) {
            loc_by_area.entry(area_id).or_default().push(location);
        }
    }
    let mut area_children: HashMap<i64, Vec<Value>> = HashMap::new();
    for mut area in areas {
        if let Some(area_id) = area.get("area_id").and_then(Value::as_i64) {
            let children = loc_by_area.remove(&area_id).unwrap_or_default();
            area["locations"] = json!(children);
        }
        area_children.entry(0).or_default().push(area);
    }
    warehouse["areas"] = json!(area_children.remove(&0).unwrap_or_default());
    warehouse["total_locations"] = json!(total);
    warehouse["occupied_locations"] = json!(occupied);
    warehouse["empty_locations"] = json!(empty);
    warehouse["locked_locations"] = json!(locked);
    warehouse["warning_locations"] = json!(warning);
    Ok(Json(ApiEnvelope::ok(warehouse)))
}

// ---------------------------------------------------------------------------
// B. 库区 WmStorageAreaController
// ---------------------------------------------------------------------------

const AREA_FILTER: &str = "a.del_flag = '0' AND a.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR a.area_code ILIKE '%' || $2 || '%' OR a.area_name ILIKE '%' || $2 || '%' OR COALESCE(w.warehouse_name, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR a.warehouse_id = CAST($3 AS bigint)) \
    AND (CAST($4 AS text) IS NULL OR a.enable_flag::text = $4)";

const AREA_COLS: &str = "a.area_id, a.area_code, a.area_name, a.warehouse_id, w.warehouse_code, w.warehouse_name, a.area, \
    a.location_flag, a.enable_flag, a.frozen_flag, a.remark, a.create_time";

const AREA_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT a.area_id, a.area_code, a.area_name, a.warehouse_id, w.warehouse_code, w.warehouse_name, a.area, a.location_flag, a.enable_flag, a.frozen_flag, a.remark, a.create_time FROM wm_storage_area a LEFT JOIN wm_warehouse w ON w.warehouse_id = a.warehouse_id WHERE a.del_flag = '0' AND a.tenant_id = $1 AND a.area_id = CAST($2 AS bigint)) t";

async fn area_code_exists(
    conn: &mut PgConnection,
    tenant: &str,
    code: &str,
    exclude: Option<i64>,
) -> Result<bool, sqlx::Error> {
    let cnt = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_storage_area WHERE del_flag = '0' AND tenant_id = $1 AND area_code = $2 AND (CAST($3 AS bigint) IS NULL OR area_id <> CAST($3 AS bigint))",
        &[util::opt(tenant), util::opt(code), exclude.map(|v| v.to_string())],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    Ok(cnt != "0")
}

async fn validate_area_parent(
    conn: &mut PgConnection,
    tenant: &str,
    warehouse_id: i64,
    locale: Locale,
) -> Result<(), ApiError> {
    let status = util::scalar(
        conn,
        "SELECT status::text FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(warehouse_id), util::opt(tenant)],
    )
    .await?;
    match status.as_deref() {
        None => Err(util::bad(locale, "wm.warehouse_not_found")),
        Some("1") => Ok(()),
        Some(_) => Err(util::bad(locale, "wm.warehouse_disabled")),
    }
}

pub async fn storage_area_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let wh = q.warehouse_id.map(|v| v.to_string());
    let flag = q.flag_str();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_storage_area a LEFT JOIN wm_warehouse w ON w.warehouse_id = a.warehouse_id WHERE {AREA_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), wh.clone(), flag.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {AREA_COLS} FROM wm_storage_area a LEFT JOIN wm_warehouse w ON w.warehouse_id = a.warehouse_id WHERE {AREA_FILTER} ORDER BY a.area_id DESC LIMIT CAST($5 AS bigint) OFFSET CAST($6 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            wh,
            flag,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn storage_area_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let wh = q.warehouse_id.map(|v| v.to_string());
    let flag = q.flag_str();
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {AREA_COLS} FROM wm_storage_area a LEFT JOIN wm_warehouse w ON w.warehouse_id = a.warehouse_id WHERE {AREA_FILTER} ORDER BY a.area_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id), kw, wh, flag]).await?;
    let cols = [
        ("area_code", "area_code"),
        ("area_name", "area_name"),
        ("warehouse_code", "warehouse_code"),
        ("warehouse_name", "warehouse_name"),
        ("location_flag", "location_flag"),
        ("enable_flag", "enable_flag"),
        ("frozen_flag", "frozen_flag"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "storage_areas", "storage-areas.xlsx").await
}

pub async fn storage_area_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, AREA_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn storage_area_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let warehouse_id = int_of(&body, "warehouse_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    validate_area_parent(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let area_name = txt(&body, "area_name").ok_or_else(|| util::bad(loc, "bill.required"))?;
    if txt(&body, "area_code").is_none() {
        let code = util::next_doc_no(conn, "wm_storage_area", "area_code", "AR").await?;
        body["area_code"] = json!(code);
    }
    let area_code = txt(&body, "area_code").unwrap_or_default();
    if area_code_exists(conn, &auth.tenant_id, &area_code, None).await? {
        return Err(util::bad_msg(loc, "wm.code_exists", &area_code));
    }
    let id = util::next_id(conn, "wm_storage_area", "area_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_storage_area (area_id, area_code, area_name, warehouse_id, area, location_flag, enable_flag, frozen_flag, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), CAST($5 AS numeric), CAST($6 AS integer), CAST($7 AS integer), CAST($8 AS integer), $9, $10, CAST($11 AS bigint), now(), '0')",
        &[
            util::opt(id),
            util::opt(area_code),
            util::opt(area_name),
            util::opt(warehouse_id),
            num_text(txt(&body, "area")).or_else(|| Some("0".to_string())),
            util::opt(int_of(&body, "location_flag").unwrap_or(1)),
            util::opt(int_of(&body, "enable_flag").unwrap_or(1)),
            util::opt(int_of(&body, "frozen_flag").unwrap_or(0)),
            txt(&body, "remark"),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, AREA_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn storage_area_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let id = int_of(&body, "area_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, AREA_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    let merged = merge_obj(
        &body,
        &current,
        &["area_code", "area_name", "warehouse_id", "area", "location_flag", "enable_flag", "frozen_flag", "remark"],
    );
    let warehouse_id = int_of(&merged, "warehouse_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    validate_area_parent(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let area_code = txt(&merged, "area_code").ok_or_else(|| util::bad(loc, "bill.required"))?;
    if area_code_exists(conn, &auth.tenant_id, &area_code, Some(id)).await? {
        return Err(util::bad_msg(loc, "wm.code_exists", &area_code));
    }
    let area_name = txt(&merged, "area_name").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let enable = int_of(&merged, "enable_flag").unwrap_or(1);
    let location_flag = int_of(&merged, "location_flag").unwrap_or(0);
    if enable != 1 {
        let cnt = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_storage_location WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND enable_flag = 1 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if cnt != "0" {
            return Err(util::bad(loc, "wm.area_has_enabled_location"));
        }
    }
    if location_flag != 1 {
        let cnt = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_storage_location WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if cnt != "0" {
            return Err(util::bad(loc, "wm.area_has_location"));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_storage_area SET area_code = $3, area_name = $4, warehouse_id = CAST($5 AS bigint), area = CAST($6 AS numeric), location_flag = CAST($7 AS integer), enable_flag = CAST($8 AS integer), frozen_flag = CAST($9 AS integer), remark = $10, update_by = CAST($11 AS bigint), update_time = now() WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            util::opt(area_code),
            util::opt(area_name),
            util::opt(warehouse_id),
            num_text(txt(&merged, "area")).or_else(|| Some("0".to_string())),
            util::opt(location_flag),
            util::opt(enable),
            util::opt(int_of(&merged, "frozen_flag").unwrap_or(0)),
            txt(&merged, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, AREA_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn storage_area_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        let area = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT warehouse_id FROM wm_storage_area WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
        let locs = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_storage_location WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if locs != "0" {
            return Err(util::bad(loc, "wm.area_has_location"));
        }
        let wh_id = area.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
        let stocks = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_material_stock WHERE warehouse_id = CAST($1 AS bigint) AND area_id = CAST($2 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
            &[util::opt(wh_id), util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if stocks != "0" {
            return Err(util::bad(loc, "wm.area_has_stock"));
        }
    }
    let mut deleted = 0u64;
    for id in &ids {
        deleted += util::exec(
            conn,
            "UPDATE wm_storage_area SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn storage_area_by_warehouse(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(warehouse_id): Path<i64>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = json_array(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT area_id, area_code, area_name, warehouse_id, area, location_flag, enable_flag, frozen_flag, remark FROM wm_storage_area WHERE del_flag = '0' AND tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND enable_flag = 1 ORDER BY area_id) t",
        &[util::opt(&auth.tenant_id), util::opt(warehouse_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// C. 库位 WmStorageLocationController
// ---------------------------------------------------------------------------

const LOC_FILTER: &str = "l.del_flag = '0' AND l.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR l.location_code ILIKE '%' || $2 || '%' OR l.location_name ILIKE '%' || $2 || '%' \
         OR COALESCE(a.area_name, '') ILIKE '%' || $2 || '%' OR COALESCE(w.warehouse_name, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR l.warehouse_id = CAST($3 AS bigint)) \
    AND (CAST($4 AS text) IS NULL OR l.area_id = CAST($4 AS bigint)) \
    AND (CAST($5 AS text) IS NULL OR l.enable_flag::text = $5)";

const LOC_COLS: &str = "l.location_id, l.location_code, l.location_name, l.warehouse_id, l.area_id, w.warehouse_code, w.warehouse_name, \
    a.area_code, a.area_name, l.category_id, l.area, l.max_loa, l.enable_flag, l.frozen_flag, l.product_mixing, l.batch_mixing, \
    l.location_type, l.rack_id, l.layer, l.col, l.row_num, l.pos_x, l.pos_y, l.pos_z, l.width, l.height, l.location_depth, \
    l.show_label, l.label_position, l.status, l.occupancy_rate, l.last_inbound_time, l.last_outbound_time, l.remark, l.create_time";

const LOC_JOINS: &str = "wm_storage_location l LEFT JOIN wm_warehouse w ON w.warehouse_id = l.warehouse_id LEFT JOIN wm_storage_area a ON a.area_id = l.area_id";

const LOC_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.warehouse_id, l.area_id, w.warehouse_code, w.warehouse_name, a.area_code, a.area_name, l.category_id, l.area, l.max_loa, l.enable_flag, l.frozen_flag, l.product_mixing, l.batch_mixing, l.location_type, l.rack_id, l.layer, l.col, l.row_num, l.pos_x, l.pos_y, l.pos_z, l.width, l.height, l.location_depth, l.show_label, l.label_position, l.status, l.occupancy_rate, l.last_inbound_time, l.last_outbound_time, l.remark, l.create_time FROM wm_storage_location l LEFT JOIN wm_warehouse w ON w.warehouse_id = l.warehouse_id LEFT JOIN wm_storage_area a ON a.area_id = l.area_id WHERE l.del_flag = '0' AND l.tenant_id = $1 AND l.location_id = CAST($2 AS bigint)) t";

async fn loc_code_exists(
    conn: &mut PgConnection,
    tenant: &str,
    code: &str,
    exclude: Option<i64>,
) -> Result<bool, sqlx::Error> {
    let cnt = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_storage_location WHERE del_flag = '0' AND tenant_id = $1 AND location_code = $2 AND (CAST($3 AS bigint) IS NULL OR location_id <> CAST($3 AS bigint))",
        &[util::opt(tenant), util::opt(code), exclude.map(|v| v.to_string())],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    Ok(cnt != "0")
}

async fn loc_area(
    conn: &mut PgConnection,
    tenant: &str,
    area_id: i64,
) -> Result<Option<(i64, i64, String)>, sqlx::Error> {
    // 返回 (warehouse_id, enable_flag, area_code)
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, enable_flag, area_code FROM wm_storage_area WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(area_id), util::opt(tenant)],
    )
    .await?;
    Ok(row.map(|r| {
        (
            r.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0),
            r.get("enable_flag").and_then(Value::as_i64).unwrap_or(0),
            r.get("area_code").and_then(Value::as_str).unwrap_or("").to_string(),
        )
    }))
}

async fn loc_stock_count(conn: &mut PgConnection, tenant: &str, location_id: i64) -> Result<i64, sqlx::Error> {
    let text = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_stock WHERE location_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(location_id), util::opt(tenant)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    Ok(text.parse::<i64>().unwrap_or(0))
}

pub async fn storage_location_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let wh = q.warehouse_id.map(|v| v.to_string());
    let area = q.area_id.map(|v| v.to_string());
    let flag = q.flag_str();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM {LOC_JOINS} WHERE {LOC_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), wh.clone(), area.clone(), flag.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {LOC_COLS} FROM {LOC_JOINS} WHERE {LOC_FILTER} ORDER BY l.location_id DESC LIMIT CAST($6 AS bigint) OFFSET CAST($7 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            wh,
            area,
            flag,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn storage_location_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let wh = q.warehouse_id.map(|v| v.to_string());
    let area = q.area_id.map(|v| v.to_string());
    let flag = q.flag_str();
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {LOC_COLS} FROM {LOC_JOINS} WHERE {LOC_FILTER} ORDER BY l.location_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(
        &mut conn,
        &sql,
        &[util::opt(&auth.tenant_id), kw, wh, area, flag],
    )
    .await?;
    let cols = [
        ("location_code", "location_code"),
        ("location_name", "location_name"),
        ("warehouse_code", "warehouse_code"),
        ("area_code", "area_code"),
        ("location_type", "location_type"),
        ("row_num", "row_num"),
        ("col", "col"),
        ("layer", "layer"),
        ("enable_flag", "enable_flag"),
        ("frozen_flag", "frozen_flag"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "storage_locations", "storage-locations.xlsx").await
}

pub async fn storage_location_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, LOC_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn storage_location_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let area_id = int_of(&body, "area_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let area = loc_area(conn, &auth.tenant_id, area_id)
        .await?
        .ok_or_else(|| util::bad(loc, "bill.lookup_invalid"))?;
    if area.1 != 1 {
        return Err(util::bad(loc, "wm.area_disabled"));
    }
    if txt(&body, "location_code").is_none() {
        let code = util::next_doc_no(conn, "wm_storage_location", "location_code", "LOC").await?;
        body["location_code"] = json!(code);
    }
    let location_code = txt(&body, "location_code").unwrap_or_default();
    if loc_code_exists(conn, &auth.tenant_id, &location_code, None).await? {
        return Err(util::bad_msg(loc, "wm.code_exists", &location_code));
    }
    let location_name = txt(&body, "location_name").unwrap_or_else(|| location_code.clone());
    let id = util::next_id(conn, "wm_storage_location", "location_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_storage_location (location_id, location_code, location_name, warehouse_id, area_id, category_id, area, max_loa, product_mixing, batch_mixing, enable_flag, frozen_flag, location_type, rack_id, layer, col, row_num, status, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS numeric), CAST($8 AS numeric), CAST($9 AS integer), CAST($10 AS integer), CAST($11 AS integer), CAST($12 AS integer), $13, $14, CAST($15 AS integer), CAST($16 AS integer), CAST($17 AS integer), 0, $18, $19, CAST($20 AS bigint), now(), '0')",
        &[
            util::opt(id),
            util::opt(location_code),
            util::opt(location_name),
            util::opt(area.0),
            util::opt(area_id),
            int_of(&body, "category_id").map(|v| v.to_string()),
            num_text(txt(&body, "area")),
            num_text(txt(&body, "max_loa")),
            util::opt(int_of(&body, "product_mixing").unwrap_or(0)),
            util::opt(int_of(&body, "batch_mixing").unwrap_or(0)),
            util::opt(int_of(&body, "enable_flag").unwrap_or(1)),
            util::opt(int_of(&body, "frozen_flag").unwrap_or(0)),
            txt(&body, "location_type"),
            txt(&body, "rack_id"),
            int_of(&body, "layer").map(|v| v.to_string()),
            int_of(&body, "col").map(|v| v.to_string()),
            int_of(&body, "row_num").map(|v| v.to_string()),
            txt(&body, "remark"),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, LOC_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn storage_location_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let id = int_of(&body, "location_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, LOC_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    let merged = merge_obj(
        &body,
        &current,
        &[
            "location_code", "location_name", "area_id", "category_id", "area", "max_loa", "product_mixing",
            "batch_mixing", "enable_flag", "frozen_flag", "location_type", "rack_id", "layer", "col", "row_num", "remark",
        ],
    );
    let area_id = int_of(&merged, "area_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let area = loc_area(conn, &auth.tenant_id, area_id)
        .await?
        .ok_or_else(|| util::bad(loc, "bill.lookup_invalid"))?;
    if area.1 != 1 {
        return Err(util::bad(loc, "wm.area_disabled"));
    }
    let location_code = txt(&merged, "location_code").ok_or_else(|| util::bad(loc, "bill.required"))?;
    if loc_code_exists(conn, &auth.tenant_id, &location_code, Some(id)).await? {
        return Err(util::bad_msg(loc, "wm.code_exists", &location_code));
    }
    let enable = int_of(&merged, "enable_flag").unwrap_or(1);
    if enable != 1 && loc_stock_count(conn, &auth.tenant_id, id).await? > 0 {
        return Err(util::bad(loc, "wm.location_has_stock"));
    }
    let location_name = txt(&merged, "location_name").unwrap_or_else(|| location_code.clone());
    util::exec(
        conn,
        "UPDATE wm_storage_location SET location_code = $3, location_name = $4, warehouse_id = CAST($5 AS bigint), area_id = CAST($6 AS bigint), category_id = CAST($7 AS bigint), area = CAST($8 AS numeric), max_loa = CAST($9 AS numeric), product_mixing = CAST($10 AS integer), batch_mixing = CAST($11 AS integer), enable_flag = CAST($12 AS integer), frozen_flag = CAST($13 AS integer), location_type = $14, rack_id = $15, layer = CAST($16 AS integer), col = CAST($17 AS integer), row_num = CAST($18 AS integer), remark = $19, update_by = CAST($20 AS bigint), update_time = now() WHERE location_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            util::opt(location_code),
            util::opt(location_name),
            util::opt(area.0),
            util::opt(area_id),
            int_of(&merged, "category_id").map(|v| v.to_string()),
            num_text(txt(&merged, "area")),
            num_text(txt(&merged, "max_loa")),
            util::opt(int_of(&merged, "product_mixing").unwrap_or(0)),
            util::opt(int_of(&merged, "batch_mixing").unwrap_or(0)),
            util::opt(enable),
            util::opt(int_of(&merged, "frozen_flag").unwrap_or(0)),
            txt(&merged, "location_type"),
            txt(&merged, "rack_id"),
            int_of(&merged, "layer").map(|v| v.to_string()),
            int_of(&merged, "col").map(|v| v.to_string()),
            int_of(&merged, "row_num").map(|v| v.to_string()),
            txt(&merged, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, LOC_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn storage_location_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        if loc_stock_count(conn, &auth.tenant_id, *id).await? > 0 {
            return Err(util::bad(loc, "wm.location_has_stock"));
        }
    }
    let mut deleted = 0u64;
    for id in &ids {
        deleted += util::exec(
            conn,
            "UPDATE wm_storage_location SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE location_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn storage_location_batch_generate(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let area_id = int_of(&body, "area_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let row_start = int_of(&body, "row_start").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let row_end = int_of(&body, "row_end").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let col_count = int_of(&body, "col_count").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let layer_count = int_of(&body, "layer_count").unwrap_or(1);
    if row_start < 1 || row_end < 1 || col_count < 1 || layer_count < 1 || row_end > 999 || col_count > 999 || layer_count > 999 {
        return Err(util::bad(loc, "wm.batch_range_invalid"));
    }
    if row_end < row_start {
        return Err(util::bad(loc, "wm.batch_range_invalid"));
    }
    let rows_total = (row_end - row_start + 1) * col_count * layer_count;
    if rows_total > 5000 {
        return Err(util::bad(loc, "wm.batch_range_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let area = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT area_code, warehouse_id, enable_flag, location_flag FROM wm_storage_area WHERE area_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(area_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "bill.lookup_invalid"))?;
    if area.get("enable_flag").and_then(Value::as_i64).unwrap_or(0) != 1 {
        return Err(util::bad(loc, "wm.area_disabled"));
    }
    if area.get("location_flag").and_then(Value::as_i64).unwrap_or(0) != 1 {
        return Err(util::bad(loc, "wm.area_no_location_mgmt"));
    }
    let area_code = area.get("area_code").and_then(Value::as_str).unwrap_or("").to_string();
    let warehouse_id = area.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let prefix = txt(&body, "code_prefix").unwrap_or_else(|| format!("{area_code}-"));
    let location_type = txt(&body, "location_type");
    let mut codes: Vec<String> = Vec::with_capacity(rows_total as usize);
    for row in row_start..=row_end {
        for col in 1..=col_count {
            for layer in 1..=layer_count {
                codes.push(format!("{prefix}R{row:02}C{col:02}L{layer:02}"));
            }
        }
    }
    if let Some(existing) = util::scalar(
        conn,
        "SELECT location_code FROM wm_storage_location WHERE tenant_id = $1 AND del_flag = '0' AND location_code = ANY(string_to_array($2, ',')) LIMIT 1",
        &[util::opt(&auth.tenant_id), util::opt(codes.join(","))],
    )
    .await?
    {
        return Err(util::bad_msg(loc, "wm.code_exists", &existing));
    }
    let mut next = util::next_id(conn, "wm_storage_location", "location_id").await?;
    let mut inserted = 0i64;
    for (idx, code) in codes.iter().enumerate() {
        let pos = idx as i64;
        let layer = pos % layer_count + 1;
        let rest = pos / layer_count;
        let col = rest % col_count + 1;
        let row = row_start + rest / col_count;
        let name = format!("行{row}-列{col}-层{layer}");
        util::exec(
            conn,
            "INSERT INTO wm_storage_location (location_id, location_code, location_name, warehouse_id, area_id, location_type, row_num, col, layer, enable_flag, frozen_flag, product_mixing, batch_mixing, status, tenant_id, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), CAST($5 AS bigint), $6, CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS bigint), 1, 0, 0, 0, 0, $10, CAST($11 AS bigint), now(), '0')",
            &[
                util::opt(next),
                util::opt(code),
                util::opt(&name),
                util::opt(warehouse_id),
                util::opt(area_id),
                location_type.clone(),
                util::opt(row),
                util::opt(col),
                util::opt(layer),
                util::opt(&auth.tenant_id),
                util::opt(auth.user_id),
            ],
        )
        .await?;
        next += 1;
        inserted += 1;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(inserted))))
}

pub async fn storage_location_by_area(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(area_id): Path<i64>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = json_array(
        &mut conn,
        "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT location_id, location_code, location_name, warehouse_id, area_id, location_type, enable_flag, frozen_flag FROM wm_storage_location WHERE del_flag = '0' AND tenant_id = $1 AND area_id = CAST($2 AS bigint) AND enable_flag = 1 ORDER BY location_code) t",
        &[util::opt(&auth.tenant_id), util::opt(area_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// D. 到货通知 WmArrivalNoticeController + E. 到货通知行 WmArrivalNoticeLineController
// ---------------------------------------------------------------------------

const NOTICE_FILTER: &str = "n.del_flag = '0' AND n.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR n.notice_code ILIKE '%' || $2 || '%' OR n.notice_name ILIKE '%' || $2 || '%' \
         OR COALESCE(n.pur_order_code, '') ILIKE '%' || $2 || '%' OR COALESCE(n.vendor_name, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR n.status = $3)";

const NOTICE_COLS: &str = "n.notice_id, n.notice_code, n.notice_name, n.pur_order_code, n.purchase_order_id, n.vendor_id, n.vendor_code, \
    n.vendor_name, n.vendor_nick, n.arrival_date, n.contact, n.phone, n.status, n.select_flow_id, n.remark, n.attr1, n.attr2, n.create_time, \
    (SELECT COUNT(*)::int FROM wm_arrival_notice_line l WHERE l.notice_id = n.notice_id AND l.del_flag = '0') AS line_count, \
    (SELECT COALESCE(SUM(l.quantity_arrival), 0) FROM wm_arrival_notice_line l WHERE l.notice_id = n.notice_id AND l.del_flag = '0') AS total_qty, \
    (SELECT COALESCE(SUM(l.received_qty), 0) FROM wm_arrival_notice_line l WHERE l.notice_id = n.notice_id AND l.del_flag = '0') AS received_qty";

const NOTICE_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT n.notice_id, n.notice_code, n.notice_name, n.pur_order_code, n.purchase_order_id, n.vendor_id, n.vendor_code, n.vendor_name, n.vendor_nick, n.arrival_date, n.contact, n.phone, n.status, n.select_flow_id, n.remark, n.attr1, n.attr2, n.create_time, (SELECT COUNT(*)::int FROM wm_arrival_notice_line l WHERE l.notice_id = n.notice_id AND l.del_flag = '0') AS line_count, (SELECT COALESCE(SUM(l.quantity_arrival), 0) FROM wm_arrival_notice_line l WHERE l.notice_id = n.notice_id AND l.del_flag = '0') AS total_qty, (SELECT COALESCE(SUM(l.received_qty), 0) FROM wm_arrival_notice_line l WHERE l.notice_id = n.notice_id AND l.del_flag = '0') AS received_qty FROM wm_arrival_notice n WHERE n.del_flag = '0' AND n.tenant_id = $1 AND n.notice_id = CAST($2 AS bigint)) t";

const NOTICE_LINE_SELECT: &str = "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.notice_id, l.material_id, l.material_code, l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.quantity_arrival, l.quantity_quanlified, l.received_qty, l.iqc_check, l.iqc_id, l.iqc_code, l.iqc_status, l.remark FROM wm_arrival_notice_line l WHERE l.notice_id = CAST($1 AS bigint) AND l.tenant_id = $2 AND l.del_flag = '0' ORDER BY l.line_id) t";

const NOTICE_LINE_COLS: &str = "l.line_id, l.notice_id, n.notice_code, l.material_id, l.material_code, l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.quantity_arrival, l.quantity_quanlified, l.received_qty, l.iqc_check, l.iqc_id, l.iqc_code, l.iqc_status, l.remark, l.create_time";

const NOTICE_LINE_FILTER: &str = "l.del_flag = '0' AND l.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR l.material_code ILIKE '%' || $2 || '%' OR COALESCE(l.material_name, '') ILIKE '%' || $2 || '%' OR COALESCE(n.notice_code, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR l.notice_id = CAST($3 AS bigint))";

const NOTICE_LINE_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT l.line_id, l.notice_id, n.notice_code, l.material_id, l.material_code, l.material_name, l.material_spec, l.base_uom_id, l.base_uom_name, l.quantity_arrival, l.quantity_quanlified, l.received_qty, l.iqc_check, l.iqc_id, l.iqc_code, l.iqc_status, l.remark, l.create_time FROM wm_arrival_notice_line l LEFT JOIN wm_arrival_notice n ON n.notice_id = l.notice_id WHERE l.del_flag = '0' AND l.tenant_id = $1 AND l.line_id = CAST($2 AS bigint)) t";

fn nested_lines(body: &Value) -> Option<Vec<Value>> {
    for key in ["lines", "wmArrivalNoticeLineList", "wm_arrival_notice_line_list"] {
        if let Some(Value::Array(arr)) = body.get(key) {
            return Some(arr.clone());
        }
    }
    None
}

async fn notice_lines(conn: &mut PgConnection, tenant: &str, notice_id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(conn, NOTICE_LINE_SELECT, &[util::opt(notice_id), util::opt(tenant)]).await?)
}

async fn notice_detail(conn: &mut PgConnection, tenant: &str, locale: Locale, notice_id: i64) -> Result<Value, ApiError> {
    let mut row = fetch_detail(conn, NOTICE_DETAIL, tenant, notice_id, locale, "bill.not_found").await?;
    row["lines"] = json!(notice_lines(conn, tenant, notice_id).await?);
    Ok(row)
}

async fn notice_code_exists(
    conn: &mut PgConnection,
    tenant: &str,
    code: &str,
    exclude: Option<i64>,
) -> Result<bool, sqlx::Error> {
    let cnt = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_arrival_notice WHERE del_flag = '0' AND tenant_id = $1 AND notice_code = $2 AND (CAST($3 AS bigint) IS NULL OR notice_id <> CAST($3 AS bigint))",
        &[util::opt(tenant), util::opt(code), exclude.map(|v| v.to_string())],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    Ok(cnt != "0")
}

async fn notice_editable(conn: &mut PgConnection, tenant: &str, notice_id: i64, locale: Locale) -> Result<String, ApiError> {
    let status = util::scalar(
        conn,
        "SELECT status FROM wm_arrival_notice WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(notice_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    if status != "DRAFT" && status != "REJECTED" {
        return Err(util::bad(locale, "bill.locked"));
    }
    Ok(status)
}

async fn insert_notice_line(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    notice_id: i64,
    line: &Value,
) -> Result<i64, ApiError> {
    let material_id = int_of(line, "material_id").ok_or_else(|| util::bad(Locale::En, "bill.required"))?;
    // 物料校验：调用方已用 locale 解析过多语言提示，这里统一抛 bill.required / wm.material_not_found 由上层捕获
    let mat = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, base_uom_id FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(material_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(Locale::En, "wm.material_not_found"))?;
    let material_code = txt(line, "material_code")
        .or_else(|| mat.get("material_code").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let material_name = txt(line, "material_name")
        .or_else(|| mat.get("material_name").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let material_spec = txt(line, "material_spec")
        .or_else(|| mat.get("material_spec").and_then(Value::as_str).map(str::to_string));
    let base_uom_id = txt(line, "base_uom_id")
        .or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()));
    let base_uom_name = match txt(line, "base_uom_name") {
        Some(name) => Some(name),
        None => match &base_uom_id {
            Some(uid) => util::scalar(
                conn,
                "SELECT uom_name FROM bd_unit_of_measure WHERE uom_id = CAST($1 AS bigint)",
                &[Some(uid.clone())],
            )
            .await?,
            None => None,
        },
    };
    let qty_arrival_raw = txt(line, "quantity_arrival").ok_or_else(|| util::bad(Locale::En, "bill.required"))?;
    let qty_arrival = util::parse_scaled(&qty_arrival_raw, 6).ok_or_else(|| util::bad(Locale::En, "wm.qty_invalid"))?;
    if qty_arrival <= 0 {
        return Err(util::bad(Locale::En, "wm.qty_invalid"));
    }
    let qty_qualified = num_text(txt(line, "quantity_quanlified")).unwrap_or_else(|| "0.000000".to_string());
    let received = match txt(line, "received_qty") {
        Some(raw) => match util::parse_scaled(&raw, 6) {
            Some(v) if v >= 0 => util::format_scaled(v, 6),
            _ => return Err(util::bad(Locale::En, "wm.qty_invalid")),
        },
        None => "0.000000".to_string(),
    };
    let line_id = util::next_id(conn, "wm_arrival_notice_line", "line_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_arrival_notice_line (line_id, notice_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity_arrival, quantity_quanlified, received_qty, iqc_check, iqc_id, iqc_code, iqc_status, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, CAST($9 AS numeric), CAST($10 AS numeric), CAST($11 AS numeric), $12, CAST($13 AS bigint), $14, $15, $16, $17, CAST($18 AS bigint), now(), '0')",
        &[
            util::opt(line_id),
            util::opt(notice_id),
            util::opt(material_id),
            Some(material_code),
            Some(material_name),
            material_spec,
            base_uom_id,
            base_uom_name,
            Some(util::format_scaled(qty_arrival, 6)),
            Some(qty_qualified),
            Some(received),
            txt(line, "iqc_check"),
            int_of(line, "iqc_id").map(|v| v.to_string()),
            txt(line, "iqc_code"),
            txt(line, "iqc_status"),
            txt(line, "remark"),
            util::opt(tenant),
            util::opt(user_id),
        ],
    )
    .await?;
    Ok(line_id)
}

pub async fn arrival_notice_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_arrival_notice n WHERE {NOTICE_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), st.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {NOTICE_COLS} FROM wm_arrival_notice n WHERE {NOTICE_FILTER} ORDER BY n.notice_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            st,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn arrival_notice_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {NOTICE_COLS} FROM wm_arrival_notice n WHERE {NOTICE_FILTER} ORDER BY n.notice_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id), kw, st]).await?;
    let cols = [
        ("notice_code", "notice_code"),
        ("notice_name", "notice_name"),
        ("pur_order_code", "pur_order_code"),
        ("vendor_name", "vendor_name"),
        ("arrival_date", "arrival_date"),
        ("status", "status"),
        ("total_qty", "total_qty"),
        ("received_qty", "received_qty"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "arrival_notices", "arrival-notices.xlsx").await
}

pub async fn arrival_notice_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = notice_detail(&mut conn, &auth.tenant_id, loc, id).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

fn notice_header_fields(body: &Value) -> Vec<Option<String>> {
    vec![
        txt(body, "notice_code"),
        txt(body, "notice_name"),
        txt(body, "pur_order_code"),
        int_of(body, "purchase_order_id").map(|v| v.to_string()),
        int_of(body, "vendor_id").map(|v| v.to_string()),
        txt(body, "vendor_code"),
        txt(body, "vendor_name"),
        txt(body, "vendor_nick"),
        txt(body, "contact"),
        txt(body, "phone"),
        int_of(body, "select_flow_id").map(|v| v.to_string()),
        txt(body, "remark"),
    ]
}

pub async fn arrival_notice_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if txt(&body, "notice_name").is_none() {
        return Err(util::bad(loc, "bill.required"));
    }
    if txt(&body, "notice_code").is_none() {
        let code = util::next_doc_no(conn, "wm_arrival_notice", "notice_code", "AN").await?;
        body["notice_code"] = json!(code);
    }
    let code = txt(&body, "notice_code").unwrap_or_default();
    if notice_code_exists(conn, &auth.tenant_id, &code, None).await? {
        return Err(util::bad_msg(loc, "wm.code_exists", &code));
    }
    let arrival_date = util::resolve_date(loc, txt(&body, "arrival_date").as_deref())?;
    let f = notice_header_fields(&body);
    let id = util::next_id(conn, "wm_arrival_notice", "notice_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_arrival_notice (notice_id, notice_code, notice_name, pur_order_code, purchase_order_id, vendor_id, vendor_code, vendor_name, vendor_nick, arrival_date, contact, phone, status, select_flow_id, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), CAST($6 AS bigint), $7, $8, $9, CAST($10 AS timestamptz), $11, $12, 'DRAFT', CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), now(), '0')",
        &[
            util::opt(id),
            f[0].clone(),
            f[1].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            Some(arrival_date),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            f[11].clone(),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if let Some(lines) = nested_lines(&body) {
        for line in &lines {
            insert_notice_line(conn, &auth.tenant_id, auth.user_id, id, line)
                .await
                .map_err(|_| util::bad(loc, "bill.line_invalid"))?;
        }
    }
    let row = notice_detail(conn, &auth.tenant_id, loc, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn arrival_notice_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let id = int_of(&body, "notice_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = notice_detail(conn, &auth.tenant_id, loc, id).await?;
    if !matches!(current.get("status").and_then(Value::as_str), Some("DRAFT") | Some("REJECTED")) {
        return Err(util::bad(loc, "bill.locked"));
    }
    let merged = merge_obj(
        &body,
        &current,
        &[
            "notice_code", "notice_name", "pur_order_code", "purchase_order_id", "vendor_id", "vendor_code",
            "vendor_name", "vendor_nick", "arrival_date", "contact", "phone", "select_flow_id", "remark",
        ],
    );
    if txt(&merged, "notice_name").is_none() {
        return Err(util::bad(loc, "bill.required"));
    }
    let code = txt(&merged, "notice_code").ok_or_else(|| util::bad(loc, "bill.required"))?;
    if notice_code_exists(conn, &auth.tenant_id, &code, Some(id)).await? {
        return Err(util::bad_msg(loc, "wm.code_exists", &code));
    }
    let arrival_date = util::resolve_date(loc, txt(&merged, "arrival_date").as_deref())?;
    let f = notice_header_fields(&merged);
    util::exec(
        conn,
        "UPDATE wm_arrival_notice SET notice_code = $3, notice_name = $4, pur_order_code = $5, purchase_order_id = CAST($6 AS bigint), vendor_id = CAST($7 AS bigint), vendor_code = $8, vendor_name = $9, vendor_nick = $10, arrival_date = CAST($11 AS timestamptz), contact = $12, phone = $13, select_flow_id = CAST($14 AS bigint), remark = $15, update_by = CAST($16 AS bigint), update_time = now() WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            f[0].clone(),
            f[1].clone(),
            f[2].clone(),
            f[3].clone(),
            f[4].clone(),
            f[5].clone(),
            f[6].clone(),
            f[7].clone(),
            Some(arrival_date),
            f[8].clone(),
            f[9].clone(),
            f[10].clone(),
            f[11].clone(),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if let Some(lines) = nested_lines(&body) {
        util::exec(
            conn,
            "UPDATE wm_arrival_notice_line SET del_flag = '1', update_time = now() WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?;
        for line in &lines {
            insert_notice_line(conn, &auth.tenant_id, auth.user_id, id, line)
                .await
                .map_err(|_| util::bad(loc, "bill.line_invalid"))?;
        }
    }
    let row = notice_detail(conn, &auth.tenant_id, loc, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn arrival_notice_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        notice_editable(conn, &auth.tenant_id, *id, loc).await?;
    }
    let mut deleted = 0u64;
    for id in &ids {
        util::exec(
            conn,
            "UPDATE wm_arrival_notice_line SET del_flag = '1', update_time = now() WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?;
        deleted += util::exec(
            conn,
            "UPDATE wm_arrival_notice SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

pub async fn arrival_notice_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(notice_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = parse_optional_json(&raw);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT notice_id, notice_code, status, select_flow_id FROM wm_arrival_notice WHERE del_flag = '0' AND tenant_id = $1 AND notice_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(notice_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = row.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "DRAFT" && status != "REJECTED" {
        return Err(util::bad(loc, "bill.locked"));
    }
    let flow = int_of(&body, "select_flow_id")
        .or(q.select_flow_id)
        .or_else(|| row.get("select_flow_id").and_then(Value::as_i64));
    let Some(flow) = flow else {
        return Err(util::bad(loc, "wm.flow_required"));
    };
    util::exec(
        conn,
        "UPDATE wm_arrival_notice SET status = 'APPROVED', select_flow_id = CAST($3 AS bigint), update_by = CAST($4 AS bigint), update_time = now() WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(notice_id),
            util::opt(&auth.tenant_id),
            util::opt(flow),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "notice_id": notice_id,
        "status": "APPROVED",
        "select_flow_id": flow,
    }))))
}

pub async fn arrival_notice_receive(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(notice_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let notice = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT notice_id, notice_code, pur_order_code, purchase_order_id, vendor_id, vendor_code, vendor_name, vendor_nick, status FROM wm_arrival_notice WHERE del_flag = '0' AND tenant_id = $1 AND notice_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(notice_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    let status = notice.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "APPROVED" && status != "PARTIAL_RECEIVED" {
        return Err(util::bad(loc, "wm.not_receivable"));
    }
    if let Some(existing) = util::scalar(
        conn,
        "SELECT receive_id::text FROM wm_material_receive WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'DRAFT' AND del_flag = '0' ORDER BY receive_id LIMIT 1",
        &[util::opt(notice_id), util::opt(&auth.tenant_id)],
    )
    .await?
    {
        let existing_id = existing.parse::<i64>().unwrap_or(0);
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!(existing_id))));
    }
    let lines = notice_lines(conn, &auth.tenant_id, notice_id).await?;
    let mut pending: Vec<(Value, String)> = Vec::new();
    for line in lines {
        let arrival = line
            .get("quantity_arrival")
            .map(|v| util::parse_scaled(&v.to_string(), 6))
            .unwrap_or(None);
        let received = match line.get("received_qty") {
            Some(Value::Null) | None => Some(0i128),
            Some(v) => util::parse_scaled(&v.to_string(), 6),
        };
        let (Some(arrival), Some(received)) = (arrival, received) else {
            return Err(util::bad(loc, "wm.qty_invalid"));
        };
        if arrival <= 0 || received < 0 || received > arrival {
            return Err(util::bad(loc, "wm.qty_invalid"));
        }
        let remaining = arrival - received;
        if remaining > 0 {
            pending.push((line, util::format_scaled(remaining, 6)));
        }
    }
    if pending.is_empty() {
        return Err(util::bad(loc, "wm.no_remainder"));
    }
    let receive_id = util::next_id(conn, "wm_material_receive", "receive_id").await?;
    let prefix = format!("RC{}", chrono::Utc::now().format("%Y%m%d"));
    let code = util::next_doc_no(conn, "wm_material_receive", "receive_code", &prefix).await?;
    let notice_code = notice.get("notice_code").and_then(Value::as_str).unwrap_or("").to_string();
    util::exec(
        conn,
        "INSERT INTO wm_material_receive (receive_id, receive_code, receive_name, notice_id, notice_code, pur_id, pur_code, vendor_id, vendor_code, vendor_name, vendor_nick, receive_date, status, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, CAST($6 AS bigint), $7, CAST($8 AS bigint), $9, $10, $11, now(), 'DRAFT', $12, $13, CAST($14 AS bigint), now(), '0')",
        &[
            util::opt(receive_id),
            util::opt(&code),
            Some("采购到货收货单".to_string()),
            util::opt(notice_id),
            Some(notice_code),
            notice.get("purchase_order_id").and_then(Value::as_i64).map(|v| v.to_string()),
            notice.get("pur_order_code").and_then(Value::as_str).map(str::to_string),
            notice.get("vendor_id").and_then(Value::as_i64).map(|v| v.to_string()),
            notice.get("vendor_code").and_then(Value::as_str).map(str::to_string),
            notice.get("vendor_name").and_then(Value::as_str).map(str::to_string),
            notice.get("vendor_nick").and_then(Value::as_str).map(str::to_string),
            Some("由到货通知生成".to_string()),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    for (line, remaining) in &pending {
        let line_id = util::next_id(conn, "wm_material_receive_line", "line_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_material_receive_line (line_id, receive_id, notice_line_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, quantity_received, remark, tenant_id, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), $5, $6, $7, $8, $9, CAST($10 AS numeric), $11, $12, CAST($13 AS bigint), now(), '0')",
            &[
                util::opt(line_id),
                util::opt(receive_id),
                line.get("line_id").and_then(Value::as_i64).map(|v| v.to_string()),
                line.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                line.get("material_code").and_then(Value::as_str).map(str::to_string),
                line.get("material_name").and_then(Value::as_str).map(str::to_string),
                line.get("material_spec").and_then(Value::as_str).map(str::to_string),
                line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                Some(remaining.clone()),
                line.get("remark").and_then(Value::as_str).map(str::to_string),
                util::opt(&auth.tenant_id),
                util::opt(auth.user_id),
            ],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(receive_id))))
}

pub async fn arrival_notice_close_remainder(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(notice_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = parse_optional_json(&raw);
    let reason = txt(&body, "reason").ok_or_else(|| util::bad(loc, "wm.reason_required"))?;
    if reason.chars().count() > 255 {
        return Err(util::bad(loc, "wm.reason_required"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let status = util::scalar(
        conn,
        "SELECT status FROM wm_arrival_notice WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(notice_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    if status != "APPROVED" && status != "PARTIAL_RECEIVED" {
        return Err(util::bad(loc, "wm.not_receivable"));
    }
    let pending = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_material_receive WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND status = 'DRAFT' AND del_flag = '0'",
        &[util::opt(notice_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if pending != "0" {
        return Err(util::bad(loc, "wm.receipt_pending"));
    }
    let lines = notice_lines(conn, &auth.tenant_id, notice_id).await?;
    let mut has_remainder = false;
    for line in &lines {
        let arrival = line
            .get("quantity_arrival")
            .map(|v| util::parse_scaled(&v.to_string(), 6))
            .unwrap_or(None);
        let received = match line.get("received_qty") {
            Some(Value::Null) | None => Some(0i128),
            Some(v) => util::parse_scaled(&v.to_string(), 6),
        };
        let (Some(arrival), Some(received)) = (arrival, received) else {
            return Err(util::bad(loc, "wm.qty_invalid"));
        };
        if arrival > received {
            has_remainder = true;
            break;
        }
    }
    if !has_remainder {
        return Err(util::bad(loc, "wm.no_remainder"));
    }
    util::exec(
        conn,
        "UPDATE wm_arrival_notice SET status = 'CLOSED', attr2 = $3, update_by = CAST($4 AS bigint), update_time = now() WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(notice_id),
            util::opt(&auth.tenant_id),
            Some(reason),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    let mut conn2 = state.pool.acquire().await?;
    let row = notice_detail(&mut conn2, &auth.tenant_id, loc, notice_id).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn arrival_notice_proc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(notice_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let exists = util::scalar(
        &mut conn,
        "SELECT COALESCE(CAST(select_flow_id AS text), '') FROM wm_arrival_notice WHERE notice_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(notice_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    match exists {
        Some(flow) => Ok(Json(ApiEnvelope::ok(json!(flow)))),
        None => Err(util::not_found(loc, "bill.not_found")),
    }
}

pub async fn arrival_notice_line_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let notice = q.notice_id.map(|v| v.to_string());
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_arrival_notice_line l LEFT JOIN wm_arrival_notice n ON n.notice_id = l.notice_id WHERE {NOTICE_LINE_FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone(), notice.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {NOTICE_LINE_COLS} FROM wm_arrival_notice_line l LEFT JOIN wm_arrival_notice n ON n.notice_id = l.notice_id WHERE {NOTICE_LINE_FILTER} ORDER BY l.line_id DESC LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            notice,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn arrival_notice_line_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let notice = q.notice_id.map(|v| v.to_string());
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {NOTICE_LINE_COLS} FROM wm_arrival_notice_line l LEFT JOIN wm_arrival_notice n ON n.notice_id = l.notice_id WHERE {NOTICE_LINE_FILTER} ORDER BY l.line_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id), kw, notice]).await?;
    let cols = [
        ("notice_code", "notice_code"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("base_uom_name", "base_uom_name"),
        ("quantity_arrival", "quantity_arrival"),
        ("received_qty", "received_qty"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "arrival_notice_lines", "arrival-notice-lines.xlsx").await
}

pub async fn arrival_notice_line_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, NOTICE_LINE_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn arrival_notice_line_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let notice_id = int_of(&body, "notice_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    notice_editable(conn, &auth.tenant_id, notice_id, loc).await?;
    let line_id = insert_notice_line(conn, &auth.tenant_id, auth.user_id, notice_id, &body)
        .await
        .map_err(|_| util::bad(loc, "bill.line_invalid"))?;
    let row = fetch_detail(conn, NOTICE_LINE_DETAIL, &auth.tenant_id, line_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn arrival_notice_line_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let line_id = int_of(&body, "line_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, NOTICE_LINE_DETAIL, &auth.tenant_id, line_id, loc, "bill.not_found").await?;
    let notice_id = current.get("notice_id").and_then(Value::as_i64).unwrap_or(0);
    notice_editable(conn, &auth.tenant_id, notice_id, loc).await?;
    let merged = merge_obj(
        &body,
        &current,
        &[
            "material_id", "material_code", "material_name", "material_spec", "base_uom_id", "base_uom_name",
            "quantity_arrival", "quantity_quanlified", "received_qty", "iqc_check", "iqc_id", "iqc_code", "iqc_status", "remark",
        ],
    );
    let material_id = int_of(&merged, "material_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mat = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_code, material_name, material_spec, base_uom_id FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(material_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.material_not_found"))?;
    let qty_raw = txt(&merged, "quantity_arrival").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let qty = util::parse_scaled(&qty_raw, 6).ok_or_else(|| util::bad(loc, "wm.qty_invalid"))?;
    if qty <= 0 {
        return Err(util::bad(loc, "wm.qty_invalid"));
    }
    let received = match txt(&merged, "received_qty") {
        Some(raw) => match util::parse_scaled(&raw, 6) {
            Some(v) if v >= 0 => util::format_scaled(v, 6),
            _ => return Err(util::bad(loc, "wm.qty_invalid")),
        },
        None => "0.000000".to_string(),
    };
    let material_code = txt(&merged, "material_code")
        .or_else(|| mat.get("material_code").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let material_name = txt(&merged, "material_name")
        .or_else(|| mat.get("material_name").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let material_spec = txt(&merged, "material_spec")
        .or_else(|| mat.get("material_spec").and_then(Value::as_str).map(str::to_string));
    let base_uom_id = txt(&merged, "base_uom_id")
        .or_else(|| mat.get("base_uom_id").and_then(Value::as_i64).map(|v| v.to_string()));
    let base_uom_name = match txt(&merged, "base_uom_name") {
        Some(name) => Some(name),
        None => match &base_uom_id {
            Some(uid) => util::scalar(
                conn,
                "SELECT uom_name FROM bd_unit_of_measure WHERE uom_id = CAST($1 AS bigint)",
                &[Some(uid.clone())],
            )
            .await?,
            None => None,
        },
    };
    util::exec(
        conn,
        "UPDATE wm_arrival_notice_line SET material_id = CAST($3 AS bigint), material_code = $4, material_name = $5, material_spec = $6, base_uom_id = $7, base_uom_name = $8, quantity_arrival = CAST($9 AS numeric), quantity_quanlified = CAST($10 AS numeric), received_qty = CAST($11 AS numeric), iqc_check = $12, iqc_id = CAST($13 AS bigint), iqc_code = $14, iqc_status = $15, remark = $16, update_by = CAST($17 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(line_id),
            util::opt(&auth.tenant_id),
            util::opt(material_id),
            Some(material_code),
            Some(material_name),
            material_spec,
            base_uom_id,
            base_uom_name,
            Some(util::format_scaled(qty, 6)),
            num_text(txt(&merged, "quantity_quanlified")).or_else(|| Some("0.000000".to_string())),
            Some(received),
            txt(&merged, "iqc_check"),
            int_of(&merged, "iqc_id").map(|v| v.to_string()),
            txt(&merged, "iqc_code"),
            txt(&merged, "iqc_status"),
            txt(&merged, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, NOTICE_LINE_DETAIL, &auth.tenant_id, line_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn arrival_notice_line_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut deleted = 0u64;
    for id in &ids {
        let notice_id = util::scalar(
            conn,
            "SELECT notice_id::text FROM wm_arrival_notice_line WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
        let notice_id = notice_id.parse::<i64>().unwrap_or(0);
        notice_editable(conn, &auth.tenant_id, notice_id, loc).await?;
        deleted += util::exec(
            conn,
            "UPDATE wm_arrival_notice_line SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE line_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": deleted}))))
}

// ---------------------------------------------------------------------------
// F. 上架规则 WmPutawayRuleController / G. 上架推荐 WmPutawayRecommendationController
// H. 拣货规则 WmPickingRuleController
// ---------------------------------------------------------------------------

const RULE_FILTER: &str = "r.del_flag = '0' AND r.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR r.rule_code ILIKE '%' || $2 || '%' OR r.rule_name ILIKE '%' || $2 || '%' OR COALESCE(w.warehouse_name, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR r.warehouse_id = CAST($3 AS bigint)) \
    AND (CAST($4 AS text) IS NULL OR r.status = $4)";

const RULE_SELECT_BASE: &str = "SELECT {cols} FROM {table} r LEFT JOIN wm_warehouse w ON w.warehouse_id = r.warehouse_id LEFT JOIN bd_material_category c ON c.category_id = r.material_category_id WHERE {filter} ORDER BY r.priority NULLS LAST, r.rule_id DESC {tail}";

const PUTAWAY_RULE_COLS: &str = "r.rule_id, r.rule_code, r.rule_name, r.warehouse_id, w.warehouse_code, w.warehouse_name, r.material_category_id, c.category_code, c.category_name, r.strategy_type, r.priority, r.status, r.remark, r.create_time";
const PUTAWAY_RULE_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT r.rule_id, r.rule_code, r.rule_name, r.warehouse_id, w.warehouse_code, w.warehouse_name, r.material_category_id, c.category_code, c.category_name, r.strategy_type, r.priority, r.status, r.remark, r.create_time FROM wm_putaway_rule r LEFT JOIN wm_warehouse w ON w.warehouse_id = r.warehouse_id LEFT JOIN bd_material_category c ON c.category_id = r.material_category_id WHERE r.del_flag = '0' AND r.tenant_id = $1 AND r.rule_id = CAST($2 AS bigint)) t";

const PICKING_RULE_COLS: &str = "r.rule_id, r.rule_code, r.rule_name, r.warehouse_id, w.warehouse_code, w.warehouse_name, r.material_category_id, c.category_code, c.category_name, r.strategy_type, r.priority, r.status, r.remark, r.create_time";
const PICKING_RULE_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT r.rule_id, r.rule_code, r.rule_name, r.warehouse_id, w.warehouse_code, w.warehouse_name, r.material_category_id, c.category_code, c.category_name, r.strategy_type, r.priority, r.status, r.remark, r.create_time FROM wm_picking_rule r LEFT JOIN wm_warehouse w ON w.warehouse_id = r.warehouse_id LEFT JOIN bd_material_category c ON c.category_id = r.material_category_id WHERE r.del_flag = '0' AND r.tenant_id = $1 AND r.rule_id = CAST($2 AS bigint)) t";

async fn rule_code_exists(
    conn: &mut PgConnection,
    table: &str,
    tenant: &str,
    code: &str,
    exclude: Option<i64>,
) -> Result<bool, sqlx::Error> {
    // table 仅来自内部常量
    let sql = format!(
        "SELECT COUNT(*)::text FROM {table} WHERE del_flag = '0' AND tenant_id = $1 AND rule_code = $2 AND (CAST($3 AS bigint) IS NULL OR rule_id <> CAST($3 AS bigint))"
    );
    let cnt = util::scalar(conn, &sql, &[util::opt(tenant), util::opt(code), exclude.map(|v| v.to_string())])
        .await?
        .unwrap_or_else(|| "0".to_string());
    Ok(cnt != "0")
}

async fn validate_rule_refs(
    conn: &mut PgConnection,
    tenant: &str,
    warehouse_id: i64,
    category_id: Option<i64>,
    locale: Locale,
) -> Result<(), ApiError> {
    let exists = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[util::opt(warehouse_id), util::opt(tenant)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if exists == "0" {
        return Err(util::bad(locale, "wm.warehouse_not_found"));
    }
    if let Some(cid) = category_id {
        let found = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM bd_material_category WHERE category_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(cid), util::opt(tenant)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if found == "0" {
            return Err(util::bad(locale, "bill.lookup_invalid"));
        }
    }
    Ok(())
}

async fn rule_list_impl(
    state: &AppState,
    auth: &AuthContext,
    q: &WmQuery,
    table: &str,
    cols: &str,
) -> Result<Value, ApiError> {
    let (page, size) = q.paging();
    let kw = q.kw();
    let wh = q.warehouse_id.map(|v| v.to_string());
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let count_sql = format!(
        "SELECT COUNT(*)::text FROM {table} r LEFT JOIN wm_warehouse w ON w.warehouse_id = r.warehouse_id WHERE {RULE_FILTER}"
    );
    let total = util::scalar(&mut conn, &count_sql, &[util::opt(&auth.tenant_id), kw.clone(), wh.clone(), st.clone()])
        .await?
        .unwrap_or_else(|| "0".to_string())
        .parse::<i64>()
        .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM ({} ) t",
        RULE_SELECT_BASE
            .replace("{cols}", cols)
            .replace("{table}", table)
            .replace("{filter}", RULE_FILTER)
            .replace("{tail}", "LIMIT CAST($5 AS bigint) OFFSET CAST($6 AS bigint)")
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            wh,
            st,
            util::opt(size),
            util::opt((page - 1) * size),
        ],
    )
    .await?;
    Ok(page_json(items, total, page, size))
}

async fn rule_export_impl(
    state: &AppState,
    auth: &AuthContext,
    q: &WmQuery,
    table: &str,
    cols: &str,
    sheet: &str,
    filename: &str,
) -> Result<Response, ApiError> {
    let kw = q.kw();
    let wh = q.warehouse_id.map(|v| v.to_string());
    let st = q.st();
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM ({} ) t",
        RULE_SELECT_BASE
            .replace("{cols}", cols)
            .replace("{table}", table)
            .replace("{filter}", RULE_FILTER)
            .replace("{tail}", "LIMIT 5000")
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id), kw, wh, st]).await?;
    let export_cols = [
        ("rule_code", "rule_code"),
        ("rule_name", "rule_name"),
        ("warehouse_code", "warehouse_code"),
        ("warehouse_name", "warehouse_name"),
        ("category_name", "category_name"),
        ("strategy_type", "strategy_type"),
        ("priority", "priority"),
        ("status", "status"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &export_cols, sheet, filename).await
}

async fn rule_create_impl(
    state: &AppState,
    auth: &AuthContext,
    body: Value,
    table: &str,
    detail_sql: &str,
    code_prefix: &str,
    strategies: &[&str],
    default_strategy: Option<&str>,
    locale: Locale,
) -> Result<Value, ApiError> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut body = body;
    let rule_name = txt(&body, "rule_name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let warehouse_id = int_of(&body, "warehouse_id").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let category_id = int_of(&body, "material_category_id");
    validate_rule_refs(conn, &auth.tenant_id, warehouse_id, category_id, locale).await?;
    if txt(&body, "rule_code").is_none() {
        let code = util::next_doc_no(conn, table, "rule_code", code_prefix).await?;
        body["rule_code"] = json!(code);
    }
    let rule_code = txt(&body, "rule_code").unwrap_or_default();
    if rule_code_exists(conn, table, &auth.tenant_id, &rule_code, None).await? {
        return Err(util::bad_msg(locale, "wm.code_exists", &rule_code));
    }
    let strategy = txt(&body, "strategy_type")
        .or_else(|| default_strategy.map(str::to_string))
        .ok_or_else(|| util::bad(locale, "bill.required"))?;
    if !strategies.contains(&strategy.as_str()) {
        return Err(util::bad(locale, "wm.strategy_invalid"));
    }
    let priority = int_of(&body, "priority").unwrap_or(10);
    let status = txt(&body, "status").unwrap_or_else(|| "0".to_string());
    let id = util::next_id(conn, table, "rule_id").await?;
    let insert_sql = format!(
        "INSERT INTO {table} (rule_id, tenant_id, rule_code, rule_name, warehouse_id, material_category_id, strategy_type, priority, status, remark, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), CAST($6 AS bigint), $7, CAST($8 AS integer), $9, $10, CAST($11 AS bigint), now(), '0')"
    );
    util::exec(
        conn,
        &insert_sql,
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            util::opt(rule_code),
            util::opt(rule_name),
            util::opt(warehouse_id),
            category_id.map(|v| v.to_string()),
            util::opt(strategy),
            util::opt(priority),
            util::opt(status),
            txt(&body, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, detail_sql, &auth.tenant_id, id, locale, "bill.not_found").await?;
    tx.commit().await?;
    Ok(row)
}

async fn rule_update_impl(
    state: &AppState,
    auth: &AuthContext,
    body: Value,
    table: &str,
    detail_sql: &str,
    strategies: &[&str],
    locale: Locale,
) -> Result<Value, ApiError> {
    let id = int_of(&body, "rule_id").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, detail_sql, &auth.tenant_id, id, locale, "bill.not_found").await?;
    let merged = merge_obj(
        &body,
        &current,
        &["rule_code", "rule_name", "warehouse_id", "material_category_id", "strategy_type", "priority", "status", "remark"],
    );
    let rule_name = txt(&merged, "rule_name").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let rule_code = txt(&merged, "rule_code").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let warehouse_id = int_of(&merged, "warehouse_id").ok_or_else(|| util::bad(locale, "bill.required"))?;
    let category_id = int_of(&merged, "material_category_id");
    validate_rule_refs(conn, &auth.tenant_id, warehouse_id, category_id, locale).await?;
    if rule_code_exists(conn, table, &auth.tenant_id, &rule_code, Some(id)).await? {
        return Err(util::bad_msg(locale, "wm.code_exists", &rule_code));
    }
    let strategy = txt(&merged, "strategy_type").ok_or_else(|| util::bad(locale, "bill.required"))?;
    if !strategies.contains(&strategy.as_str()) {
        return Err(util::bad(locale, "wm.strategy_invalid"));
    }
    let update_sql = format!(
        "UPDATE {table} SET rule_code = $3, rule_name = $4, warehouse_id = CAST($5 AS bigint), material_category_id = CAST($6 AS bigint), strategy_type = $7, priority = CAST($8 AS integer), status = $9, remark = $10, update_by = CAST($11 AS bigint), update_time = now() WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'"
    );
    util::exec(
        conn,
        &update_sql,
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            util::opt(rule_code),
            util::opt(rule_name),
            util::opt(warehouse_id),
            category_id.map(|v| v.to_string()),
            util::opt(strategy),
            util::opt(int_of(&merged, "priority").unwrap_or(10)),
            txt(&merged, "status").or_else(|| Some("0".to_string())),
            txt(&merged, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, detail_sql, &auth.tenant_id, id, locale, "bill.not_found").await?;
    tx.commit().await?;
    Ok(row)
}

async fn rule_remove_impl(
    state: &AppState,
    auth: &AuthContext,
    ids_raw: &str,
    table: &str,
    locale: Locale,
) -> Result<Value, ApiError> {
    let ids = parse_ids(ids_raw, locale)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let sql = format!(
        "UPDATE {table} SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'"
    );
    let mut deleted = 0u64;
    for id in &ids {
        deleted += util::exec(
            conn,
            &sql,
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(json!({"deleted": deleted}))
}

pub async fn putaway_rule_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(
        rule_list_impl(&state, &auth, &q, "wm_putaway_rule", PUTAWAY_RULE_COLS).await?,
    )))
}

pub async fn putaway_rule_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    rule_export_impl(&state, &auth, &q, "wm_putaway_rule", PUTAWAY_RULE_COLS, "putaway_rules", "putaway-rules.xlsx").await
}

pub async fn putaway_rule_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, PUTAWAY_RULE_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn putaway_rule_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let row = rule_create_impl(
        &state, &auth, body, "wm_putaway_rule", PUTAWAY_RULE_DETAIL, "PR",
        &["NEAREST_EMPTY", "CLASS_BASED", "FIFO_LOCATION"], None, loc,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn putaway_rule_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let row = rule_update_impl(
        &state, &auth, body, "wm_putaway_rule", PUTAWAY_RULE_DETAIL,
        &["NEAREST_EMPTY", "CLASS_BASED", "FIFO_LOCATION"], loc,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn putaway_rule_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let data = rule_remove_impl(&state, &auth, &ids, "wm_putaway_rule", loc).await?;
    Ok(Json(ApiEnvelope::ok(data)))
}

pub async fn picking_rule_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(
        rule_list_impl(&state, &auth, &q, "wm_picking_rule", PICKING_RULE_COLS).await?,
    )))
}

pub async fn picking_rule_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    rule_export_impl(&state, &auth, &q, "wm_picking_rule", PICKING_RULE_COLS, "picking_rules", "picking-rules.xlsx").await
}

pub async fn picking_rule_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, PICKING_RULE_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn picking_rule_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let row = rule_create_impl(
        &state, &auth, body, "wm_picking_rule", PICKING_RULE_DETAIL, "PK", &["FIFO", "FEFO"], Some("FIFO"), loc,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn picking_rule_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let row = rule_update_impl(
        &state, &auth, body, "wm_picking_rule", PICKING_RULE_DETAIL, &["FIFO", "FEFO"], loc,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn picking_rule_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let data = rule_remove_impl(&state, &auth, &ids, "wm_picking_rule", loc).await?;
    Ok(Json(ApiEnvelope::ok(data)))
}

struct PutawayInput {
    material_id: i64,
    warehouse_id: i64,
    quantity: String,
    batch_id: Option<i64>,
}

fn putaway_no_rule(locale: Locale) -> Value {
    json!({
        "locationId": null,
        "locationCode": null,
        "eligible": false,
        "capacityKnown": false,
        "availableQuantity": null,
        "missingReasons": [t(locale, "wm.putaway_no_rule")],
    })
}

fn opt_f64(value: Option<&Value>) -> f64 {
    value
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
        })
        .unwrap_or(0.0)
}

async fn putaway_recommend_impl(
    state: &AppState,
    auth: &AuthContext,
    locale: Locale,
    input: PutawayInput,
) -> Result<Value, ApiError> {
    let qty_micro = util::parse_scaled(&input.quantity, 6).ok_or_else(|| util::bad(locale, "wm.putaway_required"))?;
    if qty_micro <= 0 {
        return Err(util::bad(locale, "wm.putaway_required"));
    }
    let qty = qty_micro as f64 / 1_000_000.0;
    let mut conn = state.pool.acquire().await?;
    let material = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, category_id, is_batch_manage, allow_mixed_lot, weight::float8 AS weight, volume::float8 AS volume, base_uom_id::text AS base_uom_id FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(input.material_id), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.material_not_found"))?;
    let category_id = material.get("category_id").and_then(Value::as_i64);
    let cat_bind = category_id.map(|v| v.to_string());
    let rule = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_code, strategy_type FROM wm_putaway_rule WHERE tenant_id = $1 AND status = '0' AND del_flag = '0' AND warehouse_id = CAST($2 AS bigint) AND (material_category_id IS NULL OR material_category_id = CAST($3 AS bigint)) ORDER BY priority NULLS LAST, rule_id ASC LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(input.warehouse_id), cat_bind.clone()],
    )
    .await?;
    let Some(rule) = rule else {
        return Ok(putaway_no_rule(locale));
    };
    let strategy = rule.get("strategy_type").and_then(Value::as_str).unwrap_or("").to_string();
    let order = match strategy.as_str() {
        "NEAREST_EMPTY" => "l.area_id NULLS LAST, l.rack_id NULLS LAST, l.layer NULLS LAST, l.col NULLS LAST, l.location_id",
        "CLASS_BASED" => "(CASE WHEN l.category_id = CAST($3 AS bigint) THEN 0 ELSE 1 END), l.location_id",
        "FIFO_LOCATION" => "l.last_inbound_time NULLS FIRST, l.location_id",
        _ => return Err(util::bad(locale, "wm.strategy_invalid")),
    };
    let candidates_sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.area_id, l.rack_id, l.layer, l.col, l.category_id, l.enable_flag, l.frozen_flag, l.product_mixing, l.batch_mixing, l.location_type, l.max_loa::float8 AS max_loa, COALESCE((l.config_json->>'capacityVolumeM3')::float8, 0) AS capacity_volume FROM wm_storage_location l JOIN wm_storage_area a ON a.area_id = l.area_id AND a.del_flag = '0' AND a.enable_flag = 1 AND a.frozen_flag = 0 WHERE l.del_flag = '0' AND l.tenant_id = $1 AND l.warehouse_id = CAST($2 AS bigint) AND l.enable_flag = 1 AND l.frozen_flag = 0 ORDER BY {order} LIMIT 500) t"
    );
    let candidates = util::rows(
        &mut conn,
        &candidates_sql,
        &[util::opt(&auth.tenant_id), util::opt(input.warehouse_id), cat_bind],
    )
    .await?;
    if candidates.is_empty() {
        return Ok(json!({
            "locationId": null,
            "locationCode": null,
            "eligible": false,
            "capacityKnown": false,
            "availableQuantity": null,
            "missingReasons": [t(locale, "wm.putaway_no_candidate")],
        }));
    }
    let mat_weight = opt_f64(material.get("weight"));
    let mat_volume = opt_f64(material.get("volume"));
    let mat_uom = material.get("base_uom_id").and_then(Value::as_str).unwrap_or("").to_string();
    let mat_id = material.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let batch_managed = material.get("is_batch_manage").and_then(Value::as_i64).unwrap_or(0) == 1;
    let allow_mixed_lot = material.get("allow_mixed_lot").and_then(Value::as_i64).unwrap_or(0) == 1;

    let mut first: Option<Value> = None;
    for cand in candidates {
        let lid = cand.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        let mut reasons: Vec<String> = Vec::new();
        let mut push = |reason: String| {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        };
        if cand.get("location_type").and_then(Value::as_str) == Some("QUARANTINE") {
            push(t(locale, "wm.putaway_quarantine").to_string());
        }
        let loc_cat = cand.get("category_id").and_then(Value::as_i64).unwrap_or(0);
        if loc_cat > 0 && Some(loc_cat) != category_id {
            push(t(locale, "wm.putaway_category_mismatch").to_string());
        }
        if batch_managed && input.batch_id.is_none() {
            push(t(locale, "wm.putaway_batch_required").to_string());
        }
        let max_loa = opt_f64(cand.get("max_loa"));
        let capacity_volume = opt_f64(cand.get("capacity_volume"));
        let mut known = max_loa > 0.0 && capacity_volume > 0.0 && mat_weight > 0.0 && mat_volume > 0.0 && !mat_uom.is_empty();
        if !known {
            push(t(locale, "wm.putaway_measure_unknown").to_string());
        }
        let product_mixing = cand.get("product_mixing").and_then(Value::as_i64).unwrap_or(0) == 1;
        let batch_mixing = cand.get("batch_mixing").and_then(Value::as_i64).unwrap_or(0) == 1;
        let stocks = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.material_id, s.batch_id, s.batch_code, s.stock_quantity::float8 AS stock_quantity, m.weight::float8 AS weight, m.volume::float8 AS volume, m.base_uom_id::text AS base_uom_id FROM wm_material_stock s LEFT JOIN bd_material m ON m.material_id = s.material_id WHERE s.location_id = CAST($1 AS bigint) AND s.tenant_id = $2 AND s.del_flag = '0' AND s.stock_quantity > 0) t",
            &[util::opt(lid), util::opt(&auth.tenant_id)],
        )
        .await?;
        let mut used_weight = 0.0f64;
        let mut used_volume = 0.0f64;
        for stock in &stocks {
            let sq = opt_f64(stock.get("stock_quantity"));
            let sid = stock.get("material_id").and_then(Value::as_i64).unwrap_or(0);
            if sid != mat_id {
                if !product_mixing {
                    push(t(locale, "wm.putaway_mixing").to_string());
                }
            } else {
                let sb = stock.get("batch_id").and_then(Value::as_i64);
                let same_batch = if input.batch_id.is_some() || sb.is_some() {
                    input.batch_id == sb
                } else {
                    stock.get("batch_code").and_then(Value::as_str).unwrap_or("")
                        == material.get("batch_code").and_then(Value::as_str).unwrap_or("")
                };
                if !same_batch && (!batch_mixing || !allow_mixed_lot) {
                    push(t(locale, "wm.putaway_batch_mixing").to_string());
                }
            }
            let sw = opt_f64(stock.get("weight"));
            let sv = opt_f64(stock.get("volume"));
            let suom = stock.get("base_uom_id").and_then(Value::as_str).unwrap_or("");
            if sw <= 0.0 || sv <= 0.0 || suom.is_empty() || suom != mat_uom {
                known = false;
                push(t(locale, "wm.putaway_measure_unknown").to_string());
                continue;
            }
            used_weight += sq * sw;
            used_volume += sq * sv;
        }
        let mut available: Option<f64> = None;
        if known {
            let by_weight = (max_loa - used_weight).max(0.0) / mat_weight;
            let by_volume = (capacity_volume - used_volume).max(0.0) / mat_volume;
            let avail = by_weight.min(by_volume);
            available = Some((avail * 1_000_000.0).round() / 1_000_000.0);
            if qty > by_weight {
                push(t(locale, "wm.putaway_weight_insufficient").to_string());
            }
            if qty > by_volume {
                push(t(locale, "wm.putaway_volume_insufficient").to_string());
            }
        }
        let eligible = known && reasons.is_empty();
        let result = json!({
            "locationId": lid,
            "locationCode": cand.get("location_code").cloned().unwrap_or(Value::Null),
            "eligible": eligible,
            "capacityKnown": known,
            "availableQuantity": available,
            "missingReasons": reasons,
        });
        if eligible {
            return Ok(result);
        }
        if first.is_none() {
            first = Some(result);
        }
    }
    Ok(first.unwrap_or_else(|| {
        json!({
            "locationId": null,
            "locationCode": null,
            "eligible": false,
            "capacityKnown": false,
            "availableQuantity": null,
            "missingReasons": [t(locale, "wm.putaway_no_candidate")],
        })
    }))
}

pub async fn putaway_recommend_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let material_id = q.material_id.ok_or_else(|| util::bad(loc, "wm.putaway_required"))?;
    let warehouse_id = q.warehouse_id.ok_or_else(|| util::bad(loc, "wm.putaway_required"))?;
    let quantity = q.quantity.clone().ok_or_else(|| util::bad(loc, "wm.putaway_required"))?;
    let data = putaway_recommend_impl(
        &state,
        &auth,
        loc,
        PutawayInput { material_id, warehouse_id, quantity, batch_id: q.batch_id },
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(data)))
}

pub async fn putaway_recommend_post(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let material_id = int_of(&body, "material_id").ok_or_else(|| util::bad(loc, "wm.putaway_required"))?;
    let warehouse_id = int_of(&body, "warehouse_id").ok_or_else(|| util::bad(loc, "wm.putaway_required"))?;
    let quantity = txt(&body, "quantity").ok_or_else(|| util::bad(loc, "wm.putaway_required"))?;
    let data = putaway_recommend_impl(
        &state,
        &auth,
        loc,
        PutawayInput { material_id, warehouse_id, quantity, batch_id: int_of(&body, "batch_id") },
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(data)))
}

// ---------------------------------------------------------------------------
// I. 条码 WmBarcodeController + J. 编码解析 MaterialCodeController
// ---------------------------------------------------------------------------

const BARCODE_FILTER: &str = "b.del_flag = '0' AND b.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR b.barcode_code ILIKE '%' || $2 || '%' OR COALESCE(b.batch_code, '') ILIKE '%' || $2 || '%' OR COALESCE(b.biz_type, '') ILIKE '%' || $2 || '%' OR COALESCE(b.remark, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR b.status = $3) \
    AND (CAST($4 AS text) IS NULL OR b.material_id = CAST($4 AS bigint)) \
    AND (CAST($5 AS text) IS NULL OR b.sn_id = CAST($5 AS bigint)) \
    AND (CAST($6 AS text) IS NULL OR b.barcode_code = $6) \
    AND (CAST($7 AS text) IS NULL OR b.primary_object_type = $7)";

const BARCODE_COLS: &str = "b.barcode_id, b.barcode_code, b.config_id, b.config_code, b.biz_type, b.biz_id, b.biz_line_id, b.material_id, b.batch_id, b.batch_code, b.stock_id, b.sn_id, b.primary_object_type, b.status, b.generate_time, b.bind_time, b.expire_time, b.remark, b.create_time";

const BARCODE_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT b.barcode_id, b.barcode_code, b.config_id, b.config_code, b.biz_type, b.biz_id, b.biz_line_id, b.material_id, b.batch_id, b.batch_code, b.stock_id, b.sn_id, b.primary_object_type, b.status, b.generate_time, b.bind_time, b.expire_time, b.remark, b.create_time FROM wm_barcode b WHERE b.del_flag = '0' AND b.tenant_id = $1 AND b.barcode_id = CAST($2 AS bigint)) t";

fn barcode_filter_binds(q: &WmQuery, tenant: &str) -> Vec<Option<String>> {
    vec![
        util::opt(tenant),
        q.kw(),
        q.st(),
        q.material_id.map(|v| v.to_string()),
        q.sn_id.map(|v| v.to_string()),
        q.barcode_code.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
        q.primary_object_type.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
    ]
}

async fn barcode_detail(conn: &mut PgConnection, tenant: &str, locale: Locale, id: i64) -> Result<Value, ApiError> {
    fetch_detail(conn, BARCODE_DETAIL, tenant, id, locale, "bill.not_found").await
}

pub async fn barcode_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let binds = barcode_filter_binds(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_barcode b WHERE {BARCODE_FILTER}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let mut page_binds = binds.clone();
    page_binds.push(util::opt(size));
    page_binds.push(util::opt((page - 1) * size));
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {BARCODE_COLS} FROM wm_barcode b WHERE {BARCODE_FILTER} ORDER BY b.barcode_id DESC LIMIT CAST($8 AS bigint) OFFSET CAST($9 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &page_binds).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn barcode_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    let binds = barcode_filter_binds(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {BARCODE_COLS} FROM wm_barcode b WHERE {BARCODE_FILTER} ORDER BY b.barcode_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &binds).await?;
    let cols = [
        ("barcode_code", "barcode_code"),
        ("primary_object_type", "primary_object_type"),
        ("material_id", "material_id"),
        ("batch_code", "batch_code"),
        ("sn_id", "sn_id"),
        ("biz_type", "biz_type"),
        ("biz_id", "biz_id"),
        ("status", "status"),
        ("expire_time", "expire_time"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "barcodes", "barcodes.xlsx").await
}

pub async fn barcode_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = barcode_detail(&mut conn, &auth.tenant_id, loc, id).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn barcode_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let code = txt(&body, "barcode_code").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let exists = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_barcode WHERE del_flag = '0' AND tenant_id = $1 AND barcode_code = $2",
        &[util::opt(&auth.tenant_id), util::opt(&code)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if exists != "0" {
        return Err(util::bad_msg(loc, "wm.code_exists", &code));
    }
    let sn_id = int_of(&body, "sn_id");
    let material_id = int_of(&body, "material_id");
    if let Some(sid) = sn_id {
        let taken = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_barcode WHERE del_flag = '0' AND tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND status = 'ACTIVE'",
            &[util::opt(&auth.tenant_id), util::opt(sid)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if taken != "0" {
            return Err(util::bad(loc, "wm.barcode_identity_taken"));
        }
    }
    let expire_time = match txt(&body, "expire_time") {
        Some(raw) => {
            let head: String = raw.chars().take(10).collect();
            if !util::valid_date(&head) {
                return Err(util::bad(loc, "sys.bad_request"));
            }
            Some(raw)
        }
        None => None,
    };
    let primary = txt(&body, "primary_object_type").unwrap_or_else(|| {
        if sn_id.is_some() {
            "SN".to_string()
        } else if material_id.is_some() {
            "MATERIAL".to_string()
        } else {
            "STOCK".to_string()
        }
    });
    let status = txt(&body, "status").unwrap_or_else(|| "ACTIVE".to_string());
    let id = util::next_id(conn, "wm_barcode", "barcode_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_barcode (barcode_id, barcode_code, config_id, config_code, biz_type, biz_id, biz_line_id, material_id, batch_id, batch_code, stock_id, sn_id, primary_object_type, status, generate_time, bind_time, expire_time, remark, tenant_id, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS bigint), $10, CAST($11 AS bigint), CAST($12 AS bigint), $13, $14, now(), CASE WHEN $13 = 'SN' THEN now() ELSE NULL END, CAST($15 AS timestamptz), $16, $17, CAST($18 AS bigint), now(), '0')",
        &[
            util::opt(id),
            Some(code),
            int_of(&body, "config_id").map(|v| v.to_string()),
            txt(&body, "config_code"),
            txt(&body, "biz_type"),
            int_of(&body, "biz_id").map(|v| v.to_string()),
            int_of(&body, "biz_line_id").map(|v| v.to_string()),
            material_id.map(|v| v.to_string()),
            int_of(&body, "batch_id").map(|v| v.to_string()),
            txt(&body, "batch_code"),
            int_of(&body, "stock_id").map(|v| v.to_string()),
            sn_id.map(|v| v.to_string()),
            Some(primary),
            Some(status),
            expire_time,
            txt(&body, "remark"),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = barcode_detail(conn, &auth.tenant_id, loc, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn barcode_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let id = int_of(&body, "barcode_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = barcode_detail(conn, &auth.tenant_id, loc, id).await?;
    for key in [
        "barcode_code", "config_id", "config_code", "biz_type", "biz_id", "biz_line_id", "material_id", "batch_id",
        "batch_code", "stock_id", "sn_id", "primary_object_type",
    ] {
        if let Some(requested) = raw_value(&body, key) {
            if requested.is_null() {
                continue;
            }
            let requested_text = match requested {
                Value::String(s) => s.trim().to_string(),
                other => other.to_string(),
            };
            let current_text = match current.get(key) {
                Some(Value::String(s)) => s.trim().to_string(),
                Some(Value::Number(n)) => n.to_string(),
                _ => String::new(),
            };
            if requested_text != current_text {
                return Err(util::bad(loc, "wm.barcode_immutable"));
            }
        }
    }
    let merged = merge_obj(&body, &current, &["status", "expire_time", "remark"]);
    let status = txt(&merged, "status").unwrap_or_else(|| "ACTIVE".to_string());
    if status == "ACTIVE" {
        if let Some(sid) = current.get("sn_id").and_then(Value::as_i64) {
            let taken = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM wm_barcode WHERE del_flag = '0' AND tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND status = 'ACTIVE' AND barcode_id <> CAST($3 AS bigint)",
                &[util::opt(&auth.tenant_id), util::opt(sid), util::opt(id)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string());
            if taken != "0" {
                return Err(util::bad(loc, "wm.barcode_identity_taken"));
            }
        }
    }
    let expire_time = txt(&merged, "expire_time");
    util::exec(
        conn,
        "UPDATE wm_barcode SET status = $3, expire_time = CAST($4 AS timestamptz), remark = $5, update_by = CAST($6 AS bigint), update_time = now() WHERE barcode_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(id),
            util::opt(&auth.tenant_id),
            Some(status),
            expire_time,
            txt(&merged, "remark"),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = barcode_detail(conn, &auth.tenant_id, loc, id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn barcode_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let mut disabled = 0u64;
    for id in &ids {
        disabled += util::exec(
            conn,
            "UPDATE wm_barcode SET status = 'INACTIVE', update_by = CAST($3 AS bigint), update_time = now() WHERE barcode_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
            &[util::opt(id), util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"disabled": disabled}))))
}

pub async fn code_resolve(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let raw = txt(&body, "raw_code")
        .or_else(|| txt(&body, "rawCode"))
        .or_else(|| txt(&body, "code"))
        .or_else(|| txt(&body, "scan_value"))
        .unwrap_or_default();
    if raw.is_empty() || raw.chars().count() > 512 {
        return Ok(Json(ApiEnvelope::ok(json!({
            "status": "INVALID",
            "rawCode": raw,
            "candidates": [],
        }))));
    }
    let allowed: Option<HashSet<String>> = body
        .get("objectTypes")
        .or_else(|| body.get("object_types"))
        .or_else(|| body.get("types"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_uppercase())
                .collect()
        });
    let allowed_flag = |kind: &str| -> bool {
        allowed
            .as_ref()
            .map(|set| set.is_empty() || set.contains(kind))
            .unwrap_or(true)
    };
    let mut conn = state.pool.acquire().await?;
    let mut candidates: Vec<Value> = Vec::new();
    if allowed_flag("SN") {
        let rows = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, material_code, material_name, material_spec, batch_id, batch_code, warehouse_id, warehouse_name, location_code, status FROM wm_sn WHERE tenant_id = $1 AND del_flag = '0' AND sn_code = $2 LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(&raw)],
        )
        .await?;
        for row in rows {
            candidates.push(json!({
                "objectType": "SN",
                "identityId": row.get("sn_id"),
                "code": row.get("sn_code"),
                "materialId": row.get("material_id"),
                "materialCode": row.get("material_code"),
                "materialName": row.get("material_name"),
                "materialSpec": row.get("material_spec"),
                "batchId": row.get("batch_id"),
                "batchCode": row.get("batch_code"),
                "warehouseId": row.get("warehouse_id"),
                "warehouseName": row.get("warehouse_name"),
                "locationCode": row.get("location_code"),
                "status": row.get("status"),
            }));
        }
    }
    if allowed_flag("BARCODE") {
        let rows = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT barcode_id, barcode_code, primary_object_type, material_id, batch_id, batch_code, stock_id, sn_id, status FROM wm_barcode WHERE tenant_id = $1 AND del_flag = '0' AND barcode_code = $2 LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(&raw)],
        )
        .await?;
        for row in rows {
            candidates.push(json!({
                "objectType": "BARCODE",
                "identityId": row.get("barcode_id"),
                "code": row.get("barcode_code"),
                "primaryObjectType": row.get("primary_object_type"),
                "materialId": row.get("material_id"),
                "batchId": row.get("batch_id"),
                "batchCode": row.get("batch_code"),
                "stockId": row.get("stock_id"),
                "snId": row.get("sn_id"),
                "status": row.get("status"),
            }));
        }
    }
    if allowed_flag("BATCH") {
        let rows = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, material_id, material_code, material_name, warehouse_id, warehouse_name, expiry_date FROM wm_batch WHERE tenant_id = $1 AND del_flag = '0' AND batch_code = $2 LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(&raw)],
        )
        .await?;
        for row in rows {
            candidates.push(json!({
                "objectType": "BATCH",
                "identityId": row.get("batch_id"),
                "code": row.get("batch_code"),
                "materialId": row.get("material_id"),
                "materialCode": row.get("material_code"),
                "materialName": row.get("material_name"),
                "warehouseId": row.get("warehouse_id"),
                "warehouseName": row.get("warehouse_name"),
                "expiryDate": row.get("expiry_date"),
            }));
        }
    }
    if allowed_flag("MATERIAL") {
        let rows = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, category_id, base_uom_id, is_batch_manage, is_serial_manage, status FROM bd_material WHERE tenant_id = $1 AND del_flag = '0' AND material_code = $2 LIMIT 20) t",
            &[util::opt(&auth.tenant_id), util::opt(&raw)],
        )
        .await?;
        for row in rows {
            candidates.push(json!({
                "objectType": "MATERIAL",
                "identityId": row.get("material_id"),
                "code": row.get("material_code"),
                "materialName": row.get("material_name"),
                "materialSpec": row.get("material_spec"),
                "categoryId": row.get("category_id"),
                "baseUomId": row.get("base_uom_id"),
                "isBatchManage": row.get("is_batch_manage"),
                "isSerialManage": row.get("is_serial_manage"),
                "status": row.get("status"),
            }));
        }
    }
    let status = match candidates.len() {
        0 => "MISSING",
        1 => "RESOLVED",
        _ => "AMBIGUOUS",
    };
    Ok(Json(ApiEnvelope::ok(json!({
        "status": status,
        "rawCode": raw,
        "candidates": candidates,
    }))))
}

// ---------------------------------------------------------------------------
// K. 序列号档案 WmSnController
// ---------------------------------------------------------------------------

const SN_COLS: &str = "s.sn_id, s.sn_code, s.material_id, s.material_code, s.material_name, s.material_spec, s.batch_id, s.batch_code, \
    s.warehouse_id, s.warehouse_code, s.warehouse_name, s.location_id, s.location_code, s.stock_id, s.status, s.source_doc_type, \
    s.source_doc_id, s.source_doc_no, s.rule_id, s.production_date, s.expiry_date, s.remark, s.attr1, s.attr2, s.registration_command, \
    s.identity_version, s.create_time";

const SN_DETAIL: &str = "SELECT row_to_json(t)::text FROM (SELECT s.sn_id, s.sn_code, s.material_id, s.material_code, s.material_name, s.material_spec, s.batch_id, s.batch_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, s.location_id, s.location_code, s.stock_id, s.status, s.source_doc_type, s.source_doc_id, s.source_doc_no, s.rule_id, s.production_date, s.expiry_date, s.remark, s.attr1, s.attr2, s.attr3, s.attr4, s.registration_command, s.identity_version, s.create_time FROM wm_sn s WHERE s.del_flag = '0' AND s.tenant_id = $1 AND s.sn_id = CAST($2 AS bigint)) t";

fn sn_filter_binds(q: &WmQuery, tenant: &str) -> Vec<Option<String>> {
    vec![
        util::opt(tenant),
        q.kw(),
        q.st(),
        q.material_id.map(|v| v.to_string()),
        q.warehouse_id.map(|v| v.to_string()),
        q.batch_id.map(|v| v.to_string()),
        q.stock_id.map(|v| v.to_string()),
    ]
}

const SN_FILTER_FULL: &str = "s.del_flag = '0' AND s.tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR s.sn_code ILIKE '%' || $2 || '%' OR COALESCE(s.material_code, '') ILIKE '%' || $2 || '%' \
         OR COALESCE(s.material_name, '') ILIKE '%' || $2 || '%' OR COALESCE(s.warehouse_name, '') ILIKE '%' || $2 || '%' \
         OR COALESCE(s.source_doc_no, '') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR (CASE WHEN $3 IN ('SCRAP', 'SCRAPPED') THEN s.status IN ('SCRAP', 'SCRAPPED') ELSE s.status = $3 END)) \
    AND (CAST($4 AS text) IS NULL OR s.material_id = CAST($4 AS bigint)) \
    AND (CAST($5 AS text) IS NULL OR s.warehouse_id = CAST($5 AS bigint)) \
    AND (CAST($6 AS text) IS NULL OR s.batch_id = CAST($6 AS bigint)) \
    AND (CAST($7 AS text) IS NULL OR s.stock_id = CAST($7 AS bigint))";

pub async fn sn_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let binds = sn_filter_binds(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_sn s WHERE {SN_FILTER_FULL}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let mut page_binds = binds;
    page_binds.push(util::opt(size));
    page_binds.push(util::opt((page - 1) * size));
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {SN_COLS} FROM wm_sn s WHERE {SN_FILTER_FULL} ORDER BY s.sn_id DESC LIMIT CAST($8 AS bigint) OFFSET CAST($9 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &page_binds).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn sn_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> Result<Response, ApiError> {
    let binds = sn_filter_binds(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {SN_COLS} FROM wm_sn s WHERE {SN_FILTER_FULL} ORDER BY s.sn_id DESC LIMIT 5000) t"
    );
    let rows = util::rows(&mut conn, &sql, &binds).await?;
    let cols = [
        ("sn_code", "sn_code"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("batch_code", "batch_code"),
        ("warehouse_name", "warehouse_name"),
        ("location_code", "location_code"),
        ("status", "status"),
        ("source_doc_no", "source_doc_no"),
        ("production_date", "production_date"),
        ("expiry_date", "expiry_date"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "serial_numbers", "serial-numbers.xlsx").await
}

pub async fn sn_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(sn_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, SN_DETAIL, &auth.tenant_id, sn_id, loc, "bill.not_found").await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

fn same_fact(requested: &Value, current: Option<&Value>) -> bool {
    if requested.is_null() {
        return true;
    }
    let requested_text = match requested {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    };
    let current_text = match current {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
    };
    requested_text == current_text
}

pub async fn sn_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let sn_id = int_of(&body, "sn_id").ok_or_else(|| util::bad(loc, "bill.required"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = fetch_detail(conn, SN_DETAIL, &auth.tenant_id, sn_id, loc, "bill.not_found").await?;
    for key in [
        "sn_code", "material_id", "material_code", "material_name", "material_spec", "batch_id", "batch_code", "stock_id",
        "warehouse_id", "warehouse_code", "warehouse_name", "location_id", "location_code", "status", "source_doc_type",
        "source_doc_id", "source_doc_no", "rule_id", "production_date", "expiry_date",
    ] {
        if let Some(requested) = raw_value(&body, key) {
            if !same_fact(requested, current.get(key)) {
                return Err(util::bad(loc, "wm.sn_immutable"));
            }
        }
    }
    let merged = merge_obj(&body, &current, &["remark", "attr1", "attr2", "attr3", "attr4"]);
    util::exec(
        conn,
        "UPDATE wm_sn SET remark = $3, attr1 = $4, attr2 = $5, attr3 = CAST($6 AS integer), attr4 = CAST($7 AS integer), update_by = CAST($8 AS bigint), update_time = now() WHERE sn_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0'",
        &[
            util::opt(sn_id),
            util::opt(&auth.tenant_id),
            txt(&merged, "remark"),
            txt(&merged, "attr1"),
            txt(&merged, "attr2"),
            int_of(&merged, "attr3").map(|v| v.to_string()),
            int_of(&merged, "attr4").map(|v| v.to_string()),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = fetch_detail(conn, SN_DETAIL, &auth.tenant_id, sn_id, loc, "bill.not_found").await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn sn_remove(
    State(_state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    Err(util::bad(loc, "wm.sn_delete_forbidden"))
}

pub async fn sn_bind_stock(
    State(_state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    Err(util::bad(loc, "wm.sn_manual_op"))
}

pub async fn sn_unbind_stock(
    State(_state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    Err(util::bad(loc, "wm.sn_manual_op"))
}

pub async fn sn_change_status(
    State(_state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    Err(util::bad(loc, "wm.sn_manual_op"))
}

pub async fn sn_label(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<WmQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = fetch_detail(&mut conn, SN_DETAIL, &auth.tenant_id, id, loc, "bill.not_found").await?;
    let code = row.get("sn_code").and_then(Value::as_str).unwrap_or("").to_string();
    let layout = q
        .layout
        .as_ref()
        .map(|v| v.trim().to_uppercase())
        .filter(|v| matches!(v.as_str(), "QR" | "CODE128" | "EAN13"))
        .unwrap_or_else(|| "QR".to_string());
    let data = json!({
        "code": code,
        "materialCode": row.get("material_code").cloned().unwrap_or(Value::Null),
        "materialName": row.get("material_name").cloned().unwrap_or(Value::Null),
        "scanValue": code,
        "layout": layout,
        "pngBase64": null,
        "symbols": [{"symbology": layout, "value": code}],
    });
    Ok(Json(ApiEnvelope::ok(data)))
}

// ---------------------------------------------------------------------------
// L. 库存报表 WmInventoryReportController
// ---------------------------------------------------------------------------

pub async fn inventory_report_summary(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let binds = vec![
        util::opt(&auth.tenant_id),
        q.warehouse_id.map(|v| v.to_string()),
        q.category_code.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
    ];
    let sql = "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT COALESCE(mc.category_name, 'Uncategorized') AS \"categoryName\", COUNT(DISTINCT ms.material_id)::int AS \"materialCount\", SUM(ms.stock_quantity)::float8 AS \"totalQty\", SUM(ms.stock_quantity * COALESCE(ms.unit_cost, 0))::float8 AS \"totalAmount\" FROM wm_material_stock ms LEFT JOIN bd_material m ON m.material_id = ms.material_id LEFT JOIN bd_material_category mc ON mc.category_id = m.category_id WHERE ms.del_flag = '0' AND ms.tenant_id = $1 AND ms.stock_quantity > 0 AND (CAST($2 AS text) IS NULL OR ms.warehouse_id = CAST($2 AS bigint)) AND (CAST($3 AS text) IS NULL OR mc.category_code = $3) GROUP BY mc.category_name ORDER BY \"totalAmount\" DESC NULLS LAST) t";
    let rows = json_array(&mut conn, sql, &binds).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn inventory_report_aging(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let _threshold = q.days_threshold.unwrap_or(90);
    let binds = vec![util::opt(&auth.tenant_id), q.warehouse_id.map(|v| v.to_string())];
    let sql = "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT CASE WHEN now() - ms.create_time <= interval '30 days' THEN '0-30d' WHEN now() - ms.create_time <= interval '60 days' THEN '31-60d' WHEN now() - ms.create_time <= interval '90 days' THEN '61-90d' WHEN now() - ms.create_time <= interval '180 days' THEN '91-180d' ELSE '180d+' END AS \"agingRange\", COUNT(*)::int AS \"skuCount\", SUM(ms.stock_quantity)::float8 AS \"totalQty\", SUM(ms.stock_quantity * COALESCE(ms.unit_cost, 0))::float8 AS \"totalAmount\", MIN(CASE WHEN now() - ms.create_time <= interval '30 days' THEN 1 WHEN now() - ms.create_time <= interval '60 days' THEN 2 WHEN now() - ms.create_time <= interval '90 days' THEN 3 WHEN now() - ms.create_time <= interval '180 days' THEN 4 ELSE 5 END) AS sort_order FROM wm_material_stock ms WHERE ms.del_flag = '0' AND ms.tenant_id = $1 AND ms.stock_quantity > 0 AND (CAST($2 AS text) IS NULL OR ms.warehouse_id = CAST($2 AS bigint)) GROUP BY 1 ORDER BY sort_order) t";
    let raw = util::scalar(&mut conn, sql, &binds)
        .await?
        .unwrap_or_else(|| "[]".to_string());
    let mut rows: Vec<Value> = serde_json::from_str(&raw).unwrap_or_else(|_| vec![]);
    for row in rows.iter_mut() {
        if let Some(obj) = row.as_object_mut() {
            obj.remove("sort_order");
        }
    }
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn inventory_report_turnover(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<WmQuery>,
) -> ApiResult<Value> {
    let months = q.months.unwrap_or(6).clamp(1, 36);
    let mut conn = state.pool.acquire().await?;
    let binds = vec![
        util::opt(&auth.tenant_id),
        util::opt(months),
        q.category_code.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()),
    ];
    let sql = "SELECT COALESCE(json_agg(t), '[]'::json)::text FROM (SELECT to_char(stx.create_time, 'YYYY-MM') AS \"month\", COALESCE(mc.category_name, 'Uncategorized') AS \"categoryName\", SUM(CASE WHEN stx.tx_type LIKE '%OUT' THEN stx.tx_quantity ELSE 0 END)::float8 AS \"outQty\", AVG(ms.stock_quantity)::float8 AS \"avgStock\", CASE WHEN AVG(ms.stock_quantity) > 0 THEN (SUM(CASE WHEN stx.tx_type LIKE '%OUT' THEN stx.tx_quantity ELSE 0 END) / AVG(ms.stock_quantity))::float8 ELSE 0 END AS \"turnoverRate\" FROM wm_material_stock_tx stx LEFT JOIN bd_material m ON m.material_id = stx.material_id LEFT JOIN bd_material_category mc ON mc.category_id = m.category_id LEFT JOIN wm_material_stock ms ON ms.material_id = stx.material_id AND ms.del_flag = '0' WHERE stx.del_flag = '0' AND stx.tenant_id = $1 AND stx.create_time >= now() - (CAST($2 AS text) || ' months')::interval AND (CAST($3 AS text) IS NULL OR mc.category_code = $3) GROUP BY 1, 2 ORDER BY 1, 2) t";
    let rows = json_array(&mut conn, sql, &binds).await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}
