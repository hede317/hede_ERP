//! Batch B-6：erp/wm 仓储台账、库存预留、可供量与仓库孪生（原版 5 Controller / 21 接口）：
//! 库存清单（WmMaterialStockController 7：列表/导出/详情/新增/修改/删除/分类库存）、
//! 库存事务（WmMaterialStockTxController 6：列表/导出/详情/新增/修改/删除）、
//! 库存预留（WmStockReservationController 5：明细/汇总/FIFO 手工预留/释放/可用量）、
//! 库存可供解释（WmStockAvailabilityController 1：按行批次资格与冻结/效期口径）、
//! 仓库孪生（WmWarehouseTwinController 2：只读快照与单条库存/正式序列号项）。
//! 所有 SQL 参数绑定并显式按 AuthContext.tenant_id 隔离；导出为原生 XLSX。

use std::collections::{BTreeMap, HashMap};

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{int_of, page_json, txt, xlsx_response};

// ---------------------------------------------------------------------------
// 查询参数与通用辅助
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StockXQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    pub page_num: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    #[serde(alias = "category_id")]
    pub category_id: Option<i64>,
    #[serde(alias = "category_tree_id")]
    pub category_tree_id: Option<i64>,
    #[serde(alias = "material_id")]
    pub material_id: Option<i64>,
    #[serde(alias = "material_code")]
    pub material_code: Option<String>,
    #[serde(alias = "material_name")]
    pub material_name: Option<String>,
    #[serde(alias = "material_spec")]
    pub material_spec: Option<String>,
    #[serde(alias = "base_uom_id")]
    pub base_uom_id: Option<String>,
    #[serde(alias = "base_uom_name")]
    pub base_uom_name: Option<String>,
    #[serde(alias = "batch_id")]
    pub batch_id: Option<i64>,
    #[serde(alias = "batch_code")]
    pub batch_code: Option<String>,
    #[serde(alias = "warehouse_id")]
    pub warehouse_id: Option<i64>,
    #[serde(alias = "warehouse_code")]
    pub warehouse_code: Option<String>,
    #[serde(alias = "warehouse_name")]
    pub warehouse_name: Option<String>,
    #[serde(alias = "area_id")]
    pub area_id: Option<i64>,
    #[serde(alias = "area_code")]
    pub area_code: Option<String>,
    #[serde(alias = "area_name")]
    pub area_name: Option<String>,
    #[serde(alias = "location_id")]
    pub location_id: Option<i64>,
    #[serde(alias = "location_code")]
    pub location_code: Option<String>,
    #[serde(alias = "location_name")]
    pub location_name: Option<String>,
    #[serde(alias = "vendor_id")]
    pub vendor_id: Option<i64>,
    #[serde(alias = "vendor_code")]
    pub vendor_code: Option<String>,
    #[serde(alias = "vendor_name")]
    pub vendor_name: Option<String>,
    #[serde(alias = "vendor_nick")]
    pub vendor_nick: Option<String>,
    #[serde(alias = "stock_quantity")]
    pub stock_quantity: Option<String>,
    #[serde(alias = "show_zero_stock")]
    pub show_zero_stock: Option<String>,
    #[serde(alias = "wo_id")]
    pub wo_id: Option<i64>,
    #[serde(alias = "wo_no")]
    pub wo_no: Option<String>,
    #[serde(alias = "production_date")]
    pub production_date: Option<String>,
    #[serde(alias = "recpt_date")]
    pub recpt_date: Option<String>,
    #[serde(alias = "recpt_from")]
    pub recpt_from: Option<String>,
    #[serde(alias = "recpt_through")]
    pub recpt_through: Option<String>,
    #[serde(alias = "expire_from")]
    pub expire_from: Option<String>,
    #[serde(alias = "expire_through")]
    pub expire_through: Option<String>,
    #[serde(alias = "expire_date")]
    pub expire_date: Option<String>,
    #[serde(alias = "frozen_flag")]
    pub frozen_flag: Option<i64>,
    // 库存事务字段
    #[serde(alias = "tx_type")]
    pub tx_type: Option<String>,
    #[serde(alias = "package_id")]
    pub package_id: Option<i64>,
    #[serde(alias = "package_code")]
    pub package_code: Option<String>,
    #[serde(alias = "source_doc_type")]
    pub source_doc_type: Option<String>,
    #[serde(alias = "source_doc_id")]
    pub source_doc_id: Option<i64>,
    #[serde(alias = "source_doc_code")]
    pub source_doc_code: Option<String>,
    #[serde(alias = "source_doc_line_id")]
    pub source_doc_line_id: Option<i64>,
    #[serde(alias = "material_stock_id")]
    pub material_stock_id: Option<i64>,
    #[serde(alias = "tx_flag")]
    pub tx_flag: Option<i64>,
    #[serde(alias = "tx_quantity")]
    pub tx_quantity: Option<String>,
    #[serde(alias = "before_quantity")]
    pub before_quantity: Option<String>,
    #[serde(alias = "after_quantity")]
    pub after_quantity: Option<String>,
    #[serde(alias = "tx_date")]
    pub tx_date: Option<String>,
    #[serde(alias = "tx_from")]
    pub tx_from: Option<String>,
    #[serde(alias = "tx_through")]
    pub tx_through: Option<String>,
    #[serde(alias = "related_tx_id")]
    pub related_tx_id: Option<i64>,
    #[serde(alias = "erp_date")]
    pub erp_date: Option<String>,
}

impl StockXQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
}

fn clean(raw: &Option<String>) -> Option<String> {
    raw.as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn is_false(raw: &Option<String>) -> bool {
    matches!(
        raw.as_deref().map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("false") | Some("0")
    )
}

fn micro_of(value: Option<&Value>) -> i128 {
    match value {
        Some(Value::String(text)) => util::parse_scaled(text.trim(), 6).unwrap_or(0),
        Some(Value::Number(number)) => util::parse_scaled(&number.to_string(), 6).unwrap_or(0),
        _ => 0,
    }
}

fn qty_text(value: i128) -> String {
    util::format_scaled(value, 6)
}

/// 构造动态 WHERE 条件；绑定统一为文本参数，SQL 侧 CAST。
pub(crate) struct Filters {
    conds: Vec<String>,
    binds: Vec<Option<String>>,
}

impl Filters {
    pub(crate) fn new(alias: &str, tenant: &str) -> Self {
        Self {
            conds: vec![format!("{alias}.tenant_id = $1"), format!("{alias}.del_flag = '0'")],
            binds: vec![Some(tenant.to_string())],
        }
    }

    pub(crate) fn bind(&mut self, value: String) -> usize {
        self.binds.push(Some(value));
        self.binds.len()
    }

    pub(crate) fn raw(&mut self, condition: String) {
        self.conds.push(condition);
    }

    pub(crate) fn eq(&mut self, expr: &str, value: Option<String>) {
        if let Some(value) = value {
            let idx = self.bind(value);
            self.conds.push(format!("{expr} = ${idx}"));
        }
    }

    pub(crate) fn eq_num(&mut self, expr: &str, value: Option<i64>) {
        if let Some(value) = value {
            let idx = self.bind(value.to_string());
            self.conds.push(format!("{expr} = CAST(${idx} AS bigint)"));
        }
    }

    pub(crate) fn like(&mut self, expr: &str, value: Option<String>) {
        if let Some(value) = value {
            let idx = self.bind(value);
            self.conds.push(format!("{expr} ILIKE '%' || ${idx} || '%'"));
        }
    }

    pub(crate) fn date(&mut self, expr: &str, value: Option<String>, op: &str) {
        if let Some(value) = value {
            let idx = self.bind(value);
            self.conds.push(format!("{expr} {op} CAST(${idx} AS date)"));
        }
    }

    pub(crate) fn ids_in(&mut self, expr: &str, ids: &[i64]) {
        let array: Vec<String> = ids.iter().map(|v| v.to_string()).collect();
        let idx = self.bind(format!("[{}]", array.join(",")));
        self.conds.push(format!(
            "{expr} IN (SELECT (json_array_elements_text(CAST(${idx} AS json)))::bigint)"
        ));
    }

    pub(crate) fn where_sql(&self) -> String {
        self.conds.join(" AND ")
    }

    pub(crate) fn binds(&self) -> Vec<Option<String>> {
        self.binds.clone()
    }
}

const STOCK_SELECT_COLS: &str = "s.stock_id, s.category_id, s.material_id, s.material_code, s.material_name, s.material_spec, \
    s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, s.warehouse_id, s.warehouse_code, s.warehouse_name, \
    s.area_id, s.area_code, s.area_name, s.location_id, s.location_code, s.location_name, \
    s.vendor_id, s.vendor_code, s.vendor_name, s.vendor_nick, \
    s.stock_quantity, COALESCE(s.reserved_quantity, 0) AS reserved_quantity, COALESCE(s.total_cost, 0) AS total_cost, \
    (s.stock_quantity - COALESCE(s.reserved_quantity, 0)) AS available_quantity, \
    s.wo_id, s.wo_no, s.production_date, s.recpt_date, s.expire_date, s.frozen_flag, s.tracking_version, \
    s.valuation_group_id, s.create_time";

const TX_SELECT_COLS: &str = "x.tx_id, x.tx_type, x.material_id, x.material_code, x.material_name, x.material_spec, \
    x.base_uom_id, x.base_uom_name, x.batch_id, x.batch_code, x.sn_id, x.sn_code, \
    x.warehouse_id, x.warehouse_code, x.warehouse_name, x.area_id, x.area_code, x.area_name, \
    x.location_id, x.location_code, x.location_name, x.package_id, x.package_code, \
    x.source_doc_type, x.source_doc_id, x.source_doc_code, x.source_doc_line_id, x.material_stock_id, \
    x.tx_flag, x.tx_quantity, x.unit_cost, x.tx_amount, x.before_quantity, x.after_quantity, \
    x.tx_date, x.related_tx_id, x.erp_date, x.recpt_date, x.tracking_version, x.posting_group_id, x.remark, \
    (SELECT c.correction_id FROM wm_receipt_amount_correction c \
     WHERE c.tenant_id = x.tenant_id AND c.related_tx_id = x.tx_id) AS amount_correction_id, \
    (SELECT c.corrected_tx_amount FROM wm_receipt_amount_correction c \
     WHERE c.tenant_id = x.tenant_id AND c.related_tx_id = x.tx_id) AS corrected_tx_amount, \
    (SELECT c.amount_difference FROM wm_receipt_amount_correction c \
     WHERE c.tenant_id = x.tenant_id AND c.related_tx_id = x.tx_id) AS amount_difference";

/// 展开分类树根及其全部子孙分类（含自身）。
async fn expand_categories(
    conn: &mut PgConnection,
    tenant: &str,
    roots: &[i64],
) -> Result<Vec<Value>, sqlx::Error> {
    if roots.is_empty() {
        return Ok(Vec::new());
    }
    let array: Vec<String> = roots.iter().map(|v| v.to_string()).collect();
    let sql = "WITH RECURSIVE tree AS ( \
        SELECT c.category_id, c.parent_id, c.category_code, c.category_name, c.level_num, c.path_ids, c.path_names, \
               c.sort_order, c.status, c.remark \
        FROM bd_material_category c WHERE c.tenant_id = $1 AND c.del_flag = '0' \
          AND c.category_id IN (SELECT (json_array_elements_text(CAST($2 AS json)))::bigint) \
        UNION \
        SELECT c.category_id, c.parent_id, c.category_code, c.category_name, c.level_num, c.path_ids, c.path_names, \
               c.sort_order, c.status, c.remark \
        FROM bd_material_category c JOIN tree t ON c.parent_id = t.category_id \
        WHERE c.tenant_id = $1 AND c.del_flag = '0') \
        SELECT row_to_json(t)::text FROM (SELECT category_id, parent_id, category_code, category_name, level_num, \
          path_ids, path_names, sort_order, status, remark FROM tree ORDER BY category_id) t";
    util::rows(conn, sql, &[util::opt(tenant), Some(format!("[{}]", array.join(",")))])
        .await
}

fn parse_id_list(raw: &str, locale: Locale) -> Result<Vec<i64>, ApiError> {
    let ids: Vec<i64> = raw
        .split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect();
    if ids.is_empty() {
        return Err(util::bad(locale, "sys.bad_request"));
    }
    Ok(ids)
}

// ---------------------------------------------------------------------------
// 一、库存清单 WmMaterialStockController（7）
// ---------------------------------------------------------------------------

async fn build_stock_filters(
    conn: &mut PgConnection,
    tenant: &str,
    q: &StockXQuery,
) -> Result<Filters, ApiError> {
    let mut f = Filters::new("s", tenant);
    if let Some(root) = q.category_tree_id {
        let cats = expand_categories(conn, tenant, &[root]).await?;
        let ids: Vec<i64> = cats.iter().filter_map(|c| c.get("category_id").and_then(Value::as_i64)).collect();
        let array: Vec<String> = ids.iter().map(|v| v.to_string()).collect();
        let idx = f.bind(format!("[{}]", array.join(",")));
        f.conds.push(format!(
            "s.material_id IN (SELECT m2.material_id FROM bd_material m2 WHERE m2.tenant_id = $1 AND m2.del_flag = '0' \
             AND m2.category_id IN (SELECT (json_array_elements_text(CAST(${idx} AS json)))::bigint))"
        ));
    }
    f.eq_num("s.category_id", q.category_id);
    f.eq_num("s.material_id", q.material_id);
    f.eq("s.material_code", clean(&q.material_code));
    f.like("s.material_name", clean(&q.material_name));
    f.eq("s.material_spec", clean(&q.material_spec));
    f.eq("s.base_uom_id", clean(&q.base_uom_id));
    f.like("s.base_uom_name", clean(&q.base_uom_name));
    f.eq_num("s.batch_id", q.batch_id);
    f.eq("s.batch_code", clean(&q.batch_code));
    f.eq_num("s.warehouse_id", q.warehouse_id);
    f.eq("s.warehouse_code", clean(&q.warehouse_code));
    if let Some(name) = clean(&q.warehouse_name) {
        let idx = f.bind(name);
        f.conds.push(format!(
            "(s.warehouse_name ILIKE '%' || ${idx} || '%' OR (NULLIF(TRIM(s.warehouse_name), '') IS NULL AND EXISTS (\
               SELECT 1 FROM wm_warehouse w WHERE w.tenant_id = s.tenant_id AND w.warehouse_id = s.warehouse_id \
                 AND w.del_flag = '0' AND w.warehouse_name ILIKE '%' || ${idx} || '%')))"
        ));
    }
    f.eq_num("s.area_id", q.area_id);
    f.eq("s.area_code", clean(&q.area_code));
    f.like("s.area_name", clean(&q.area_name));
    f.eq_num("s.location_id", q.location_id);
    f.eq("s.location_code", clean(&q.location_code));
    f.like("s.location_name", clean(&q.location_name));
    f.eq_num("s.vendor_id", q.vendor_id);
    f.eq("s.vendor_code", clean(&q.vendor_code));
    f.like("s.vendor_name", clean(&q.vendor_name));
    f.eq("s.vendor_nick", clean(&q.vendor_nick));
    if let Some(qty) = clean(&q.stock_quantity) {
        if util::parse_scaled(&qty, 6).is_none() {
            return Err(util::bad(locale::resolve(&HeaderMap::new(), None), "sys.bad_request"));
        }
        let idx = f.bind(qty);
        f.conds.push(format!("s.stock_quantity = CAST(${idx} AS numeric)"));
    }
    if is_false(&q.show_zero_stock) {
        f.conds.push(
            "(s.stock_quantity IS NULL OR s.stock_quantity <> 0 OR COALESCE(s.reserved_quantity, 0) <> 0 \
              OR COALESCE(s.total_cost, 0) <> 0)".to_string(),
        );
    }
    f.eq_num("s.wo_id", q.wo_id);
    f.eq("s.wo_no", clean(&q.wo_no));
    f.date("s.recpt_date", clean(&q.recpt_date), "=");
    f.date("s.recpt_date", clean(&q.recpt_from), ">=");
    f.date("s.recpt_date", clean(&q.recpt_through), "<=");
    f.date("s.expire_date", clean(&q.expire_date), "=");
    f.date("s.expire_date", clean(&q.expire_from), ">=");
    f.date("s.expire_date", clean(&q.expire_through), "<=");
    f.eq_num("s.frozen_flag", q.frozen_flag);
    if let Some(kw) = clean(&q.keyword) {
        let idx = f.bind(kw);
        f.conds.push(format!(
            "(s.material_code ILIKE '%' || ${idx} || '%' OR s.material_name ILIKE '%' || ${idx} || '%' \
              OR COALESCE(s.material_spec, '') ILIKE '%' || ${idx} || '%' OR COALESCE(s.warehouse_name, '') ILIKE '%' || ${idx} || '%' \
              OR COALESCE(s.location_code, '') ILIKE '%' || ${idx} || '%' OR COALESCE(s.batch_code, '') ILIKE '%' || ${idx} || '%')"
        ));
    }
    Ok(f)
}

async fn stock_page(
    conn: &mut PgConnection,
    tenant: &str,
    q: &StockXQuery,
    page: i64,
    size: i64,
) -> Result<(Vec<Value>, i64), ApiError> {
    let f = build_stock_filters(conn, tenant, q).await?;
    let where_sql = f.where_sql();
    let total = util::scalar(
        conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_stock s WHERE {where_sql}"),
        &f.binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let mut binds = f.binds.clone();
    binds.push(Some(size.to_string()));
    let lim_idx = binds.len();
    binds.push(Some(((page - 1) * size).to_string()));
    let off_idx = binds.len();
    let order = if q.show_zero_stock.is_some() {
        "s.stock_id ASC"
    } else {
        "s.stock_id DESC"
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {STOCK_SELECT_COLS} FROM wm_material_stock s WHERE {where_sql} \
         ORDER BY {order} LIMIT CAST(${lim_idx} AS bigint) OFFSET CAST(${off_idx} AS bigint)) t"
    );
    let items = util::rows(conn, &sql, &binds).await?;
    Ok((items, total))
}

pub async fn stock_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) = stock_page(&mut conn, &auth.tenant_id, &q, page, size).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn stock_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<StockXQuery>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let (rows, _) = stock_page(&mut conn, &auth.tenant_id, &q, 1, 5000).await?;
    let cols = [
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("base_uom_name", "base_uom_name"),
        ("batch_code", "batch_code"),
        ("warehouse_name", "warehouse_name"),
        ("area_name", "area_name"),
        ("location_code", "location_code"),
        ("stock_quantity", "stock_quantity"),
        ("reserved_quantity", "reserved_quantity"),
        ("available_quantity", "available_quantity"),
        ("frozen_flag", "frozen_flag"),
    ];
    xlsx_response(&rows, &cols, "stock", "stock.xlsx").await
}

pub async fn stock_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path(stock_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {STOCK_SELECT_COLS} FROM wm_material_stock s \
             WHERE s.tenant_id = $1 AND s.del_flag = '0' AND s.stock_id = CAST($2 AS bigint)) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(stock_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    Ok(Json(ApiEnvelope::ok(row)))
}

/// 库存与已过账事实只允许由来源单据产生，三个直写入口按原版统一拒绝。
pub async fn stock_write_rejected(headers: HeaderMap, lang: Option<&str>) -> ApiError {
    let loc = locale::resolve(&headers, lang);
    util::bad(loc, "wm.stock_fact_guard")
}

pub async fn stock_add(
    State(_state): State<AppState>,
    Extension(_auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    Err(stock_write_rejected(headers, q.lang.as_deref()).await)
}

pub async fn stock_update(
    State(_state): State<AppState>,
    Extension(_auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    Err(stock_write_rejected(headers, q.lang.as_deref()).await)
}

pub async fn stock_remove(
    State(_state): State<AppState>,
    Extension(_auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path(_ids): Path<String>,
) -> ApiResult<Value> {
    Err(stock_write_rejected(headers, q.lang.as_deref()).await)
}

pub async fn stock_category_stocks(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path(category_ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let roots = parse_id_list(&category_ids, loc)?;
    let mut conn = state.pool.acquire().await?;
    let categories = expand_categories(&mut conn, &auth.tenant_id, &roots).await?;
    let ids: Vec<i64> = categories
        .iter()
        .filter_map(|c| c.get("category_id").and_then(Value::as_i64))
        .collect();
    let stocks = if ids.is_empty() {
        Vec::new()
    } else {
        let mut f = Filters::new("s", &auth.tenant_id);
        f.ids_in("s.category_id", &ids);
        let sql = format!(
            "SELECT row_to_json(t)::text FROM (SELECT {STOCK_SELECT_COLS} FROM wm_material_stock s \
             WHERE {} ORDER BY s.stock_id) t",
            f.where_sql()
        );
        util::rows(&mut conn, &sql, &f.binds).await?
    };
    Ok(Json(ApiEnvelope::ok(json!({
        "categories": categories,
        "stocks": stocks,
    }))))
}

// ---------------------------------------------------------------------------
// 二、库存事务 WmMaterialStockTxController（6）
// ---------------------------------------------------------------------------

const RESERVATION_TX_TYPES: &[&str] = &["RESERVE", "CONSUME_RESERVE", "RETURN_RESERVE", "UNRESERVE"];

fn parse_tx_types(raw: &Option<String>, locale: Locale) -> Result<Option<Vec<String>>, ApiError> {
    match clean(raw) {
        None => Ok(None),
        Some(text) => {
            let mut types = Vec::new();
            for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                if !types.iter().any(|t: &String| t == part) {
                    types.push(part.to_string());
                }
            }
            if types.is_empty() {
                return Err(util::bad(locale, "sys.bad_request"));
            }
            Ok(Some(types))
        }
    }
}

async fn build_tx_filters(
    tenant: &str,
    q: &StockXQuery,
    tx_types: Option<&[String]>,
    locale: Locale,
) -> Result<Filters, ApiError> {
    let mut f = Filters::new("x", tenant);
    if let Some(types) = tx_types {
        let array: Vec<String> = types.iter().map(|t| json!(t).to_string()).collect();
        let idx = f.bind(format!("[{}]", array.join(",")));
        f.conds.push(format!(
            "x.tx_type IN (SELECT json_array_elements_text(CAST(${idx} AS json)))"
        ));
    }
    f.eq_num("x.material_id", q.material_id);
    f.eq("x.material_code", clean(&q.material_code));
    f.like("x.material_name", clean(&q.material_name));
    f.eq("x.material_spec", clean(&q.material_spec));
    f.eq("x.base_uom_id", clean(&q.base_uom_id));
    f.like("x.base_uom_name", clean(&q.base_uom_name));
    f.eq_num("x.batch_id", q.batch_id);
    f.eq("x.batch_code", clean(&q.batch_code));
    f.eq_num("x.warehouse_id", q.warehouse_id);
    f.eq("x.warehouse_code", clean(&q.warehouse_code));
    f.like("x.warehouse_name", clean(&q.warehouse_name));
    f.eq_num("x.area_id", q.area_id);
    f.eq("x.area_code", clean(&q.area_code));
    f.like("x.area_name", clean(&q.area_name));
    f.eq_num("x.location_id", q.location_id);
    f.eq("x.location_code", clean(&q.location_code));
    f.like("x.location_name", clean(&q.location_name));
    f.eq_num("x.package_id", q.package_id);
    f.eq("x.package_code", clean(&q.package_code));
    f.eq("x.source_doc_type", clean(&q.source_doc_type));
    f.eq_num("x.source_doc_id", q.source_doc_id);
    if let Some(code) = clean(&q.source_doc_code) {
        let idx = f.bind(code);
        f.conds.push(format!(
            "(x.source_doc_code = ${idx} OR (COALESCE(TRIM(x.source_doc_code), '') = '' AND ((\
               x.source_doc_type = 'WM_SALES_ISSUE' AND x.tx_type = 'SALES_OUT' AND EXISTS (\
                 SELECT 1 FROM wm_sales_issue i WHERE i.tenant_id = x.tenant_id AND i.issue_id = x.source_doc_id \
                   AND i.del_flag = '0' AND i.issue_code = ${idx})) OR (\
               x.source_doc_type = 'WM_MISC_ISSUE' AND x.tx_type = 'MISC_OUT' AND EXISTS (\
                 SELECT 1 FROM wm_misc_issue m WHERE m.tenant_id = x.tenant_id AND m.issue_id = x.source_doc_id \
                   AND m.del_flag = '0' AND m.issue_code = ${idx})) OR (\
               x.source_doc_type = 'WM_MISC_RECPT' AND x.tx_type = 'MISC_IN' AND EXISTS (\
                 SELECT 1 FROM wm_misc_recpt r WHERE r.tenant_id = x.tenant_id AND r.recpt_id = x.source_doc_id \
                   AND r.del_flag = '0' AND r.recpt_code = ${idx})))))"
        ));
    }
    f.eq_num("x.source_doc_line_id", q.source_doc_line_id);
    f.eq_num("x.material_stock_id", q.material_stock_id);
    f.eq_num("x.tx_flag", q.tx_flag);
    if let Some(qty) = clean(&q.tx_quantity) {
        if util::parse_scaled(&qty, 6).is_none() {
            return Err(util::bad(locale, "sys.bad_request"));
        }
        let idx = f.bind(qty);
        f.conds.push(format!("x.tx_quantity = CAST(${idx} AS numeric)"));
    }
    if let Some(qty) = clean(&q.before_quantity) {
        if util::parse_scaled(&qty, 6).is_none() {
            return Err(util::bad(locale, "sys.bad_request"));
        }
        let idx = f.bind(qty);
        f.conds.push(format!("x.before_quantity = CAST(${idx} AS numeric)"));
    }
    if let Some(qty) = clean(&q.after_quantity) {
        if util::parse_scaled(&qty, 6).is_none() {
            return Err(util::bad(locale, "sys.bad_request"));
        }
        let idx = f.bind(qty);
        f.conds.push(format!("x.after_quantity = CAST(${idx} AS numeric)"));
    }
    if let Some(date) = clean(&q.tx_date) {
        let idx = f.bind(date);
        f.conds.push(format!(
            "x.tx_date >= CAST(${idx} AS date) AND x.tx_date < CAST(${idx} AS date) + INTERVAL '1 day'"
        ));
    }
    f.date("x.tx_date", clean(&q.tx_from), ">=");
    if let Some(date) = clean(&q.tx_through) {
        let idx = f.bind(date);
        f.conds.push(format!(
            "x.tx_date < CAST(${idx} AS date) + INTERVAL '1 day'"
        ));
    }
    f.eq_num("x.related_tx_id", q.related_tx_id);
    f.date("x.erp_date", clean(&q.erp_date), "=");
    f.date("x.recpt_date", clean(&q.recpt_date), "=");
    if let Some(kw) = clean(&q.keyword) {
        let idx = f.bind(kw);
        f.conds.push(format!(
            "(x.material_code ILIKE '%' || ${idx} || '%' OR x.material_name ILIKE '%' || ${idx} || '%' \
              OR COALESCE(x.source_doc_code, '') ILIKE '%' || ${idx} || '%' OR COALESCE(x.warehouse_name, '') ILIKE '%' || ${idx} || '%')"
        ));
    }
    Ok(f)
}

/// 成本字段仅对具备估值或金额更正权限的调用者投影；其余情况清理为 null。
fn project_tx_cost(auth: &AuthContext, row: &mut Value) {
    let can_cost = auth.has_perm("wm:valuation:list") || auth.has_perm("wm:receive:amountCorrection");
    if let Some(obj) = row.as_object_mut() {
        if can_cost {
            let amount = obj.get("tx_amount").cloned().unwrap_or(Value::Null);
            obj.insert("recorded_tx_amount".into(), amount);
            let corrected = obj
                .get("amount_correction_id")
                .map(|v| !v.is_null())
                .unwrap_or(false);
            obj.insert("amount_corrected".into(), json!(corrected));
            if corrected {
                let correction_id = obj.get("amount_correction_id").cloned().unwrap_or(Value::Null);
                if let Some(value) = correction_id.as_i64() {
                    obj.insert("amount_correction_id".into(), json!(value.to_string()));
                }
            }
        } else {
            for key in [
                "unit_cost",
                "tx_amount",
                "recorded_tx_amount",
                "amount_correction_id",
                "corrected_tx_amount",
                "amount_difference",
                "amount_corrected",
            ] {
                obj.insert(key.into(), Value::Null);
            }
        }
    }
}

async fn tx_page(
    conn: &mut PgConnection,
    auth: &AuthContext,
    q: &StockXQuery,
    tx_types: Option<&[String]>,
    page: i64,
    size: i64,
    locale: Locale,
) -> Result<(Vec<Value>, i64), ApiError> {
    let f = build_tx_filters(&auth.tenant_id, q, tx_types, locale).await?;
    let where_sql = f.where_sql();
    let total = util::scalar(
        conn,
        &format!("SELECT COUNT(*)::text FROM wm_material_stock_tx x WHERE {where_sql}"),
        &f.binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let mut binds = f.binds.clone();
    binds.push(Some(size.to_string()));
    let lim_idx = binds.len();
    binds.push(Some(((page - 1) * size).to_string()));
    let off_idx = binds.len();
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {TX_SELECT_COLS} FROM wm_material_stock_tx x WHERE {where_sql} \
         ORDER BY x.tx_date DESC NULLS LAST, x.tx_id DESC LIMIT CAST(${lim_idx} AS bigint) OFFSET CAST(${off_idx} AS bigint)) t"
    );
    let mut items = util::rows(conn, &sql, &binds).await?;
    for item in &mut items {
        project_tx_cost(auth, item);
    }
    Ok((items, total))
}

pub async fn stocktx_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let tx_types = parse_tx_types(&q.tx_type, loc)?;
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) = tx_page(
        &mut conn,
        &auth,
        &q,
        tx_types.as_deref(),
        page,
        size,
        loc,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn stocktx_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let tx_types = parse_tx_types(&q.tx_type, loc)?;
    let mut conn = state.pool.acquire().await?;
    let (rows, _) = tx_page(&mut conn, &auth, &q, tx_types.as_deref(), 1, 5000, loc).await?;
    let cols = [
        ("tx_type", "tx_type"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("base_uom_name", "base_uom_name"),
        ("batch_code", "batch_code"),
        ("warehouse_name", "warehouse_name"),
        ("location_code", "location_code"),
        ("source_doc_type", "source_doc_type"),
        ("source_doc_code", "source_doc_code"),
        ("tx_quantity", "tx_quantity"),
        ("before_quantity", "before_quantity"),
        ("after_quantity", "after_quantity"),
        ("tx_date", "tx_date"),
    ];
    xlsx_response(&rows, &cols, "stocktx", "stocktx.xlsx").await
}

pub async fn stocktx_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path(tx_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let mut row = util::one(
        &mut conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {TX_SELECT_COLS} FROM wm_material_stock_tx x \
             WHERE x.tenant_id = $1 AND COALESCE(x.del_flag, '0') = '0' AND x.tx_id = CAST($2 AS bigint)) t"
        ),
        &[util::opt(&auth.tenant_id), util::opt(tx_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    project_tx_cost(&auth, &mut row);
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn stocktx_add(
    State(_state): State<AppState>,
    Extension(_auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    Err(stock_write_rejected(headers, q.lang.as_deref()).await)
}

pub async fn stocktx_update(
    State(_state): State<AppState>,
    Extension(_auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    Err(stock_write_rejected(headers, q.lang.as_deref()).await)
}

pub async fn stocktx_remove(
    State(_state): State<AppState>,
    Extension(_auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path(_ids): Path<String>,
) -> ApiResult<Value> {
    Err(stock_write_rejected(headers, q.lang.as_deref()).await)
}

// ---------------------------------------------------------------------------
// 三、库存预留 WmStockReservationController（5）
// ---------------------------------------------------------------------------

pub async fn reservation_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let requested = match parse_tx_types(&q.tx_type, loc)? {
        None => RESERVATION_TX_TYPES.iter().map(|t| t.to_string()).collect::<Vec<_>>(),
        Some(types) => {
            if types.iter().any(|t| !RESERVATION_TX_TYPES.contains(&t.as_str())) {
                return Err(util::bad(loc, "wm.reservation_invalid_types"));
            }
            types
        }
    };
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) = tx_page(&mut conn, &auth, &q, Some(&requested), page, size, loc).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn reservation_summary(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) = stock_page(&mut conn, &auth.tenant_id, &q, page, size).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

/// 候选库存（带绑定批次事实与效期比较）统一字段；供预留与可供量共用。
const CANDIDATE_SQL: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT s.tenant_id, s.stock_id, s.material_id, s.material_code, s.material_name, s.material_spec, \
           s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, \
           s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, \
           s.location_id, s.location_code, s.location_name, \
           COALESCE(s.stock_quantity, 0)::text AS stock_qty, \
           COALESCE(s.reserved_quantity, 0)::text AS reserved_qty, \
           s.frozen_flag, s.expire_date::text AS expire_date, s.recpt_date::text AS recpt_date, \
           COALESCE(s.version, 0) AS version, COALESCE(s.tracking_version, 1) AS tracking_version, \
           (s.expire_date IS NOT NULL AND s.expire_date < (now() AT TIME ZONE 'Asia/Shanghai')::date) AS stock_expired, \
           b.batch_id AS bound_batch_id, b.batch_code AS bound_batch_code, b.material_id AS bound_material_id, \
           b.tenant_id AS bound_tenant_id, b.del_flag AS bound_del_flag, b.status AS bound_status, \
           b.expiry_date::text AS bound_expiry_date, b.qc_status AS bound_qc_status, \
           (b.expiry_date IS NOT NULL AND b.expiry_date < (now() AT TIME ZONE 'Asia/Shanghai')::date) AS bound_expired \
    FROM wm_material_stock s \
    LEFT JOIN wm_batch b ON b.batch_id = s.batch_id AND b.tenant_id = s.tenant_id \
    WHERE s.tenant_id = $1 AND s.del_flag = '0' AND s.material_id = CAST($2 AS bigint) \
      AND (CAST($3 AS text) IS NULL OR s.warehouse_id = CAST($3 AS bigint)) \
      {where_extra} \
    ORDER BY s.expire_date ASC NULLS LAST, s.recpt_date ASC NULLS LAST, s.stock_id ASC {lock_extra}) t";

/// 判断库存行绑定批次的资格：ELIGIBLE / BATCH_UNVERIFIED / BATCH_NOT_ACTIVE / BATCH_EXPIRED / BATCH_QUALITY_BLOCKED。
pub(crate) fn batch_eligibility(stock: &Value) -> &'static str {
    let batch_id = stock.get("batch_id").and_then(Value::as_i64);
    let Some(batch_id) = batch_id else {
        let code = stock.get("batch_code").and_then(Value::as_str).unwrap_or("").trim();
        return if code.is_empty() { "ELIGIBLE" } else { "BATCH_UNVERIFIED" };
    };
    let bound_id = stock.get("bound_batch_id").and_then(Value::as_i64);
    let tenant = stock.get("tenant_id").and_then(Value::as_str);
    let bound_tenant = stock.get("bound_tenant_id").and_then(Value::as_str);
    let bound_del = stock.get("bound_del_flag").and_then(Value::as_str).unwrap_or("1");
    let material_id = stock.get("material_id").and_then(Value::as_i64);
    let bound_material = stock.get("bound_material_id").and_then(Value::as_i64);
    let batch_code = stock.get("batch_code").and_then(Value::as_str).unwrap_or("").trim();
    let bound_code = stock.get("bound_batch_code").and_then(Value::as_str).unwrap_or("");
    let match_ok = bound_id == Some(batch_id)
        && bound_del == "0"
        && (tenant.is_none() || bound_tenant == tenant)
        && material_id.is_some()
        && bound_material == material_id
        && (batch_code.is_empty() || batch_code == bound_code);
    if !match_ok {
        return "BATCH_UNVERIFIED";
    }
    let status = stock.get("bound_status").and_then(Value::as_str).unwrap_or("");
    if status.is_empty() {
        return "BATCH_UNVERIFIED";
    }
    if status != "ACTIVE" {
        return "BATCH_NOT_ACTIVE";
    }
    if stock.get("bound_expired").and_then(Value::as_bool).unwrap_or(false) {
        return "BATCH_EXPIRED";
    }
    let qc = stock.get("bound_qc_status").and_then(Value::as_str).unwrap_or("").trim();
    if !(qc.is_empty() || qc == "QUALIFIED") {
        return "BATCH_QUALITY_BLOCKED";
    }
    "ELIGIBLE"
}

/// 当前租户某物料的合格可供量（与预留可用量同口径：排除冻结、过期、不合格批次与无效数量）。
pub(crate) async fn eligible_on_hand(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
) -> Result<i128, sqlx::Error> {
    let stocks = reservation_candidates(conn, tenant, material_id, None, "", "").await?;
    let mut eligible = 0i128;
    for stock in &stocks {
        let stock_qty = micro_of(stock.get("stock_qty"));
        let reserved = micro_of(stock.get("reserved_qty"));
        let Some(frozen) = stock.get("frozen_flag").and_then(Value::as_i64) else {
            continue;
        };
        let expired = stock.get("stock_expired").and_then(Value::as_bool).unwrap_or(false);
        let bound_expired = stock.get("bound_expired").and_then(Value::as_bool).unwrap_or(false);
        if stock_qty < 0 || reserved < 0 || reserved > stock_qty || frozen != 0 || expired || bound_expired {
            continue;
        }
        if batch_eligibility(stock) != "ELIGIBLE" {
            continue;
        }
        eligible += stock_qty - reserved;
    }
    Ok(eligible)
}

async fn reservation_candidates(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
    warehouse_id: Option<i64>,
    where_extra: &str,
    lock_extra: &str,
) -> Result<Vec<Value>, sqlx::Error> {
    let sql = CANDIDATE_SQL
        .replace("{where_extra}", where_extra)
        .replace("{lock_extra}", lock_extra);
    util::rows(
        conn,
        &sql,
        &[
            util::opt(tenant),
            util::opt(material_id),
            warehouse_id.map(|v| v.to_string()),
        ],
    )
    .await
}

async fn insert_reserve_tx(
    conn: &mut PgConnection,
    tenant: &str,
    _user_id: i64,
    stock: &Value,
    qty: i128,
    tx_type: &str,
    source_doc_type: &str,
    source_doc_id: i64,
    source_doc_line_id: Option<i64>,
    source_doc_code: Option<&str>,
    related_tx_id: Option<i64>,
) -> Result<(), sqlx::Error> {
    let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
    let stock_qty = micro_of(stock.get("stock_qty"));
    util::exec(
        conn,
        "INSERT INTO wm_material_stock_tx \
         (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, \
          batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, \
          location_id, location_code, location_name, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, \
          material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, tx_date, recpt_date, related_tx_id, \
          tenant_id, remark, del_flag, create_by, create_time, tracking_version) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, \
          CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, \
          CAST($17 AS bigint), $18, $19, $20, CAST($21 AS bigint), $22, CAST($23 AS bigint), \
          CAST($24 AS bigint), 0, CAST($25 AS numeric), CAST($26 AS numeric), CAST($26 AS numeric), now(), CAST($27 AS timestamptz), CAST($28 AS bigint), \
          $29, $30, '0', CAST($31 AS bigint), now(), CAST($32 AS integer))",
        &[
            util::opt(tx_id),
            util::opt(tx_type),
            stock.get("material_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("material_code").and_then(Value::as_str).map(str::to_string),
            stock.get("material_name").and_then(Value::as_str).map(str::to_string),
            stock.get("material_spec").and_then(Value::as_str).map(str::to_string),
            stock.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
            stock.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            stock.get("batch_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("batch_code").and_then(Value::as_str).map(str::to_string),
            stock.get("warehouse_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            stock.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            stock.get("area_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("area_code").and_then(Value::as_str).map(str::to_string),
            stock.get("area_name").and_then(Value::as_str).map(str::to_string),
            stock.get("location_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("location_code").and_then(Value::as_str).map(str::to_string),
            stock.get("location_name").and_then(Value::as_str).map(str::to_string),
            util::opt(source_doc_type),
            util::opt(source_doc_id),
            source_doc_code.map(str::to_string),
            source_doc_line_id.map(util::opt).unwrap_or(None),
            stock.get("stock_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            util::opt(qty_text(qty)),
            util::opt(qty_text(stock_qty)),
            stock.get("recpt_date").and_then(Value::as_str).map(str::to_string),
            related_tx_id.map(util::opt).unwrap_or(None),
            util::opt(tenant),
            util::opt("库存预留/释放（库存预留账本）"),
            util::opt(_user_id),
            stock.get("tracking_version").and_then(Value::as_i64).map(|v| if v >= 2 { "2" } else { "1" }).map(str::to_string),
        ],
    )
    .await?;
    Ok(())
}

pub async fn reservation_reserve(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let material_id = int_of(&body, "material_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.reservation_invalid"))?;
    let warehouse_id = int_of(&body, "warehouse_id").filter(|v| *v > 0);
    let qty_micro = body
        .get("reserveQty")
        .or_else(|| body.get("reserve_qty"))
        .and_then(util::parse_qty)
        .unwrap_or(0);
    if qty_micro <= 0 || qty_micro % 100 != 0 {
        // 最多四位小数（6 位微单位下，末两位必须为 0）
        return Err(util::bad(loc, "wm.reserve_qty_invalid"));
    }
    let src_type_raw = txt(&body, "source_doc_type").ok_or_else(|| util::bad(loc, "wm.reservation_invalid"))?;
    if !src_type_raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(util::bad(loc, "wm.reservation_invalid"));
    }
    let upper = src_type_raw.to_ascii_uppercase();
    let source_doc_id = int_of(&body, "source_doc_id").filter(|v| *v > 0);
    let source_line_id = int_of(&body, "source_doc_line_id").filter(|v| *v > 0);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (canonical_type, line_id, source_code): (String, Option<i64>, Option<String>) = if upper == "SALES_ORDER" {
        let order_id = source_doc_id.ok_or_else(|| util::bad(loc, "wm.reservation_invalid"))?;
        let head = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, order_status, client_id FROM so_sales_order_header \
             WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(order_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "so.not_found"))?;
        let order_status = head.get("order_status").and_then(Value::as_str).unwrap_or("").to_string();
        let finished = |s: &str| matches!(s, "CANCELLED" | "FULFILLED" | "CLOSED");
        if order_status.is_empty() || finished(&order_status) {
            return Err(util::bad(loc, "wm.reservation_source_locked"));
        }
        let lines = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, line_status, reserved_qty::text AS reserved_qty, \
             delivered_qty::text AS delivered_qty, ordered_qty::text AS ordered_qty FROM so_sales_order_line \
             WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(order_id)],
        )
        .await?;
        let target = if let Some(lid) = source_line_id {
            lines
                .iter()
                .find(|l| l.get("line_id").and_then(Value::as_i64) == Some(lid))
                .cloned()
                .ok_or_else(|| util::bad(loc, "wm.reservation_line_invalid"))?
        } else {
            let matches: Vec<&Value> = lines
                .iter()
                .filter(|l| l.get("material_id").and_then(Value::as_i64) == Some(material_id))
                .collect();
            if matches.len() != 1 {
                return Err(util::bad(loc, "wm.reservation_line_invalid"));
            }
            matches[0].clone()
        };
        let line_status = target.get("line_status").and_then(Value::as_str).unwrap_or("").to_string();
        if line_status.is_empty() || finished(&line_status) {
            return Err(util::bad(loc, "wm.reservation_source_locked"));
        }
        let lid = target.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let ordered = micro_of(target.get("ordered_qty"));
        let delivered = micro_of(target.get("delivered_qty"));
        let reserved = micro_of(target.get("reserved_qty"));
        if ordered > 0 && delivered + reserved + qty_micro > ordered {
            return Err(util::bad(loc, "wm.reservation_exceeds_order"));
        }
        (
            "SALES_ORDER".to_string(),
            Some(lid),
            head.get("so_no").and_then(Value::as_str).map(str::to_string),
        )
    } else if upper == "WORK_ORDER" {
        let wo_id = source_doc_id.ok_or_else(|| util::bad(loc, "wm.reservation_invalid"))?;
        let wo = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, material_id, wo_status FROM prd_work_order \
             WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(wo_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
        let wo_material = wo.get("material_id").and_then(Value::as_i64);
        if wo_material.is_some() && wo_material != Some(material_id) {
            return Err(util::bad(loc, "wm.reservation_source_invalid"));
        }
        (
            "WORK_ORDER".to_string(),
            source_line_id,
            wo.get("wo_no").and_then(Value::as_str).map(str::to_string),
        )
    } else {
        return Err(util::bad(loc, "wm.reservation_source_unsupported"));
    };
    let doc_id = source_doc_id.unwrap_or(0);
    let stocks = reservation_candidates(
        conn,
        &auth.tenant_id,
        material_id,
        warehouse_id,
        "AND COALESCE(s.frozen_flag, 0) = 0 AND COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0) > 0",
        "FOR UPDATE OF s",
    )
    .await?;
    let mut remaining = qty_micro;
    let mut reserved_total = 0i128;
    for mut stock in stocks {
        if remaining <= 0 {
            break;
        }
        if batch_eligibility(&stock) != "ELIGIBLE" {
            continue;
        }
        let stock_qty = micro_of(stock.get("stock_qty"));
        let reserved_qty = micro_of(stock.get("reserved_qty"));
        let available = stock_qty - reserved_qty;
        if available <= 0 {
            continue;
        }
        let take = available.min(remaining);
        let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
        let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE wm_material_stock SET reserved_quantity = COALESCE(reserved_quantity, 0) + CAST($2 AS numeric), \
             version = COALESCE(version, 0) + 1, update_time = now() \
             WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0' \
               AND COALESCE(version, 0) = CAST($4 AS integer) \
               AND COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0) >= CAST($2 AS numeric)",
            &[
                util::opt(stock_id),
                util::opt(qty_text(take)),
                util::opt(&auth.tenant_id),
                util::opt(version),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.reservation_conflict"));
        }
        insert_reserve_tx(
            conn,
            &auth.tenant_id,
            auth.user_id,
            &stock,
            take,
            "RESERVE",
            &canonical_type,
            doc_id,
            line_id,
            source_code.as_deref(),
            None,
        )
        .await?;
        stock["reserved_qty"] = json!(qty_text(reserved_qty + take));
        reserved_total += take;
        remaining -= take;
    }
    if remaining > 0 {
        return Err(util::bad_msg(
            loc,
            "wm.reservation_insufficient",
            &format!("need={} reserved={}", qty_text(qty_micro), qty_text(reserved_total)),
        ));
    }
    if canonical_type == "SALES_ORDER" {
        if let Some(lid) = line_id {
            util::exec(
                conn,
                "UPDATE so_sales_order_line SET reserved_qty = COALESCE(reserved_qty, 0) + CAST($3 AS numeric), update_time = now() \
                 WHERE line_id = CAST($1 AS bigint) AND so_id = CAST($2 AS bigint) AND tenant_id = $4",
                &[
                    util::opt(lid),
                    util::opt(doc_id),
                    util::opt(qty_text(reserved_total)),
                    util::opt(&auth.tenant_id),
                ],
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(qty_text(reserved_total)))))
}

pub async fn reservation_unreserve(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let src_type_raw = txt(&body, "source_doc_type").ok_or_else(|| util::bad(loc, "wm.reservation_invalid"))?;
    if !src_type_raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(util::bad(loc, "wm.reservation_invalid"));
    }
    let upper = src_type_raw.to_ascii_uppercase();
    let doc_id = int_of(&body, "source_doc_id").filter(|v| *v > 0).ok_or_else(|| util::bad(loc, "wm.reservation_invalid"))?;
    let line_id = int_of(&body, "source_doc_line_id").filter(|v| *v > 0);
    let scope = txt(&body, "release_scope").unwrap_or_default().to_ascii_uppercase();
    if scope != "DOCUMENT" && scope != "LINE" {
        return Err(util::bad(loc, "wm.reservation_scope_invalid"));
    }
    if (scope == "LINE") != line_id.is_some() {
        return Err(util::bad(loc, "wm.reservation_scope_invalid"));
    }
    let confirmed = body
        .get("confirmed")
        .and_then(Value::as_bool)
        .or_else(|| txt(&body, "confirmed").map(|v| v.eq_ignore_ascii_case("true")))
        .unwrap_or(false);
    if !confirmed {
        return Err(util::bad(loc, "wm.reservation_confirm_required"));
    }
    let canonical_type = if upper == "SALES_ORDER" {
        "SALES_ORDER"
    } else if upper == "WORK_ORDER" || upper == "WM_PRODUCTION_ISSUE" {
        if upper == "WORK_ORDER" {
            "WORK_ORDER"
        } else {
            "WM_PRODUCTION_ISSUE"
        }
    } else {
        return Err(util::bad(loc, "wm.reservation_release_unsupported"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if canonical_type == "SALES_ORDER" {
        util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT so_id FROM so_sales_order_header WHERE tenant_id = $1 AND so_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(doc_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "so.not_found"))?;
    }
    let ledger = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT tx_id, tx_type, material_stock_id, tx_quantity::text AS tx_quantity \
         FROM wm_material_stock_tx WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' \
           AND tx_type IN ('RESERVE', 'CONSUME_RESERVE', 'RETURN_RESERVE', 'UNRESERVE') \
           AND source_doc_type = $2 AND source_doc_id = CAST($3 AS bigint) \
           AND (CAST($4 AS bigint) IS NULL OR source_doc_line_id = CAST($4 AS bigint)) \
         ORDER BY tx_id FOR UPDATE) t",
        &[
            util::opt(&auth.tenant_id),
            util::opt(canonical_type),
            util::opt(doc_id),
            line_id.map(|v| v.to_string()),
        ],
    )
    .await?;
    let mut balances: BTreeMap<i64, i128> = BTreeMap::new();
    for row in &ledger {
        let tx_type = row.get("tx_type").and_then(Value::as_str).unwrap_or("");
        if tx_type == "RETURN_RESERVE" {
            return Err(util::bad(loc, "wm.reservation_ledger_invalid"));
        }
        let Some(stock_id) = row.get("material_stock_id").and_then(Value::as_i64) else {
            continue;
        };
        let qty = micro_of(row.get("tx_quantity"));
        let signed = if tx_type == "RESERVE" { qty } else { -qty };
        *balances.entry(stock_id).or_insert(0) += signed;
    }
    let mut released_total = 0i128;
    for (stock_id, net) in balances {
        if net <= 0 {
            continue;
        }
        let Some(stock) = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_id, material_id, material_code, material_name, material_spec, \
             base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, \
             area_id, area_code, area_name, location_id, location_code, location_name, stock_quantity::text AS stock_qty, \
             reserved_quantity::text AS reserved_qty, frozen_flag, expire_date::text AS expire_date, recpt_date::text AS recpt_date, \
             COALESCE(version, 0) AS version, COALESCE(tracking_version, 1) AS tracking_version \
             FROM wm_material_stock WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' FOR UPDATE) t",
            &[util::opt(stock_id), util::opt(&auth.tenant_id)],
        )
        .await?
        else {
            return Err(util::bad(loc, "wm.reservation_stock_missing"));
        };
        let reserved_now = micro_of(stock.get("reserved_qty"));
        let release = net.min(reserved_now.max(0));
        if release <= 0 {
            continue;
        }
        let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE wm_material_stock SET reserved_quantity = CAST($2 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() \
             WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0' AND COALESCE(version, 0) = CAST($4 AS integer)",
            &[
                util::opt(stock_id),
                util::opt(qty_text(reserved_now - release)),
                util::opt(&auth.tenant_id),
                util::opt(version),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.reservation_conflict"));
        }
        insert_reserve_tx(
            conn,
            &auth.tenant_id,
            auth.user_id,
            &stock,
            release,
            "UNRESERVE",
            canonical_type,
            doc_id,
            line_id,
            None,
            None,
        )
        .await?;
        released_total += release;
    }
    if canonical_type == "SALES_ORDER" && released_total > 0 {
        if let Some(lid) = line_id {
            util::exec(
                conn,
                "UPDATE so_sales_order_line SET reserved_qty = GREATEST(COALESCE(reserved_qty, 0) - CAST($3 AS numeric), 0), update_time = now() \
                 WHERE line_id = CAST($1 AS bigint) AND so_id = CAST($2 AS bigint) AND tenant_id = $4",
                &[
                    util::opt(lid),
                    util::opt(doc_id),
                    util::opt(qty_text(released_total)),
                    util::opt(&auth.tenant_id),
                ],
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(qty_text(released_total)))))
}

pub async fn reservation_available(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path(material_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    if material_id <= 0 {
        return Err(util::bad(loc, "wm.availability_invalid"));
    }
    let mut conn = state.pool.acquire().await?;
    let stocks = reservation_candidates(&mut conn, &auth.tenant_id, material_id, q.warehouse_id, "", "")
        .await?;
    let today_expired_key = "stock_expired";
    let mut eligible = 0i128;
    for stock in &stocks {
        let stock_qty = micro_of(stock.get("stock_qty"));
        let reserved = micro_of(stock.get("reserved_qty"));
        let frozen = stock.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0);
        let expired = stock.get(today_expired_key).and_then(Value::as_bool).unwrap_or(false);
        if stock_qty < 0 || reserved < 0 || reserved > stock_qty || frozen != 0 || expired {
            continue;
        }
        if batch_eligibility(stock) != "ELIGIBLE" {
            continue;
        }
        eligible += stock_qty - reserved;
    }
    Ok(Json(ApiEnvelope::ok(json!(qty_text(eligible)))))
}

// ---------------------------------------------------------------------------
// 四、库存可供解释 WmStockAvailabilityController（1）
// ---------------------------------------------------------------------------

pub async fn stock_availability(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let material_id = q.material_id.unwrap_or(0);
    if material_id <= 0 || q.warehouse_id.is_some_and(|v| v <= 0) {
        return Err(util::bad(loc, "wm.availability_invalid"));
    }
    let mut conn = state.pool.acquire().await?;
    let stocks = reservation_candidates(&mut conn, &auth.tenant_id, material_id, q.warehouse_id, "", "").await?;
    let mut on_hand = 0i128;
    let mut reserved_sum = 0i128;
    let mut eligible = 0i128;
    let mut frozen_sum = 0i128;
    let mut expired_sum = 0i128;
    let mut missing: Vec<String> = Vec::new();
    let mut lots: Vec<Value> = Vec::new();
    for stock in &stocks {
        let stock_qty = micro_of(stock.get("stock_qty"));
        let reserved = micro_of(stock.get("reserved_qty"));
        let frozen_flag = stock.get("frozen_flag").and_then(Value::as_i64);
        let valid = stock_qty >= 0 && reserved >= 0 && reserved <= stock_qty;
        if stock_qty >= 0 {
            on_hand += stock_qty;
        }
        if reserved >= 0 {
            reserved_sum += reserved;
        }
        let mut reasons: Vec<String> = Vec::new();
        if !valid {
            reasons.push("QUANTITY_INVALID".into());
            if !missing.iter().any(|m| m == "QUANTITY_INVALID") {
                missing.push("QUANTITY_INVALID".into());
            }
        }
        match frozen_flag {
            None => {
                reasons.push("FREEZE_STATE_UNKNOWN".into());
                if !missing.iter().any(|m| m == "FREEZE_STATE_UNKNOWN") {
                    missing.push("FREEZE_STATE_UNKNOWN".into());
                }
            }
            Some(flag) if flag != 0 => reasons.push("FROZEN".into()),
            _ => {}
        }
        let stock_expired = stock.get("stock_expired").and_then(Value::as_bool).unwrap_or(false);
        let bound_expired = stock.get("bound_expired").and_then(Value::as_bool).unwrap_or(false);
        if stock_expired || bound_expired {
            reasons.push("EXPIRED".into());
        }
        let eligibility = batch_eligibility(stock);
        if eligibility == "BATCH_UNVERIFIED" {
            reasons.push("BATCH_UNVERIFIED".into());
            if !missing.iter().any(|m| m == "BATCH_UNVERIFIED") {
                missing.push("BATCH_UNVERIFIED".into());
            }
        } else if eligibility == "BATCH_EXPIRED" {
            reasons.push("BATCH_EXPIRED".into());
        } else if eligibility != "ELIGIBLE" {
            reasons.push(eligibility.to_string());
        }
        let free = if valid { stock_qty - reserved } else { 0 };
        let supplied = if reasons.is_empty() { free } else { 0 };
        if reasons.is_empty() {
            eligible += free;
        } else if valid && reasons.iter().any(|r| r == "FROZEN") {
            frozen_sum += free;
        } else if valid && reasons.iter().any(|r| r == "EXPIRED") {
            expired_sum += free;
        }
        lots.push(json!({
            "stock_id": stock.get("stock_id").and_then(Value::as_i64).map(|v| v.to_string()),
            "batch_code": stock.get("batch_code"),
            "stock_qty": qty_text(stock_qty),
            "reserved_qty": qty_text(reserved),
            "eligible_qty": qty_text(supplied),
            "reasons": reasons,
        }));
    }
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    Ok(Json(ApiEnvelope::ok(json!({
        "policy_version": "STOCK_ELIGIBILITY_V3",
        "calculated_at": now,
        "material_id": material_id.to_string(),
        "warehouse_id": q.warehouse_id.map(|v| v.to_string()),
        "on_hand_qty": qty_text(on_hand),
        "reserved_qty": qty_text(reserved_sum),
        "eligible_qty": qty_text(eligible),
        "frozen_qty": qty_text(frozen_sum),
        "expired_qty": qty_text(expired_sum),
        "missing_reasons": missing,
        "lots": lots,
        "supply_facts": [],
        "source_access": {"receipt": true, "purchase": true},
    }))))
}

// ---------------------------------------------------------------------------
// 五、仓库孪生 WmWarehouseTwinController（2）
// ---------------------------------------------------------------------------

const TWIN_STOCK_JOINS: &str = "FROM wm_material_stock s \
    INNER JOIN wm_storage_location l ON l.location_id = s.location_id AND l.area_id = s.area_id \
        AND l.warehouse_id = s.warehouse_id AND l.tenant_id = s.tenant_id AND l.del_flag = '0' \
    INNER JOIN wm_storage_area a ON a.area_id = l.area_id AND a.warehouse_id = l.warehouse_id \
        AND a.tenant_id = l.tenant_id AND a.del_flag = '0' \
    INNER JOIN wm_warehouse w ON w.warehouse_id = a.warehouse_id AND w.tenant_id = a.tenant_id AND w.del_flag = '0'";

fn twin_item_select(include_batch: bool, include_sn: bool) -> String {
    let batch_cols = if include_batch {
        "b.batch_id, COALESCE(b.batch_code, s.batch_code) AS batch_code, (b.batch_id IS NOT NULL) AS batch_matched"
    } else {
        "FALSE AS batch_matched"
    };
    let sn_cols = if include_sn {
        ", n.sn_id, n.sn_code"
    } else {
        ""
    };
    format!(
        "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, s.location_id, s.area_id, s.material_id, \
         COALESCE(m.material_code, s.material_code, '') AS material_code, \
         COALESCE(m.material_name, s.material_name, '') AS material_name, \
         COALESCE(m.material_spec, s.material_spec) AS material_spec, \
         s.stock_quantity, COALESCE(s.reserved_quantity, 0) AS reserved_quantity, \
         CASE WHEN NULLIF(TRIM(s.base_uom_name), '') IS NULL THEN u.uom_name ELSE s.base_uom_name END AS base_uom_name, \
         s.frozen_flag, (m.material_id IS NOT NULL) AS master_matched, {batch_cols}{sn_cols} \
         {TWIN_STOCK_JOINS} \
         LEFT JOIN bd_material m ON m.material_id = s.material_id AND m.tenant_id = s.tenant_id AND m.del_flag = '0' \
         LEFT JOIN bd_unit_of_measure u ON u.tenant_id = s.tenant_id AND u.del_flag = '0' \
             AND NULLIF(TRIM(s.base_uom_name), '') IS NULL AND CAST(u.uom_id AS text) = s.base_uom_id \
         {batch_join} {sn_join} \
         WHERE {{where}} ORDER BY s.area_id, s.location_id, s.stock_id {{limit}}) t",
        batch_join = if include_batch {
            "LEFT JOIN wm_batch b ON b.batch_id = s.batch_id AND b.material_id = s.material_id AND b.tenant_id = s.tenant_id AND b.del_flag = '0'"
        } else {
            ""
        },
        sn_join = if include_sn {
            "LEFT JOIN wm_sn n ON n.sn_id = s.active_sn_id AND s.active_sn_id = s.sn_id AND s.tracking_version >= 2 \
                AND n.tenant_id = s.tenant_id AND n.del_flag = '0' AND n.status = 'IN_STOCK' AND n.identity_version > 0 \
                AND n.material_id = s.material_id AND n.warehouse_id = s.warehouse_id \
                AND n.location_id = s.location_id AND n.stock_id = s.stock_id"
        } else {
            ""
        },
    )
}

pub async fn warehouse_twin(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path(warehouse_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    if warehouse_id <= 0 {
        return Err(util::bad(loc, "wm.twin_invalid_id"));
    }
    let mut conn = state.pool.acquire().await?;
    let mut warehouse = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, status \
         FROM wm_warehouse WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(&auth.tenant_id), util::opt(warehouse_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.warehouse_not_found"))?;
    let inventory_visible = auth.has_perm("wm:stock:list");
    let areas_raw = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT area_id, area_code, area_name, warehouse_id, layout_type, \
         pos_x::float8 AS pos_x, pos_y::float8 AS pos_y, pos_z::float8 AS pos_z, area_width::float8 AS area_width, \
         area_length::float8 AS area_length, area_height::float8 AS area_height, rotation_x::float8 AS rotation_x, \
         rotation_y::float8 AS rotation_y, rotation_z::float8 AS rotation_z, color, opacity::float8 AS opacity, \
         model_type, model_url, show_walls, show_label, grid_visible, config_json \
         FROM wm_storage_area WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND del_flag = '0' \
         ORDER BY area_id LIMIT 257) t",
        &[util::opt(&auth.tenant_id), util::opt(warehouse_id)],
    )
    .await?;
    let areas_truncated = areas_raw.len() > 256;
    let mut areas: Vec<Value> = areas_raw.into_iter().take(256).collect();
    let area_ids: Vec<i64> = areas
        .iter()
        .filter_map(|a| a.get("area_id").and_then(Value::as_i64))
        .collect();
    let mut locations: Vec<Value> = Vec::new();
    let mut loc_truncated = false;
    if !area_ids.is_empty() {
        let area_json = format!(
            "[{}]",
            area_ids.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
        );
        let loc_sql = format!(
            "SELECT row_to_json(t)::text FROM (SELECT location_id, location_code, location_name, area_id, \
             pos_x::float8 AS pos_x, pos_y::float8 AS pos_y, pos_z::float8 AS pos_z, width::float8 AS width, \
             height::float8 AS height, location_depth::float8 AS location_depth, rotation_x::float8 AS rotation_x, \
             rotation_y::float8 AS rotation_y, rotation_z::float8 AS rotation_z, color_empty, color_occupied, \
             color_locked, color_warning, opacity::float8 AS opacity, show_border, border_color, border_width::float8 AS border_width, \
             show_label, label_position, label_size, enable_flag, rack_id, layer, col, row_num{} \
             FROM wm_storage_location WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND del_flag = '0' \
               AND area_id IN (SELECT (json_array_elements_text(CAST($3 AS json)))::bigint) \
             ORDER BY area_id, location_id LIMIT 2049) t",
            if inventory_visible { ", frozen_flag, occupancy_rate::float8 AS occupancy_rate" } else { "" }
        );
        let locs_raw = util::rows(
            &mut conn,
            &loc_sql,
            &[
                util::opt(&auth.tenant_id),
                util::opt(warehouse_id),
                Some(area_json),
            ],
        )
        .await?;
        loc_truncated = locs_raw.len() > 2048;
        locations = locs_raw.into_iter().take(2048).collect();
    }
    let mut occupied = 0i64;
    let mut empty = 0i64;
    let mut locked = 0i64;
    let mut warning = 0i64;
    let mut loc_by_area: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut stock_map: HashMap<i64, Value> = HashMap::new();
    if inventory_visible && !locations.is_empty() {
        let loc_ids: Vec<i64> = locations
            .iter()
            .filter_map(|l| l.get("location_id").and_then(Value::as_i64))
            .collect();
        let loc_json = format!(
            "[{}]",
            loc_ids.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
        );
        let agg_sql = format!(
            "SELECT row_to_json(t)::text FROM (SELECT s.location_id, COUNT(*)::int AS stock_count, \
             COALESCE(SUM(s.stock_quantity), 0) AS stock_quantity, COALESCE(SUM(s.reserved_quantity), 0) AS reserved_quantity, \
             MAX(COALESCE(s.frozen_flag, 0))::int AS frozen_flag \
             {TWIN_STOCK_JOINS} \
             WHERE s.tenant_id = $1 AND s.warehouse_id = CAST($2 AS bigint) AND s.del_flag = '0' \
               AND s.location_id IN (SELECT (json_array_elements_text(CAST($3 AS json)))::bigint) \
             GROUP BY s.location_id) t"
        );
        let aggs = util::rows(
            &mut conn,
            &agg_sql,
            &[
                util::opt(&auth.tenant_id),
                util::opt(warehouse_id),
                Some(loc_json),
            ],
        )
        .await?;
        for agg in aggs {
            if let Some(lid) = agg.get("location_id").and_then(Value::as_i64) {
                stock_map.insert(lid, agg);
            }
        }
    }
    for location in locations.iter_mut() {
        let lid = location.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        let aid = location.get("area_id").and_then(Value::as_i64).unwrap_or(0);
        location["location_id"] = json!(lid.to_string());
        location["area_id"] = json!(aid.to_string());
        if inventory_visible {
            let frozen = location.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0) == 1;
            let agg = stock_map.get(&lid);
            let (stock_count, stock_qty, reserved_qty, agg_frozen) = match agg {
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
        }
        loc_by_area.entry(aid).or_default().push(location.clone());
    }
    let total_locations = locations.len() as i64;
    let mut area_items: Vec<Value> = Vec::with_capacity(areas.len());
    for area in areas.iter_mut() {
        let aid = area.get("area_id").and_then(Value::as_i64).unwrap_or(0);
        area["area_id"] = json!(aid.to_string());
        area["warehouse_id"] = area
            .get("warehouse_id")
            .and_then(Value::as_i64)
            .map(|v| json!(v.to_string()))
            .unwrap_or(Value::Null);
        let children = loc_by_area.remove(&aid).unwrap_or_default();
        area["locations"] = json!(children);
        area_items.push(area.clone());
    }
    warehouse["warehouse_id"] = warehouse
        .get("warehouse_id")
        .and_then(Value::as_i64)
        .map(|v| json!(v.to_string()))
        .unwrap_or(Value::Null);
    warehouse["areas"] = json!(area_items);
    warehouse["total_locations"] = json!(total_locations);
    warehouse["occupied_locations"] = json!(occupied);
    warehouse["empty_locations"] = json!(empty);
    warehouse["locked_locations"] = json!(locked);
    warehouse["warning_locations"] = json!(warning);

    let mut items: Vec<Value> = Vec::new();
    let mut items_truncated = false;
    if inventory_visible && !locations.is_empty() {
        let loc_ids: Vec<i64> = locations
            .iter()
            .filter_map(|l| l.get("location_id").and_then(Value::as_str).and_then(|v| v.parse::<i64>().ok()))
            .collect();
        let loc_json = format!(
            "[{}]",
            loc_ids.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
        );
        let select = twin_item_select(auth.has_perm("wm:batch:list"), auth.has_perm("wm:sn:list"));
        let sql = select
            .replace(
                "{where}",
                "s.tenant_id = $1 AND s.warehouse_id = CAST($2 AS bigint) AND s.del_flag = '0' \
                 AND s.location_id IN (SELECT (json_array_elements_text(CAST($3 AS json)))::bigint) \
                 AND s.stock_quantity > 0",
            )
            .replace("{limit}", "LIMIT 2001");
        let rows = util::rows(
            &mut conn,
            &sql,
            &[
                util::opt(&auth.tenant_id),
                util::opt(warehouse_id),
                Some(loc_json),
            ],
        )
        .await?;
        items_truncated = rows.len() > 2000;
        items = rows.into_iter().take(2000).collect();
    }
    let truncated = areas_truncated || loc_truncated || items_truncated;
    let as_of = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    Ok(Json(ApiEnvelope::ok(json!({
        "warehouse": warehouse,
        "inventory_visible": inventory_visible,
        "items": items,
        "as_of": as_of,
        "truncated": truncated,
    }))))
}

pub async fn warehouse_twin_item(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<StockXQuery>,
    Path((warehouse_id, kind, item_id)): Path<(i64, String, i64)>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    if warehouse_id <= 0 || item_id <= 0 {
        return Err(util::bad(loc, "wm.twin_invalid_id"));
    }
    let upper = kind.trim().to_ascii_uppercase();
    if upper != "STOCK" && upper != "SN" {
        return Err(util::bad(loc, "wm.twin_kind_invalid"));
    }
    if upper == "SN" && !auth.has_perm("wm:sn:query") {
        return Err(util::forbidden(loc, "wm.twin_sn_forbidden"));
    }
    let include_batch = auth.has_perm("wm:batch:query");
    let include_sn = upper == "SN" || auth.has_perm("wm:sn:query");
    let mut conn = state.pool.acquire().await?;
    let mut row = if upper == "SN" {
        // 正式 SN：必须同时命中库存行、库位与序列号档案
        let sql = twin_item_select(include_batch, true)
            .replace(
                "{where}",
                "s.tenant_id = $1 AND s.warehouse_id = CAST($2 AS bigint) AND s.del_flag = '0' \
                 AND s.active_sn_id = CAST($3 AS bigint) AND s.stock_quantity > 0",
            )
            .replace("{limit}", "");
        util::one(
            &mut conn,
            &sql,
            &[
                util::opt(&auth.tenant_id),
                util::opt(warehouse_id),
                util::opt(item_id),
            ],
        )
        .await?
    } else {
        let sql = twin_item_select(include_batch, include_sn)
            .replace(
                "{where}",
                "s.tenant_id = $1 AND s.warehouse_id = CAST($2 AS bigint) AND s.del_flag = '0' \
                 AND s.stock_id = CAST($3 AS bigint) AND s.stock_quantity > 0",
            )
            .replace("{limit}", "");
        util::one(
            &mut conn,
            &sql,
            &[
                util::opt(&auth.tenant_id),
                util::opt(warehouse_id),
                util::opt(item_id),
            ],
        )
        .await?
    };
    if let Some(obj) = row.as_mut().and_then(Value::as_object_mut) {
        for key in ["stock_id", "location_id", "area_id", "material_id", "batch_id", "sn_id"] {
            if let Some(v) = obj.get(key).and_then(Value::as_i64) {
                obj.insert(key.to_string(), json!(v.to_string()));
            } else if obj.contains_key(key) {
                obj.insert(key.to_string(), Value::Null);
            }
        }
    }
    let row = row.ok_or_else(|| util::not_found(loc, "wm.twin_item_not_found"))?;
    Ok(Json(ApiEnvelope::ok(row)))
}
