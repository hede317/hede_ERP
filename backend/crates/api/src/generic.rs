//! 元数据驱动的通用 CRUD 引擎：基于 information_schema 对全库数据表提供
//! 分页查询 / 详情 / 新增 / 修改 / 删除，以及表与字段的本地化元数据。
//!
//! 说明：这是“通用数据访问层”，不等于原版每个模块的业务规则（业务单据状态机、
//! 过账、库存预留等仍由专门模块实现）。对敏感/二进制列（bytea 等）不开放读写。

use std::collections::{HashMap, HashSet};

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::{ApiEnvelope, AppError, PageData};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::{PgPool, Row};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

const RESERVED_PARAMS: &[&str] = &[
    "page",
    "pageNum",
    "page_num",
    "pageSize",
    "page_size",
    "orderBy",
    "order_by",
    "orderDir",
    "order_dir",
    "keyword",
    "lang",
    "_t",
];

#[derive(Debug, Clone)]
pub struct ColumnMeta {
    pub name: String,
    pub udt: String,
    pub data_type: String,
    pub nullable: bool,
    pub has_default: bool,
    pub is_identity: bool,
    pub is_generated: bool,
}

impl ColumnMeta {
    pub fn cast_type(&self) -> Option<&'static str> {
        cast_type(&self.udt)
    }

    pub fn is_text(&self) -> bool {
        matches!(self.udt.as_str(), "varchar" | "text" | "bpchar")
    }

    pub fn is_integer(&self) -> bool {
        matches!(self.udt.as_str(), "int2" | "int4" | "int8")
    }

    pub fn writable(&self) -> bool {
        self.cast_type().is_some() && !self.is_identity && !self.is_generated
    }
}

#[derive(Debug, Clone)]
pub struct TableMeta {
    pub name: String,
    pub columns: Vec<ColumnMeta>,
    pub pk: Vec<String>,
    pub has_del_flag: bool,
}

impl TableMeta {
    pub fn column(&self, name: &str) -> Option<&ColumnMeta> {
        self.columns.iter().find(|column| column.name == name)
    }

    /// 可读取列（跳过 bytea 等无法转 JSON 文本的列）。
    pub fn readable_columns(&self) -> Vec<&ColumnMeta> {
        self.columns
            .iter()
            .filter(|column| column.cast_type().is_some())
            .collect()
    }

    pub fn single_pk(&self) -> Option<&ColumnMeta> {
        if self.pk.len() == 1 {
            self.column(&self.pk[0])
        } else {
            None
        }
    }
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn cast_type(udt: &str) -> Option<&'static str> {
    match udt {
        "varchar" => Some("varchar"),
        "text" => Some("text"),
        "bpchar" => Some("bpchar"),
        "int2" => Some("int2"),
        "int4" => Some("int4"),
        "int8" => Some("int8"),
        "numeric" => Some("numeric"),
        "float4" => Some("float4"),
        "float8" => Some("float8"),
        "bool" => Some("bool"),
        "date" => Some("date"),
        "time" => Some("time"),
        "timetz" => Some("timetz"),
        "timestamp" => Some("timestamp"),
        "timestamptz" => Some("timestamptz"),
        "json" => Some("json"),
        "jsonb" => Some("jsonb"),
        "uuid" => Some("uuid"),
        "interval" => Some("interval"),
        "inet" => Some("inet"),
        _ => None,
    }
}

pub async fn load_table_meta(pool: &PgPool, table: &str) -> Result<Option<TableMeta>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT column_name, udt_name, data_type, \
                (is_nullable = 'YES') AS nullable, \
                (column_default IS NOT NULL OR is_identity = 'YES') AS has_default, \
                (is_identity = 'YES') AS is_identity, \
                (is_generated = 'ALWAYS') AS is_generated \
         FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 \
         ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut columns = Vec::with_capacity(rows.len());
    for row in rows {
        columns.push(ColumnMeta {
            name: row.try_get("column_name")?,
            udt: row.try_get("udt_name")?,
            data_type: row.try_get("data_type")?,
            nullable: row.try_get("nullable")?,
            has_default: row.try_get("has_default")?,
            is_identity: row.try_get("is_identity")?,
            is_generated: row.try_get("is_generated")?,
        });
    }
    let pk_rows = sqlx::query(
        "SELECT a.attname \
         FROM pg_index i \
         JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey) \
         WHERE i.indrelid = CAST($1 AS regclass) AND i.indisprimary",
    )
    .bind(quote_ident(table))
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    let pk: Vec<String> = pk_rows
        .iter()
        .filter_map(|row| row.try_get::<String, _>("attname").ok())
        .collect();
    let has_del_flag = columns.iter().any(|column| column.name == "del_flag");
    Ok(Some(TableMeta {
        name: table.to_string(),
        columns,
        pk,
        has_del_flag,
    }))
}

/// 加载某命名空间下指定语言的词条映射。
pub async fn load_i18n_map(
    pool: &PgPool,
    namespace: &str,
    locale: Locale,
) -> HashMap<String, String> {
    let rows = sqlx::query(
        "SELECT entity_key, text FROM sys_i18n_entry WHERE namespace = $1 AND locale = $2",
    )
    .bind(namespace)
    .bind(locale.code())
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    rows.into_iter()
        .filter_map(|row| {
            let key: String = row.try_get("entity_key").ok()?;
            let text: String = row.try_get("text").ok()?;
            Some((key, text))
        })
        .collect()
}

fn module_prefix(table: &str) -> &str {
    table.split('_').next().unwrap_or("other")
}

/// JSON 值转成可绑定的文本参数；None 表示该列类型不支持通用写入。
fn value_to_bind(value: &Value, column: &ColumnMeta) -> Option<Option<String>> {
    if column.cast_type().is_none() {
        return None;
    }
    match value {
        Value::Null => Some(None),
        Value::String(text) => {
            if column.is_text() || !text.trim().is_empty() {
                Some(Some(text.clone()))
            } else {
                Some(None)
            }
        }
        Value::Number(number) => Some(Some(number.to_string())),
        Value::Bool(flag) => {
            if column.udt == "bool" {
                Some(Some(flag.to_string()))
            } else {
                Some(Some(if *flag { "1" } else { "0" }.to_string()))
            }
        }
        Value::Array(_) | Value::Object(_) => {
            if matches!(column.udt.as_str(), "json" | "jsonb") {
                Some(Some(value.to_string()))
            } else {
                Some(None)
            }
        }
    }
}

fn next_id_sql(table: &str, pk: &str) -> String {
    format!(
        "SELECT COALESCE(MAX({pk}), 0) + 1 FROM {table}",
        pk = quote_ident(pk),
        table = quote_ident(table)
    )
}

async fn fetch_row_by_pk(
    pool: &PgPool,
    meta: &TableMeta,
    pk_column: &ColumnMeta,
    id: &str,
) -> Result<Option<Value>, sqlx::Error> {
    let cast = pk_column.cast_type().unwrap_or("text");
    let cols = meta
        .readable_columns()
        .iter()
        .map(|column| quote_ident(&column.name))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {cols} FROM {table} WHERE {pk} = CAST($1 AS {cast}) LIMIT 1) t",
        table = quote_ident(&meta.name),
        pk = quote_ident(&pk_column.name),
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.and_then(|row| {
        row.try_get::<String, _>(0)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
    }))
}

pub(crate) fn tenant_scoped(meta: &TableMeta) -> bool {
    meta.name != "sys_tenant" && meta.column("tenant_id").is_some()
}

/// 读取当前用户角色在目标表上的字段级权限配置（HIDDEN / READONLY）；admin 不受限。
pub(crate) async fn load_field_perms(pool: &PgPool, auth: &AuthContext, table: &str) -> HashMap<String, String> {
    if auth.is_admin {
        return HashMap::new();
    }
    let rows = sqlx::query(
        "SELECT role_key, field_name, perm_type FROM sys_field_perm WHERE tenant_id = $1 AND table_name = $2",
    )
    .bind(&auth.tenant_id)
    .bind(table)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    let roles: HashSet<&str> = auth.role_keys.iter().map(String::as_str).collect();
    let mut map: HashMap<String, String> = HashMap::new();
    for row in rows {
        let role_key: String = row.try_get::<String, _>("role_key").unwrap_or_default();
        if !roles.contains(role_key.as_str()) {
            continue;
        }
        let field: String = row.try_get::<String, _>("field_name").unwrap_or_default();
        let perm_type: String = row.try_get::<String, _>("perm_type").unwrap_or_default().to_uppercase();
        let rank = |kind: &str| match kind {
            "HIDDEN" => 3,
            "MASK" => 2,
            "READONLY" => 1,
            _ => 0,
        };
        let replace = match map.get(&field) {
            None => true,
            Some(existing) => rank(&perm_type) > rank(existing),
        };
        if replace {
            map.insert(field, perm_type);
        }
    }
    map
}

pub(crate) fn strip_response_fields(row: &mut Value, perms: &HashMap<String, String>) {
    if let Value::Object(map) = row {
        for (field, perm_type) in perms {
            if perm_type == "HIDDEN" {
                map.remove(field);
            } else if perm_type == "MASK" {
                if let Some(value) = map.get(field) {
                    let masked = crate::rbac::mask_value(value);
                    map.insert(field.clone(), masked);
                }
            }
        }
    }
}

/// 写请求字段级权限：HIDDEN 与 READONLY 字段一律从提交体中剔除（由既有值保持不变）。
pub(crate) fn strip_write_fields(payload: &mut Value, perms: &HashMap<String, String>) {
    if let Value::Object(map) = payload {
        for field in perms.keys() {
            map.remove(field);
        }
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Deserialize)]
pub struct ListQuery {
    pub lang: Option<String>,
}

pub async fn meta_tables(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Vec<Value>> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let rows = sqlx::query(
        "SELECT c.relname, GREATEST(c.reltuples, 0)::bigint AS est_rows \
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p') AND c.relname NOT LIKE '\\_%' \
         ORDER BY c.relname",
    )
    .fetch_all(&state.pool)
    .await?;
    let table_labels = load_i18n_map(&state.pool, "table", locale).await;
    let module_labels = load_i18n_map(&state.pool, "module", locale).await;
    let other = module_labels
        .get("other")
        .cloned()
        .unwrap_or_else(|| "Other".to_string());
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let table: String = row.try_get("relname")?;
        let estimated_rows: i64 = row.try_get("est_rows")?;
        let prefix = module_prefix(&table).to_string();
        let module_label = module_labels.get(&prefix).cloned().unwrap_or_else(|| other.clone());
        let label = table_labels.get(&table).cloned().unwrap_or_else(|| table.clone());
        items.push(json!({
            "table": table,
            "module": prefix,
            "moduleLabel": module_label,
            "label": label,
            "estimatedRows": estimated_rows,
        }));
    }
    Ok(Json(ApiEnvelope::ok(items)))
}

pub async fn meta_table_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(table): Path<String>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(meta) = load_table_meta(&state.pool, &table).await? else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.table_not_found").to_string())));
    };
    let table_labels = load_i18n_map(&state.pool, "table", locale).await;
    let column_labels = load_i18n_map(&state.pool, "column", locale).await;
    let columns: Vec<Value> = meta
        .readable_columns()
        .iter()
        .map(|column| {
            let label = column_labels
                .get(&column.name)
                .cloned()
                .unwrap_or_else(|| column.name.clone());
            json!({
                "name": column.name,
                "label": label,
                "udt": column.udt,
                "dataType": column.data_type,
                "nullable": column.nullable,
                "hasDefault": column.has_default,
                "writable": column.writable(),
                "isPk": meta.pk.contains(&column.name),
                "isText": column.is_text(),
            })
        })
        .collect();
    Ok(Json(ApiEnvelope::ok(json!({
        "table": meta.name,
        "label": table_labels.get(&meta.name).cloned().unwrap_or_else(|| meta.name.clone()),
        "primaryKey": meta.pk,
        "hasDelFlag": meta.has_del_flag,
        "columns": columns,
    }))))
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(table): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<PageData<Value>> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let Some(meta) = load_table_meta(&state.pool, &table).await? else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.table_not_found").to_string())));
    };
    let perms = load_field_perms(&state.pool, &auth, &meta.name).await;
    let hidden: HashSet<String> = perms
        .iter()
        .filter(|(_, perm_type)| perm_type.as_str() == "HIDDEN")
        .map(|(field, _)| field.clone())
        .collect();
    let page = params
        .get("page")
        .or_else(|| params.get("pageNum"))
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(1)
        .max(1);
    let page_size = params
        .get("pageSize")
        .or_else(|| params.get("page_size"))
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(20)
        .clamp(1, 200);
    let keyword = params.get("keyword").map(|value| value.trim().to_string()).filter(|value| !value.is_empty());

    let readable: Vec<&ColumnMeta> = meta
        .readable_columns()
        .into_iter()
        .filter(|column| !hidden.contains(&column.name))
        .collect();
    let select_cols = readable
        .iter()
        .map(|column| quote_ident(&column.name))
        .collect::<Vec<_>>()
        .join(", ");

    let mut binds: Vec<Option<String>> = Vec::new();
    let mut conditions: Vec<String> = Vec::new();
    if meta.has_del_flag {
        conditions.push("\"del_flag\" = '0'".to_string());
    }
    if tenant_scoped(&meta) {
        binds.push(Some(auth.tenant_id.clone()));
        conditions.push(format!("CAST(\"tenant_id\" AS text) = ${}", binds.len()));
    }

    // 列等值过滤（除保留参数外，所有能匹配到列的查询参数都作为过滤条件）
    for (key, value) in &params {
        if RESERVED_PARAMS.contains(&key.as_str()) || value.trim().is_empty() {
            continue;
        }
        let Some(column) = meta.column(key) else {
            continue;
        };
        let Some(cast) = column.cast_type() else {
            continue;
        };
        bind_filter_value(&mut binds, &mut conditions, column, cast, value.trim());
    }

    if let Some(keyword) = &keyword {
        let text_cols: Vec<&ColumnMeta> = readable
            .iter()
            .filter(|column| column.is_text())
            .take(10)
            .copied()
            .collect();
        if !text_cols.is_empty() {
            let index = binds.len() + 1;
            binds.push(Some(format!("%{keyword}%")));
            let ors = text_cols
                .iter()
                .map(|column| format!("{} ILIKE ${index}", quote_ident(&column.name)))
                .collect::<Vec<_>>()
                .join(" OR ");
            conditions.push(format!("({ors})"));
        }
    }

    let colnames: Vec<String> = meta.columns.iter().map(|column| column.name.clone()).collect();
    let table_scope = crate::rbac::table_scope(&state.pool, &auth, &meta.name, &colnames).await;
    if let Some(scope_cond) = table_scope.bind_condition(&mut binds) {
        conditions.push(scope_cond);
    }
    let where_sql = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };

    // 排序
    let order_by = params
        .get("orderBy")
        .or_else(|| params.get("order_by"))
        .and_then(|name| meta.column(name))
        .filter(|column| column.cast_type().is_some())
        .map(|column| column.name.clone())
        .unwrap_or_else(|| meta.pk.first().cloned().unwrap_or_else(|| {
            readable
                .first()
                .map(|column| column.name.clone())
                .unwrap_or_else(|| "1".to_string())
        }));
    let order_dir = params
        .get("orderDir")
        .or_else(|| params.get("order_dir"))
        .map(|value| value.to_ascii_lowercase())
        .filter(|value| value == "asc")
        .unwrap_or_else(|| "desc".to_string());
    let order_sql = if meta.column(&order_by).is_some() {
        format!(" ORDER BY {} {}", quote_ident(&order_by), order_dir.to_ascii_uppercase())
    } else {
        String::new()
    };

    let count_sql = format!(
        "SELECT COUNT(*) FROM {}{where_sql}",
        quote_ident(&meta.name)
    );
    let mut count_query = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql));
    for bind in &binds {
        count_query = count_query.bind(bind.clone());
    }
    let total = count_query.fetch_one(&state.pool).await?;

    let limit_idx = binds.len() + 1;
    let offset_idx = binds.len() + 2;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {select_cols} FROM {table}{where_sql}{order_sql} LIMIT ${limit_idx} OFFSET ${offset_idx}) t",
        table = quote_ident(&meta.name)
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for bind in &binds {
        query = query.bind(bind.clone());
    }
    query = query.bind(page_size).bind((page - 1) * page_size);
    let rows = query.fetch_all(&state.pool).await?;
    let items = rows
        .into_iter()
        .filter_map(|row| row.try_get::<String, _>(0).ok())
        .filter_map(|text| serde_json::from_str::<Value>(&text).ok())
        .collect::<Vec<_>>();
    Ok(Json(ApiEnvelope::ok(PageData {
        items,
        total,
        page,
        page_size,
    })))
}

fn bind_filter_value(
    binds: &mut Vec<Option<String>>,
    conditions: &mut Vec<String>,
    column: &ColumnMeta,
    cast: &str,
    value: &str,
) {
    let index = binds.len() + 1;
    if column.is_text() {
        binds.push(Some(value.to_string()));
        conditions.push(format!("CAST({} AS text) ILIKE ${index}", quote_ident(&column.name)));
    } else {
        binds.push(Some(value.to_string()));
        conditions.push(format!(
            "{} = CAST(${index} AS {cast})",
            quote_ident(&column.name)
        ));
    }
}

pub async fn get_one(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path((table, id)): Path<(String, String)>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, None);
    let Some(meta) = load_table_meta(&state.pool, &table).await? else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.table_not_found").to_string())));
    };
    let Some(pk_column) = meta.single_pk() else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.no_primary_key").to_string())));
    };
    let perms = load_field_perms(&state.pool, &auth, &meta.name).await;
    match fetch_row_by_pk(&state.pool, &meta, pk_column, &id).await? {
        Some(mut row) => {
            if tenant_scoped(&meta) && row.get("tenant_id").and_then(Value::as_str) != Some(auth.tenant_id.as_str()) {
                return Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string())));
            }
            let colnames: Vec<String> = meta.columns.iter().map(|column| column.name.clone()).collect();
            let table_scope = crate::rbac::table_scope(&state.pool, &auth, &meta.name, &colnames).await;
            let owner = table_scope.owner_col.and_then(|c| crate::rbac::json_id(&row, c));
            let dept = table_scope.dept_col.and_then(|c| crate::rbac::json_id(&row, c));
            if !table_scope.allows(owner, dept) {
                return Err(ApiError::from(AppError::Forbidden(t(locale, "auth.forbidden").to_string())));
            }
            strip_response_fields(&mut row, &perms);
            Ok(Json(ApiEnvelope::ok(row)))
        }
        None => Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string()))),
    }
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(table): Path<String>,
    body: Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, None);
    let Some(meta) = load_table_meta(&state.pool, &table).await? else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.table_not_found").to_string())));
    };
    let perms = load_field_perms(&state.pool, &auth, &meta.name).await;
    let scoped = tenant_scoped(&meta);
    let payload = match body {
        Ok(Json(Value::Object(map))) => map,
        _ => {
            return Err(ApiError::from(AppError::BadRequest(
                t(locale, "gen.write_empty").to_string(),
            )));
        }
    };

    let mut supplied: HashMap<&str, &Value> = HashMap::new();
    for (key, value) in &payload {
        if perms.contains_key(key)
            || (scoped && key == "tenant_id")
            || (!auth.is_admin && (key == "create_by" || key == "create_dept"))
        {
            continue;
        }
        if let Some(column) = meta.column(key) {
            if column.writable() {
                supplied.insert(key.as_str(), value);
            }
        }
    }

    // 单列整型主键且未提供时自动取 max+1
    let single_pk = meta.single_pk();
    let mut auto_pk: Option<String> = None;
    if let Some(pk_column) = single_pk {
        if !supplied.contains_key(pk_column.name.as_str())
            && pk_column.is_integer()
            && !pk_column.has_default
        {
            let id: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(next_id_sql(&meta.name, &pk_column.name)))
                .fetch_one(&state.pool)
                .await?;
            auto_pk = Some(id.to_string());
        }
    }

    let mut cols: Vec<String> = Vec::new();
    let mut exprs: Vec<String> = Vec::new();
    let mut binds: Vec<Option<String>> = Vec::new();
    let mut pk_value: Option<String> = None;

    fn push_column(
        cols: &mut Vec<String>,
        exprs: &mut Vec<String>,
        binds: &mut Vec<Option<String>>,
        column: &ColumnMeta,
        value: Option<String>,
    ) {
        cols.push(quote_ident(&column.name));
        binds.push(value);
        exprs.push(format!(
            "CAST(${} AS {})",
            binds.len(),
            column.cast_type().unwrap_or("text")
        ));
    }

    for (key, value) in &supplied {
        let Some(column) = meta.column(key) else { continue };
        let Some(bind) = value_to_bind(value, column) else {
            continue;
        };
        if let Some(pk) = single_pk {
            if pk.name == column.name {
                pk_value = bind.clone();
            }
        }
        let is_text = column.is_text();
        if bind.is_none() && !is_text && !matches!(value, Value::Null) {
            continue;
        }
        push_column(&mut cols, &mut exprs, &mut binds, column, bind);
    }

    if let (Some(pk_column), Some(id)) = (single_pk, auto_pk.clone()) {
        if !supplied.contains_key(pk_column.name.as_str()) {
            pk_value = Some(id.clone());
            push_column(&mut cols, &mut exprs, &mut binds, pk_column, Some(id));
        }
    }

    if scoped {
        if let Some(column) = meta.column("tenant_id") {
            push_column(&mut cols, &mut exprs, &mut binds, column, Some(auth.tenant_id.clone()));
        }
    }

    // 自动写入 create_time / update_time
    for time_col in ["create_time", "update_time"] {
        if let Some(column) = meta.column(time_col) {
            if column.cast_type().is_some() && !supplied.contains_key(time_col) {
                cols.push(quote_ident(time_col));
                exprs.push("now()".to_string());
            }
        }
    }

    if let Some(column) = meta.column("create_by") {
        if column.writable() && !supplied.contains_key("create_by") && auth.user_id > 0 {
            push_column(&mut cols, &mut exprs, &mut binds, column, Some(auth.user_id.to_string()));
        }
    }
    if let Some(column) = meta.column("create_dept") {
        if column.writable() && !supplied.contains_key("create_dept") {
            if let Some(dept_id) = crate::rbac::user_dept_id(&state.pool, auth.user_id, &auth.tenant_id).await {
                push_column(&mut cols, &mut exprs, &mut binds, column, Some(dept_id.to_string()));
            }
        }
    }
    if cols.is_empty() {
        return Err(ApiError::from(AppError::BadRequest(
            t(locale, "gen.write_empty").to_string(),
        )));
    }

    let returning = single_pk
        .map(|pk| format!(" RETURNING {}::text", quote_ident(&pk.name)))
        .unwrap_or_default();
    let sql = format!(
        "INSERT INTO {table} ({cols}) VALUES ({vals}){returning}",
        table = quote_ident(&meta.name),
        cols = cols.join(", "),
        vals = exprs.join(", "),
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for bind in &binds {
        query = query.bind(bind.clone());
    }
    let row = query.fetch_one(&state.pool).await.map_err(|err| {
        ApiError::from(AppError::BadRequest(format!(
            "{}: {err}",
            t(locale, "gen.create_failed")
        )))
    })?;
    if pk_value.is_none() {
        pk_value = row.try_get::<String, _>(0).ok();
    }

    if let (Some(pk_column), Some(id)) = (single_pk, pk_value) {
        if let Some(mut created) = fetch_row_by_pk(&state.pool, &meta, pk_column, &id).await? {
            strip_response_fields(&mut created, &perms);
            return Ok(Json(ApiEnvelope::ok(created)));
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({"created": 1}))))
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path((table, id)): Path<(String, String)>,
    body: Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, None);
    let Some(meta) = load_table_meta(&state.pool, &table).await? else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.table_not_found").to_string())));
    };
    let perms = load_field_perms(&state.pool, &auth, &meta.name).await;
    let scoped = tenant_scoped(&meta);
    let Some(pk_column) = meta.single_pk() else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.no_primary_key").to_string())));
    };
    let payload = match body {
        Ok(Json(Value::Object(map))) => map,
        _ => {
            return Err(ApiError::from(AppError::BadRequest(
                t(locale, "gen.write_empty").to_string(),
            )));
        }
    };

    let mut sets: Vec<String> = Vec::new();
    let mut binds: Vec<Option<String>> = Vec::new();
    let mut provided: HashMap<&str, &Value> = HashMap::new();
    for (key, value) in &payload {
        if perms.contains_key(key) || (scoped && key == "tenant_id") {
            continue;
        }
        if let Some(column) = meta.column(key) {
            if column.writable() {
                provided.insert(key.as_str(), value);
            }
        }
    }
    for key in &meta.pk {
        if provided.contains_key(key.as_str()) {
            return Err(ApiError::from(AppError::BadRequest(
                t(locale, "gen.column_invalid").to_string(),
            )));
        }
    }
    let Some(existing) = fetch_row_by_pk(&state.pool, &meta, pk_column, &id).await? else {
        return Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string())));
    };
    if scoped && existing.get("tenant_id").and_then(Value::as_str) != Some(auth.tenant_id.as_str()) {
        return Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string())));
    }
    let colnames: Vec<String> = meta.columns.iter().map(|column| column.name.clone()).collect();
    let table_scope = crate::rbac::table_scope(&state.pool, &auth, &meta.name, &colnames).await;
    let owner = table_scope.owner_col.and_then(|c| crate::rbac::json_id(&existing, c));
    let dept = table_scope.dept_col.and_then(|c| crate::rbac::json_id(&existing, c));
    if !table_scope.allows(owner, dept) {
        return Err(ApiError::from(AppError::Forbidden(t(locale, "auth.forbidden").to_string())));
    }
    for (key, value) in &provided {
        if !auth.is_admin && (*key == "create_by" || *key == "create_dept") {
            continue;
        }
        let Some(column) = meta.column(key) else { continue };
        let Some(bind) = value_to_bind(value, column) else {
            continue;
        };
        if bind.is_none() && !column.is_text() && !column.nullable && !matches!(value, Value::Null) {
            continue;
        }
        binds.push(bind);
        sets.push(format!(
            "{} = CAST(${} AS {})",
            quote_ident(&column.name),
            binds.len(),
            column.cast_type().unwrap_or("text")
        ));
    }
    if sets.is_empty() {
        return Err(ApiError::from(AppError::BadRequest(
            t(locale, "gen.write_empty").to_string(),
        )));
    }
    if let Some(column) = meta.column("update_time") {
        if column.cast_type().is_some() && !provided.contains_key("update_time") {
            sets.push(format!("{} = now()", quote_ident("update_time")));
        }
    }
    let cast = pk_column.cast_type().unwrap_or("text");
    binds.push(Some(id.clone()));
    let id_idx = binds.len();
    let tenant_sql = if scoped {
        binds.push(Some(auth.tenant_id.clone()));
        format!(" AND CAST(\"tenant_id\" AS text) = ${}", binds.len())
    } else {
        String::new()
    };
    let sql = format!(
        "UPDATE {table} SET {sets} WHERE {pk} = CAST(${idx} AS {cast}){tenant_sql}",
        sets = sets.join(", "),
        table = quote_ident(&meta.name),
        pk = quote_ident(&pk_column.name),
        idx = id_idx,
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for bind in &binds {
        query = query.bind(bind.clone());
    }
    let result = query.execute(&state.pool).await.map_err(|err| {
        ApiError::from(AppError::BadRequest(format!(
            "{}: {err}",
            t(locale, "gen.update_failed")
        )))
    })?;
    if result.rows_affected() == 0 {
        return Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string())));
    }
    match fetch_row_by_pk(&state.pool, &meta, pk_column, &id).await? {
        Some(mut row) => {
            strip_response_fields(&mut row, &perms);
            Ok(Json(ApiEnvelope::ok(row)))
        }
        None => Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string()))),
    }
}

pub async fn remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path((table, id)): Path<(String, String)>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, None);
    let Some(meta) = load_table_meta(&state.pool, &table).await? else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.table_not_found").to_string())));
    };
    let scoped = tenant_scoped(&meta);
    let Some(pk_column) = meta.single_pk() else {
        return Err(ApiError::from(AppError::BadRequest(t(locale, "gen.no_primary_key").to_string())));
    };
    let cast = pk_column.cast_type().unwrap_or("text");
    let Some(existing) = fetch_row_by_pk(&state.pool, &meta, pk_column, &id).await? else {
        return Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string())));
    };
    if scoped && existing.get("tenant_id").and_then(Value::as_str) != Some(auth.tenant_id.as_str()) {
        return Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string())));
    }
    let colnames: Vec<String> = meta.columns.iter().map(|column| column.name.clone()).collect();
    let table_scope = crate::rbac::table_scope(&state.pool, &auth, &meta.name, &colnames).await;
    let owner = table_scope.owner_col.and_then(|c| crate::rbac::json_id(&existing, c));
    let dept = table_scope.dept_col.and_then(|c| crate::rbac::json_id(&existing, c));
    if !table_scope.allows(owner, dept) {
        return Err(ApiError::from(AppError::Forbidden(t(locale, "auth.forbidden").to_string())));
    }
    let tenant_sql = if scoped {
        " AND CAST(\"tenant_id\" AS text) = $2".to_string()
    } else {
        String::new()
    };
    let sql = if meta.has_del_flag {
        format!(
            "UPDATE {table} SET \"del_flag\" = '1' WHERE {pk} = CAST($1 AS {cast}){tenant_sql}",
            table = quote_ident(&meta.name),
            pk = quote_ident(&pk_column.name),
        )
    } else {
        format!(
            "DELETE FROM {table} WHERE {pk} = CAST($1 AS {cast}){tenant_sql}",
            table = quote_ident(&meta.name),
            pk = quote_ident(&pk_column.name),
        )
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if scoped {
        query = query.bind(&auth.tenant_id);
    }
    let result = query
        .execute(&state.pool)
        .await
        .map_err(|err| {
            ApiError::from(AppError::BadRequest(format!(
                "{}: {err}",
                t(locale, "gen.delete_failed")
            )))
        })?;
    if result.rows_affected() == 0 {
        return Err(ApiError::from(AppError::NotFound(t(locale, "gen.record_not_found").to_string())));
    }
    Ok(Json(ApiEnvelope::ok(json!({"deleted": result.rows_affected()}))))
}

/// `GET /api/v1/i18n/entries?namespace=status&locale=en-US`
pub async fn i18n_entries(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let locale = params
        .get("locale")
        .and_then(|value| Locale::from_code(value))
        .unwrap_or(locale);
    let namespace = params.get("namespace").cloned().unwrap_or_else(|| "status".to_string());
    let map = load_i18n_map(&state.pool, &namespace, locale).await;
    Ok(Json(ApiEnvelope::ok(json!({
        "locale": locale.code(),
        "namespace": namespace,
        "entries": map,
    }))))
}

#[derive(Debug, Serialize)]
pub struct LocalePayload {
    pub locales: Vec<hede_ERP_common::i18n::LocaleInfo>,
}

pub async fn i18n_locales() -> Json<ApiEnvelope<LocalePayload>> {
    Json(ApiEnvelope::ok(LocalePayload {
        locales: hede_ERP_common::i18n::locales(),
    }))
}
