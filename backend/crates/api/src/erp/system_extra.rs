//! Wave 0 余项：岗位（sys_post）、通知公告（sys_notice，内容为 bytea 以 UTF-8 文本存取）、文件存储记录（sys_oss）。
//! 三张表均无 del_flag，删除为物理删除；接口仅 admin 可访问（`/api/v1/system/*` 默认规则）。

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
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

pub async fn post_create(State(state): State<AppState>, headers: HeaderMap, Extension(auth): Extension<AuthContext>, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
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
         VALUES (CAST($1 AS bigint), $9, CAST($2 AS bigint), $3, $4, $5, CAST($6 AS int), $7, $8, 103, 1, now())",
        &[
            util::opt(post_id),
            util::opt(int_of(&body, "dept_id").unwrap_or(0)),
            util::opt(code),
            text_of(&body, "post_category"),
            util::opt(name),
            util::opt(int_of(&body, "post_sort").unwrap_or(0)),
            Some(text_of(&body, "status").unwrap_or_else(|| "0".to_string())),
            text_of(&body, "remark"),
            util::opt(&auth.tenant_id),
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

pub async fn notice_create(State(state): State<AppState>, headers: HeaderMap, Extension(auth): Extension<AuthContext>, Query(query): Query<ListQuery>, Json(body): Json<Value>) -> ApiResult<Value> {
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
         VALUES (CAST($1 AS bigint), $7, $2, $3, convert_to($4, 'UTF8'), $5, $6, 103, 1, now())",
        &[
            util::opt(notice_id),
            util::opt(title),
            Some(text_of(&body, "notice_type").unwrap_or_else(|| "1".into())),
            Some(text_of(&body, "notice_content").unwrap_or_default()),
            Some(text_of(&body, "status").unwrap_or_else(|| "0".into())),
            text_of(&body, "remark"),
            util::opt(&auth.tenant_id),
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

// ==================== 文件存储记录（OSS）：元数据 + 本地二进制上传/下载 ====================

use serde::Deserialize;

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OssUploadQuery {
    pub lang: Option<String>,
    pub file_name: Option<String>,
    pub original_name: Option<String>,
}

fn oss_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(
        std::env::var("HEDE_ERP_OSS_DIR").unwrap_or_else(|_| "data/oss".to_string()),
    )
}

fn sanitize_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') { ch } else { '_' })
        .take(80)
        .collect();
    if cleaned.trim_matches('.').is_empty() {
        "file".to_string()
    } else {
        cleaned
    }
}

fn suffix_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| {
            ext.chars()
                .filter(|ch| ch.is_ascii_alphanumeric())
                .collect::<String>()
                .to_lowercase()
                .chars()
                .take(10)
                .collect()
        })
        .unwrap_or_default()
}

fn percent_encode(raw: &str) -> String {
    let mut out = String::new();
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

const OSS_ROW_FIELDS: &str = "oss_id, file_name, original_name, file_suffix, url, service, create_time";

pub async fn oss_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let (page, page_size) = query.paging();
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    const FILTER: &str = "tenant_id = $1 AND (CAST($2 AS text) IS NULL OR original_name ILIKE '%' || $2 || '%' \
        OR file_name ILIKE '%' || $2 || '%' OR url ILIKE '%' || $2 || '%' OR service ILIKE '%' || $2 || '%')";
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM sys_oss WHERE {FILTER}"),
        &[util::opt(&auth.tenant_id), kw.clone()],
    )
    .await?
    .unwrap_or_else(|| "0".into())
    .parse::<i64>()
    .unwrap_or(0);
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {OSS_ROW_FIELDS} FROM sys_oss WHERE {FILTER} \
         ORDER BY oss_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t"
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
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "page": page, "page_size": page_size }))))
}

pub async fn oss_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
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
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, $7, 103, CAST($8 AS bigint), now())",
        &[
            util::opt(oss_id),
            util::opt(&auth.tenant_id),
            util::opt(file_name),
            util::opt(original),
            Some(text_of(&body, "file_suffix").unwrap_or_default()),
            Some(text_of(&body, "url").unwrap_or_default()),
            Some(text_of(&body, "service").unwrap_or_else(|| "local".into())),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {OSS_ROW_FIELDS} FROM sys_oss WHERE oss_id = CAST($1 AS bigint)) t"),
        &[util::opt(oss_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn oss_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<OssUploadQuery>,
    body: Bytes,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    if body.is_empty() {
        return Err(util::bad(locale, "bill.required"));
    }
    if body.len() > 20 * 1024 * 1024 {
        return Err(util::bad(locale, "sys.upload_too_large"));
    }
    let original = query
        .original_name
        .or_else(|| query.file_name.clone())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "file.bin".to_string());
    let ext = suffix_of(&original);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let oss_id = util::next_id(conn, "sys_oss", "oss_id").await?;
    let stored_name = format!("{}_{}", oss_id, sanitize_name(&original));
    let storage = crate::minio::storage_mode();
    if storage == "minio" {
        crate::minio::put_object(&stored_name, &body)
            .await
            .map_err(|err| ApiError::from(hede_ERP_common::AppError::Internal(err)))?;
    } else {
        let dir = oss_dir();
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|err| ApiError::from(hede_ERP_common::AppError::Internal(err.to_string())))?;
        let file_path = dir.join(&stored_name);
        tokio::fs::write(&file_path, &body)
            .await
            .map_err(|err| ApiError::from(hede_ERP_common::AppError::Internal(err.to_string())))?;
    }
    let url = format!("/api/v1/system/oss-files/download/{oss_id}");
    util::exec(
        conn,
        "INSERT INTO sys_oss (oss_id, tenant_id, file_name, original_name, file_suffix, url, service, ext1, create_dept, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, $9, $7, 103, CAST($8 AS bigint), now())",
        &[
            util::opt(oss_id),
            util::opt(&auth.tenant_id),
            util::opt(&stored_name),
            util::opt(&original),
            util::opt(&ext),
            util::opt(&url),
            util::opt(&stored_name),
            util::opt(auth.user_id),
            util::opt(storage),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {OSS_ROW_FIELDS} FROM sys_oss WHERE oss_id = CAST($1 AS bigint)) t"),
        &[util::opt(oss_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    tx.commit().await?;
    let mut row = row;
    if let Value::Object(map) = &mut row {
        map.insert("file_size".to_string(), json!(body.len()));
    }
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn oss_download(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(oss_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> Result<Response, ApiError> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let Some(row) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT oss_id, original_name, file_name, ext1, service \
         FROM sys_oss WHERE oss_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(oss_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let service = row.get("service").and_then(Value::as_str).unwrap_or("");
    let stored = row
        .get("ext1")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or("");
    if (service != "local" && service != "minio") || stored.is_empty() || stored.contains('/') || stored.contains('\\') || stored.contains("..") {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let bytes = if service == "minio" {
        crate::minio::get_object(stored)
            .await
            .map_err(|_| util::not_found(locale, "bill.not_found"))?
    } else {
        let path = oss_dir().join(stored);
        match tokio::fs::read(&path).await {
            Ok(bytes) => bytes,
            Err(_) => return Err(util::not_found(locale, "bill.not_found")),
        }
    };
    let original = row
        .get("original_name")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or_else(|| row.get("file_name").and_then(Value::as_str))
        .unwrap_or("download.bin");
    let mut response_headers = HeaderMap::new();
    response_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    let disposition = format!("attachment; filename*=UTF-8''{}", percent_encode(original));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        response_headers.insert(header::CONTENT_DISPOSITION, value);
    }
    let mut response = (StatusCode::OK, response_headers, bytes).into_response();
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

pub async fn oss_remove(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(oss_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let Some(row) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT oss_id, ext1, service FROM sys_oss \
         WHERE oss_id = CAST($1 AS bigint) AND tenant_id = $2) t",
        &[util::opt(oss_id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let affected = util::exec(
        &mut conn,
        "DELETE FROM sys_oss WHERE oss_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[util::opt(oss_id), util::opt(&auth.tenant_id)],
    )
    .await?;
    if affected == 0 {
        return Err(util::not_found(locale, "bill.not_found"));
    }
    let service = row.get("service").and_then(Value::as_str).unwrap_or("");
    if let Some(stored) = row.get("ext1").and_then(Value::as_str).filter(|value| !value.is_empty()) {
        if !stored.contains('/') && !stored.contains('\\') && !stored.contains("..") {
            if service == "local" {
                let _ = tokio::fs::remove_file(oss_dir().join(stored)).await;
            } else if service == "minio" {
                let _ = crate::minio::delete_object(stored).await;
            }
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1 }))))
}


pub async fn oss_storage_info(
    State(_state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> ApiResult<Value> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let mode = crate::minio::storage_mode();
    let (bucket, endpoint) = match crate::minio::MinioConfig::from_env() {
        Some(config) => (config.bucket, config.endpoint),
        None => (String::new(), String::new()),
    };
    Ok(Json(ApiEnvelope::ok(json!({
        "storage": mode,
        "bucket": bucket,
        "endpoint": endpoint,
        "ossDir": oss_dir().display().to_string(),
    }))))
}
