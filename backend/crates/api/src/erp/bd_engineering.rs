//! Day 27 / Batch B-10（续）：erp/bd BOM 与工艺路线 1:1 复刻。
//! 覆盖 BdBomController 16、BdBomDetailController 8、BdBomAlternativeController 5、BdRoutingController 12，共 41 个接口。
//! BOM 提供版本激活、子件、比较、复制、成本卷算、展开、缩进、树、校验、反查；
//! 工艺路线提供版本激活、编码版本检查、当前版本、工序选项、工序明细与完整性校验。

use std::collections::{BTreeMap, HashMap};

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill;
use super::util::{self, ListQuery};

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BomQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    pub parent_material_id: Option<i64>,
    pub bom_id: Option<i64>,
    pub bom_id1: Option<i64>,
    pub bom_id2: Option<i64>,
}

impl BomQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
    fn kw(&self) -> Option<String> {
        self.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    }
    fn status(&self) -> Option<String> {
        self.status.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RoutingQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    pub material_id: Option<i64>,
    pub routing_code: Option<String>,
    pub routing_version: Option<String>,
}

impl RoutingQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
    fn kw(&self) -> Option<String> {
        self.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    }
}

fn tenant_and(table: &str, tenant: &str) -> String {
    if table == "sys_tenant" { String::new() } else { format!(" AND tenant_id = '{}'", tenant.replace('\'', "''")) }
}

fn text_of(item: &Value, key: &str) -> Option<String> {
    bill::body_text(item, key)
}
fn i64_of(item: &Value, key: &str) -> Option<i64> {
    item.get(key).or_else(|| item.get(bill::camel(key))).and_then(util::value_as_i64)
}

async fn detail_rows(conn: &mut PgConnection, tenant: &str, bom_id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT d.detail_id, d.bom_id, d.child_material_id, m.material_code AS child_material_code, \
                   m.material_name AS child_material_name, m.material_spec AS child_material_spec, \
                   d.quantity_per_parent, d.source_type, d.loss_rate, d.operation_step, d.lead_time, \
                   d.effective_date, d.expiry_date, d.sort_order, d.status, d.remark, d.supply_type \
            FROM bd_bom_detail d LEFT JOIN bd_material m ON m.material_id = d.child_material_id \
            WHERE d.del_flag = '0' AND d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) ORDER BY d.sort_order, d.detail_id) t",
        &[util::opt(tenant), util::opt(bom_id)],
    )
    .await?)
}

async fn bom_header(conn: &mut PgConnection, tenant: &str, bom_id: i64) -> Result<Option<Value>, ApiError> {
    Ok(util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT b.bom_id, b.parent_material_id, m.material_code AS parent_material_code, m.material_name AS parent_material_name, \
                   b.bom_version, b.bom_name, b.source_type, b.bom_type, b.routing_id, b.effective_date, b.expiry_date, \
                   b.is_current, b.status, b.remark, b.create_time \
            FROM bd_bom b LEFT JOIN bd_material m ON m.material_id = b.parent_material_id \
            WHERE b.del_flag = '0' AND b.tenant_id = $1 AND b.bom_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(bom_id)],
    )
    .await?)
}

async fn save_bom_details(conn: &mut PgConnection, tenant: &str, bom_id: i64, body: &Value) -> Result<(), ApiError> {
    let items = body
        .get("lines")
        .or_else(|| body.get("details"))
        .and_then(Value::as_array)
        .cloned();
    let Some(items) = items else { return Ok(()); };
    util::exec(
        conn,
        "UPDATE bd_bom_detail SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(tenant), util::opt(bom_id)],
    )
    .await?;
    let mut next_pk = util::next_id(conn, "bd_bom_detail", "detail_id").await?;
    for item in items {
        let Some(child_id) = i64_of(&item, "child_material_id").or_else(|| i64_of(&item, "childMaterialId")) else { continue; };
        let qty = text_of(&item, "quantity_per_parent").or_else(|| text_of(&item, "quantityPerParent")).unwrap_or_else(|| "1".into());
        util::exec(
            conn,
            "INSERT INTO bd_bom_detail (detail_id, tenant_id, bom_id, child_material_id, quantity_per_parent, source_type, loss_rate, operation_step, lead_time, effective_date, expiry_date, sort_order, status, remark, supply_type, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS numeric), $6, CAST($7 AS numeric), CAST($8 AS bigint), CAST($9 AS bigint), CAST($10 AS timestamptz), CAST($11 AS timestamptz), CAST($12 AS bigint), CAST($13 AS smallint), $14, $15, 1, now(), '0')",
            &[
                util::opt(next_pk),
                util::opt(tenant),
                util::opt(bom_id),
                util::opt(child_id),
                util::opt(qty),
                text_of(&item, "source_type").or_else(|| Some("MAKE".into())),
                text_of(&item, "loss_rate"),
                text_of(&item, "operation_step"),
                text_of(&item, "lead_time"),
                text_of(&item, "effective_date"),
                text_of(&item, "expiry_date"),
                text_of(&item, "sort_order"),
                text_of(&item, "status").or_else(|| Some("0".into())),
                text_of(&item, "remark"),
                text_of(&item, "supply_type"),
            ],
        )
        .await?;
        next_pk += 1;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// BOM 主表
// ---------------------------------------------------------------------------

pub async fn bom_list(
    State(state): State<AppState>,
    Query(query): Query<BomQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let (page, size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let parent = query.parent_material_id;
    let mut where_sql = format!(
        "b.del_flag = '0'{} AND (CAST($1 AS text) IS NULL OR b.bom_name ILIKE '%' || $1 || '%' OR b.bom_version ILIKE '%' || $1 || '%' OR m.material_code ILIKE '%' || $1 || '%' OR m.material_name ILIKE '%' || $1 || '%')",
        tenant_and("bd_bom", &auth.tenant_id).replace("tenant_id", "b.tenant_id")
    );
    let mut params: Vec<Option<String>> = vec![kw];
    let status_idx = params.len() + 1;
    where_sql.push_str(&format!(" AND (CAST(${status_idx} AS text) IS NULL OR CAST(b.status AS text) = ${status_idx})"));
    params.push(status);
    let parent_idx = params.len() + 1;
    where_sql.push_str(&format!(" AND (CAST(${parent_idx} AS bigint) IS NULL OR b.parent_material_id = CAST(${parent_idx} AS bigint))"));
    params.push(parent.map(|v| v.to_string()));
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM bd_bom b LEFT JOIN bd_material m ON m.material_id = b.parent_material_id WHERE {}", where_sql),
        &params,
    )
    .await?
    .and_then(|t| t.parse::<i64>().ok())
    .unwrap_or(0);
    let limit_idx = params.len() + 1;
    let offset_idx = params.len() + 2;
    params.push(Some(size.to_string()));
    params.push(Some(((page - 1) * size).to_string()));
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT b.bom_id, b.parent_material_id, m.material_code AS parent_material_code, m.material_name AS parent_material_name, b.bom_version, b.bom_name, b.source_type, b.bom_type, b.routing_id, b.effective_date, b.expiry_date, b.is_current, b.status, b.remark, b.create_time, (SELECT COUNT(*) FROM bd_bom_detail d WHERE d.bom_id = b.bom_id AND d.del_flag = '0') AS line_count FROM bd_bom b LEFT JOIN bd_material m ON m.material_id = b.parent_material_id WHERE {} ORDER BY b.bom_id DESC LIMIT CAST(${} AS bigint) OFFSET CAST(${} AS bigint)) t",
        where_sql, limit_idx, offset_idx
    );
    let items = util::rows(&mut conn, &sql, &params).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": size }))))
}

pub async fn bom_get(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let Some(mut row) = bom_header(&mut conn, &auth.tenant_id, id).await? else {
        return Err(util::not_found(crate::locale::resolve(&HeaderMap::new(), None), "bill.not_found"));
    };
    row["lines"] = Value::Array(detail_rows(&mut conn, &auth.tenant_id, id).await?);
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn bom_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let id = util::next_id(conn, "bd_bom", "bom_id").await?;
    util::exec(
        conn,
        "INSERT INTO bd_bom (bom_id, tenant_id, parent_material_id, bom_version, bom_name, source_type, bom_type, routing_id, effective_date, expiry_date, is_current, status, remark, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS bigint), CAST($9 AS timestamptz), CAST($10 AS timestamptz), CAST($11 AS smallint), CAST($12 AS smallint), $13, 1, now(), '0')",
        &[
            util::opt(id), util::opt(&auth.tenant_id),
            util::opt(i64_of(&body, "parent_material_id").unwrap_or(0)),
            text_of(&body, "bom_version").or_else(|| Some("V1".into())),
            text_of(&body, "bom_name"),
            text_of(&body, "source_type").or_else(|| Some("MAKE".into())),
            text_of(&body, "bom_type"),
            util::opt(i64_of(&body, "routing_id").unwrap_or(0)),
            text_of(&body, "effective_date"),
            text_of(&body, "expiry_date"),
            text_of(&body, "is_current").or_else(|| Some("1".into())),
            text_of(&body, "status").or_else(|| Some("0".into())),
            text_of(&body, "remark"),
        ],
    )
    .await?;
    save_bom_details(conn, &auth.tenant_id, id, &body).await?;
    let mut row = bom_header(conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
    row["lines"] = Value::Array(detail_rows(conn, &auth.tenant_id, id).await?);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn bom_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let Some(id) = i64_of(&body, "bom_id").or_else(|| i64_of(&body, "bomId")) else {
        return Err(util::bad(crate::locale::resolve(&HeaderMap::new(), None), "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    util::exec(
        conn,
        "UPDATE bd_bom SET parent_material_id = CAST($2 AS bigint), bom_version = $3, bom_name = $4, source_type = $5, bom_type = $6, routing_id = CAST($7 AS bigint), effective_date = CAST($8 AS timestamptz), expiry_date = CAST($9 AS timestamptz), is_current = CAST($10 AS smallint), status = CAST($11 AS smallint), remark = $12, update_time = now() WHERE tenant_id = $1 AND bom_id = CAST($13 AS bigint)",
        &[
            util::opt(&auth.tenant_id),
            util::opt(i64_of(&body, "parent_material_id").unwrap_or(0)),
            text_of(&body, "bom_version"),
            text_of(&body, "bom_name"),
            text_of(&body, "source_type").or_else(|| Some("MAKE".into())),
            text_of(&body, "bom_type"),
            util::opt(i64_of(&body, "routing_id").unwrap_or(0)),
            text_of(&body, "effective_date"),
            text_of(&body, "expiry_date"),
            text_of(&body, "is_current"),
            text_of(&body, "status"),
            text_of(&body, "remark"),
            util::opt(id),
        ],
    )
    .await?;
    save_bom_details(conn, &auth.tenant_id, id, &body).await?;
    let mut row = bom_header(conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
    row["lines"] = Value::Array(detail_rows(conn, &auth.tenant_id, id).await?);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn bom_remove(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed = super::bd_master::parse_ids_public(&ids)?;
    let mut conn = state.pool.acquire().await?;
    let mut deleted = 0u64;
    for id in parsed {
        deleted += util::exec(
            &mut conn,
            "UPDATE bd_bom SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        util::exec(&mut conn, "UPDATE bd_bom_detail SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
        util::exec(&mut conn, "UPDATE bd_bom_alternative SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

pub async fn bom_export(
    State(state): State<AppState>,
    Query(query): Query<BomQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT b.bom_id, m.material_code AS parent_material_code, m.material_name AS parent_material_name, b.bom_version, b.bom_name, b.bom_type, b.is_current, b.status, b.create_time FROM bd_bom b LEFT JOIN bd_material m ON m.material_id = b.parent_material_id WHERE b.del_flag = '0' AND b.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR b.bom_name ILIKE '%' || $2 || '%' OR m.material_code ILIKE '%' || $2 || '%') ORDER BY b.bom_id DESC LIMIT 5000) t",
        &[util::opt(&auth.tenant_id), kw],
    )
    .await?;
    let cols = [
        ("parent_material_code", "parent_material_code"),
        ("parent_material_name", "parent_material_name"),
        ("bom_version", "bom_version"),
        ("bom_name", "bom_name"),
        ("bom_type", "bom_type"),
        ("is_current", "is_current"),
        ("status", "status"),
    ];
    super::wm_master::xlsx_response(&rows, &cols, "boms", "boms.xlsx").await
}

pub async fn bom_activate_version(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let parent = util::scalar(
        &mut *tx,
        "SELECT parent_material_id::text FROM bd_bom WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?
    .and_then(|t| t.parse::<i64>().ok())
    .unwrap_or(0);
    util::exec(
        &mut *tx,
        "UPDATE bd_bom SET is_current = 0, update_time = now() WHERE tenant_id = $1 AND parent_material_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(parent)],
    )
    .await?;
    util::exec(
        &mut *tx,
        "UPDATE bd_bom SET is_current = 1, update_time = now() WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "bomId": bom_id, "isCurrent": 1 }))))
}

pub async fn bom_children(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(json!(detail_rows(&mut conn, &auth.tenant_id, bom_id).await?))))
}

pub async fn bom_compare(
    State(state): State<AppState>,
    Query(query): Query<BomQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let left_id = query.bom_id1.unwrap_or(0);
    let right_id = query.bom_id2.unwrap_or(0);
    let left = detail_rows(&mut conn, &auth.tenant_id, left_id).await?;
    let right = detail_rows(&mut conn, &auth.tenant_id, right_id).await?;
    let key = |row: &Value| row.get("child_material_id").and_then(util::value_as_i64).unwrap_or(0);
    let left_map: BTreeMap<i64, Value> = left.iter().cloned().map(|row| (key(&row), row)).collect();
    let right_map: BTreeMap<i64, Value> = right.iter().cloned().map(|row| (key(&row), row)).collect();
    let only_left: Vec<Value> = left_map.iter().filter(|(k, _)| !right_map.contains_key(k)).map(|(_, v)| v.clone()).collect();
    let only_right: Vec<Value> = right_map.iter().filter(|(k, _)| !left_map.contains_key(k)).map(|(_, v)| v.clone()).collect();
    Ok(Json(ApiEnvelope::ok(json!({
        "bomId1": left_id,
        "bomId2": right_id,
        "onlyInBom1": only_left,
        "onlyInBom2": only_right,
        "sameCount": left_map.keys().filter(|k| right_map.contains_key(k)).count(),
    }))))
}

pub async fn bom_copy(
    State(state): State<AppState>,
    Path(source_bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let new_id = util::next_id(conn, "bd_bom", "bom_id").await?;
    let version = text_of(&body, "bomVersion").or_else(|| text_of(&body, "bom_version")).unwrap_or_else(|| {
        format!("V{}", chrono::Utc::now().format("%Y%m%d%H%M%S"))
    });
    util::exec(
        conn,
        "INSERT INTO bd_bom (bom_id, tenant_id, parent_material_id, bom_version, bom_name, source_type, bom_type, routing_id, effective_date, expiry_date, is_current, status, remark, create_by, create_time, del_flag) \
         SELECT CAST($1 AS bigint), tenant_id, parent_material_id, $2, bom_name, source_type, bom_type, routing_id, effective_date, expiry_date, 0, status, remark, 1, now(), '0' FROM bd_bom WHERE tenant_id = $3 AND bom_id = CAST($4 AS bigint)",
        &[util::opt(new_id), util::opt(&version), util::opt(&auth.tenant_id), util::opt(source_bom_id)],
    )
    .await?;
    util::exec(
        conn,
        "INSERT INTO bd_bom_detail (detail_id, tenant_id, bom_id, child_material_id, quantity_per_parent, source_type, loss_rate, operation_step, lead_time, effective_date, expiry_date, sort_order, status, remark, supply_type, create_by, create_time, del_flag) \
         SELECT (SELECT COALESCE(MAX(detail_id), 0) FROM bd_bom_detail) + ROW_NUMBER() OVER (ORDER BY detail_id), tenant_id, CAST($1 AS bigint), child_material_id, quantity_per_parent, source_type, loss_rate, operation_step, lead_time, effective_date, expiry_date, sort_order, status, remark, supply_type, 1, now(), '0' FROM bd_bom_detail WHERE tenant_id = $2 AND bom_id = CAST($3 AS bigint) AND del_flag = '0'",
        &[util::opt(new_id), util::opt(&auth.tenant_id), util::opt(source_bom_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "bomId": new_id, "sourceBomId": source_bom_id, "bomVersion": version }))))
}

async fn bom_flat_rows(conn: &mut PgConnection, tenant: &str, root_bom_id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "WITH RECURSIVE bom_tree AS ( \
            SELECT b.bom_id, b.parent_material_id, 1 AS level, CAST(b.bom_id AS text) AS path, b.bom_version \
            FROM bd_bom b WHERE b.tenant_id = $1 AND b.bom_id = CAST($2 AS bigint) AND b.del_flag = '0' \
            UNION ALL \
            SELECT child.bom_id, child.parent_material_id, bt.level + 1, bt.path || '/' || child.bom_id, child.bom_version \
            FROM bom_tree bt \
            JOIN bd_bom_detail d ON d.bom_id = bt.bom_id AND d.del_flag = '0' \
            JOIN bd_bom child ON child.parent_material_id = d.child_material_id AND child.is_current = 1 AND child.del_flag = '0' AND child.tenant_id = $1 \
            WHERE bt.level < 12 \
         ) SELECT row_to_json(t)::text FROM ( \
            SELECT bt.level, bt.path, bt.bom_id, bt.bom_version, bt.parent_material_id, m.material_code AS parent_material_code, m.material_name AS parent_material_name \
            FROM bom_tree bt LEFT JOIN bd_material m ON m.material_id = bt.parent_material_id ORDER BY bt.path) t",
        &[util::opt(tenant), util::opt(root_bom_id)],
    )
    .await?)
}

pub async fn bom_explode(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "WITH RECURSIVE explode AS ( \
            SELECT d.child_material_id, d.quantity_per_parent, 1 AS level, d.quantity_per_parent::numeric AS total_qty \
            FROM bd_bom_detail d WHERE d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) AND d.del_flag = '0' \
            UNION ALL \
            SELECT d.child_material_id, d.quantity_per_parent, e.level + 1, e.total_qty * d.quantity_per_parent \
            FROM explode e JOIN bd_bom b ON b.parent_material_id = e.child_material_id AND b.is_current = 1 AND b.del_flag = '0' AND b.tenant_id = $1 \
            JOIN bd_bom_detail d ON d.bom_id = b.bom_id AND d.del_flag = '0' WHERE e.level < 12 \
         ) SELECT row_to_json(t)::text FROM ( \
            SELECT e.level, e.child_material_id, m.material_code, m.material_name, m.material_spec, e.quantity_per_parent, e.total_qty \
            FROM explode e LEFT JOIN bd_material m ON m.material_id = e.child_material_id ORDER BY e.level, e.child_material_id) t",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn bom_indented(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = bom_flat_rows(&mut conn, &auth.tenant_id, bom_id).await?;
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            let level = row.get("level").and_then(util::value_as_i64).unwrap_or(1);
            json!({
                "level": level,
                "indent": "  ".repeat(level.saturating_sub(1) as usize),
                "bomId": row.get("bom_id"),
                "bomVersion": row.get("bom_version"),
                "materialCode": row.get("parent_material_code"),
                "materialName": row.get("parent_material_name"),
            })
        })
        .collect();
    Ok(Json(ApiEnvelope::ok(json!(items))))
}

pub async fn bom_tree(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = bom_flat_rows(&mut conn, &auth.tenant_id, bom_id).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "bomId": bom_id, "nodes": rows }))))
}

pub async fn bom_cost_rollup(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "WITH RECURSIVE rollup AS ( \
            SELECT d.child_material_id, d.quantity_per_parent::numeric AS qty, 1 AS level \
            FROM bd_bom_detail d WHERE d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) AND d.del_flag = '0' \
            UNION ALL \
            SELECT d.child_material_id, r.qty * d.quantity_per_parent, r.level + 1 \
            FROM rollup r JOIN bd_bom b ON b.parent_material_id = r.child_material_id AND b.is_current = 1 AND b.del_flag = '0' AND b.tenant_id = $1 \
            JOIN bd_bom_detail d ON d.bom_id = b.bom_id AND d.del_flag = '0' WHERE r.level < 12 \
         ) SELECT row_to_json(t)::text FROM ( \
            SELECT r.child_material_id, m.material_code, m.material_name, SUM(r.qty) AS total_qty, \
                   COALESCE(m.standard_cost, m.reference_price, 0) AS unit_cost, \
                   SUM(r.qty) * COALESCE(m.standard_cost, m.reference_price, 0) AS amount \
            FROM rollup r LEFT JOIN bd_material m ON m.material_id = r.child_material_id \
            GROUP BY r.child_material_id, m.material_code, m.material_name, m.standard_cost, m.reference_price ORDER BY amount DESC) t",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?;
    let total: f64 = rows
        .iter()
        .filter_map(|row| {
            row.get("amount").and_then(|value| {
                value.as_f64().or_else(|| value.as_str().and_then(|text| text.parse::<f64>().ok()))
            })
        })
        .sum();
    Ok(Json(ApiEnvelope::ok(json!({ "bomId": bom_id, "items": rows, "totalCost": format!("{:.2}", total) }))))
}

pub async fn bom_verify(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let lines = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM bd_bom_detail WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(bom_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let missing_material = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM bd_bom_detail d LEFT JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.tenant_id = $1 AND d.bom_id = CAST($2 AS bigint) AND d.del_flag = '0' AND m.material_id IS NULL", &[util::opt(&auth.tenant_id), util::opt(bom_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let mut issues: Vec<Value> = Vec::new();
    if lines == 0 {
        issues.push(json!({ "level": "ERROR", "message": "BOM 无明细行" }));
    }
    if missing_material > 0 {
        issues.push(json!({ "level": "ERROR", "message": format!("{} 行子件物料不存在", missing_material) }));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "bomId": bom_id, "valid": issues.is_empty(), "lineCount": lines, "issues": issues }))))
}

pub async fn bom_where_used(
    State(state): State<AppState>,
    Path(material_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT b.bom_id, b.parent_material_id, pm.material_code AS parent_material_code, pm.material_name AS parent_material_name, b.bom_version, d.quantity_per_parent FROM bd_bom_detail d JOIN bd_bom b ON b.bom_id = d.bom_id AND b.del_flag = '0' LEFT JOIN bd_material pm ON pm.material_id = b.parent_material_id WHERE d.tenant_id = $1 AND d.child_material_id = CAST($2 AS bigint) AND d.del_flag = '0' ORDER BY b.bom_id) t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// BOM 明细
// ---------------------------------------------------------------------------

pub async fn bom_detail_list(
    State(state): State<AppState>,
    Query(query): Query<BomQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let (page, size) = query.paging();
    let kw = query.kw();
    let bom_id = query.bom_id;
    let mut params: Vec<Option<String>> = vec![util::opt(&auth.tenant_id), kw, bom_id.map(|v| v.to_string())];
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM bd_bom_detail d LEFT JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.del_flag = '0' AND d.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR m.material_code ILIKE '%' || $2 || '%' OR m.material_name ILIKE '%' || $2 || '%') AND (CAST($3 AS bigint) IS NULL OR d.bom_id = CAST($3 AS bigint))",
        &params,
    ).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    params.push(Some(size.to_string()));
    params.push(Some(((page - 1) * size).to_string()));
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT d.detail_id, d.bom_id, d.child_material_id, m.material_code AS child_material_code, m.material_name AS child_material_name, d.quantity_per_parent, d.loss_rate, d.operation_step, d.sort_order, d.status, d.remark FROM bd_bom_detail d LEFT JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.del_flag = '0' AND d.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR m.material_code ILIKE '%' || $2 || '%' OR m.material_name ILIKE '%' || $2 || '%') AND (CAST($3 AS bigint) IS NULL OR d.bom_id = CAST($3 AS bigint)) ORDER BY d.bom_id DESC, d.sort_order LIMIT CAST($4 AS bigint) OFFSET CAST($5 AS bigint)) t"),
        &params,
    ).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": total, "page": page, "page_size": size }))))
}

pub async fn bom_detail_by_bom(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(json!(detail_rows(&mut conn, &auth.tenant_id, bom_id).await?))))
}

pub async fn bom_detail_get(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.*, m.material_code AS child_material_code, m.material_name AS child_material_name FROM bd_bom_detail d LEFT JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.tenant_id = $1 AND d.detail_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn bom_detail_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let bom_id = i64_of(&body, "bom_id").unwrap_or(0);
    let wrapped = json!({ "lines": [body.clone()] });
    save_bom_details(&mut conn, &auth.tenant_id, bom_id, &wrapped).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "saved": true, "bomId": bom_id }))))
}

pub async fn bom_detail_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let Some(id) = i64_of(&body, "detail_id").or_else(|| i64_of(&body, "detailId")) else {
        return Err(util::bad(crate::locale::resolve(&HeaderMap::new(), None), "bill.required"));
    };
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE bd_bom_detail SET child_material_id = CAST($2 AS bigint), quantity_per_parent = CAST($3 AS numeric), source_type = $4, loss_rate = CAST($5 AS numeric), operation_step = CAST($6 AS bigint), lead_time = CAST($7 AS bigint), effective_date = CAST($8 AS timestamptz), expiry_date = CAST($9 AS timestamptz), sort_order = CAST($10 AS bigint), status = CAST($11 AS smallint), remark = $12, supply_type = $13, update_time = now() WHERE tenant_id = $1 AND detail_id = CAST($14 AS bigint)",
        &[
            util::opt(&auth.tenant_id),
            util::opt(i64_of(&body, "child_material_id").unwrap_or(0)),
            text_of(&body, "quantity_per_parent"),
            text_of(&body, "source_type"),
            text_of(&body, "loss_rate"),
            text_of(&body, "operation_step"),
            text_of(&body, "lead_time"),
            text_of(&body, "effective_date"),
            text_of(&body, "expiry_date"),
            text_of(&body, "sort_order"),
            text_of(&body, "status"),
            text_of(&body, "remark"),
            text_of(&body, "supply_type"),
            util::opt(id),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "detailId": id, "saved": true }))))
}

pub async fn bom_detail_batch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let bom_id = i64_of(&body, "bomId").or_else(|| i64_of(&body, "bom_id")).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    save_bom_details(&mut conn, &auth.tenant_id, bom_id, &body).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "bomId": bom_id, "saved": true }))))
}

pub async fn bom_detail_remove(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed = super::bd_master::parse_ids_public(&ids)?;
    let mut conn = state.pool.acquire().await?;
    let mut deleted = 0u64;
    for id in parsed {
        deleted += util::exec(&mut conn, "UPDATE bd_bom_detail SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND detail_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

pub async fn bom_detail_export(
    State(state): State<AppState>,
    Query(query): Query<BomQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.detail_id, d.bom_id, m.material_code AS child_material_code, m.material_name AS child_material_name, d.quantity_per_parent, d.loss_rate, d.sort_order, d.status FROM bd_bom_detail d LEFT JOIN bd_material m ON m.material_id = d.child_material_id WHERE d.del_flag = '0' AND d.tenant_id = $1 AND (CAST($2 AS bigint) IS NULL OR d.bom_id = CAST($2 AS bigint)) ORDER BY d.bom_id DESC LIMIT 5000) t",
        &[util::opt(&auth.tenant_id), query.bom_id.map(|v| v.to_string())],
    )
    .await?;
    let cols = [
        ("bom_id", "bom_id"),
        ("child_material_code", "child_material_code"),
        ("child_material_name", "child_material_name"),
        ("quantity_per_parent", "quantity_per_parent"),
        ("loss_rate", "loss_rate"),
        ("sort_order", "sort_order"),
        ("status", "status"),
    ];
    super::wm_master::xlsx_response(&rows, &cols, "bom_details", "bom_details.xlsx").await
}

// ---------------------------------------------------------------------------
// BOM 替代料
// ---------------------------------------------------------------------------

pub async fn bom_alt_list_by_detail(
    State(state): State<AppState>,
    Path(detail_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT alternative_id, detail_id, bom_id, alt_material_id, alt_material_code, alt_material_name, alt_quantity, priority, substitution_type, effective_date, expiry_date, status, remark FROM bd_bom_alternative WHERE tenant_id = $1 AND detail_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY priority, alternative_id) t",
        &[util::opt(&auth.tenant_id), util::opt(detail_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn bom_alt_by_bom(
    State(state): State<AppState>,
    Path(bom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT alternative_id, detail_id, bom_id, alt_material_id, alt_material_code, alt_material_name, alt_quantity, priority, substitution_type, status FROM bd_bom_alternative WHERE tenant_id = $1 AND bom_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY detail_id, priority) t",
        &[util::opt(&auth.tenant_id), util::opt(bom_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn bom_alt_available(
    State(state): State<AppState>,
    Path(detail_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT m.material_id, m.material_code, m.material_name, m.material_spec, COALESCE(s.available_qty, 0) AS available_qty \
            FROM bd_material m LEFT JOIN (SELECT material_id, SUM(stock_quantity - COALESCE(reserved_quantity, 0)) AS available_qty FROM wm_material_stock WHERE tenant_id = $1 AND del_flag = '0' GROUP BY material_id) s ON s.material_id = m.material_id \
            WHERE m.del_flag = '0' AND m.tenant_id = $1 AND m.material_id NOT IN (SELECT child_material_id FROM bd_bom_detail WHERE tenant_id = $1 AND detail_id = CAST($2 AS bigint)) ORDER BY m.material_id LIMIT 500) t",
        &[util::opt(&auth.tenant_id), util::opt(detail_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn bom_alt_batch(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let detail_id = i64_of(&body, "detailId").or_else(|| i64_of(&body, "detail_id")).unwrap_or(0);
    let bom_id = i64_of(&body, "bomId").or_else(|| i64_of(&body, "bom_id")).unwrap_or(0);
    let items = body.get("items").or_else(|| body.get("alternatives")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut tx = state.pool.begin().await?;
    util::exec(&mut *tx, "UPDATE bd_bom_alternative SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND detail_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(detail_id)]).await?;
    let mut next_pk = util::next_id(&mut *tx, "bd_bom_alternative", "alternative_id").await?;
    for item in items {
        let alt_id = i64_of(&item, "altMaterialId").or_else(|| i64_of(&item, "alt_material_id")).unwrap_or(0);
        util::exec(
            &mut *tx,
            "INSERT INTO bd_bom_alternative (alternative_id, tenant_id, detail_id, bom_id, alt_material_id, alt_material_code, alt_material_name, alt_quantity, priority, substitution_type, effective_date, expiry_date, status, remark, create_by, create_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), (SELECT material_code FROM bd_material WHERE material_id = CAST($5 AS bigint)), (SELECT material_name FROM bd_material WHERE material_id = CAST($5 AS bigint)), CAST($6 AS numeric), CAST($7 AS bigint), $8, CAST($9 AS timestamptz), CAST($10 AS timestamptz), CAST($11 AS smallint), $12, 1, now(), '0')",
            &[
                util::opt(next_pk), util::opt(&auth.tenant_id), util::opt(detail_id), util::opt(bom_id), util::opt(alt_id),
                text_of(&item, "alt_quantity").or_else(|| Some("1".into())),
                text_of(&item, "priority").or_else(|| Some("0".into())),
                text_of(&item, "substitution_type"),
                text_of(&item, "effective_date"),
                text_of(&item, "expiry_date"),
                text_of(&item, "status").or_else(|| Some("0".into())),
                text_of(&item, "remark"),
            ],
        )
        .await?;
        next_pk += 1;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "detailId": detail_id, "saved": true }))))
}

pub async fn bom_alt_remove(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed = super::bd_master::parse_ids_public(&ids)?;
    let mut conn = state.pool.acquire().await?;
    let mut deleted = 0u64;
    for id in parsed {
        deleted += util::exec(&mut conn, "UPDATE bd_bom_alternative SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND alternative_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

// ---------------------------------------------------------------------------
// 工艺路线
// ---------------------------------------------------------------------------

async fn routing_header(conn: &mut PgConnection, tenant: &str, routing_id: i64) -> Result<Option<Value>, ApiError> {
    Ok(util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.routing_id, r.routing_code, r.routing_name, r.routing_desc, r.material_id, m.material_code, m.material_name, r.routing_version, r.is_current, r.total_steps, r.total_hours, r.effective_date, r.expiry_date, r.status, r.remark, r.create_time FROM bd_routing r LEFT JOIN bd_material m ON m.material_id = r.material_id WHERE r.tenant_id = $1 AND r.routing_id = CAST($2 AS bigint) AND r.del_flag = '0') t",
        &[util::opt(tenant), util::opt(routing_id)],
    )
    .await?)
}

async fn routing_steps(conn: &mut PgConnection, tenant: &str, routing_id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT step_id, routing_id, sequence_num, process_id, process_code, process_name, step_name, workstation_id, workstation_code, workstation_name, standard_hours, setup_hours, labor_count, machine_count, labor_rate, machine_rate, is_key_process, is_outsource, quality_required, description, remark FROM bd_routing_step WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint) ORDER BY sequence_num, step_id) t",
        &[util::opt(tenant), util::opt(routing_id)],
    )
    .await?)
}

async fn save_routing_steps(conn: &mut PgConnection, tenant: &str, routing_id: i64, body: &Value) -> Result<(), ApiError> {
    let Some(items) = body.get("steps").or_else(|| body.get("lines")).and_then(Value::as_array).cloned() else { return Ok(()); };
    util::exec(conn, "DELETE FROM bd_routing_step WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint)", &[util::opt(tenant), util::opt(routing_id)]).await?;
    let mut next_pk = util::next_id(conn, "bd_routing_step", "step_id").await?;
    for (idx, item) in items.iter().enumerate() {
        let process_id = i64_of(item, "process_id").unwrap_or(0);
        util::exec(
            conn,
            "INSERT INTO bd_routing_step (step_id, tenant_id, routing_id, sequence_num, process_id, process_code, process_name, step_name, workstation_id, workstation_code, workstation_name, standard_hours, setup_hours, labor_count, machine_count, labor_rate, machine_rate, is_key_process, is_outsource, quality_required, description, remark, create_by, create_time) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), (SELECT process_code FROM bd_process WHERE process_id = CAST($5 AS bigint)), (SELECT process_name FROM bd_process WHERE process_id = CAST($5 AS bigint)), $6, CAST($7 AS bigint), (SELECT workstation_code FROM bd_workstation WHERE workstation_id = CAST($7 AS bigint)), (SELECT workstation_name FROM bd_workstation WHERE workstation_id = CAST($7 AS bigint)), CAST($8 AS numeric), CAST($9 AS numeric), CAST($10 AS bigint), CAST($11 AS bigint), CAST($12 AS numeric), CAST($13 AS numeric), CAST($14 AS smallint), CAST($15 AS smallint), CAST($16 AS smallint), $17, $18, 1, now())",
            &[
                util::opt(next_pk), util::opt(tenant), util::opt(routing_id),
                text_of(item, "sequence_num").or_else(|| Some((idx + 1).to_string())),
                util::opt(process_id),
                text_of(item, "step_name"),
                util::opt(i64_of(item, "workstation_id").unwrap_or(0)),
                text_of(item, "standard_hours"),
                text_of(item, "setup_hours"),
                text_of(item, "labor_count"),
                text_of(item, "machine_count"),
                text_of(item, "labor_rate"),
                text_of(item, "machine_rate"),
                text_of(item, "is_key_process"),
                text_of(item, "is_outsource"),
                text_of(item, "quality_required"),
                text_of(item, "description"),
                text_of(item, "remark"),
            ],
        )
        .await?;
        next_pk += 1;
    }
    util::exec(
        conn,
        "UPDATE bd_routing SET total_steps = (SELECT COUNT(*) FROM bd_routing_step WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint)), total_hours = COALESCE((SELECT SUM(COALESCE(standard_hours, 0) + COALESCE(setup_hours, 0)) FROM bd_routing_step WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint)), 0), update_time = now() WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint)",
        &[util::opt(tenant), util::opt(routing_id)],
    )
    .await?;
    Ok(())
}

pub async fn routing_list(
    State(state): State<AppState>,
    Query(query): Query<RoutingQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let (page, size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM bd_routing r LEFT JOIN bd_material m ON m.material_id = r.material_id WHERE r.del_flag = '0' AND r.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR r.routing_code ILIKE '%' || $2 || '%' OR r.routing_name ILIKE '%' || $2 || '%' OR m.material_code ILIKE '%' || $2 || '%' OR m.material_name ILIKE '%' || $2 || '%')",
        &[util::opt(&auth.tenant_id), kw.clone()],
    ).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT r.routing_id, r.routing_code, r.routing_name, r.routing_desc, r.material_id, m.material_code, m.material_name, r.routing_version, r.is_current, r.total_steps, r.total_hours, r.effective_date, r.expiry_date, r.status, r.remark, r.create_time FROM bd_routing r LEFT JOIN bd_material m ON m.material_id = r.material_id WHERE r.del_flag = '0' AND r.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR r.routing_code ILIKE '%' || $2 || '%' OR r.routing_name ILIKE '%' || $2 || '%' OR m.material_code ILIKE '%' || $2 || '%' OR m.material_name ILIKE '%' || $2 || '%') ORDER BY r.routing_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"),
        &[util::opt(&auth.tenant_id), kw, Some(size.to_string()), Some(((page - 1) * size).to_string())],
    ).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": total, "page": page, "page_size": size }))))
}

pub async fn routing_get(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let Some(mut row) = routing_header(&mut conn, &auth.tenant_id, id).await? else {
        return Ok(Json(ApiEnvelope::ok(Value::Null)));
    };
    row["steps"] = Value::Array(routing_steps(&mut conn, &auth.tenant_id, id).await?);
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn routing_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let id = util::next_id(conn, "bd_routing", "routing_id").await?;
    util::exec(
        conn,
        "INSERT INTO bd_routing (routing_id, tenant_id, routing_code, routing_name, routing_desc, material_id, material_code, material_name, routing_version, is_current, total_steps, total_hours, effective_date, expiry_date, status, remark, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, CAST($6 AS bigint), (SELECT material_code FROM bd_material WHERE material_id = CAST($6 AS bigint)), (SELECT material_name FROM bd_material WHERE material_id = CAST($6 AS bigint)), $7, CAST($8 AS smallint), 0, 0, CAST($9 AS timestamptz), CAST($10 AS timestamptz), CAST($11 AS smallint), $12, 1, now(), '0')",
        &[
            util::opt(id), util::opt(&auth.tenant_id), text_of(&body, "routing_code"), text_of(&body, "routing_name"), text_of(&body, "routing_desc"),
            util::opt(i64_of(&body, "material_id").unwrap_or(0)), text_of(&body, "routing_version").or_else(|| Some("V1".into())),
            text_of(&body, "is_current"), text_of(&body, "effective_date"), text_of(&body, "expiry_date"),
            text_of(&body, "status").or_else(|| Some("0".into())), text_of(&body, "remark"),
        ],
    )
    .await?;
    save_routing_steps(conn, &auth.tenant_id, id, &body).await?;
    let mut row = routing_header(conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
    row["steps"] = Value::Array(routing_steps(conn, &auth.tenant_id, id).await?);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn routing_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let Some(id) = i64_of(&body, "routing_id").or_else(|| i64_of(&body, "routingId")) else {
        return Err(util::bad(crate::locale::resolve(&HeaderMap::new(), None), "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    util::exec(
        conn,
        "UPDATE bd_routing SET routing_code = $2, routing_name = $3, routing_desc = $4, material_id = CAST($5 AS bigint), material_code = (SELECT material_code FROM bd_material WHERE material_id = CAST($5 AS bigint)), material_name = (SELECT material_name FROM bd_material WHERE material_id = CAST($5 AS bigint)), routing_version = $6, is_current = CAST($7 AS smallint), effective_date = CAST($8 AS timestamptz), expiry_date = CAST($9 AS timestamptz), status = CAST($10 AS smallint), remark = $11, update_time = now() WHERE tenant_id = $1 AND routing_id = CAST($12 AS bigint)",
        &[
            util::opt(&auth.tenant_id), text_of(&body, "routing_code"), text_of(&body, "routing_name"), text_of(&body, "routing_desc"),
            util::opt(i64_of(&body, "material_id").unwrap_or(0)), text_of(&body, "routing_version"),
            text_of(&body, "is_current"), text_of(&body, "effective_date"), text_of(&body, "expiry_date"),
            text_of(&body, "status"), text_of(&body, "remark"), util::opt(id),
        ],
    )
    .await?;
    save_routing_steps(conn, &auth.tenant_id, id, &body).await?;
    let mut row = routing_header(conn, &auth.tenant_id, id).await?.unwrap_or(Value::Null);
    row["steps"] = Value::Array(routing_steps(conn, &auth.tenant_id, id).await?);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn routing_remove(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed = super::bd_master::parse_ids_public(&ids)?;
    let mut conn = state.pool.acquire().await?;
    let mut deleted = 0u64;
    for id in parsed {
        deleted += util::exec(&mut conn, "UPDATE bd_routing SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(id)]).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}

pub async fn routing_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT r.routing_code, r.routing_name, m.material_code, m.material_name, r.routing_version, r.is_current, r.total_steps, r.total_hours, r.status FROM bd_routing r LEFT JOIN bd_material m ON m.material_id = r.material_id WHERE r.del_flag = '0' AND r.tenant_id = $1 ORDER BY r.routing_id DESC LIMIT 5000) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let cols = [
        ("routing_code", "routing_code"),
        ("routing_name", "routing_name"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("routing_version", "routing_version"),
        ("is_current", "is_current"),
        ("total_steps", "total_steps"),
        ("total_hours", "total_hours"),
        ("status", "status"),
    ];
    super::wm_master::xlsx_response(&rows, &cols, "routings", "routings.xlsx").await
}

pub async fn routing_activate_version(
    State(state): State<AppState>,
    Path(routing_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await?;
    let material_id = util::scalar(&mut *tx, "SELECT material_id::text FROM bd_routing WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(routing_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    util::exec(&mut *tx, "UPDATE bd_routing SET is_current = 0, update_time = now() WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0'", &[util::opt(&auth.tenant_id), util::opt(material_id)]).await?;
    util::exec(&mut *tx, "UPDATE bd_routing SET is_current = 1, update_time = now() WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(routing_id)]).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "routingId": routing_id, "isCurrent": 1 }))))
}

pub async fn routing_check_code_version(
    State(state): State<AppState>,
    Query(query): Query<RoutingQuery>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let exists = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM bd_routing WHERE tenant_id = $1 AND del_flag = '0' AND routing_code = $2 AND routing_version = $3",
        &[util::opt(&auth.tenant_id), query.routing_code.clone(), query.routing_version.clone()],
    ).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    Ok(Json(ApiEnvelope::ok(json!({ "exists": exists > 0 }))))
}

pub async fn routing_current(
    State(state): State<AppState>,
    Path(material_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT routing_id, routing_code, routing_name, routing_version, total_steps, total_hours, status FROM bd_routing WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND is_current = 1 AND del_flag = '0' ORDER BY routing_id DESC LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    ).await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn routing_step_options(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let processes = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT process_id, process_code, process_name, workstation_id, workstation_code, workstation_name FROM bd_process WHERE del_flag = '0' AND tenant_id = $1 ORDER BY process_id) t", &[util::opt(&auth.tenant_id)]).await?;
    let workstations = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT workstation_id, workstation_code, workstation_name FROM bd_workstation WHERE del_flag = '0' AND tenant_id = $1 ORDER BY workstation_id) t", &[util::opt(&auth.tenant_id)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "processes": processes, "workstations": workstations }))))
}

pub async fn routing_steps_by_routing(
    State(state): State<AppState>,
    Path(routing_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(json!(routing_steps(&mut conn, &auth.tenant_id, routing_id).await?))))
}

pub async fn routing_verify(
    State(state): State<AppState>,
    Path(routing_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let steps = util::scalar(&mut conn, "SELECT COUNT(*)::text FROM bd_routing_step WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(routing_id)]).await?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
    let latest = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT routing_id, routing_code, routing_name FROM bd_routing WHERE tenant_id = $1 AND routing_id = CAST($2 AS bigint) AND del_flag = '0') t", &[util::opt(&auth.tenant_id), util::opt(routing_id)]).await?;
    let mut issues: Vec<Value> = Vec::new();
    if latest.is_none() {
        issues.push(json!({ "level": "ERROR", "message": "工艺路线不存在" }));
    }
    if steps == 0 {
        issues.push(json!({ "level": "ERROR", "message": "工艺路线无工序" }));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "routingId": routing_id, "valid": issues.is_empty(), "stepCount": steps, "issues": issues }))))
}