//! Wave 0 余项：岗位（sys_post）、通知公告（sys_notice，内容为 bytea 以 UTF-8 文本存取）、文件存储记录（sys_oss）。
//! 三张表均无 del_flag，删除为物理删除；接口仅 admin 可访问（`/api/v1/system/*` 默认规则）。

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::error::ApiResult;
use crate::locale;
use crate::routes::AppState;

use super::bill::camel;
use super::util::{self, ListQuery};

fn text_of(body: &Value, key: &str) -> Option<String> {
    let camel_key = camel(key);
    match body.get(&camel_key).or_else(|| body.get(key)) {
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn int_of(body: &Value, key: &str) -> Option<i64> {
    text_of(body, key).and_then(|t| t.parse::<i64>().ok())
}

// ==================== 岗位 ====================
pub async fn post_list(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR post_name ILIKE '%' || $1 || '%' OR post_code ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')";
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM sys_post WHERE {FILTER}"), &[kw.clone()])
        .await?.unwrap_or_else(|| "0".into()).parse::<i64>().unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT post_id, dept_id, post_code, post_category, post_name, post_sort, status, remark, create_time \
         FROM sys_post WHERE {FILTER} ORDER BY post_sort, post_id LIMIT CAST($2 AS bigint) OFFSET CAST($3 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &[kw, util::opt(page_size), util::opt((page - 1) * page_size)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))))
}

pub async fn post_create(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let (Some(code), Some(name)) = (text_of(&body, "post_code"), text_of(&body, "post_name")) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let post_id = util::next_id(conn, "sys_post", "post_id").await?;
    util::exec(
        conn,
        "INSERT INTO sys_post (post_id, tenant_id, dept_id, post_code, post_category, post_name, post_sort, status, remark, create_dept, create_by, create_time) \
         VALUES (CAST($1 AS bigint), '000000', CAST($2 AS bigint), $3, $4, $5, CAST($6 AS int), $7, $8, 103, 1, now())",
        &[
            util::opt(post_id),
            util::opt(int_of(&body, "dept_id").unwrap_or(0)),
            util::opt(code),
            text_of(&body, "post_category"),
            util::opt(name),
            util::opt(int_of(&body, "post_sort").unwrap_or(0)),
            Some(text_of(&body, "status").unwrap_or_else(|| "0".to_string())),
            text_of(&body, "remark"),
        ],
    ).await?;
    let row = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT post_id, dept_id, post_code, post_category, post_name, post_sort, status, remark, create_time FROM sys_post WHERE post_id = CAST($1 AS bigint)) t", &[util::opt(post_id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn post_update(State(state): State<AppState>, headers: HeaderMap, Path(post_id): Path<i64>, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(current) = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT post_id, dept_id, post_code, post_category, post_name, post_sort, status, remark FROM sys_post WHERE post_id = CAST($1 AS bigint)) t", &[util::opt(post_id)]).await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let cur = |k: &str| current.get(k).cloned().unwrap_or(Value::Null);
    let (code, name) = (
        text_of(&body, "post_code").or_else(|| cur("post_code").as_str().map(str::to_string)).ok_or_else(|| util::bad(locale, "bill.required"))?,
        text_of(&body, "post_name").or_else(|| cur("post_name").as_str().map(str::to_string)).ok_or_else(|| util::bad(locale, "bill.required"))?,
    );
    util::exec(
        conn,
        "UPDATE sys_post SET post_code = $2, post_name = $3, post_category = $4, post_sort = CAST($5 AS int), status = $6, remark = $7, update_time = now() WHERE post_id = CAST($1 AS bigint)",
        &[
            util::opt(post_id),
            util::opt(code),
            util::opt(name),
            text_of(&body, "post_category").or_else(|| cur("post_category").as_str().map(str::to_string)),
            util::opt(int_of(&body, "post_sort").unwrap_or_else(|| current.get("post_sort").and_then(util::value_as_i64).unwrap_or(0))),
            Some(text_of(&body, "status").or_else(|| cur("status").as_str().map(str::to_string)).unwrap_or_else(|| "0".into())),
            text_of(&body, "remark").or_else(|| cur("remark").as_str().map(str::to_string)),
        ],
    ).await?;
    let row = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT post_id, dept_id, post_code, post_category, post_name, post_sort, status, remark, create_time FROM sys_post WHERE post_id = CAST($1 AS bigint)) t", &[util::opt(post_id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn post_remove(State(state): State<AppState>, headers: HeaderMap, Path(post_id): Path<i64>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(&mut conn, "DELETE FROM sys_post WHERE post_id = CAST($1 AS bigint)", &[util::opt(post_id)]).await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

// ==================== 通知公告 ====================
const NOTICE_COLS: &str = "notice_id, notice_title, notice_type, COALESCE(convert_from(notice_content, 'UTF8'), '') AS notice_content, status, remark, create_time";

pub async fn notice_list(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR notice_title ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')";
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM sys_notice WHERE {FILTER}"), &[kw.clone()])
        .await?.unwrap_or_else(|| "0".into()).parse::<i64>().unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {NOTICE_COLS} FROM sys_notice WHERE {FILTER} ORDER BY notice_id DESC LIMIT CAST($2 AS bigint) OFFSET CAST($3 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &[kw, util::opt(page_size), util::opt((page - 1) * page_size)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))))
}

pub async fn notice_get(State(state): State<AppState>, headers: HeaderMap, Path(notice_id): Path<i64>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = util::one(&mut conn, &format!("SELECT row_to_json(t)::text FROM (SELECT {NOTICE_COLS} FROM sys_notice WHERE notice_id = CAST($1 AS bigint)) t"), &[util::opt(notice_id)]).await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn notice_create(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let Some(title) = text_of(&body, "notice_title") else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let notice_id = util::next_id(conn, "sys_notice", "notice_id").await?;
    util::exec(
        conn,
        "INSERT INTO sys_notice (notice_id, tenant_id, notice_title, notice_type, notice_content, status, remark, create_dept, create_by, create_time) \
         VALUES (CAST($1 AS bigint), '000000', $2, $3, convert_to($4, 'UTF8'), $5, $6, 103, 1, now())",
        &[
            util::opt(notice_id),
            util::opt(title),
            Some(text_of(&body, "notice_type").unwrap_or_else(|| "1".into())),
            Some(text_of(&body, "notice_content").unwrap_or_default()),
            Some(text_of(&body, "status").unwrap_or_else(|| "0".into())),
            text_of(&body, "remark"),
        ],
    ).await?;
    let row = util::one(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT {NOTICE_COLS} FROM sys_notice WHERE notice_id = CAST($1 AS bigint)) t"), &[util::opt(notice_id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn notice_update(State(state): State<AppState>, headers: HeaderMap, Path(notice_id): Path<i64>, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let Some(current) = util::one(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT {NOTICE_COLS} FROM sys_notice WHERE notice_id = CAST($1 AS bigint)) t"), &[util::opt(notice_id)]).await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let cur = |k: &str| current.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    util::exec(
        conn,
        "UPDATE sys_notice SET notice_title = $2, notice_type = $3, notice_content = convert_to($4, 'UTF8'), status = $5, remark = $6, update_time = now() WHERE notice_id = CAST($1 AS bigint)",
        &[
            util::opt(notice_id),
            Some(text_of(&body, "notice_title").unwrap_or_else(|| cur("notice_title"))),
            Some(text_of(&body, "notice_type").unwrap_or_else(|| cur("notice_type"))),
            Some(text_of(&body, "notice_content").unwrap_or_else(|| cur("notice_content"))),
            Some(text_of(&body, "status").unwrap_or_else(|| cur("status"))),
            Some(text_of(&body, "remark").unwrap_or_else(|| cur("remark"))),
        ],
    ).await?;
    let row = util::one(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT {NOTICE_COLS} FROM sys_notice WHERE notice_id = CAST($1 AS bigint)) t"), &[util::opt(notice_id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn notice_remove(State(state): State<AppState>, headers: HeaderMap, Path(notice_id): Path<i64>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(&mut conn, "DELETE FROM sys_notice WHERE notice_id = CAST($1 AS bigint)", &[util::opt(notice_id)]).await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}

// ==================== 文件存储记录（OSS） ====================
pub async fn oss_list(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "(CAST($1 AS text) IS NULL OR original_name ILIKE '%' || $1 || '%' OR file_name ILIKE '%' || $1 || '%' OR url ILIKE '%' || $1 || '%' OR service ILIKE '%' || $1 || '%')";
    let total = util::scalar(&mut conn, &format!("SELECT COUNT(*)::text FROM sys_oss WHERE {FILTER}"), &[kw.clone()])
        .await?.unwrap_or_else(|| "0".into()).parse::<i64>().unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT oss_id, file_name, original_name, file_suffix, url, service, create_time FROM sys_oss WHERE {FILTER} ORDER BY oss_id DESC LIMIT CAST($2 AS bigint) OFFSET CAST($3 AS bigint)) t"
    );
    let items = util::rows(&mut conn, &sql, &[kw, util::opt(page_size), util::opt((page - 1) * page_size)]).await?;
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))))
}

pub async fn oss_create(State(state): State<AppState>, headers: HeaderMap, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let (Some(file_name), Some(original)) = (text_of(&body, "file_name"), text_of(&body, "original_name")) else {
        return Err(util::bad(locale, "bill.required"));
    };
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let oss_id = util::next_id(conn, "sys_oss", "oss_id").await?;
    util::exec(
        conn,
        "INSERT INTO sys_oss (oss_id, tenant_id, file_name, original_name, file_suffix, url, service, create_dept, create_by, create_time) \
         VALUES (CAST($1 AS bigint), '000000', $2, $3, $4, $5, $6, 103, 1, now())",
        &[
            util::opt(oss_id),
            util::opt(file_name),
            util::opt(original),
            Some(text_of(&body, "file_suffix").unwrap_or_default()),
            Some(text_of(&body, "url").unwrap_or_default()),
            Some(text_of(&body, "service").unwrap_or_else(|| "local".into())),
        ],
    ).await?;
    let row = util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT oss_id, file_name, original_name, file_suffix, url, service, create_time FROM sys_oss WHERE oss_id = CAST($1 AS bigint)) t", &[util::opt(oss_id)]).await?.unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn oss_remove(State(state): State<AppState>, headers: HeaderMap, Path(oss_id): Path<i64>, Query(query): Query<ListQuery>) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let affected = util::exec(&mut conn, "DELETE FROM sys_oss WHERE oss_id = CAST($1 AS bigint)", &[util::opt(oss_id)]).await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}
