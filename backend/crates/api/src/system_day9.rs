//! Day 9 系统与安全收尾：
//! - 字段级权限（sys_field_perm）：按角色配置表字段 HIDDEN / READONLY，供通用数据接口过滤；
//! - 在线用户：基于会话存储（内存/Redis）列出在线会话并强制下线（吊销 JWT jti）；
//! - 缓存监控：按前缀统计验证码/登录限流/在线会话/吊销黑名单键数量，并支持按范围清理。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::cache::{now_ms, CAPTCHA_PREFIX, LOGIN_GUARD_PREFIX, REVOKED_PREFIX, SESSION_PREFIX};
use crate::error::ApiResult;
use crate::erp::util::{self, ListQuery};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn body_text(body: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(Value::as_str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 字段级权限
// ---------------------------------------------------------------------------

const FIELD_PERM_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT perm_id, role_key, table_name, field_name, perm_type, remark, create_time \
    FROM sys_field_perm WHERE perm_id = CAST($1 AS bigint) AND tenant_id = $2) t";

async fn field_perm_row(
    conn: &mut sqlx::PgConnection,
    locale: hede_ERP_common::i18n::Locale,
    perm_id: i64,
    tenant_id: &str,
) -> Result<Value, crate::error::ApiError> {
    util::one(conn, FIELD_PERM_SELECT, &[util::opt(perm_id), util::opt(tenant_id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

async fn validate_table_field(
    conn: &mut sqlx::PgConnection,
    locale: hede_ERP_common::i18n::Locale,
    table_name: &str,
    field_name: &str,
) -> Result<(), crate::error::ApiError> {
    let exists = util::scalar(
        conn,
        "SELECT 1::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2 LIMIT 1",
        &[util::opt(table_name), util::opt(field_name)],
    )
    .await?;
    if exists.is_none() {
        return Err(util::bad(locale, "sys.field_invalid"));
    }
    Ok(())
}

pub async fn field_perm_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 \
        AND (CAST($2 AS text) IS NULL OR role_key ILIKE '%' || $2 || '%' OR table_name ILIKE '%' || $2 || '%' \
             OR field_name ILIKE '%' || $2 || '%' OR COALESCE(remark, '') ILIKE '%' || $2 || '%')";
    let binds = [util::opt(&auth.tenant_id), kw.clone()];
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM sys_field_perm WHERE {FILTER}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT perm_id, role_key, table_name, field_name, perm_type, remark, create_time \
         FROM sys_field_perm WHERE {FILTER} ORDER BY perm_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn field_perm_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(role_key) = body_text(&body, &["roleKey", "role_key"]) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(table_name) = body_text(&body, &["tableName", "table_name"]) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(field_name) = body_text(&body, &["fieldName", "field_name"]) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let perm_type = body_text(&body, &["permType", "perm_type"])
        .unwrap_or_else(|| "HIDDEN".to_string())
        .to_uppercase();
    if !matches!(perm_type.as_str(), "HIDDEN" | "READONLY" | "MASK") {
        return Err(util::bad(locale, "bill.required"));
    }
    let remark = body_text(&body, &["remark"]);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    validate_table_field(conn, locale, &table_name, &field_name).await?;
    let duplicate = util::scalar(
        conn,
        "SELECT 1::text FROM sys_field_perm WHERE tenant_id = $1 AND role_key = $2 AND table_name = $3 AND field_name = $4 LIMIT 1",
        &[
            util::opt(&auth.tenant_id),
            util::opt(&role_key),
            util::opt(&table_name),
            util::opt(&field_name),
        ],
    )
    .await?;
    if duplicate.is_some() {
        return Err(util::bad(locale, "bill.duplicate"));
    }
    let perm_id = util::next_id(conn, "sys_field_perm", "perm_id").await?;
    util::exec(
        conn,
        "INSERT INTO sys_field_perm (perm_id, tenant_id, role_key, table_name, field_name, perm_type, remark, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, $7, CAST($8 AS bigint), now(), now())",
        &[
            util::opt(perm_id),
            util::opt(&auth.tenant_id),
            util::opt(&role_key),
            util::opt(&table_name),
            util::opt(&field_name),
            util::opt(&perm_type),
            remark,
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = field_perm_row(conn, locale, perm_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn field_perm_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(perm_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = field_perm_row(conn, locale, perm_id, &auth.tenant_id).await?;
    let cur = |key: &str| current.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let role_key = body_text(&body, &["roleKey", "role_key"]).unwrap_or_else(|| cur("role_key"));
    let table_name = body_text(&body, &["tableName", "table_name"]).unwrap_or_else(|| cur("table_name"));
    let field_name = body_text(&body, &["fieldName", "field_name"]).unwrap_or_else(|| cur("field_name"));
    let perm_type = body_text(&body, &["permType", "perm_type"])
        .unwrap_or_else(|| cur("perm_type"))
        .to_uppercase();
    if !matches!(perm_type.as_str(), "HIDDEN" | "READONLY" | "MASK") {
        return Err(util::bad(locale, "bill.required"));
    }
    validate_table_field(conn, locale, &table_name, &field_name).await?;
    let duplicate = util::scalar(
        conn,
        "SELECT 1::text FROM sys_field_perm WHERE tenant_id = $1 AND role_key = $2 AND table_name = $3 AND field_name = $4 \
           AND perm_id <> CAST($5 AS bigint) LIMIT 1",
        &[
            util::opt(&auth.tenant_id),
            util::opt(&role_key),
            util::opt(&table_name),
            util::opt(&field_name),
            util::opt(perm_id),
        ],
    )
    .await?;
    if duplicate.is_some() {
        return Err(util::bad(locale, "bill.duplicate"));
    }
    let remark = body_text(&body, &["remark"]).or_else(|| current.get("remark").and_then(Value::as_str).map(str::to_string));
    util::exec(
        conn,
        "UPDATE sys_field_perm SET role_key = $2, table_name = $3, field_name = $4, perm_type = $5, remark = $6, update_time = now() \
         WHERE perm_id = CAST($1 AS bigint) AND tenant_id = $7",
        &[
            util::opt(perm_id),
            util::opt(&role_key),
            util::opt(&table_name),
            util::opt(&field_name),
            util::opt(&perm_type),
            remark,
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let row = field_perm_row(conn, locale, perm_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn field_perm_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(perm_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "DELETE FROM sys_field_perm WHERE perm_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(perm_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

// ---------------------------------------------------------------------------
// Day 14：行级数据权限范围（sys_data_scope）
// ---------------------------------------------------------------------------

const DATA_SCOPE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT scope_id, role_key, resource, scope_type, remark, create_time, update_time \
    FROM sys_data_scope WHERE scope_id = CAST($1 AS bigint) AND tenant_id = $2) t";

async fn data_scope_row(
    conn: &mut sqlx::PgConnection,
    locale: hede_ERP_common::i18n::Locale,
    scope_id: i64,
    tenant_id: &str,
) -> Result<Value, crate::error::ApiError> {
    util::one(conn, DATA_SCOPE_SELECT, &[util::opt(scope_id), util::opt(tenant_id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

pub async fn data_scope_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 \
        AND (CAST($2 AS text) IS NULL OR role_key ILIKE '%' || $2 || '%' OR resource ILIKE '%' || $2 || '%' \
             OR scope_type ILIKE '%' || $2 || '%' OR COALESCE(remark, '') ILIKE '%' || $2 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM sys_data_scope WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT scope_id, role_key, resource, scope_type, remark, create_time, update_time \
         FROM sys_data_scope WHERE {FILTER} ORDER BY scope_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[
            util::opt(&auth.tenant_id),
            kw,
            util::opt(page_size),
            util::opt((page - 1) * page_size),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn data_scope_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(role_key) = body_text(&body, &["roleKey", "role_key"]) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let Some(resource) = body_text(&body, &["resource"]) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let scope_type = body_text(&body, &["scopeType", "scope_type"])
        .unwrap_or_else(|| "ALL".to_string())
        .to_uppercase();
    if !matches!(scope_type.as_str(), "ALL" | "SELF" | "DEPT" | "DEPT_AND_CHILD" | "CUSTOM") {
        return Err(util::bad(locale, "bill.required"));
    }
    let remark = body_text(&body, &["remark"]);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let duplicate = util::scalar(
        conn,
        "SELECT 1::text FROM sys_data_scope WHERE tenant_id = $1 AND role_key = $2 AND resource = $3 LIMIT 1",
        &[util::opt(&auth.tenant_id), util::opt(&role_key), util::opt(&resource)],
    )
    .await?;
    if duplicate.is_some() {
        return Err(util::bad(locale, "bill.duplicate"));
    }
    let scope_id = util::next_id(conn, "sys_data_scope", "scope_id").await?;
    util::exec(
        conn,
        "INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, CAST($7 AS bigint), now(), now())",
        &[
            util::opt(scope_id),
            util::opt(&auth.tenant_id),
            util::opt(&role_key),
            util::opt(&resource),
            util::opt(&scope_type),
            remark,
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = data_scope_row(conn, locale, scope_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn data_scope_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(scope_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = data_scope_row(conn, locale, scope_id, &auth.tenant_id).await?;
    let cur = |key: &str| current.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let role_key = body_text(&body, &["roleKey", "role_key"]).unwrap_or_else(|| cur("role_key"));
    let resource = body_text(&body, &["resource"]).unwrap_or_else(|| cur("resource"));
    let scope_type = body_text(&body, &["scopeType", "scope_type"])
        .unwrap_or_else(|| cur("scope_type"))
        .to_uppercase();
    if !matches!(scope_type.as_str(), "ALL" | "SELF" | "DEPT" | "DEPT_AND_CHILD" | "CUSTOM") {
        return Err(util::bad(locale, "bill.required"));
    }
    let duplicate = util::scalar(
        conn,
        "SELECT 1::text FROM sys_data_scope WHERE tenant_id = $1 AND role_key = $2 AND resource = $3 \
           AND scope_id <> CAST($4 AS bigint) LIMIT 1",
        &[
            util::opt(&auth.tenant_id),
            util::opt(&role_key),
            util::opt(&resource),
            util::opt(scope_id),
        ],
    )
    .await?;
    if duplicate.is_some() {
        return Err(util::bad(locale, "bill.duplicate"));
    }
    let remark = body_text(&body, &["remark"]).or_else(|| current.get("remark").and_then(Value::as_str).map(str::to_string));
    util::exec(
        conn,
        "UPDATE sys_data_scope SET role_key = $2, resource = $3, scope_type = $4, remark = $5, update_time = now() \
         WHERE scope_id = CAST($1 AS bigint) AND tenant_id = $6",
        &[
            util::opt(scope_id),
            util::opt(&role_key),
            util::opt(&resource),
            util::opt(&scope_type),
            remark,
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let row = data_scope_row(conn, locale, scope_id, &auth.tenant_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn data_scope_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(scope_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(
        &mut conn,
        "DELETE FROM sys_data_scope WHERE scope_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(scope_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

// ---------------------------------------------------------------------------
// 在线用户
// ---------------------------------------------------------------------------

pub async fn online_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw().map(|value| value.to_lowercase());
    let mut sessions: Vec<Value> = state
        .cache
        .list_sessions()
        .into_iter()
        .filter(|item| item.tenant_id == auth.tenant_id)
        .filter(|item| match &kw {
            None => true,
            Some(keyword) => {
                item.username.to_lowercase().contains(keyword)
                    || item.ip.to_lowercase().contains(keyword)
                    || item.jti.to_lowercase().contains(keyword)
            }
        })
        .map(|item| {
            json!({
                "session_id": item.jti,
                "user_id": item.user_id,
                "user_name": item.username,
                "tenant_id": item.tenant_id,
                "ipaddr": item.ip,
                "login_time": item.login_time,
                "last_seen": item.last_seen,
                "expire_at": chrono::DateTime::from_timestamp(item.exp, 0)
                    .map(|value| value.to_rfc3339())
                    .unwrap_or_default(),
            })
        })
        .collect();
    let total = sessions.len() as i64;
    let offset = ((page - 1) * page_size) as usize;
    sessions = sessions
        .into_iter()
        .skip(offset)
        .take(page_size as usize)
        .collect();
    Ok(Json(ApiEnvelope::ok(json!({
        "items": sessions,
        "total": total,
        "page": page,
        "page_size": page_size,
        "backend": state.cache.backend_name(),
    }))))
}

pub async fn online_kick(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(jti): Path<String>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(session) = state
        .cache
        .list_sessions()
        .into_iter()
        .find(|item| item.jti == jti)
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if session.tenant_id != auth.tenant_id {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    state.cache.remove_session(&jti);
    let ttl = (session.exp - chrono::Utc::now().timestamp()).max(1) as u64;
    state.cache.revoke(&jti, ttl);
    Ok(Json(ApiEnvelope::ok(json!({ "kicked": 1, "session_id": jti }))))
}

// ---------------------------------------------------------------------------
// 缓存监控
// ---------------------------------------------------------------------------

pub async fn cache_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let captcha = state.cache.keys(CAPTCHA_PREFIX).len();
    let login_guard = state.cache.keys(LOGIN_GUARD_PREFIX).len();
    let sessions = state.cache.keys(SESSION_PREFIX).len();
    let revoked = state.cache.keys(REVOKED_PREFIX).len();
    Ok(Json(ApiEnvelope::ok(json!({
        "backend": state.cache.backend_name(),
        "counts": {
            "captcha": captcha,
            "loginGuard": login_guard,
            "sessions": sessions,
            "revoked": revoked,
        },
        "total": captcha + login_guard + sessions + revoked,
        "redisConfigured": std::env::var("HEDE_ERP_REDIS_URL").map(|v| !v.trim().is_empty()).unwrap_or(false),
        "serverTime": now_ms(),
    }))))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CacheClearQuery {
    pub lang: Option<String>,
    pub scope: Option<String>,
}

pub async fn cache_clear(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CacheClearQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let scope = query.scope.unwrap_or_else(|| "captcha".to_string()).to_lowercase();
    let mut cleared = 0usize;
    let mut applied: Vec<&str> = Vec::new();
    match scope.as_str() {
        "guard" | "loginguard" => {
            cleared += state.cache.delete_prefix(LOGIN_GUARD_PREFIX);
            applied.push("guard");
        }
        "revoked" => {
            cleared += state.cache.delete_prefix(REVOKED_PREFIX);
            applied.push("revoked");
        }
        "all" => {
            cleared += state.cache.delete_prefix(CAPTCHA_PREFIX);
            cleared += state.cache.delete_prefix(LOGIN_GUARD_PREFIX);
            cleared += state.cache.delete_prefix(REVOKED_PREFIX);
            applied.extend(["captcha", "guard", "revoked"]);
        }
        _ => {
            cleared += state.cache.delete_prefix(CAPTCHA_PREFIX);
            applied.push("captcha");
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "scope": applied,
        "cleared": cleared,
        "backend": state.cache.backend_name(),
    }))))
}
