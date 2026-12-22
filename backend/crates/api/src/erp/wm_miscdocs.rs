//! Batch B-6：仓储单据原版路径闭环（24 接口）：
//! - 杂项出库 WmMiscIssueController 7（列表/导出/详情/新增/修改/删除/执行出库）
//! - 杂项入库 WmMiscRecptController 7（列表/导出/详情/新增/修改/删除/执行入库）
//! - 库存调拨 WmTransferController 10（列表/导出/详情/新增/修改/删除/执行/提交审批/流程实例/撤销下架）
//! 状态机沿用原版：DRAFT → EXECUTING → EXECUTED；调拨另含 APPROVING/APPROVED/TAKEN_OFF。
//! 过账写入真实库存与 `wm_material_stock_tx`（MISC_OUT/MISC_IN/TRANSFER_OUT/TRANSFER_IN），
//! 所有 SQL 参数绑定并按 AuthContext.tenant_id 隔离；导出为原生 XLSX。

use axum::body::Bytes;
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
use super::wm_stockx::{batch_eligibility, Filters};

// ---------------------------------------------------------------------------
// 查询参数与共享辅助
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DocQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    pub page_num: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    #[serde(alias = "issue_code")]
    pub issue_code: Option<String>,
    #[serde(alias = "issue_name")]
    pub issue_name: Option<String>,
    #[serde(alias = "recpt_code")]
    pub recpt_code: Option<String>,
    #[serde(alias = "transfer_no")]
    pub transfer_no: Option<String>,
    #[serde(alias = "issue_type")]
    pub issue_type: Option<String>,
    #[serde(alias = "recpt_type")]
    pub recpt_type: Option<String>,
    #[serde(alias = "warehouse_id")]
    pub warehouse_id: Option<i64>,
    #[serde(alias = "warehouse_code")]
    pub warehouse_code: Option<String>,
    #[serde(alias = "warehouse_name")]
    pub warehouse_name: Option<String>,
    #[serde(alias = "from_warehouse_id")]
    pub from_warehouse_id: Option<i64>,
    #[serde(alias = "to_warehouse_id")]
    pub to_warehouse_id: Option<i64>,
    #[serde(alias = "transfer_type")]
    pub transfer_type: Option<String>,
    #[serde(alias = "so_id")]
    pub so_id: Option<i64>,
    pub so_no: Option<String>,
    #[serde(alias = "client_id")]
    pub client_id: Option<i64>,
    #[serde(alias = "client_code")]
    pub client_code: Option<String>,
    #[serde(alias = "client_name")]
    pub client_name: Option<String>,
    #[serde(alias = "issue_date")]
    pub issue_date: Option<String>,
    #[serde(alias = "begin_time")]
    pub begin_time: Option<String>,
    #[serde(alias = "end_time")]
    pub end_time: Option<String>,
    #[serde(alias = "select_flow_id")]
    pub select_flow_id: Option<i64>,
    pub repeat: Option<String>,
}

impl DocQuery {
    pub(crate) fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
}

pub(crate) fn clean(raw: &Option<String>) -> Option<String> {
    raw.as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(crate) fn micro_of(value: Option<&Value>) -> i128 {
    match value {
        Some(Value::String(text)) => util::parse_scaled(text.trim(), 6).unwrap_or(0),
        Some(Value::Number(number)) => util::parse_scaled(&number.to_string(), 6).unwrap_or(0),
        _ => 0,
    }
}

pub(crate) fn qty_text(value: i128) -> String {
    util::format_scaled(value, 6)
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

/// 兼容原版 BO 的明细数组键（不同单据使用不同 Java 字段名）与简化键 `lines`。
pub(crate) fn body_lines(body: &Value) -> Vec<Value> {
    for key in [
        "lines",
        "wmMiscIssueLineList",
        "wmMiscRecptLineList",
        "wmTransferLineList",
        "wmSalesIssueLineList",
        "wm_misc_issue_line_list",
        "wm_misc_recpt_line_list",
        "wm_transfer_line_list",
        "wm_sales_issue_line_list",
    ] {
        if let Some(arr) = body.get(key).and_then(Value::as_array) {
            return arr.clone();
        }
    }
    Vec::new()
}

/// 读取同租户有效物料主档（含单位、批次/序列策略、检验要求与成本参考）。
pub(crate) async fn material_info(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
         CAST(m.base_uom_id AS text) AS base_uom_id, u.uom_name AS base_uom_name, \
         m.standard_cost::text AS standard_cost, m.reference_price::text AS reference_price, \
         COALESCE(m.is_batch_manage, 0) AS is_batch_manage, COALESCE(m.is_serial_manage, 0) AS is_serial_manage, \
         COALESCE(m.tracking_version, 1) AS tracking_version, COALESCE(m.tracking_stage, 'AUDIT') AS tracking_stage, \
         COALESCE(m.inspection_required, 0) AS inspection_required, COALESCE(m.is_phantom, 0) AS is_phantom, m.status \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.material_id = CAST($1 AS bigint) AND m.tenant_id = $2 AND m.del_flag = '0') t",
        &[util::opt(material_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.material_not_found"))
}

/// 读取同租户已启用仓库。
pub(crate) async fn warehouse_info(
    conn: &mut PgConnection,
    tenant: &str,
    warehouse_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, status::text AS status \
         FROM wm_warehouse WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(warehouse_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.warehouse_not_found"))?;
    if row.get("status").and_then(Value::as_str) != Some("1") {
        return Err(util::bad(locale, "wm.warehouse_disabled"));
    }
    Ok(row)
}

pub(crate) struct JournalTx<'a> {
    pub tx_type: &'a str,
    pub flag: i64,
    pub qty: i128,
    pub before: i128,
    pub after: i128,
    pub unit_cost: i128,
    pub amount: i128,
    pub doc_type: &'a str,
    pub doc_id: i64,
    pub doc_code: &'a str,
    pub line_id: i64,
}

/// 写入一条库存流水；库存身份（物料/批次/库位/SN/单位）完整继承实际库存行。
pub(crate) async fn insert_journal_tx(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    stock: &Value,
    tx: &JournalTx<'_>,
) -> Result<i64, sqlx::Error> {
    let tx_id = util::next_id(conn, "wm_material_stock_tx", "tx_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_material_stock_tx \
         (tx_id, tx_type, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, \
          batch_id, batch_code, sn_id, sn_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, \
          location_id, location_code, location_name, source_doc_type, source_doc_id, source_doc_code, source_doc_line_id, \
          material_stock_id, tx_flag, tx_quantity, before_quantity, after_quantity, unit_cost, tx_amount, tx_date, \
          recpt_date, tenant_id, del_flag, create_by, create_time, tracking_version) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, \
          CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, CAST($13 AS bigint), $14, $15, CAST($16 AS bigint), $17, $18, \
          CAST($19 AS bigint), $20, $21, $22, CAST($23 AS bigint), $24, CAST($25 AS bigint), \
          CAST($26 AS bigint), CAST($27 AS integer), CAST($28 AS numeric), CAST($29 AS numeric), CAST($30 AS numeric), \
          CAST($31 AS numeric), CAST($32 AS numeric), now(), CAST($33 AS timestamptz), $34, '0', CAST($35 AS bigint), now(), CAST($36 AS integer))",
        &[
            util::opt(tx_id),
            util::opt(tx.tx_type),
            stock.get("material_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("material_code").and_then(Value::as_str).map(str::to_string),
            stock.get("material_name").and_then(Value::as_str).map(str::to_string),
            stock.get("material_spec").and_then(Value::as_str).map(str::to_string),
            stock.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
            stock.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
            stock.get("batch_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("batch_code").and_then(Value::as_str).map(str::to_string),
            stock.get("sn_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("sn_code").and_then(Value::as_str).map(str::to_string),
            stock.get("warehouse_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            stock.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            stock.get("area_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("area_code").and_then(Value::as_str).map(str::to_string),
            stock.get("area_name").and_then(Value::as_str).map(str::to_string),
            stock.get("location_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            stock.get("location_code").and_then(Value::as_str).map(str::to_string),
            stock.get("location_name").and_then(Value::as_str).map(str::to_string),
            util::opt(tx.doc_type),
            util::opt(tx.doc_id),
            util::opt(tx.doc_code),
            util::opt(tx.line_id),
            stock.get("stock_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
            util::opt(tx.flag),
            util::opt(qty_text(tx.qty)),
            util::opt(qty_text(tx.before)),
            util::opt(qty_text(tx.after)),
            util::opt(qty_text(tx.unit_cost)),
            util::opt(qty_text(tx.amount)),
            stock.get("recpt_date").and_then(Value::as_str).map(str::to_string),
            util::opt(tenant),
            util::opt(user_id),
            stock.get("tracking_version").and_then(Value::as_i64).map(|v| if v >= 2 { "2".to_string() } else { "1".to_string() }),
        ],
    )
    .await?;
    Ok(tx_id)
}

/// 解析调拨/杂项单据中的库位（按 ID 或编码），并核对仓库归属、启用与冻结状态。
async fn resolve_location(
    conn: &mut PgConnection,
    tenant: &str,
    warehouse_id: i64,
    location_id: Option<i64>,
    location_code: Option<&str>,
    locale: Locale,
    not_found_key: &str,
) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT l.location_id, l.location_code, l.location_name, l.warehouse_id, \
         l.enable_flag, l.frozen_flag, l.area_id, a.area_code, a.area_name, a.location_flag \
         FROM wm_storage_location l \
         LEFT JOIN wm_storage_area a ON a.area_id = l.area_id AND a.warehouse_id = l.warehouse_id \
           AND a.tenant_id = l.tenant_id AND a.del_flag = '0' \
         WHERE l.tenant_id = $1 AND l.del_flag = '0' AND ((\
           CAST($2 AS bigint) IS NOT NULL AND l.location_id = CAST($2 AS bigint)) OR (\
           CAST($2 AS bigint) IS NULL AND CAST($3 AS text) IS NOT NULL AND l.warehouse_id = CAST($4 AS bigint) \
             AND l.location_code = $3)) LIMIT 1) t",
        &[
            util::opt(tenant),
            location_id.map(|v| v.to_string()),
            location_code.map(str::to_string),
            util::opt(warehouse_id),
        ],
    )
    .await?
    .ok_or_else(|| util::bad(locale, not_found_key))?;
    if row.get("warehouse_id").and_then(Value::as_i64) != Some(warehouse_id) {
        return Err(util::bad(locale, not_found_key));
    }
    if row.get("enable_flag").and_then(Value::as_i64) != Some(1)
        || row.get("frozen_flag").and_then(Value::as_i64) == Some(1)
    {
        return Err(util::bad(locale, "wm.location_disabled"));
    }
    if let Some(code) = location_code {
        if row.get("location_code").and_then(Value::as_str) != Some(code) {
            return Err(util::bad(locale, "wm.location_disabled"));
        }
    }
    Ok(row)
}

fn today_compact() -> String {
    chrono::Utc::now().format("%Y%m%d").to_string()
}

fn price_cents_of_line(line: &Value, fallback_price: Option<i128>) -> Option<i64> {
    match line.get("unitPrice").or_else(|| line.get("unit_price")) {
        Some(Value::Null) | None => fallback_price.map(|micro| (micro / 10_000) as i64),
        Some(v) => util::parse_price_cents(v),
    }
}

fn fallback_price_micro(material: &Value) -> Option<i128> {
    for key in ["reference_price", "standard_cost"] {
        if let Some(text) = material.get(key).and_then(Value::as_str) {
            if let Some(micro) = util::parse_scaled(text.trim(), 6) {
                if micro > 0 {
                    return Some(micro);
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 一、杂项出库 WmMiscIssueController（7）
// ---------------------------------------------------------------------------

const MISC_ISSUE_COLS: &str = "i.issue_id, i.issue_code, i.issue_type, i.warehouse_id, i.warehouse_code, i.warehouse_name, \
    i.issue_date, i.status, i.remark, i.create_time, \
    (SELECT COUNT(*)::int FROM wm_misc_issue_line l WHERE l.issue_id = i.issue_id AND l.del_flag = '0') AS line_count";

const MISC_ISSUE_LINE_COLS: &str = "l.line_id, l.issue_id, l.material_id, l.material_code, l.material_name, l.material_spec, \
    l.base_uom_id, l.base_uom_name, l.batch_id, l.batch_code, l.location_id, l.location_code, l.location_name, \
    l.quantity, l.unit_price, l.amount, l.remark";

async fn misc_issue_detail(
    conn: &mut PgConnection,
    tenant: &str,
    issue_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    let mut row = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {MISC_ISSUE_COLS} FROM wm_misc_issue i \
             WHERE i.tenant_id = $1 AND i.del_flag = '0' AND i.issue_id = CAST($2 AS bigint)) t"
        ),
        &[util::opt(tenant), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.miscissue_not_found"))?;
    let lines = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {MISC_ISSUE_LINE_COLS} FROM wm_misc_issue_line l \
             WHERE l.tenant_id = $1 AND l.del_flag = '0' AND l.issue_id = CAST($2 AS bigint) ORDER BY l.line_id) t"
        ),
        &[util::opt(tenant), util::opt(issue_id)],
    )
    .await?;
    row["lines"] = json!(lines);
    Ok(row)
}

async fn misc_issue_list_rows(
    conn: &mut PgConnection,
    tenant: &str,
    q: &DocQuery,
    limit: i64,
    offset: i64,
) -> Result<(Vec<Value>, i64), ApiError> {
    let mut f = Filters::new("i", tenant);
    f.eq("i.issue_code", clean(&q.issue_code));
    f.eq("i.issue_type", clean(&q.issue_type));
    f.eq_num("i.warehouse_id", q.warehouse_id);
    f.eq("i.status", clean(&q.status));
    f.date("i.issue_date", clean(&q.issue_date), "=");
    if let Some(kw) = clean(&q.keyword) {
        let idx = f.bind(kw);
        f.raw(format!(
            "(i.issue_code ILIKE '%' || ${idx} || '%' OR COALESCE(i.issue_type, '') ILIKE '%' || ${idx} || '%' \
              OR COALESCE(i.warehouse_name, '') ILIKE '%' || ${idx} || '%' OR COALESCE(i.remark, '') ILIKE '%' || ${idx} || '%')"
        ));
    }
    let where_sql = f.where_sql();
    let mut binds = f.binds();
    let total = util::scalar(
        conn,
        &format!("SELECT COUNT(*)::text FROM wm_misc_issue i WHERE {where_sql}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    binds.push(Some(limit.to_string()));
    let lim_idx = binds.len();
    binds.push(Some(offset.to_string()));
    let off_idx = binds.len();
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {MISC_ISSUE_COLS} FROM wm_misc_issue i WHERE {where_sql} \
         ORDER BY i.create_time DESC NULLS LAST, i.issue_id DESC LIMIT CAST(${lim_idx} AS bigint) OFFSET CAST(${off_idx} AS bigint)) t"
    );
    let items = util::rows(conn, &sql, &binds).await?;
    Ok((items, total))
}

async fn save_misc_issue_lines(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    issue_id: i64,
    lines: &[Value],
    locale: Locale,
) -> Result<(), ApiError> {
    let mut next_line_id = util::next_id(conn, "wm_misc_issue_line", "line_id").await?;
    for line in lines {
        let material_id = int_of(line, "material_id")
            .filter(|v| *v > 0)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let material = material_info(conn, tenant, material_id, locale).await?;
        let qty = line
            .get("quantity")
            .and_then(util::parse_qty)
            .filter(|v| *v > 0)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let price_cents = price_cents_of_line(line, fallback_price_micro(&material))
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        if price_cents < 0 {
            return Err(util::bad(locale, "wm.line_invalid"));
        }
        let amount = util::line_amount_cents(qty, price_cents);
        util::exec(
            conn,
            "INSERT INTO wm_misc_issue_line \
             (line_id, issue_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, \
              batch_id, batch_code, location_id, location_code, location_name, quantity, unit_price, amount, remark, \
              tenant_id, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, \
              CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS numeric), CAST($15 AS numeric), \
              CAST($16 AS numeric), $17, $18, CAST($19 AS bigint), now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(issue_id),
                util::opt(material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                int_of(line, "batch_id").filter(|v| *v > 0).map(|v| v.to_string()),
                txt(line, "batch_code"),
                int_of(line, "location_id").filter(|v| *v > 0).map(|v| v.to_string()),
                txt(line, "location_code"),
                txt(line, "location_name"),
                util::opt(qty_text(qty)),
                util::opt(util::cents_str(price_cents)),
                util::opt(util::cents_str(amount)),
                txt(line, "remark"),
                util::opt(tenant),
                util::opt(user_id),
            ],
        )
        .await?;
        next_line_id += 1;
    }
    Ok(())
}

pub async fn misc_issue_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<DocQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) =
        misc_issue_list_rows(&mut conn, &auth.tenant_id, &q, size, (page - 1) * size).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn misc_issue_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<DocQuery>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let (rows, _) = misc_issue_list_rows(&mut conn, &auth.tenant_id, &q, 5000, 0).await?;
    let cols = [
        ("issue_code", "issue_code"),
        ("issue_type", "issue_type"),
        ("warehouse_name", "warehouse_name"),
        ("issue_date", "issue_date"),
        ("status", "status"),
        ("line_count", "line_count"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "miscissue", "miscissue.xlsx").await
}

pub async fn misc_issue_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(
        misc_issue_detail(&mut conn, &auth.tenant_id, issue_id, loc).await?,
    )))
}

pub async fn misc_issue_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let warehouse_id = int_of(&body, "warehouse_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.warehouse_required"))?;
    let issue_date = util::optional_date(loc, txt(&body, "issue_date").as_deref())?;
    let remark = txt(&body, "remark");
    let lines = body_lines(&body);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let issue_id = util::next_id(conn, "wm_misc_issue", "issue_id").await?;
    let issue_code = match txt(&body, "issue_code") {
        Some(code) => code,
        None => {
            let prefix = format!("MI{}", today_compact());
            util::next_doc_no(conn, "wm_misc_issue", "issue_code", &prefix).await?
        }
    };
    util::exec(
        conn,
        "INSERT INTO wm_misc_issue \
         (issue_id, issue_code, issue_type, warehouse_id, warehouse_code, warehouse_name, issue_date, status, remark, \
          tenant_id, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS timestamp), 'DRAFT', $8, \
          $9, CAST($10 AS bigint), now(), now(), '0')",
        &[
            util::opt(issue_id),
            util::opt(&issue_code),
            txt(&body, "issue_type").or_else(|| Some("OTHER".to_string())),
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            issue_date,
            remark,
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    save_misc_issue_lines(conn, &auth.tenant_id, auth.user_id, issue_id, &lines, loc).await?;
    let result = misc_issue_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn misc_issue_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let issue_id = int_of(&body, "issue_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.miscissue_not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, issue_type, warehouse_id, warehouse_code, \
         warehouse_name, issue_date, status, remark FROM wm_misc_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) \
         AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.miscissue_not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.miscissue_locked"));
    }
    let warehouse_id = int_of(&body, "warehouse_id")
        .or_else(|| head.get("warehouse_id").and_then(Value::as_i64))
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.warehouse_required"))?;
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let issue_date = match txt(&body, "issue_date") {
        Some(_) => util::optional_date(loc, txt(&body, "issue_date").as_deref())?,
        None => head
            .get("issue_date")
            .and_then(Value::as_str)
            .and_then(|text| util::parse_scaled(text, 0).map(|_| text.chars().take(10).collect::<String>())),
    };
    let issue_code = txt(&body, "issue_code")
        .or_else(|| head.get("issue_code").and_then(Value::as_str).map(str::to_string));
    let issue_type = txt(&body, "issue_type")
        .or_else(|| head.get("issue_type").and_then(Value::as_str).map(str::to_string));
    let remark = txt(&body, "remark")
        .or_else(|| head.get("remark").and_then(Value::as_str).map(str::to_string));
    let lines = body_lines(&body);
    util::exec(
        conn,
        "UPDATE wm_misc_issue SET issue_code = $3, issue_type = $4, warehouse_id = CAST($5 AS bigint), \
         warehouse_code = $6, warehouse_name = $7, issue_date = CAST($8 AS timestamp), status = 'DRAFT', remark = $9, \
         update_by = CAST($10 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' AND status = 'DRAFT'",
        &[
            util::opt(&auth.tenant_id),
            util::opt(issue_id),
            issue_code,
            issue_type,
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            issue_date,
            remark,
            util::opt(auth.user_id),
        ],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM wm_misc_issue_line WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    save_misc_issue_lines(conn, &auth.tenant_id, auth.user_id, issue_id, &lines, loc).await?;
    let result = misc_issue_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn misc_issue_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(raw_ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&raw_ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        let status = util::scalar(
            conn,
            "SELECT status::text FROM wm_misc_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        match status.as_deref() {
            None => return Err(util::not_found(loc, "wm.miscissue_not_found")),
            Some("DRAFT") => {}
            Some(_) => return Err(util::bad(loc, "wm.miscissue_locked")),
        }
    }
    for id in &ids {
        util::exec(
            conn,
            "UPDATE wm_misc_issue_line SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE wm_misc_issue SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": ids.len()}))))
}

pub async fn misc_issue_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(issue_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT issue_id, issue_code, warehouse_id, warehouse_code, warehouse_name, \
         issue_date, status, remark FROM wm_misc_issue WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) \
         AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.miscissue_not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "EXECUTED" {
        let result = misc_issue_detail(conn, &auth.tenant_id, issue_id, loc).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(result)));
    }
    if status != "DRAFT" {
        return Err(util::bad(loc, "wm.miscissue_locked"));
    }
    let warehouse_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let _warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let claimed = util::exec(
        conn,
        "UPDATE wm_misc_issue SET status = 'EXECUTING', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND status = 'DRAFT'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(auth.user_id)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(loc, "wm.miscissue_locked"));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_code, material_name, material_spec, \
         base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, \
         quantity::text AS quantity, remark FROM wm_misc_issue_line \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(issue_id)],
    )
    .await?;
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.lines_required"));
    }
    let issue_code = head.get("issue_code").and_then(Value::as_str).unwrap_or("").to_string();
    let record_date = head.get("issue_date").and_then(Value::as_str).map(|v| v.chars().take(10).collect::<String>());
    for line in &lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let qty = micro_of(line.get("quantity"));
        if qty <= 0 {
            return Err(util::bad(loc, "wm.line_invalid"));
        }
        let mut line_loc_id = line.get("location_id").and_then(Value::as_i64);
        let mut line_loc_code = line.get("location_code").and_then(Value::as_str).map(str::to_string);
        if line_loc_id.is_some() || line_loc_code.is_some() {
            let resolved = resolve_location(
                conn,
                &auth.tenant_id,
                warehouse_id,
                line_loc_id,
                line_loc_code.as_deref(),
                loc,
                "wm.receive_location_invalid",
            )
            .await?;
            line_loc_id = resolved.get("location_id").and_then(Value::as_i64);
            line_loc_code = resolved.get("location_code").and_then(Value::as_str).map(str::to_string);
            util::exec(
                conn,
                "UPDATE wm_misc_issue_line SET location_id = CAST($2 AS bigint), location_code = $3, location_name = $4 \
                 WHERE tenant_id = $1 AND line_id = CAST($5 AS bigint)",
                &[
                    util::opt(&auth.tenant_id),
                    line_loc_id.map(|v| v.to_string()),
                    line_loc_code.clone(),
                    resolved.get("location_name").and_then(Value::as_str).map(str::to_string),
                    util::opt(line_id),
                ],
            )
            .await?;
        }
        let mut batch_id = line.get("batch_id").and_then(Value::as_i64);
        let mut batch_code = line.get("batch_code").and_then(Value::as_str).map(str::to_string);
        if batch_id.is_some() || batch_code.is_some() {
            let batch = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code FROM wm_batch \
                 WHERE tenant_id = $1 AND del_flag = '0' AND material_id = CAST($2 AS bigint) \
                   AND ((CAST($3 AS bigint) IS NOT NULL AND batch_id = CAST($3 AS bigint)) \
                     OR (CAST($3 AS bigint) IS NULL AND batch_code = $4)) LIMIT 1) t",
                &[
                    util::opt(&auth.tenant_id),
                    util::opt(material_id),
                    batch_id.map(|v| v.to_string()),
                    batch_code.clone(),
                ],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.batch_invalid"))?;
            batch_id = batch.get("batch_id").and_then(Value::as_i64);
            batch_code = batch.get("batch_code").and_then(Value::as_str).map(str::to_string);
            util::exec(
                conn,
                "UPDATE wm_misc_issue_line SET batch_id = CAST($2 AS bigint), batch_code = $3 \
                 WHERE tenant_id = $1 AND line_id = CAST($4 AS bigint)",
                &[
                    util::opt(&auth.tenant_id),
                    batch_id.map(|v| v.to_string()),
                    batch_code.clone(),
                    util::opt(line_id),
                ],
            )
            .await?;
        }
        let stocks = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.tenant_id, s.stock_id, s.material_id, s.material_code, \
             s.material_name, s.material_spec, s.base_uom_id, s.base_uom_name, s.batch_id, s.batch_code, \
             s.warehouse_id, s.warehouse_code, s.warehouse_name, s.area_id, s.area_code, s.area_name, \
             s.location_id, s.location_code, s.location_name, COALESCE(s.stock_quantity, 0)::text AS stock_qty, \
             COALESCE(s.reserved_quantity, 0)::text AS reserved_qty, COALESCE(s.unit_cost, 0)::text AS unit_cost, \
             COALESCE(s.total_cost, 0)::text AS total_cost, COALESCE(s.version, 0) AS version, \
             COALESCE(s.tracking_version, 1) AS tracking_version, s.recpt_date::text AS recpt_date, \
             b.batch_id AS bound_batch_id, b.batch_code AS bound_batch_code, b.material_id AS bound_material_id, \
             b.tenant_id AS bound_tenant_id, b.del_flag AS bound_del_flag, b.status AS bound_status, \
             b.expiry_date::text AS bound_expiry_date, b.qc_status AS bound_qc_status, \
             (b.expiry_date IS NOT NULL AND b.expiry_date < (now() AT TIME ZONE 'Asia/Shanghai')::date) AS bound_expired \
             FROM wm_material_stock s LEFT JOIN wm_batch b ON b.batch_id = s.batch_id AND b.tenant_id = s.tenant_id \
             WHERE s.tenant_id = $1 AND s.del_flag = '0' AND s.material_id = CAST($2 AS bigint) \
               AND s.warehouse_id = CAST($3 AS bigint) AND COALESCE(s.frozen_flag, 0) = 0 \
               AND COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0) > 0 \
               AND s.sn_id IS NULL AND COALESCE(s.tracking_version, 1) < 2 \
               AND (s.expire_date IS NULL OR s.expire_date >= (now() AT TIME ZONE 'Asia/Shanghai')::date) \
               AND (CAST($4 AS bigint) IS NULL OR s.location_id = CAST($4 AS bigint)) \
               AND (CAST($5 AS bigint) IS NULL OR s.batch_id = CAST($5 AS bigint)) \
             ORDER BY s.expire_date ASC NULLS LAST, s.recpt_date ASC NULLS LAST, s.stock_id ASC FOR UPDATE OF s) t",
            &[
                util::opt(&auth.tenant_id),
                util::opt(material_id),
                util::opt(warehouse_id),
                line_loc_id.map(|v| v.to_string()),
                batch_id.map(|v| v.to_string()),
            ],
        )
        .await?;
        let mut remaining = qty;
        let mut line_amount_total = 0i128;
        for stock in &stocks {
            if remaining <= 0 {
                break;
            }
            if batch_eligibility(stock) != "ELIGIBLE" {
                continue;
            }
            let stock_qty = micro_of(stock.get("stock_qty"));
            let reserved = micro_of(stock.get("reserved_qty"));
            let available = (stock_qty - reserved).max(0);
            if available <= 0 {
                continue;
            }
            let take = available.min(remaining);
            let before_total = micro_of(stock.get("total_cost"));
            let amount_out = if stock_qty > 0 {
                (before_total * take + stock_qty / 2) / stock_qty
            } else {
                0
            };
            let after_qty = stock_qty - take;
            let after_total = (before_total - amount_out).max(0);
            let new_unit_cost = if after_qty > 0 {
                (after_total * 1_000_000 + after_qty / 2) / after_qty
            } else {
                0
            };
            let out_unit_cost = if take > 0 {
                (amount_out * 1_000_000 + take / 2) / take
            } else {
                0
            };
            let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
            let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
            let updated = util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), total_cost = CAST($3 AS numeric), \
                 unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() \
                 WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $5 AND del_flag = '0' AND COALESCE(frozen_flag, 0) = 0 \
                   AND COALESCE(version, 0) = CAST($6 AS integer) \
                   AND COALESCE(reserved_quantity, 0) >= 0 \
                   AND COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0) >= CAST($2 AS numeric)",
                &[
                    util::opt(stock_id),
                    util::opt(qty_text(after_qty)),
                    util::opt(qty_text(after_total)),
                    util::opt(qty_text(new_unit_cost)),
                    util::opt(&auth.tenant_id),
                    util::opt(version),
                ],
            )
            .await?;
            if updated != 1 {
                return Err(util::bad(loc, "wm.stock_insufficient"));
            }
            insert_journal_tx(
                conn,
                &auth.tenant_id,
                auth.user_id,
                stock,
                &JournalTx {
                    tx_type: "MISC_OUT",
                    flag: -1,
                    qty: take,
                    before: stock_qty,
                    after: after_qty,
                    unit_cost: out_unit_cost,
                    amount: amount_out,
                    doc_type: "WM_MISC_ISSUE",
                    doc_id: issue_id,
                    doc_code: &issue_code,
                    line_id,
                },
            )
            .await?;
            if let Some(bid) = stock.get("batch_id").and_then(Value::as_i64) {
                util::exec(
                    conn,
                    "UPDATE wm_batch SET issued_qty = COALESCE(issued_qty, 0) + CAST($2 AS numeric), update_time = now() \
                     WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
                    &[util::opt(bid), util::opt(qty_text(take)), util::opt(&auth.tenant_id)],
                )
                .await?;
            }
            line_amount_total += amount_out;
            remaining -= take;
        }
        if remaining > 0 {
            return Err(util::bad_msg(
                loc,
                "wm.stock_insufficient",
                &format!(
                    "{} {}",
                    line.get("material_code").and_then(Value::as_str).unwrap_or(""),
                    line.get("material_name").and_then(Value::as_str).unwrap_or("")
                ),
            ));
        }
        let avg_unit = if qty > 0 {
            (line_amount_total * 1_000_000 + qty / 2) / qty
        } else {
            0
        };
        util::exec(
            conn,
            "UPDATE wm_misc_issue_line SET unit_price = CAST($3 AS numeric), amount = CAST($4 AS numeric), update_time = now() \
             WHERE tenant_id = $1 AND line_id = CAST($2 AS bigint)",
            &[
                util::opt(&auth.tenant_id),
                util::opt(line_id),
                util::opt(qty_text(avg_unit)),
                util::opt(qty_text(line_amount_total)),
            ],
        )
        .await?;
    }
    let _ = record_date;
    util::exec(
        conn,
        "UPDATE wm_misc_issue SET status = 'EXECUTED', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND issue_id = CAST($2 AS bigint) AND status = 'EXECUTING'",
        &[util::opt(&auth.tenant_id), util::opt(issue_id), util::opt(auth.user_id)],
    )
    .await?;
    let result = misc_issue_detail(conn, &auth.tenant_id, issue_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

// ---------------------------------------------------------------------------
// 二、杂项入库 WmMiscRecptController（7）
// ---------------------------------------------------------------------------

const MISC_RECPT_COLS: &str = "i.recpt_id, i.recpt_code, i.recpt_type, i.warehouse_id, i.warehouse_code, i.warehouse_name, \
    i.area_id, i.area_code, i.area_name, i.recpt_date, i.status, i.remark, i.create_time, \
    (SELECT COUNT(*)::int FROM wm_misc_recpt_line l WHERE l.recpt_id = i.recpt_id AND l.del_flag = '0') AS line_count";

const MISC_RECPT_LINE_COLS: &str = "l.line_id, l.recpt_id, l.material_id, l.material_code, l.material_name, l.material_spec, \
    l.base_uom_id, l.base_uom_name, l.batch_id, l.batch_code, l.location_id, l.location_code, l.location_name, \
    l.quantity, l.unit_price, l.amount, l.remark";

async fn misc_recpt_detail(
    conn: &mut PgConnection,
    tenant: &str,
    recpt_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    let mut row = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {MISC_RECPT_COLS} FROM wm_misc_recpt i \
             WHERE i.tenant_id = $1 AND i.del_flag = '0' AND i.recpt_id = CAST($2 AS bigint)) t"
        ),
        &[util::opt(tenant), util::opt(recpt_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.miscrept_not_found"))?;
    let lines = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {MISC_RECPT_LINE_COLS} FROM wm_misc_recpt_line l \
             WHERE l.tenant_id = $1 AND l.del_flag = '0' AND l.recpt_id = CAST($2 AS bigint) ORDER BY l.line_id) t"
        ),
        &[util::opt(tenant), util::opt(recpt_id)],
    )
    .await?;
    row["lines"] = json!(lines);
    Ok(row)
}

async fn misc_recpt_list_rows(
    conn: &mut PgConnection,
    tenant: &str,
    q: &DocQuery,
    limit: i64,
    offset: i64,
) -> Result<(Vec<Value>, i64), ApiError> {
    let mut f = Filters::new("i", tenant);
    f.eq("i.recpt_code", clean(&q.recpt_code));
    f.eq("i.recpt_type", clean(&q.recpt_type));
    f.eq_num("i.warehouse_id", q.warehouse_id);
    f.eq("i.status", clean(&q.status));
    if let Some(kw) = clean(&q.keyword) {
        let idx = f.bind(kw);
        f.raw(format!(
            "(i.recpt_code ILIKE '%' || ${idx} || '%' OR COALESCE(i.recpt_type, '') ILIKE '%' || ${idx} || '%' \
              OR COALESCE(i.warehouse_name, '') ILIKE '%' || ${idx} || '%' OR COALESCE(i.remark, '') ILIKE '%' || ${idx} || '%')"
        ));
    }
    let where_sql = f.where_sql();
    let mut binds = f.binds();
    let total = util::scalar(
        conn,
        &format!("SELECT COUNT(*)::text FROM wm_misc_recpt i WHERE {where_sql}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    binds.push(Some(limit.to_string()));
    let lim_idx = binds.len();
    binds.push(Some(offset.to_string()));
    let off_idx = binds.len();
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {MISC_RECPT_COLS} FROM wm_misc_recpt i WHERE {where_sql} \
         ORDER BY i.create_time DESC NULLS LAST, i.recpt_id DESC LIMIT CAST(${lim_idx} AS bigint) OFFSET CAST(${off_idx} AS bigint)) t"
    );
    let items = util::rows(conn, &sql, &binds).await?;
    Ok((items, total))
}

async fn save_misc_recpt_lines(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    recpt_id: i64,
    lines: &[Value],
    locale: Locale,
) -> Result<(), ApiError> {
    let mut next_line_id = util::next_id(conn, "wm_misc_recpt_line", "line_id").await?;
    for line in lines {
        let material_id = int_of(line, "material_id")
            .filter(|v| *v > 0)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let material = material_info(conn, tenant, material_id, locale).await?;
        let qty = line
            .get("quantity")
            .and_then(util::parse_qty)
            .filter(|v| *v > 0)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let price_cents = price_cents_of_line(line, fallback_price_micro(&material))
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        if price_cents < 0 {
            return Err(util::bad(locale, "wm.line_invalid"));
        }
        let amount = util::line_amount_cents(qty, price_cents);
        util::exec(
            conn,
            "INSERT INTO wm_misc_recpt_line \
             (line_id, recpt_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, \
              batch_id, batch_code, location_id, location_code, location_name, quantity, unit_price, amount, remark, \
              tenant_id, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, \
              CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS numeric), CAST($15 AS numeric), \
              CAST($16 AS numeric), $17, $18, CAST($19 AS bigint), now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(recpt_id),
                util::opt(material_id),
                material.get("material_code").and_then(Value::as_str).map(str::to_string),
                material.get("material_name").and_then(Value::as_str).map(str::to_string),
                material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                material.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                int_of(line, "batch_id").filter(|v| *v > 0).map(|v| v.to_string()),
                txt(line, "batch_code"),
                int_of(line, "location_id").filter(|v| *v > 0).map(|v| v.to_string()),
                txt(line, "location_code"),
                txt(line, "location_name"),
                util::opt(qty_text(qty)),
                util::opt(util::cents_str(price_cents)),
                util::opt(util::cents_str(amount)),
                txt(line, "remark"),
                util::opt(tenant),
                util::opt(user_id),
            ],
        )
        .await?;
        next_line_id += 1;
    }
    Ok(())
}

pub async fn misc_recpt_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<DocQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) =
        misc_recpt_list_rows(&mut conn, &auth.tenant_id, &q, size, (page - 1) * size).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn misc_recpt_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<DocQuery>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let (rows, _) = misc_recpt_list_rows(&mut conn, &auth.tenant_id, &q, 5000, 0).await?;
    let cols = [
        ("recpt_code", "recpt_code"),
        ("recpt_type", "recpt_type"),
        ("warehouse_name", "warehouse_name"),
        ("recpt_date", "recpt_date"),
        ("status", "status"),
        ("line_count", "line_count"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "miscrept", "miscrept.xlsx").await
}

pub async fn misc_recpt_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(recpt_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(
        misc_recpt_detail(&mut conn, &auth.tenant_id, recpt_id, loc).await?,
    )))
}

pub async fn misc_recpt_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let warehouse_id = int_of(&body, "warehouse_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.warehouse_required"))?;
    let area_id = int_of(&body, "area_id").filter(|v| *v > 0);
    let recpt_date = util::optional_date(loc, txt(&body, "recpt_date").as_deref())?;
    let remark = txt(&body, "remark");
    let lines = body_lines(&body);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let (area_code, area_name) = match area_id {
        Some(aid) => {
            let area = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT area_id, area_code, area_name FROM wm_storage_area \
                 WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND area_id = CAST($3 AS bigint) AND del_flag = '0') t",
                &[util::opt(&auth.tenant_id), util::opt(warehouse_id), util::opt(aid)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.misc_area_mismatch"))?;
            (
                area.get("area_code").and_then(Value::as_str).map(str::to_string),
                area.get("area_name").and_then(Value::as_str).map(str::to_string),
            )
        }
        None => (None, None),
    };
    let recpt_id = util::next_id(conn, "wm_misc_recpt", "recpt_id").await?;
    let recpt_code = match txt(&body, "recpt_code") {
        Some(code) => code,
        None => {
            let prefix = format!("MR{}", today_compact());
            util::next_doc_no(conn, "wm_misc_recpt", "recpt_code", &prefix).await?
        }
    };
    util::exec(
        conn,
        "INSERT INTO wm_misc_recpt \
         (recpt_id, recpt_code, recpt_type, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, \
          recpt_date, status, remark, tenant_id, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, CAST($7 AS bigint), $8, $9, \
          CAST($10 AS timestamp), 'DRAFT', $11, $12, CAST($13 AS bigint), now(), now(), '0')",
        &[
            util::opt(recpt_id),
            util::opt(&recpt_code),
            txt(&body, "recpt_type").or_else(|| Some("OTHER".to_string())),
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            area_id.map(|v| v.to_string()),
            area_code,
            area_name,
            recpt_date,
            remark,
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    save_misc_recpt_lines(conn, &auth.tenant_id, auth.user_id, recpt_id, &lines, loc).await?;
    let result = misc_recpt_detail(conn, &auth.tenant_id, recpt_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn misc_recpt_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let recpt_id = int_of(&body, "recpt_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.miscrept_not_found"))?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT recpt_id, recpt_code, recpt_type, warehouse_id, area_id, \
         recpt_date, status, remark FROM wm_misc_recpt WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint) \
         AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(recpt_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.miscrept_not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.miscrept_locked"));
    }
    let warehouse_id = int_of(&body, "warehouse_id")
        .or_else(|| head.get("warehouse_id").and_then(Value::as_i64))
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.warehouse_required"))?;
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let area_id = int_of(&body, "area_id")
        .filter(|v| *v > 0)
        .or_else(|| head.get("area_id").and_then(Value::as_i64));
    let (area_code, area_name) = match area_id {
        Some(aid) => {
            let area = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT area_code, area_name FROM wm_storage_area \
                 WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND area_id = CAST($3 AS bigint) AND del_flag = '0') t",
                &[util::opt(&auth.tenant_id), util::opt(warehouse_id), util::opt(aid)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.misc_area_mismatch"))?;
            (
                area.get("area_code").and_then(Value::as_str).map(str::to_string),
                area.get("area_name").and_then(Value::as_str).map(str::to_string),
            )
        }
        None => (None, None),
    };
    let recpt_date = match txt(&body, "recpt_date") {
        Some(_) => util::optional_date(loc, txt(&body, "recpt_date").as_deref())?,
        None => head
            .get("recpt_date")
            .and_then(Value::as_str)
            .map(|text| text.chars().take(10).collect::<String>()),
    };
    let recpt_code = txt(&body, "recpt_code")
        .or_else(|| head.get("recpt_code").and_then(Value::as_str).map(str::to_string));
    let recpt_type = txt(&body, "recpt_type")
        .or_else(|| head.get("recpt_type").and_then(Value::as_str).map(str::to_string));
    let remark = txt(&body, "remark")
        .or_else(|| head.get("remark").and_then(Value::as_str).map(str::to_string));
    let lines = body_lines(&body);
    util::exec(
        conn,
        "UPDATE wm_misc_recpt SET recpt_code = $3, recpt_type = $4, warehouse_id = CAST($5 AS bigint), \
         warehouse_code = $6, warehouse_name = $7, area_id = CAST($8 AS bigint), area_code = $9, area_name = $10, \
         recpt_date = CAST($11 AS timestamp), status = 'DRAFT', remark = $12, update_by = CAST($13 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint) AND del_flag = '0' AND status = 'DRAFT'",
        &[
            util::opt(&auth.tenant_id),
            util::opt(recpt_id),
            recpt_code,
            recpt_type,
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            area_id.map(|v| v.to_string()),
            area_code,
            area_name,
            recpt_date,
            remark,
            util::opt(auth.user_id),
        ],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM wm_misc_recpt_line WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(recpt_id)],
    )
    .await?;
    save_misc_recpt_lines(conn, &auth.tenant_id, auth.user_id, recpt_id, &lines, loc).await?;
    let result = misc_recpt_detail(conn, &auth.tenant_id, recpt_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn misc_recpt_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(raw_ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&raw_ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        let status = util::scalar(
            conn,
            "SELECT status::text FROM wm_misc_recpt WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        match status.as_deref() {
            None => return Err(util::not_found(loc, "wm.miscrept_not_found")),
            Some("DRAFT") => {}
            Some(_) => return Err(util::bad(loc, "wm.miscrept_locked")),
        }
    }
    for id in &ids {
        util::exec(
            conn,
            "UPDATE wm_misc_recpt_line SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE wm_misc_recpt SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": ids.len()}))))
}

pub async fn misc_recpt_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(recpt_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT recpt_id, recpt_code, warehouse_id, area_id, area_code, area_name, \
         recpt_date, status, remark FROM wm_misc_recpt WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint) \
         AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(recpt_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.miscrept_not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "EXECUTED" {
        let result = misc_recpt_detail(conn, &auth.tenant_id, recpt_id, loc).await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(result)));
    }
    if status != "DRAFT" {
        return Err(util::bad(loc, "wm.miscrept_locked"));
    }
    let warehouse_id = head.get("warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    let head_area_id = head.get("area_id").and_then(Value::as_i64);
    let claimed = util::exec(
        conn,
        "UPDATE wm_misc_recpt SET status = 'EXECUTING', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint) AND status = 'DRAFT'",
        &[util::opt(&auth.tenant_id), util::opt(recpt_id), util::opt(auth.user_id)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(loc, "wm.miscrept_locked"));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_code, material_name, material_spec, \
         base_uom_id, base_uom_name, batch_id, batch_code, location_id, location_code, location_name, \
         quantity::text AS quantity, unit_price::text AS unit_price, remark FROM wm_misc_recpt_line \
         WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY line_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(recpt_id)],
    )
    .await?;
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.lines_required"));
    }
    let recpt_code = head.get("recpt_code").and_then(Value::as_str).unwrap_or("").to_string();
    for line in &lines {
        let line_id = line.get("line_id").and_then(Value::as_i64).unwrap_or(0);
        let material_id = line.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let qty = micro_of(line.get("quantity"));
        if qty <= 0 {
            return Err(util::bad(loc, "wm.line_invalid"));
        }
        let material = material_info(conn, &auth.tenant_id, material_id, loc).await?;
        // 目标库位与库区解析
        let mut loc_row: Option<Value> = None;
        let line_loc_id = line.get("location_id").and_then(Value::as_i64);
        let line_loc_code = line.get("location_code").and_then(Value::as_str).map(str::to_string);
        if line_loc_id.is_some() || line_loc_code.is_some() {
            let resolved = resolve_location(
                conn,
                &auth.tenant_id,
                warehouse_id,
                line_loc_id,
                line_loc_code.as_deref(),
                loc,
                "wm.receive_location_invalid",
            )
            .await?;
            loc_row = Some(resolved);
        }
        let effective_area_id = match &loc_row {
            Some(lr) => lr.get("area_id").and_then(Value::as_i64),
            None => head_area_id,
        };
        if let (Some(ha), Some(ea)) = (head_area_id, effective_area_id) {
            if ha != ea {
                return Err(util::bad(loc, "wm.misc_area_mismatch"));
            }
        }
        let mut area_id = effective_area_id;
        let mut area_code = head.get("area_code").and_then(Value::as_str).map(str::to_string);
        let mut area_name = head.get("area_name").and_then(Value::as_str).map(str::to_string);
        if let Some(lr) = &loc_row {
            area_id = lr.get("area_id").and_then(Value::as_i64);
            area_code = lr.get("area_code").and_then(Value::as_str).map(str::to_string);
            area_name = lr.get("area_name").and_then(Value::as_str).map(str::to_string);
        } else if let Some(aid) = head_area_id {
            let area = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT area_id, area_code, area_name, location_flag FROM wm_storage_area \
                 WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND area_id = CAST($3 AS bigint) AND del_flag = '0') t",
                &[util::opt(&auth.tenant_id), util::opt(warehouse_id), util::opt(aid)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.misc_area_mismatch"))?;
            if area.get("location_flag").and_then(Value::as_i64) == Some(1) {
                return Err(util::bad(loc, "wm.misc_location_required"));
            }
            area_id = area.get("area_id").and_then(Value::as_i64);
            area_code = area.get("area_code").and_then(Value::as_str).map(str::to_string);
            area_name = area.get("area_name").and_then(Value::as_str).map(str::to_string);
        }
        // 批次解析（批次管理物料必须指定真实批次）
        let mut batch_id = line.get("batch_id").and_then(Value::as_i64);
        let mut batch_code = line.get("batch_code").and_then(Value::as_str).map(str::to_string);
        if batch_id.is_some() || batch_code.is_some() {
            let batch = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code FROM wm_batch \
                 WHERE tenant_id = $1 AND del_flag = '0' AND material_id = CAST($2 AS bigint) \
                   AND ((CAST($3 AS bigint) IS NOT NULL AND batch_id = CAST($3 AS bigint)) \
                     OR (CAST($3 AS bigint) IS NULL AND batch_code = $4)) LIMIT 1) t",
                &[
                    util::opt(&auth.tenant_id),
                    util::opt(material_id),
                    batch_id.map(|v| v.to_string()),
                    batch_code.clone(),
                ],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.batch_invalid"))?;
            batch_id = batch.get("batch_id").and_then(Value::as_i64);
            batch_code = batch.get("batch_code").and_then(Value::as_str).map(str::to_string);
        }
        if material.get("is_batch_manage").and_then(Value::as_i64) == Some(1) && batch_id.is_none() {
            return Err(util::bad(loc, "wm.misc_batch_required"));
        }
        // 入账成本：优先行单价，其次物料参考价/标准成本
        let price_micro = match line.get("unit_price").and_then(Value::as_str).and_then(|s| util::parse_scaled(s, 6)) {
            Some(v) if v > 0 => v,
            _ => fallback_price_micro(&material).unwrap_or(0),
        };
        let cost_micro = (qty * price_micro + 500_000) / 1_000_000;
        let unit_cost = if qty > 0 { (cost_micro * 1_000_000 + qty / 2) / qty } else { 0 };
        let loc_id = loc_row.as_ref().and_then(|lr| lr.get("location_id").and_then(Value::as_i64));
        let loc_code = loc_row.as_ref().and_then(|lr| lr.get("location_code").and_then(Value::as_str).map(str::to_string));
        let loc_name = loc_row.as_ref().and_then(|lr| lr.get("location_name").and_then(Value::as_str).map(str::to_string));
        let existing = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_id, COALESCE(stock_quantity, 0)::text AS stock_qty, \
             COALESCE(reserved_quantity, 0)::text AS reserved_qty, COALESCE(unit_cost, 0)::text AS unit_cost, \
             COALESCE(total_cost, 0)::text AS total_cost, COALESCE(version, 0) AS version, \
             COALESCE(tracking_version, 1) AS tracking_version, batch_id, batch_code, location_id, location_code, \
             location_name, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, \
             warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name \
             FROM wm_material_stock WHERE tenant_id = $1 AND del_flag = '0' AND material_id = CAST($2 AS bigint) \
               AND warehouse_id = CAST($3 AS bigint) AND COALESCE(location_id, 0) = COALESCE(CAST($4 AS bigint), 0) \
               AND ((CAST($5 AS bigint) IS NULL AND batch_id IS NULL) OR batch_id = CAST($5 AS bigint)) \
               AND COALESCE(frozen_flag, 0) = 0 AND sn_id IS NULL AND COALESCE(tracking_version, 1) < 2 \
             ORDER BY stock_id LIMIT 1 FOR UPDATE) t",
            &[
                util::opt(&auth.tenant_id),
                util::opt(material_id),
                util::opt(warehouse_id),
                loc_id.map(|v| v.to_string()),
                batch_id.map(|v| v.to_string()),
            ],
        )
        .await?;
        let (before_qty, after_qty, stock_for_tx): (i128, i128, Value) = if let Some(stock) = existing {
            let stock_id = stock.get("stock_id").and_then(Value::as_i64).unwrap_or(0);
            let before = micro_of(stock.get("stock_qty"));
            let before_total = micro_of(stock.get("total_cost"));
            let after = before + qty;
            let after_total = before_total + cost_micro;
            let new_unit = if after > 0 {
                (after_total * 1_000_000 + after / 2) / after
            } else {
                0
            };
            let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
            let updated = util::exec(
                conn,
                "UPDATE wm_material_stock SET stock_quantity = CAST($2 AS numeric), total_cost = CAST($3 AS numeric), \
                 unit_cost = CAST($4 AS numeric), version = COALESCE(version, 0) + 1, update_time = now() \
                 WHERE stock_id = CAST($1 AS bigint) AND tenant_id = $5 AND del_flag = '0' \
                   AND COALESCE(version, 0) = CAST($6 AS integer)",
                &[
                    util::opt(stock_id),
                    util::opt(qty_text(after)),
                    util::opt(qty_text(after_total)),
                    util::opt(qty_text(new_unit)),
                    util::opt(&auth.tenant_id),
                    util::opt(version),
                ],
            )
            .await?;
            if updated != 1 {
                return Err(util::bad(loc, "wm.stock_conflict"));
            }
            (before, after, stock)
        } else {
            let mut stock = json!({
                "material_id": material_id,
                "material_code": material.get("material_code"),
                "material_name": material.get("material_name"),
                "material_spec": material.get("material_spec"),
                "base_uom_id": material.get("base_uom_id"),
                "base_uom_name": material.get("base_uom_name"),
                "batch_id": batch_id,
                "batch_code": batch_code,
                "warehouse_id": warehouse_id,
                "warehouse_code": warehouse.get("warehouse_code"),
                "warehouse_name": warehouse.get("warehouse_name"),
                "area_id": area_id,
                "area_code": area_code,
                "area_name": area_name,
                "location_id": loc_id,
                "location_code": loc_code,
                "location_name": loc_name,
                "recpt_date": null,
                "tracking_version": 1,
            });
            let new_id = util::next_id(conn, "wm_material_stock", "stock_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_material_stock \
                 (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, \
                  batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, \
                  location_id, location_code, location_name, stock_quantity, reserved_quantity, unit_cost, total_cost, \
                  frozen_flag, version, tracking_version, recpt_date, del_flag, create_by, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, $8, \
                  CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, \
                  CAST($17 AS bigint), $18, $19, CAST($20 AS numeric), 0, CAST($21 AS numeric), CAST($22 AS numeric), \
                  0, 0, 1, now(), '0', CAST($23 AS bigint), now(), now())",
                &[
                    util::opt(new_id),
                    util::opt(&auth.tenant_id),
                    util::opt(material_id),
                    material.get("material_code").and_then(Value::as_str).map(str::to_string),
                    material.get("material_name").and_then(Value::as_str).map(str::to_string),
                    material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    material.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                    material.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                    batch_id.map(|v| v.to_string()),
                    batch_code.clone(),
                    util::opt(warehouse_id),
                    warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
                    warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
                    area_id.map(|v| v.to_string()),
                    area_code.clone(),
                    area_name.clone(),
                    loc_id.map(|v| v.to_string()),
                    loc_code.clone(),
                    loc_name.clone(),
                    util::opt(qty_text(qty)),
                    util::opt(qty_text(unit_cost)),
                    util::opt(qty_text(cost_micro)),
                    util::opt(auth.user_id),
                ],
            )
            .await?;
            stock["stock_id"] = json!(new_id);
            (0, qty, stock)
        };
        insert_journal_tx(
            conn,
            &auth.tenant_id,
            auth.user_id,
            &stock_for_tx,
            &JournalTx {
                tx_type: "MISC_IN",
                flag: 1,
                qty,
                before: before_qty,
                after: after_qty,
                unit_cost,
                amount: cost_micro,
                doc_type: "WM_MISC_RECPT",
                doc_id: recpt_id,
                doc_code: &recpt_code,
                line_id,
            },
        )
        .await?;
        if let Some(bid) = batch_id {
            util::exec(
                conn,
                "UPDATE wm_batch SET received_qty = COALESCE(received_qty, 0) + CAST($2 AS numeric), update_time = now() \
                 WHERE batch_id = CAST($1 AS bigint) AND tenant_id = $3 AND del_flag = '0'",
                &[util::opt(bid), util::opt(qty_text(qty)), util::opt(&auth.tenant_id)],
            )
            .await?;
        }
        util::exec(
            conn,
            "UPDATE wm_misc_recpt_line SET location_id = CAST($2 AS bigint), location_code = $3, location_name = $4, \
             batch_id = CAST($5 AS bigint), batch_code = $6, unit_price = CAST($7 AS numeric), amount = CAST($8 AS numeric), \
             update_time = now() WHERE tenant_id = $1 AND line_id = CAST($9 AS bigint)",
            &[
                util::opt(&auth.tenant_id),
                loc_id.map(|v| v.to_string()),
                loc_code,
                loc_name,
                batch_id.map(|v| v.to_string()),
                batch_code,
                util::opt(qty_text(unit_cost)),
                util::opt(qty_text(cost_micro)),
                util::opt(line_id),
            ],
        )
        .await?;
    }
    util::exec(
        conn,
        "UPDATE wm_misc_recpt SET status = 'EXECUTED', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND recpt_id = CAST($2 AS bigint) AND status = 'EXECUTING'",
        &[util::opt(&auth.tenant_id), util::opt(recpt_id), util::opt(auth.user_id)],
    )
    .await?;
    let result = misc_recpt_detail(conn, &auth.tenant_id, recpt_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

// ---------------------------------------------------------------------------
// 三、库存调拨 WmTransferController（10）
// ---------------------------------------------------------------------------

const TRANSFER_COLS: &str = "t.transfer_id, t.transfer_no, t.from_warehouse_id, t.from_warehouse_code, t.from_warehouse_name, \
    t.from_area_id, t.from_area_code, t.from_area_name, t.to_warehouse_id, t.to_warehouse_code, t.to_warehouse_name, \
    t.to_area_id, t.to_area_code, t.to_area_name, t.transfer_type, t.total_quantity, t.status, t.operator_id, \
    t.operator_name, t.transfer_date, t.execute_date, t.select_flow_id, t.remark, t.create_time, \
    (SELECT COUNT(*)::int FROM wm_transfer_line l WHERE l.transfer_id = t.transfer_id AND l.del_flag = '0') AS line_count, \
    EXISTS (SELECT 1 FROM wm_transfer_line l WHERE l.transfer_id = t.transfer_id AND l.del_flag = '0' AND l.takeoff_qty IS NOT NULL) AS has_takeoff";

const TRANSFER_LINE_COLS: &str = "l.line_id, l.transfer_id, l.material_id, l.material_code, l.material_name, l.material_spec, \
    l.base_uom_id, l.base_uom_name, l.batch_id, l.batch_code, l.from_location_id, l.from_location_code, l.from_location_name, \
    l.to_location_id, l.to_location_code, l.to_location_name, l.quantity, l.takeoff_qty, l.remark";

fn apply_transfer_flags(row: &mut Value, locale: Locale) {
    let status = row.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    let has_takeoff = row.get("has_takeoff").and_then(Value::as_bool).unwrap_or(false);
    let has_lines = row.get("line_count").and_then(Value::as_i64).unwrap_or(0) > 0;
    let has_workflow = row.get("select_flow_id").map(|v| !v.is_null()).unwrap_or(false);
    let reason: Option<&str> = if status == "TAKEN_OFF" || (status == "APPROVED" && has_takeoff) {
        Some(hede_ERP_common::i18n::t(locale, "wm.transfer_pda_required"))
    } else if status != "APPROVED" {
        Some(hede_ERP_common::i18n::t(locale, "wm.transfer_desktop_locked"))
    } else if !has_lines {
        Some(hede_ERP_common::i18n::t(locale, "wm.transfer_no_lines"))
    } else {
        None
    };
    if let Some(obj) = row.as_object_mut() {
        obj.insert("has_workflow".into(), json!(has_workflow));
        obj.insert("has_takeoff".into(), json!(has_takeoff));
        obj.insert("desktop_executable".into(), json!(reason.is_none()));
        obj.insert("desktop_execution_block_reason".into(), json!(reason));
    }
}

async fn transfer_detail(
    conn: &mut PgConnection,
    tenant: &str,
    transfer_id: i64,
    locale: Locale,
) -> Result<Value, ApiError> {
    let mut row = util::one(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {TRANSFER_COLS} FROM wm_transfer t \
             WHERE t.tenant_id = $1 AND t.del_flag = '0' AND t.transfer_id = CAST($2 AS bigint)) t"
        ),
        &[util::opt(tenant), util::opt(transfer_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "wm.transfer_not_found"))?;
    let lines = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(t)::text FROM (SELECT {TRANSFER_LINE_COLS} FROM wm_transfer_line l \
             WHERE l.tenant_id = $1 AND l.del_flag = '0' AND l.transfer_id = CAST($2 AS bigint) ORDER BY l.line_id) t"
        ),
        &[util::opt(tenant), util::opt(transfer_id)],
    )
    .await?;
    row["lines"] = json!(lines);
    apply_transfer_flags(&mut row, locale);
    Ok(row)
}

async fn transfer_list_rows(
    conn: &mut PgConnection,
    tenant: &str,
    q: &DocQuery,
    limit: i64,
    offset: i64,
    locale: Locale,
) -> Result<(Vec<Value>, i64), ApiError> {
    let mut f = Filters::new("t", tenant);
    f.eq("t.transfer_no", clean(&q.transfer_no));
    f.eq_num("t.from_warehouse_id", q.from_warehouse_id);
    f.eq_num("t.to_warehouse_id", q.to_warehouse_id);
    f.eq("t.transfer_type", clean(&q.transfer_type));
    f.eq("t.status", clean(&q.status));
    if let Some(kw) = clean(&q.keyword) {
        let idx = f.bind(kw);
        f.raw(format!(
            "(t.transfer_no ILIKE '%' || ${idx} || '%' OR COALESCE(t.from_warehouse_name, '') ILIKE '%' || ${idx} || '%' \
              OR COALESCE(t.to_warehouse_name, '') ILIKE '%' || ${idx} || '%' \
              OR COALESCE(t.operator_name, '') ILIKE '%' || ${idx} || '%' OR COALESCE(t.remark, '') ILIKE '%' || ${idx} || '%')"
        ));
    }
    let where_sql = f.where_sql();
    let mut binds = f.binds();
    let total = util::scalar(
        conn,
        &format!("SELECT COUNT(*)::text FROM wm_transfer t WHERE {where_sql}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    binds.push(Some(limit.to_string()));
    let lim_idx = binds.len();
    binds.push(Some(offset.to_string()));
    let off_idx = binds.len();
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {TRANSFER_COLS} FROM wm_transfer t WHERE {where_sql} \
         ORDER BY t.create_time DESC NULLS LAST, t.transfer_id DESC LIMIT CAST(${lim_idx} AS bigint) OFFSET CAST(${off_idx} AS bigint)) t"
    );
    let mut items = util::rows(conn, &sql, &binds).await?;
    for item in &mut items {
        apply_transfer_flags(item, locale);
    }
    Ok((items, total))
}

/// 调拨单头/明细统一校验与解析：仓库启用、来源/目标库位归属与启用、行物料与数量、合计数量。
async fn normalize_transfer(
    conn: &mut PgConnection,
    tenant: &str,
    body: &Value,
    existing: Option<&Value>,
    lines: &[Value],
    locale: Locale,
) -> Result<(Value, Vec<Value>), ApiError> {
    if lines.is_empty() {
        return Err(util::bad(locale, "wm.transfer_lines_required"));
    }
    let from_wh_id = int_of(body, "from_warehouse_id")
        .filter(|v| *v > 0)
        .or_else(|| existing.and_then(|e| e.get("from_warehouse_id").and_then(Value::as_i64)))
        .ok_or_else(|| util::bad(locale, "wm.transfer_warehouse_invalid"))?;
    let to_wh_id = int_of(body, "to_warehouse_id")
        .filter(|v| *v > 0)
        .or_else(|| existing.and_then(|e| e.get("to_warehouse_id").and_then(Value::as_i64)))
        .ok_or_else(|| util::bad(locale, "wm.transfer_warehouse_invalid"))?;
    let from_wh = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, status::text AS status \
         FROM wm_warehouse WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(from_wh_id)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.transfer_warehouse_invalid"))?;
    let to_wh = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT warehouse_id, warehouse_code, warehouse_name, status::text AS status \
         FROM wm_warehouse WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) AND del_flag = '0') t",
        &[util::opt(tenant), util::opt(to_wh_id)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.transfer_warehouse_invalid"))?;
    if from_wh.get("status").and_then(Value::as_str) != Some("1")
        || to_wh.get("status").and_then(Value::as_str) != Some("1")
    {
        return Err(util::bad(locale, "wm.transfer_warehouse_invalid"));
    }
    let from_area_id = int_of(body, "from_area_id").filter(|v| *v > 0);
    let to_area_id = int_of(body, "to_area_id").filter(|v| *v > 0);
    let mut normalized_lines: Vec<Value> = Vec::with_capacity(lines.len());
    let mut total_qty: i128 = 0;
    let mut any_from_area: Option<i64> = None;
    let mut any_to_area: Option<i64> = None;
    for line in lines {
        let material_id = int_of(line, "material_id")
            .filter(|v| *v > 0)
            .ok_or_else(|| util::bad(locale, "wm.line_invalid"))?;
        let qty = line
            .get("quantity")
            .and_then(util::parse_qty)
            .filter(|v| *v > 0 && v % 100 == 0)
            .ok_or_else(|| util::bad(locale, "wm.transfer_line_invalid"))?;
        let material = material_info(conn, tenant, material_id, locale).await?;
        let from_loc = resolve_location(
            conn,
            tenant,
            from_wh_id,
            int_of(line, "from_location_id").filter(|v| *v > 0),
            txt(line, "from_location_code").as_deref(),
            locale,
            "wm.transfer_location_invalid",
        )
        .await?;
        let to_loc = resolve_location(
            conn,
            tenant,
            to_wh_id,
            int_of(line, "to_location_id").filter(|v| *v > 0),
            txt(line, "to_location_code").as_deref(),
            locale,
            "wm.transfer_location_invalid",
        )
        .await?;
        let from_loc_id = from_loc.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        let to_loc_id = to_loc.get("location_id").and_then(Value::as_i64).unwrap_or(0);
        if from_loc_id == to_loc_id {
            return Err(util::bad(locale, "wm.transfer_same_location"));
        }
        let from_area = from_loc.get("area_id").and_then(Value::as_i64);
        let to_area = to_loc.get("area_id").and_then(Value::as_i64);
        if from_area.is_none() || to_area.is_none() {
            return Err(util::bad(locale, "wm.transfer_location_invalid"));
        }
        if let Some(area) = from_area_id {
            if from_area != Some(area) {
                return Err(util::bad(locale, "wm.transfer_area_mismatch"));
            }
        }
        if let Some(area) = to_area_id {
            if to_area != Some(area) {
                return Err(util::bad(locale, "wm.transfer_area_mismatch"));
            }
        }
        if any_from_area.is_none() {
            any_from_area = from_area;
        }
        if any_to_area.is_none() {
            any_to_area = to_area;
        }
        total_qty += qty;
        normalized_lines.push(json!({
            "line_id": line.get("line_id"),
            "material_id": material_id,
            "material_code": material.get("material_code"),
            "material_name": material.get("material_name"),
            "material_spec": material.get("material_spec"),
            "base_uom_id": material.get("base_uom_id"),
            "base_uom_name": material.get("base_uom_name"),
            "batch_id": int_of(line, "batch_id").filter(|v| *v > 0),
            "batch_code": txt(line, "batch_code"),
            "from_location_id": from_loc_id,
            "from_location_code": from_loc.get("location_code"),
            "from_location_name": from_loc.get("location_name"),
            "to_location_id": to_loc_id,
            "to_location_code": to_loc.get("location_code"),
            "to_location_name": to_loc.get("location_name"),
            "quantity": qty_text(qty),
            "remark": txt(line, "remark"),
        }));
    }
    let from_area_row = match from_area_id.or(any_from_area) {
        Some(aid) => util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT area_id, area_code, area_name FROM wm_storage_area \
             WHERE tenant_id = $1 AND area_id = CAST($2 AS bigint) AND del_flag = '0' AND warehouse_id = CAST($3 AS bigint)) t",
            &[util::opt(tenant), util::opt(aid), util::opt(from_wh_id)],
        )
        .await?,
        None => None,
    };
    let to_area_row = match to_area_id.or(any_to_area) {
        Some(aid) => util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT area_id, area_code, area_name FROM wm_storage_area \
             WHERE tenant_id = $1 AND area_id = CAST($2 AS bigint) AND del_flag = '0' AND warehouse_id = CAST($3 AS bigint)) t",
            &[util::opt(tenant), util::opt(aid), util::opt(to_wh_id)],
        )
        .await?,
        None => None,
    };
    if to_area_row.is_none() {
        return Err(util::bad(locale, "wm.transfer_location_invalid"));
    }
    let transfer_no = txt(body, "transfer_no")
        .or_else(|| existing.and_then(|e| e.get("transfer_no").and_then(Value::as_str).map(str::to_string)));
    let transfer_type = txt(body, "transfer_type")
        .or_else(|| existing.and_then(|e| e.get("transfer_type").and_then(Value::as_str).map(str::to_string)));
    let operator_name = txt(body, "operator_name")
        .or_else(|| existing.and_then(|e| e.get("operator_name").and_then(Value::as_str).map(str::to_string)));
    let remark = txt(body, "remark")
        .or_else(|| existing.and_then(|e| e.get("remark").and_then(Value::as_str).map(str::to_string)));
    let transfer_date = match txt(body, "transfer_date") {
        Some(_) => util::optional_date(locale, txt(body, "transfer_date").as_deref())?,
        None => existing
            .and_then(|e| e.get("transfer_date").and_then(Value::as_str))
            .map(|text| text.chars().take(10).collect::<String>()),
    };
    let head = json!({
        "transfer_no": transfer_no,
        "from_warehouse_id": from_wh_id,
        "from_warehouse_code": from_wh.get("warehouse_code"),
        "from_warehouse_name": from_wh.get("warehouse_name"),
        "from_area_id": from_area_row.as_ref().and_then(|a| a.get("area_id").and_then(Value::as_i64)),
        "from_area_code": from_area_row.as_ref().and_then(|a| a.get("area_code").and_then(Value::as_str).map(str::to_string)),
        "from_area_name": from_area_row.as_ref().and_then(|a| a.get("area_name").and_then(Value::as_str).map(str::to_string)),
        "to_warehouse_id": to_wh_id,
        "to_warehouse_code": to_wh.get("warehouse_code"),
        "to_warehouse_name": to_wh.get("warehouse_name"),
        "to_area_id": to_area_row.as_ref().and_then(|a| a.get("area_id").and_then(Value::as_i64)),
        "to_area_code": to_area_row.as_ref().and_then(|a| a.get("area_code").and_then(Value::as_str).map(str::to_string)),
        "to_area_name": to_area_row.as_ref().and_then(|a| a.get("area_name").and_then(Value::as_str).map(str::to_string)),
        "transfer_type": transfer_type,
        "total_quantity": qty_text(total_qty),
        "operator_id": existing.and_then(|e| e.get("operator_id").and_then(Value::as_i64)),
        "operator_name": operator_name,
        "transfer_date": transfer_date,
        "remark": remark,
    });
    Ok((head, normalized_lines))
}

async fn insert_transfer_lines(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    transfer_id: i64,
    lines: &[Value],
) -> Result<(), sqlx::Error> {
    let mut next_line_id = util::next_id(conn, "wm_transfer_line", "line_id").await?;
    for line in lines {
        util::exec(
            conn,
            "INSERT INTO wm_transfer_line \
             (line_id, transfer_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, \
              batch_id, batch_code, from_location_id, from_location_code, from_location_name, \
              to_location_id, to_location_code, to_location_name, quantity, takeoff_qty, remark, \
              tenant_id, create_by, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), CAST($2 AS bigint), CAST($3 AS bigint), $4, $5, $6, $7, $8, \
              CAST($9 AS bigint), $10, CAST($11 AS bigint), $12, $13, CAST($14 AS bigint), $15, $16, \
              CAST($17 AS numeric), NULL, $18, $19, CAST($20 AS bigint), now(), now(), '0')",
            &[
                util::opt(next_line_id),
                util::opt(transfer_id),
                line.get("material_id").and_then(Value::as_i64).map(util::opt).unwrap_or(None),
                line.get("material_code").and_then(Value::as_str).map(str::to_string),
                line.get("material_name").and_then(Value::as_str).map(str::to_string),
                line.get("material_spec").and_then(Value::as_str).map(str::to_string),
                line.get("base_uom_id").and_then(Value::as_str).map(str::to_string),
                line.get("base_uom_name").and_then(Value::as_str).map(str::to_string),
                line.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                line.get("batch_code").and_then(Value::as_str).map(str::to_string),
                line.get("from_location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                line.get("from_location_code").and_then(Value::as_str).map(str::to_string),
                line.get("from_location_name").and_then(Value::as_str).map(str::to_string),
                line.get("to_location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                line.get("to_location_code").and_then(Value::as_str).map(str::to_string),
                line.get("to_location_name").and_then(Value::as_str).map(str::to_string),
                line.get("quantity").and_then(Value::as_str).map(str::to_string),
                line.get("remark").and_then(Value::as_str).map(str::to_string),
                util::opt(tenant),
                util::opt(user_id),
            ],
        )
        .await?;
        next_line_id += 1;
    }
    Ok(())
}

pub async fn transfer_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let (page, size) = q.paging();
    let mut conn = state.pool.acquire().await?;
    let (items, total) =
        transfer_list_rows(&mut conn, &auth.tenant_id, &q, size, (page - 1) * size, loc).await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn transfer_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
) -> Result<Response, ApiError> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let (rows, _) = transfer_list_rows(&mut conn, &auth.tenant_id, &q, 5000, 0, loc).await?;
    let cols = [
        ("transfer_no", "transfer_no"),
        ("from_warehouse_name", "from_warehouse_name"),
        ("to_warehouse_name", "to_warehouse_name"),
        ("transfer_type", "transfer_type"),
        ("total_quantity", "total_quantity"),
        ("status", "status"),
        ("transfer_date", "transfer_date"),
        ("execute_date", "execute_date"),
        ("operator_name", "operator_name"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "transfer", "transfer.xlsx").await
}

pub async fn transfer_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(transfer_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(
        transfer_detail(&mut conn, &auth.tenant_id, transfer_id, loc).await?,
    )))
}

pub async fn transfer_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let lines = body_lines(&body);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let (head, normalized) = normalize_transfer(conn, &auth.tenant_id, &body, None, &lines, loc).await?;
    let transfer_id = util::next_id(conn, "wm_transfer", "transfer_id").await?;
    let transfer_no = match head.get("transfer_no").and_then(Value::as_str) {
        Some(no) => no.to_string(),
        None => {
            let prefix = format!("TR{}", today_compact());
            util::next_doc_no(conn, "wm_transfer", "transfer_no", &prefix).await?
        }
    };
    util::exec(
        conn,
        "INSERT INTO wm_transfer \
         (transfer_id, transfer_no, from_warehouse_id, from_warehouse_code, from_warehouse_name, \
          from_area_id, from_area_code, from_area_name, to_warehouse_id, to_warehouse_code, to_warehouse_name, \
          to_area_id, to_area_code, to_area_name, transfer_type, total_quantity, status, operator_id, operator_name, \
          transfer_date, select_flow_id, remark, tenant_id, create_by, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, \
          CAST($6 AS bigint), $7, $8, CAST($9 AS bigint), $10, $11, \
          CAST($12 AS bigint), $13, $14, $15, CAST($16 AS numeric), 'DRAFT', CAST($17 AS bigint), $18, \
          CAST($19 AS date), CAST($20 AS bigint), $21, $22, CAST($23 AS bigint), now(), now(), '0')",
        &[
            util::opt(transfer_id),
            util::opt(&transfer_no),
            head.get("from_warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("from_warehouse_code").and_then(Value::as_str).map(str::to_string),
            head.get("from_warehouse_name").and_then(Value::as_str).map(str::to_string),
            head.get("from_area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("from_area_code").and_then(Value::as_str).map(str::to_string),
            head.get("from_area_name").and_then(Value::as_str).map(str::to_string),
            head.get("to_warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("to_warehouse_code").and_then(Value::as_str).map(str::to_string),
            head.get("to_warehouse_name").and_then(Value::as_str).map(str::to_string),
            head.get("to_area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("to_area_code").and_then(Value::as_str).map(str::to_string),
            head.get("to_area_name").and_then(Value::as_str).map(str::to_string),
            head.get("transfer_type").and_then(Value::as_str).map(str::to_string),
            head.get("total_quantity").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id),
            head.get("operator_name").and_then(Value::as_str).map(str::to_string),
            head.get("transfer_date").and_then(Value::as_str).map(str::to_string),
            int_of(&body, "select_flow_id").filter(|v| *v > 0).map(|v| v.to_string()),
            head.get("remark").and_then(Value::as_str).map(str::to_string),
            util::opt(&auth.tenant_id),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    insert_transfer_lines(conn, &auth.tenant_id, auth.user_id, transfer_id, &normalized).await?;
    let result = transfer_detail(conn, &auth.tenant_id, transfer_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn transfer_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let transfer_id = int_of(&body, "transfer_id")
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.transfer_not_found"))?;
    let lines = body_lines(&body);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let existing = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, from_warehouse_id, from_warehouse_code, \
         from_warehouse_name, from_area_id, from_area_code, from_area_name, to_warehouse_id, to_warehouse_code, \
         to_warehouse_name, to_area_id, to_area_code, to_area_name, transfer_type, total_quantity, status, operator_id, \
         operator_name, transfer_date, execute_date, select_flow_id, remark FROM wm_transfer \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.transfer_not_found"))?;
    if existing.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.transfer_locked"));
    }
    let (head, normalized) =
        normalize_transfer(conn, &auth.tenant_id, &body, Some(&existing), &lines, loc).await?;
    let transfer_no = match head.get("transfer_no").and_then(Value::as_str) {
        Some(no) => no.to_string(),
        None => {
            let prefix = format!("TR{}", today_compact());
            util::next_doc_no(conn, "wm_transfer", "transfer_no", &prefix).await?
        }
    };
    let updated = util::exec(
        conn,
        "UPDATE wm_transfer SET transfer_no = $3, from_warehouse_id = CAST($4 AS bigint), from_warehouse_code = $5, \
         from_warehouse_name = $6, from_area_id = CAST($7 AS bigint), from_area_code = $8, from_area_name = $9, \
         to_warehouse_id = CAST($10 AS bigint), to_warehouse_code = $11, to_warehouse_name = $12, \
         to_area_id = CAST($13 AS bigint), to_area_code = $14, to_area_name = $15, transfer_type = $16, \
         total_quantity = CAST($17 AS numeric), status = 'DRAFT', operator_name = $18, transfer_date = CAST($19 AS date), \
         select_flow_id = COALESCE(CAST($20 AS bigint), select_flow_id), remark = $21, update_by = CAST($22 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' AND status = 'DRAFT'",
        &[
            util::opt(&auth.tenant_id),
            util::opt(transfer_id),
            util::opt(&transfer_no),
            head.get("from_warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("from_warehouse_code").and_then(Value::as_str).map(str::to_string),
            head.get("from_warehouse_name").and_then(Value::as_str).map(str::to_string),
            head.get("from_area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("from_area_code").and_then(Value::as_str).map(str::to_string),
            head.get("from_area_name").and_then(Value::as_str).map(str::to_string),
            head.get("to_warehouse_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("to_warehouse_code").and_then(Value::as_str).map(str::to_string),
            head.get("to_warehouse_name").and_then(Value::as_str).map(str::to_string),
            head.get("to_area_id").and_then(Value::as_i64).map(|v| v.to_string()),
            head.get("to_area_code").and_then(Value::as_str).map(str::to_string),
            head.get("to_area_name").and_then(Value::as_str).map(str::to_string),
            head.get("transfer_type").and_then(Value::as_str).map(str::to_string),
            head.get("total_quantity").and_then(Value::as_str).map(str::to_string),
            head.get("operator_name").and_then(Value::as_str).map(str::to_string),
            head.get("transfer_date").and_then(Value::as_str).map(str::to_string),
            int_of(&body, "select_flow_id").filter(|v| *v > 0).map(|v| v.to_string()),
            head.get("remark").and_then(Value::as_str).map(str::to_string),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    if updated != 1 {
        return Err(util::bad(loc, "wm.transfer_locked"));
    }
    util::exec(
        conn,
        "DELETE FROM wm_transfer_line WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?;
    insert_transfer_lines(conn, &auth.tenant_id, auth.user_id, transfer_id, &normalized).await?;
    let result = transfer_detail(conn, &auth.tenant_id, transfer_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn transfer_remove(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(raw_ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let ids = parse_ids(&raw_ids, loc)?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    for id in &ids {
        let status = util::scalar(
            conn,
            "SELECT status::text FROM wm_transfer WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        match status.as_deref() {
            None => continue,
            Some("DRAFT") => {}
            Some(_) => return Err(util::bad(loc, "wm.transfer_locked")),
        }
    }
    for id in &ids {
        util::exec(
            conn,
            "UPDATE wm_transfer_line SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        util::exec(
            conn,
            "UPDATE wm_transfer SET del_flag = '1', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(id), util::opt(auth.user_id)],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": ids.len()}))))
}

pub async fn transfer_execute(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(transfer_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, status, from_warehouse_id, to_warehouse_id \
         FROM wm_transfer WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.transfer_not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    let transfer_no = head.get("transfer_no").and_then(Value::as_str).unwrap_or("").to_string();
    if status == "EXECUTED" {
        return Err(util::bad_msg(loc, "wm.transfer_executed", &transfer_no));
    }
    if status != "APPROVED" {
        return Err(util::bad(loc, "wm.transfer_execute_locked"));
    }
    let lines = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT line_id, material_id, material_name, batch_id, batch_code, \
         from_location_id, to_location_id, quantity::text AS quantity, takeoff_qty::text AS takeoff_qty \
         FROM wm_transfer_line WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' \
         ORDER BY line_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?;
    if lines.is_empty() {
        return Err(util::bad(loc, "wm.transfer_lines_required"));
    }
    if lines.iter().any(|l| l.get("takeoff_qty").map(|v| !v.is_null()).unwrap_or(false)) {
        return Err(util::bad(loc, "wm.transfer_pda_required"));
    }
    let from_wh = head.get("from_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    let to_wh = head.get("to_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    if to_wh <= 0 {
        return Err(util::bad(loc, "wm.transfer_warehouse_invalid"));
    }
    for line in &lines {
        let to_loc = line.get("to_location_id").and_then(Value::as_i64);
        let from_loc = line.get("from_location_id").and_then(Value::as_i64);
        if to_loc.is_none() {
            return Err(util::bad_msg(
                loc,
                "wm.transfer_no_target_location",
                line.get("material_name").and_then(Value::as_str).unwrap_or(""),
            ));
        }
        if from_wh == to_wh && from_loc == to_loc {
            return Err(util::bad_msg(
                loc,
                "wm.transfer_same_location",
                line.get("material_name").and_then(Value::as_str).unwrap_or(""),
            ));
        }
    }
    let claimed = util::exec(
        conn,
        "UPDATE wm_transfer SET status = 'EXECUTING', update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND status = 'APPROVED'",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id), util::opt(auth.user_id)],
    )
    .await?;
    if claimed != 1 {
        return Err(util::bad(loc, "wm.transfer_execute_locked"));
    }
    for line in &lines {
        let from_loc = line.get("from_location_id").and_then(Value::as_i64).unwrap_or(0);
        let to_loc = line.get("to_location_id").and_then(Value::as_i64).unwrap_or(0);
        let qty = micro_of(line.get("quantity"));
        if qty <= 0 {
            return Err(util::bad(loc, "wm.transfer_line_invalid"));
        }
        super::wm_pda::move_stock(
            conn,
            &auth.tenant_id,
            auth.user_id,
            "WM_TRANSFER",
            transfer_id,
            &transfer_no,
            line.get("line_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("material_id").and_then(Value::as_i64).unwrap_or(0),
            line.get("batch_id").and_then(Value::as_i64),
            line.get("batch_code").and_then(Value::as_str),
            qty,
            from_wh,
            from_loc,
            to_wh,
            to_loc,
            loc,
        )
        .await?;
    }
    util::exec(
        conn,
        "UPDATE wm_transfer SET status = 'EXECUTED', execute_date = CURRENT_DATE, update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND status = 'EXECUTING'",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id), util::opt(auth.user_id)],
    )
    .await?;
    let result = transfer_detail(conn, &auth.tenant_id, transfer_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn transfer_submit(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(transfer_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let body = if raw.is_empty() {
        json!({})
    } else {
        serde_json::from_slice::<Value>(&raw).unwrap_or_else(|_| json!({}))
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, status, select_flow_id FROM wm_transfer \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.transfer_not_found"))?;
    if head.get("status").and_then(Value::as_str) != Some("DRAFT") {
        return Err(util::bad(loc, "wm.transfer_submit_locked"));
    }
    let flow = int_of(&body, "select_flow_id")
        .or(q.select_flow_id)
        .or_else(|| head.get("select_flow_id").and_then(Value::as_i64));
    let Some(flow) = flow else {
        return Err(util::bad(loc, "wm.flow_required"));
    };
    util::exec(
        conn,
        "UPDATE wm_transfer SET status = 'APPROVED', select_flow_id = CAST($3 AS bigint), \
         update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND status = 'DRAFT'",
        &[
            util::opt(&auth.tenant_id),
            util::opt(transfer_id),
            util::opt(flow),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "transfer_id": transfer_id,
        "status": "APPROVED",
        "select_flow_id": flow,
    }))))
}

pub async fn transfer_proc(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(transfer_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let flow = util::scalar(
        &mut conn,
        "SELECT COALESCE(CAST(select_flow_id AS text), '') FROM wm_transfer \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.transfer_not_found"))?;
    Ok(Json(ApiEnvelope::ok(json!(flow))))
}

pub async fn transfer_cancel_takeoff(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<DocQuery>,
    Path(transfer_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let reason = txt(&body, "reason").filter(|v| !v.trim().is_empty());
    if reason.is_none() {
        return Err(util::bad(loc, "wm.reason_required"));
    }
    let rows = body.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    if rows.is_empty() {
        return Err(util::bad(loc, "wm.transfer_return_rows_required"));
    }
    for row in &rows {
        let reservation_tx = int_of(row, "reservation_tx_id").filter(|v| *v > 0);
        let stock_id = int_of(row, "stock_id").filter(|v| *v > 0);
        let location_code = txt(row, "location_code").filter(|v| !v.is_empty());
        let quantity = row.get("quantity").and_then(util::parse_qty).unwrap_or(0);
        if reservation_tx.is_none() || stock_id.is_none() || location_code.is_none() || quantity <= 0 {
            return Err(util::bad(loc, "wm.transfer_return_rows_required"));
        }
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT transfer_id, transfer_no, status, from_warehouse_id \
         FROM wm_transfer WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.transfer_not_found"))?;
    let status = head.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if status != "APPROVED" && status != "TAKEN_OFF" {
        return Err(util::bad(loc, "wm.transfer_cancel_locked"));
    }
    let line_count = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM wm_transfer_line WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if line_count == "0" {
        return Err(util::bad(loc, "wm.transfer_lines_required"));
    }
    let warehouse_id = head.get("from_warehouse_id").and_then(Value::as_i64).unwrap_or(0);
    for row in &rows {
        let stock_id = int_of(row, "stock_id").unwrap_or(0);
        let location_code = txt(row, "location_code").unwrap_or_default();
        let stock_ok = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT s.stock_id, l.location_id FROM wm_material_stock s \
             JOIN wm_storage_location l ON l.location_id = s.location_id AND l.tenant_id = s.tenant_id AND l.del_flag = '0' \
             WHERE s.tenant_id = $1 AND s.del_flag = '0' AND s.stock_id = CAST($2 AS bigint) \
               AND s.warehouse_id = CAST($3 AS bigint) AND l.location_code = $4 LIMIT 1) t",
            &[
                util::opt(&auth.tenant_id),
                util::opt(stock_id),
                util::opt(warehouse_id),
                util::opt(&location_code),
            ],
        )
        .await?;
        if stock_ok.is_none() {
            return Err(util::bad(loc, "wm.transfer_return_invalid"));
        }
    }
    util::exec(
        conn,
        "UPDATE wm_transfer_line SET takeoff_qty = NULL, update_by = CAST($3 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint) AND del_flag = '0' AND takeoff_qty IS NOT NULL",
        &[util::opt(&auth.tenant_id), util::opt(transfer_id), util::opt(auth.user_id)],
    )
    .await?;
    if status == "TAKEN_OFF" {
        util::exec(
            conn,
            "UPDATE wm_transfer SET status = 'APPROVED', update_by = CAST($3 AS bigint), update_time = now() \
             WHERE tenant_id = $1 AND transfer_id = CAST($2 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(transfer_id), util::opt(auth.user_id)],
        )
        .await?;
    }
    let result = transfer_detail(conn, &auth.tenant_id, transfer_id, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}
