//! 系统管理（用户 / 角色 / 菜单）+ RBAC：全部接口仅 `admin` 角色可访问；
//! `/getInfo` 返回真实角色与权限，`/getRouters` 按角色裁剪菜单（admin 拥有全部菜单）。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::{ApiEnvelope, AppError};
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::auth;
use crate::erp::util::{self, ListQuery};
use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/users", get(list_users).post(create_user))
        .route("/users/{user_id}", axum::routing::put(update_user).delete(remove_user))
        .route("/roles", get(list_roles).post(create_role))
        .route("/roles/{role_id}", axum::routing::put(update_role).delete(remove_role))
        .route("/menus", get(list_menus).post(create_menu))
        .route("/menus/{menu_id}", axum::routing::put(update_menu).delete(remove_menu))
        .route("/profile/language", axum::routing::put(update_language))
        .route("/oper-logs", get(list_oper_logs))
        .route("/login-logs", get(list_login_logs))
}

async fn require_admin(state: &AppState, headers: &HeaderMap, locale: Locale) -> Result<i64, ApiError> {
    let claims = auth::bearer_claims(headers).map_err(|key| {
        ApiError::from(AppError::Unauthorized(t(locale, key).to_string()))
    })?;
    let user_id: i64 = claims.sub.parse().unwrap_or(0);
    if auth::is_admin(&state.pool, user_id).await {
        Ok(user_id)
    } else {
        Err(ApiError::from(AppError::Forbidden(t(locale, "auth.forbidden").to_string())))
    }
}

fn text_field(body: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = body.get(*key).and_then(Value::as_str) {
            return Some(value.trim().to_string());
        }
    }
    None
}

fn id_list(body: &Value, key: &str) -> Option<Vec<i64>> {
    body.get(key).and_then(Value::as_array).map(|items| {
        items
            .iter()
            .filter_map(util::value_as_i64)
            .collect::<Vec<i64>>()
    })
}

fn parse_id_list(value: Option<&Value>) -> Vec<i64> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(util::value_as_i64).collect())
        .unwrap_or_default()
}

async fn replace_user_roles(
    conn: &mut PgConnection,
    locale: Locale,
    user_id: i64,
    role_ids: &[i64],
) -> Result<(), ApiError> {
    util::exec(
        conn,
        "DELETE FROM sys_user_role WHERE user_id = CAST($1 AS bigint)",
        &[util::opt(user_id)],
    )
    .await?;
    for role_id in role_ids {
        let exists = util::scalar(
            conn,
            "SELECT 1::text FROM sys_role WHERE role_id = CAST($1 AS bigint) AND del_flag = '0'",
            &[util::opt(role_id)],
        )
        .await?;
        if exists.is_none() {
            return Err(util::not_found(locale, "sys.role_not_found"));
        }
        util::exec(
            conn,
            "INSERT INTO sys_user_role (user_id, role_id) VALUES (CAST($1 AS bigint), CAST($2 AS bigint)) \
             ON CONFLICT DO NOTHING",
            &[util::opt(user_id), util::opt(role_id)],
        )
        .await?;
    }
    Ok(())
}

async fn replace_role_menus(
    conn: &mut PgConnection,
    role_id: i64,
    menu_ids: &[i64],
) -> Result<(), ApiError> {
    util::exec(
        conn,
        "DELETE FROM sys_role_menu WHERE role_id = CAST($1 AS bigint)",
        &[util::opt(role_id)],
    )
    .await?;
    for menu_id in menu_ids {
        util::exec(
            conn,
            "INSERT INTO sys_role_menu (role_id, menu_id) VALUES (CAST($1 AS bigint), CAST($2 AS bigint)) \
             ON CONFLICT DO NOTHING",
            &[util::opt(role_id), util::opt(menu_id)],
        )
        .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 用户
// ---------------------------------------------------------------------------

const USER_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT u.user_id, u.tenant_id, u.user_name, u.nick_name, u.email, u.phonenumber, u.sex, u.status, \
           u.create_time, u.login_date, \
           COALESCE((SELECT json_agg(json_build_object('roleId', r.role_id, 'roleName', r.role_name, 'roleKey', r.role_key) ORDER BY r.role_sort) \
                     FROM sys_user_role ur JOIN sys_role r ON r.role_id = ur.role_id \
                     WHERE ur.user_id = u.user_id AND r.del_flag = '0'), '[]'::json) AS roles, \
           COALESCE((SELECT array_agg(ur.role_id) FROM sys_user_role ur WHERE ur.user_id = u.user_id), '{}') AS role_ids \
    FROM sys_user u WHERE u.user_id = CAST($1 AS bigint) AND u.del_flag = '0') t";

async fn user_row(conn: &mut PgConnection, locale: Locale, user_id: i64) -> Result<Value, ApiError> {
    util::one(conn, USER_SELECT, &[util::opt(user_id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "sys.user_not_found"))
}

pub async fn list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let status = query.status();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM sys_user u WHERE u.del_flag = '0' \
         AND (CAST($1 AS text) IS NULL OR u.user_name ILIKE '%' || $1 || '%' OR u.nick_name ILIKE '%' || $1 || '%' OR u.phonenumber ILIKE '%' || $1 || '%') \
         AND (CAST($2 AS text) IS NULL OR u.status = $2)",
        &[kw.clone(), status.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT u.user_id, u.tenant_id, u.user_name, u.nick_name, u.email, u.phonenumber, u.sex, u.status, \
               u.create_time, u.login_date, \
               COALESCE((SELECT json_agg(json_build_object('roleId', r.role_id, 'roleName', r.role_name, 'roleKey', r.role_key) ORDER BY r.role_sort) \
                         FROM sys_user_role ur JOIN sys_role r ON r.role_id = ur.role_id \
                         WHERE ur.user_id = u.user_id AND r.del_flag = '0'), '[]'::json) AS roles, \
               COALESCE((SELECT array_agg(ur.role_id) FROM sys_user_role ur WHERE ur.user_id = u.user_id), '{}') AS role_ids \
        FROM sys_user u WHERE u.del_flag = '0' \
          AND (CAST($1 AS text) IS NULL OR u.user_name ILIKE '%' || $1 || '%' OR u.nick_name ILIKE '%' || $1 || '%' OR u.phonenumber ILIKE '%' || $1 || '%') \
          AND (CAST($2 AS text) IS NULL OR u.status = $2) \
        ORDER BY u.user_id LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t";
    let items = util::rows(
        &mut conn,
        sql,
        &[kw, status, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let user_name = text_field(&body, &["userName"]).unwrap_or_default();
    let nick_name = text_field(&body, &["nickName"]).unwrap_or_default();
    if user_name.is_empty() || nick_name.is_empty() {
        return Err(util::bad(locale, "sys.user_required"));
    }
    let password = text_field(&body, &["password"]).unwrap_or_default();
    if password.len() < 6 {
        return Err(util::bad(locale, "sys.password_too_short"));
    }
    let email = text_field(&body, &["email"]).filter(|value| !value.is_empty());
    let phone = text_field(&body, &["phonenumber", "phone"]).filter(|value| !value.is_empty());
    let status = text_field(&body, &["status"])
        .filter(|value| value == "0" || value == "1")
        .unwrap_or_else(|| "0".to_string());
    let role_ids = parse_id_list(body.get("roleIds"));
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let existing = util::scalar(
        conn,
        "SELECT 1::text FROM sys_user WHERE tenant_id = '000000' AND user_name = $1 AND del_flag = '0'",
        &[util::opt(&user_name)],
    )
    .await?;
    if existing.is_some() {
        return Err(util::bad(locale, "sys.user_exists"));
    }
    let user_id = util::next_id(conn, "sys_user", "user_id").await?;
    let hash = bcrypt::hash(&password, 10)
        .map_err(|err| ApiError::from(AppError::Internal(err.to_string())))?;
    util::exec(
        conn,
        "INSERT INTO sys_user (user_id, tenant_id, user_name, nick_name, user_type, email, phonenumber, sex, password, status, del_flag, create_dept, create_by, create_time, update_time) \
         VALUES (CAST($1 AS bigint), '000000', $2, $3, 'sys_user', $4, $5, '0', $6, $7, '0', 103, 1, now(), now())",
        &[
            util::opt(user_id),
            util::opt(&user_name),
            util::opt(&nick_name),
            email,
            phone,
            util::opt(hash),
            util::opt(&status),
        ],
    )
    .await?;
    replace_user_roles(conn, locale, user_id, &role_ids).await?;
    let result = user_row(conn, locale, user_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn update_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(user_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT user_id, nick_name, email, phonenumber, status FROM sys_user \
         WHERE user_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(user_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "sys.user_not_found"))?;
    let nick_name = text_field(&body, &["nickName"])
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| {
            current
                .get("nick_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        });
    let email = text_field(&body, &["email"]).filter(|value| !value.is_empty()).or_else(|| {
        current.get("email").and_then(Value::as_str).map(str::to_string)
    });
    let phone = text_field(&body, &["phonenumber", "phone"])
        .filter(|value| !value.is_empty())
        .or_else(|| current.get("phonenumber").and_then(Value::as_str).map(str::to_string));
    let status = text_field(&body, &["status"])
        .filter(|value| value == "0" || value == "1")
        .unwrap_or_else(|| {
            current
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("0")
                .to_string()
        });
    let role_ids = id_list(&body, "roleIds");
    if user_id == 1 {
        if status != "0" {
            return Err(util::bad(locale, "sys.admin_locked"));
        }
        if let Some(ids) = &role_ids {
            if !ids.contains(&1) {
                return Err(util::bad(locale, "sys.admin_locked"));
            }
        }
    }
    util::exec(
        conn,
        "UPDATE sys_user SET nick_name = $2, email = $3, phonenumber = $4, status = $5, update_time = now() \
         WHERE user_id = CAST($1 AS bigint)",
        &[
            util::opt(user_id),
            util::opt(&nick_name),
            email,
            phone,
            util::opt(&status),
        ],
    )
    .await?;
    let password = text_field(&body, &["password"]).unwrap_or_default();
    if !password.is_empty() {
        if password.len() < 6 {
            return Err(util::bad(locale, "sys.password_too_short"));
        }
        let hash = bcrypt::hash(&password, 10)
            .map_err(|err| ApiError::from(AppError::Internal(err.to_string())))?;
        util::exec(
            conn,
            "UPDATE sys_user SET password = $2, update_time = now() WHERE user_id = CAST($1 AS bigint)",
            &[util::opt(user_id), util::opt(hash)],
        )
        .await?;
    }
    if let Some(ids) = role_ids {
        replace_user_roles(conn, locale, user_id, &ids).await?;
    }
    let result = user_row(conn, locale, user_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn remove_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(user_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    if user_id == 1 {
        return Err(util::bad(locale, "sys.admin_locked"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let exists = util::scalar(
        conn,
        "SELECT 1::text FROM sys_user WHERE user_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(user_id)],
    )
    .await?;
    if exists.is_none() {
        return Err(util::not_found(locale, "sys.user_not_found"));
    }
    util::exec(
        conn,
        "UPDATE sys_user SET del_flag = '2', status = '1', update_time = now() WHERE user_id = CAST($1 AS bigint)",
        &[util::opt(user_id)],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM sys_user_role WHERE user_id = CAST($1 AS bigint)",
        &[util::opt(user_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

// ---------------------------------------------------------------------------
// 角色
// ---------------------------------------------------------------------------

const ROLE_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT r.role_id, r.role_name, r.role_key, r.role_sort, r.status, r.remark, r.create_time, \
           COALESCE((SELECT array_agg(rm.menu_id) FROM sys_role_menu rm WHERE rm.role_id = r.role_id), '{}') AS menu_ids, \
           (SELECT COUNT(*) FROM sys_user_role ur JOIN sys_user u ON u.user_id = ur.user_id \
            WHERE ur.role_id = r.role_id AND u.del_flag = '0') AS user_count \
    FROM sys_role r WHERE r.role_id = CAST($1 AS bigint) AND r.del_flag = '0') t";

async fn role_row(conn: &mut PgConnection, locale: Locale, role_id: i64) -> Result<Value, ApiError> {
    util::one(conn, ROLE_SELECT, &[util::opt(role_id)])
        .await?
        .ok_or_else(|| util::not_found(locale, "sys.role_not_found"))
}

pub async fn list_roles(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM sys_role r WHERE r.del_flag = '0' \
         AND (CAST($1 AS text) IS NULL OR r.role_name ILIKE '%' || $1 || '%' OR r.role_key ILIKE '%' || $1 || '%')",
        &[kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT r.role_id, r.role_name, r.role_key, r.role_sort, r.status, r.remark, r.create_time, \
               COALESCE((SELECT array_agg(rm.menu_id) FROM sys_role_menu rm WHERE rm.role_id = r.role_id), '{}') AS menu_ids, \
               (SELECT COUNT(*) FROM sys_user_role ur JOIN sys_user u ON u.user_id = ur.user_id \
                WHERE ur.role_id = r.role_id AND u.del_flag = '0') AS user_count \
        FROM sys_role r WHERE r.del_flag = '0' \
          AND (CAST($1 AS text) IS NULL OR r.role_name ILIKE '%' || $1 || '%' OR r.role_key ILIKE '%' || $1 || '%') \
        ORDER BY r.role_sort, r.role_id LIMIT CAST($2 AS bigint) OFFSET CAST($3 AS bigint)) t";
    let items = util::rows(
        &mut conn,
        sql,
        &[kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn create_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let role_name = text_field(&body, &["roleName"]).unwrap_or_default();
    let role_key = text_field(&body, &["roleKey"]).unwrap_or_default();
    if role_name.is_empty() || role_key.is_empty() {
        return Err(util::bad(locale, "sys.role_key_required"));
    }
    let role_sort = body.get("roleSort").and_then(util::value_as_i64).unwrap_or(0) as i32;
    let status = text_field(&body, &["status"])
        .filter(|value| value == "0" || value == "1")
        .unwrap_or_else(|| "0".to_string());
    let remark = text_field(&body, &["remark"]).unwrap_or_default();
    let menu_ids = parse_id_list(body.get("menuIds"));
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let dup = util::scalar(
        conn,
        "SELECT 1::text FROM sys_role WHERE tenant_id = '000000' AND role_key = $1 AND del_flag = '0'",
        &[util::opt(&role_key)],
    )
    .await?;
    if dup.is_some() {
        return Err(util::bad(locale, "sys.role_key_dup"));
    }
    let role_id = util::next_id(conn, "sys_role", "role_id").await?;
    util::exec(
        conn,
        "INSERT INTO sys_role (role_id, tenant_id, role_name, role_key, role_sort, data_scope, status, del_flag, create_dept, create_by, create_time, update_time, remark) \
         VALUES (CAST($1 AS bigint), '000000', $2, $3, CAST($4 AS int), '1', $5, '0', 103, 1, now(), now(), $6)",
        &[
            util::opt(role_id),
            util::opt(&role_name),
            util::opt(&role_key),
            util::opt(role_sort),
            util::opt(&status),
            util::opt(remark),
        ],
    )
    .await?;
    replace_role_menus(conn, role_id, &menu_ids).await?;
    let result = role_row(conn, locale, role_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn update_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(role_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT role_id, role_name, role_key, role_sort, status, remark FROM sys_role \
         WHERE role_id = CAST($1 AS bigint) AND del_flag = '0') t",
        &[util::opt(role_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "sys.role_not_found"))?;
    let current_key = current.get("role_key").and_then(Value::as_str).unwrap_or("").to_string();
    let is_admin_role = current_key == "admin";
    let role_name = text_field(&body, &["roleName"])
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| current.get("role_name").and_then(Value::as_str).unwrap_or("").to_string());
    let mut role_key = if is_admin_role {
        "admin".to_string()
    } else {
        text_field(&body, &["roleKey"])
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| current_key.clone())
    };
    if is_admin_role {
        role_key = "admin".to_string();
    }
    let role_sort = body
        .get("roleSort")
        .and_then(util::value_as_i64)
        .map(|value| value as i32)
        .unwrap_or_else(|| current.get("role_sort").and_then(util::value_as_i64).unwrap_or(0) as i32);
    let status = text_field(&body, &["status"])
        .filter(|value| value == "0" || value == "1")
        .unwrap_or_else(|| current.get("status").and_then(Value::as_str).unwrap_or("0").to_string());
    let remark = text_field(&body, &["remark"]).unwrap_or_else(|| {
        current.get("remark").and_then(Value::as_str).unwrap_or("").to_string()
    });
    if is_admin_role && (status != "0" || role_key != "admin") {
        return Err(util::bad(locale, "sys.admin_locked"));
    }
    if role_key != current_key {
        let dup = util::scalar(
            conn,
            "SELECT 1::text FROM sys_role WHERE tenant_id = '000000' AND role_key = $1 AND del_flag = '0' AND role_id <> CAST($2 AS bigint)",
            &[util::opt(&role_key), util::opt(role_id)],
        )
        .await?;
        if dup.is_some() {
            return Err(util::bad(locale, "sys.role_key_dup"));
        }
    }
    util::exec(
        conn,
        "UPDATE sys_role SET role_name = $2, role_key = $3, role_sort = CAST($4 AS int), status = $5, remark = $6, update_time = now() \
         WHERE role_id = CAST($1 AS bigint)",
        &[
            util::opt(role_id),
            util::opt(&role_name),
            util::opt(&role_key),
            util::opt(role_sort),
            util::opt(&status),
            util::opt(remark),
        ],
    )
    .await?;
    if let Some(menu_ids) = id_list(&body, "menuIds") {
        if !is_admin_role {
            replace_role_menus(conn, role_id, &menu_ids).await?;
        }
    }
    let result = role_row(conn, locale, role_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn remove_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(role_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    if role_id == 1 {
        return Err(util::bad(locale, "sys.admin_locked"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let exists = util::scalar(
        conn,
        "SELECT 1::text FROM sys_role WHERE role_id = CAST($1 AS bigint) AND del_flag = '0'",
        &[util::opt(role_id)],
    )
    .await?;
    if exists.is_none() {
        return Err(util::not_found(locale, "sys.role_not_found"));
    }
    let in_use = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM sys_user_role ur JOIN sys_user u ON u.user_id = ur.user_id \
         WHERE ur.role_id = CAST($1 AS bigint) AND u.del_flag = '0'",
        &[util::opt(role_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if in_use != "0" {
        return Err(util::bad(locale, "sys.role_in_use"));
    }
    util::exec(
        conn,
        "DELETE FROM sys_role_menu WHERE role_id = CAST($1 AS bigint)",
        &[util::opt(role_id)],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE sys_role SET del_flag = '2', update_time = now() WHERE role_id = CAST($1 AS bigint)",
        &[util::opt(role_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

// ---------------------------------------------------------------------------
// 菜单
// ---------------------------------------------------------------------------

const MENU_SELECT: &str = "SELECT row_to_json(t)::text FROM ( \
    SELECT m.menu_id, m.menu_name, m.parent_id, m.order_num, m.path, m.component, m.menu_type, m.icon, m.perms, \
           m.visible, m.status, COALESCE(i.text, m.menu_name) AS title \
    FROM sys_menu m \
    LEFT JOIN sys_i18n_entry i ON i.namespace = 'menu' AND i.entity_key = CAST(m.menu_id AS text) AND i.locale = $2 \
    WHERE (CAST($1 AS text) IS NULL OR m.menu_id = CAST(CAST($1 AS text) AS bigint)) \
    ORDER BY m.parent_id, m.order_num, m.menu_id) t";

async fn menu_row(conn: &mut PgConnection, locale: Locale, menu_id: i64) -> Result<Value, ApiError> {
    util::one(conn, MENU_SELECT, &[util::opt(menu_id), util::opt(locale.code())])
        .await?
        .ok_or_else(|| util::not_found(locale, "sys.menu_not_found"))
}

async fn upsert_menu_i18n(
    conn: &mut PgConnection,
    menu_id: i64,
    menu_name: &str,
    update_all: bool,
) -> Result<(), ApiError> {
    let locales: Vec<String> = if update_all {
        hede_ERP_common::i18n::Locale::ALL
            .iter()
            .map(|item| item.code().to_string())
            .collect()
    } else {
        vec!["zh-CN".to_string()]
    };
    for code in locales {
        util::exec(
            conn,
            "INSERT INTO sys_i18n_entry (namespace, entity_key, locale, text) VALUES ('menu', $1, $2, $3) \
             ON CONFLICT (namespace, entity_key, locale) DO UPDATE SET text = EXCLUDED.text",
            &[util::opt(menu_id), util::opt(code), util::opt(menu_name)],
        )
        .await?;
    }
    Ok(())
}

pub async fn list_menus(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let mut conn = state.pool.acquire().await?;
    let items = util::rows(&mut conn, MENU_SELECT, &[None, util::opt(locale.code())]).await?;
    Ok(Json(ApiEnvelope::ok(Value::Array(items))))
}

pub async fn create_menu(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let menu_name = text_field(&body, &["menuName", "name"]).unwrap_or_default();
    if menu_name.is_empty() {
        return Err(util::bad(locale, "sys.menu_required"));
    }
    let parent_id = body.get("parentId").and_then(util::value_as_i64).unwrap_or(0);
    let order_num = body.get("orderNum").and_then(util::value_as_i64).unwrap_or(0) as i32;
    let menu_type = match text_field(&body, &["menuType"]).as_deref() {
        Some("M") => "M",
        Some("F") => "F",
        _ => "C",
    };
    let path = text_field(&body, &["path"]).unwrap_or_default();
    let component = text_field(&body, &["component"]).unwrap_or_default();
    let icon = text_field(&body, &["icon"]).unwrap_or_default();
    let perms = text_field(&body, &["perms"]).unwrap_or_default();
    let visible = if text_field(&body, &["visible"]).as_deref() == Some("1") { "1" } else { "0" };
    let status = if text_field(&body, &["status"]).as_deref() == Some("1") { "1" } else { "0" };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    if parent_id > 0 {
        let parent = util::scalar(
            conn,
            "SELECT 1::text FROM sys_menu WHERE menu_id = CAST($1 AS bigint)",
            &[util::opt(parent_id)],
        )
        .await?;
        if parent.is_none() {
            return Err(util::bad(locale, "sys.menu_not_found"));
        }
    }
    let menu_id = util::next_id(conn, "sys_menu", "menu_id").await?;
    util::exec(
        conn,
        "INSERT INTO sys_menu (menu_id, menu_name, parent_id, order_num, path, component, query_param, is_frame, is_cache, menu_type, visible, status, perms, icon, create_dept, create_by, create_time, remark) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS int), $5, $6, NULL, 1, 0, $7, $8, $9, $10, $11, 103, 1, now(), $2)",
        &[
            util::opt(menu_id),
            util::opt(&menu_name),
            util::opt(parent_id),
            util::opt(order_num),
            util::opt(path),
            util::opt(component),
            util::opt(menu_type),
            util::opt(visible),
            util::opt(status),
            util::opt(perms),
            util::opt(icon),
        ],
    )
    .await?;
    upsert_menu_i18n(conn, menu_id, &menu_name, true).await?;
    let result = menu_row(conn, locale, menu_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn update_menu(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(menu_id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let current = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, parent_id, order_num, path, component, menu_type, visible, status, perms, icon \
         FROM sys_menu WHERE menu_id = CAST($1 AS bigint)) t",
        &[util::opt(menu_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "sys.menu_not_found"))?;
    let cur = |key: &str| -> String {
        current
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let menu_name = text_field(&body, &["menuName", "name"])
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| cur("menu_name"));
    if menu_name.is_empty() {
        return Err(util::bad(locale, "sys.menu_required"));
    }
    let parent_id = body
        .get("parentId")
        .and_then(util::value_as_i64)
        .unwrap_or_else(|| current.get("parent_id").and_then(util::value_as_i64).unwrap_or(0));
    if parent_id == menu_id {
        return Err(util::bad(locale, "sys.bad_request"));
    }
    let order_num = body
        .get("orderNum")
        .and_then(util::value_as_i64)
        .map(|value| value as i32)
        .unwrap_or_else(|| current.get("order_num").and_then(util::value_as_i64).unwrap_or(0) as i32);
    let menu_type = match text_field(&body, &["menuType"]).as_deref() {
        Some("M") => "M".to_string(),
        Some("F") => "F".to_string(),
        Some("C") => "C".to_string(),
        _ => cur("menu_type").chars().next().map(|c| c.to_string()).unwrap_or_else(|| "C".to_string()),
    };
    let path = text_field(&body, &["path"]).unwrap_or_else(|| cur("path"));
    let component = text_field(&body, &["component"]).unwrap_or_else(|| cur("component"));
    let icon = text_field(&body, &["icon"]).unwrap_or_else(|| cur("icon"));
    let perms = text_field(&body, &["perms"]).unwrap_or_else(|| cur("perms"));
    let visible = text_field(&body, &["visible"]).filter(|v| v == "0" || v == "1").unwrap_or_else(|| cur("visible"));
    let status = text_field(&body, &["status"]).filter(|v| v == "0" || v == "1").unwrap_or_else(|| cur("status"));
    util::exec(
        conn,
        "UPDATE sys_menu SET menu_name = $2, parent_id = CAST($3 AS bigint), order_num = CAST($4 AS int), path = $5, \
         component = $6, menu_type = $7, visible = $8, status = $9, perms = $10, icon = $11, update_time = now() \
         WHERE menu_id = CAST($1 AS bigint)",
        &[
            util::opt(menu_id),
            util::opt(&menu_name),
            util::opt(parent_id),
            util::opt(order_num),
            util::opt(path),
            util::opt(component),
            util::opt(menu_type),
            util::opt(visible),
            util::opt(status),
            util::opt(perms),
            util::opt(icon),
        ],
    )
    .await?;
    if menu_name != cur("menu_name") {
        let old_locale_text = util::scalar(
            conn,
            "SELECT text FROM sys_i18n_entry WHERE namespace = 'menu' AND entity_key = $1 AND locale = 'zh-CN'",
            &[util::opt(menu_id)],
        )
        .await?;
        let keep_others = old_locale_text.as_deref() == Some(cur("menu_name").as_str());
        upsert_menu_i18n(conn, menu_id, &menu_name, keep_others).await?;
    }
    let result = menu_row(conn, locale, menu_id).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn remove_menu(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(menu_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    if menu_id < 100 {
        return Err(util::bad(locale, "sys.system_menu_locked"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let exists = util::scalar(
        conn,
        "SELECT 1::text FROM sys_menu WHERE menu_id = CAST($1 AS bigint)",
        &[util::opt(menu_id)],
    )
    .await?;
    if exists.is_none() {
        return Err(util::not_found(locale, "sys.menu_not_found"));
    }
    let children = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM sys_menu WHERE parent_id = CAST($1 AS bigint)",
        &[util::opt(menu_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if children != "0" {
        return Err(util::bad(locale, "sys.menu_has_children"));
    }
    util::exec(
        conn,
        "DELETE FROM sys_role_menu WHERE menu_id = CAST($1 AS bigint)",
        &[util::opt(menu_id)],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM sys_i18n_entry WHERE namespace = 'menu' AND entity_key = $1",
        &[util::opt(menu_id)],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM sys_menu WHERE menu_id = CAST($1 AS bigint)",
        &[util::opt(menu_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({"deleted": 1}))))
}

// ---------------------------------------------------------------------------
// 个人语言偏好（任意登录用户可调用，由全局 RBAC 中间件放行）
// ---------------------------------------------------------------------------

pub async fn update_language(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Extension(ctx): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let raw = body.get("lang").and_then(Value::as_str).unwrap_or("").trim();
    let Some(target) = Locale::from_code(raw) else {
        return Err(util::bad(locale, "sys.i18n_bad_locale"));
    };
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE sys_user SET lang = $2, update_time = now() WHERE user_id = CAST($1 AS bigint)",
        &[util::opt(ctx.user_id), util::opt(target.code())],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "lang": target.code(),
        "message": t(target, "auth.lang_updated"),
    }))))
}

// ---------------------------------------------------------------------------
// 日志审计（操作日志 / 登录日志，仅 admin）
// ---------------------------------------------------------------------------

pub async fn list_oper_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR title ILIKE '%' || $1 || '%' OR oper_name ILIKE '%' || $1 || '%' OR oper_url ILIKE '%' || $1 || '%' OR request_method ILIKE '%' || $1 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM sys_oper_log WHERE {FILTER}"),
        &[kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT oper_id, title, business_type, method, request_method,                 oper_name, oper_url, oper_ip, oper_param, status, error_msg, cost_time, oper_time          FROM sys_oper_log WHERE {FILTER} ORDER BY oper_id DESC          LIMIT CAST($2 AS bigint) OFFSET CAST($3 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}

pub async fn list_login_logs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    require_admin(&state, &headers, locale).await?;
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR user_name ILIKE '%' || $1 || '%' OR msg ILIKE '%' || $1 || '%' OR ipaddr ILIKE '%' || $1 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM sys_logininfor WHERE {FILTER}"),
        &[kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT info_id, user_name, ipaddr, status, msg, login_time          FROM sys_logininfor WHERE {FILTER} ORDER BY info_id DESC          LIMIT CAST($2 AS bigint) OFFSET CAST($3 AS bigint)) t"
    );
    let items = util::rows(
        &mut conn,
        &sql,
        &[kw, util::opt(page_size), util::opt((page - 1) * page_size)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
    }))))
}
