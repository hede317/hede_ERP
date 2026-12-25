//! Day 140：MES 设备域（/api/v1/mes/eq/*）真实数据库实现。
//! 覆盖设备台账查询/创建/更新/删除/汇总、IoT 绑定与最新遥测、点检与保养收尾、设备事件核验/恢复/转工单。

use axum::Json;
use chrono::Timelike;
use serde_json::{json, Map, Value};

use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

#[derive(Clone, Debug)]
struct Col {
    name: String,
    dt: String,
    nullable: bool,
    default: Option<String>,
    identity: bool,
}

fn qp(query: &str, key: &str) -> String {
    for part in query.split('&') {
        if let Some((k, v)) = part.split_once('=') {
            if k == key {
                return percent_decode(&v.replace('+', " "));
            }
        }
    }
    String::new()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn snake_case(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn stamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
        .to_string()
}

fn cast_type(dt: &str) -> &str {
    match dt {
        "ARRAY" => "text[]",
        "USER-DEFINED" => "text",
        "character" => "text",
        other => other,
    }
}

fn sql_value(v: &Value, dt: &str) -> Option<String> {
    match v {
        Value::Null => None,
        _ if dt == "json" || dt == "jsonb" => {
            if let Some(s) = v.as_str() {
                Some(s.to_string())
            } else {
                Some(v.to_string())
            }
        }
        _ if dt == "ARRAY" => {
            if let Some(arr) = v.as_array() {
                let parts: Vec<String> = arr
                    .iter()
                    .map(|x| match x {
                        Value::String(s) => s.replace('"', "\\\""),
                        other => other.to_string(),
                    })
                    .collect();
                Some(format!("{{{}}}", parts.join(",")))
            } else {
                Some(v.to_string())
            }
        }
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        other => Some(other.to_string()),
    }
}

async fn load_cols(conn: &mut sqlx::PgConnection, table: &str) -> Result<Vec<Col>, ApiError> {
    let rows: Vec<(String, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT column_name, data_type, is_nullable, column_default, is_identity \
         FROM information_schema.columns WHERE table_schema = 'public' AND table_name = $1 \
         ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(name, dt, nullable, default, identity)| Col {
            name,
            dt,
            nullable: nullable == "YES",
            default,
            identity: identity == "YES",
        })
        .collect())
}

fn has_col(cols: &[Col], name: &str) -> bool {
    cols.iter().any(|c| c.name == name)
}

fn col_of<'a>(cols: &'a [Col], name: &str) -> Option<&'a Col> {
    cols.iter().find(|c| c.name == name)
}

fn dt_of<'a>(cols: &'a [Col], name: &str) -> &'a str {
    col_of(cols, name).map(|c| c.dt.as_str()).unwrap_or("text")
}

fn is_numeric_dt(dt: &str) -> bool {
    dt.contains("int") || dt.contains("numeric") || dt.contains("decimal") || dt.contains("double") || dt.contains("real")
}

fn pk_cond(pk: &str, cols: &[Col], idx: usize) -> String {
    let num = col_of(cols, pk).map(|c| is_numeric_dt(&c.dt)).unwrap_or(true);
    if num {
        format!("{} = CAST(${} AS bigint)", pk, idx)
    } else {
        format!("{} = CAST(${} AS varchar)", pk, idx)
    }
}

fn pk_is_auto(col: &Col) -> bool {
    col.identity
        || col
            .default
            .as_deref()
            .map(|d| d.to_ascii_lowercase().contains("nextval"))
            .unwrap_or(false)
}

async fn fetch_pk(
    conn: &mut sqlx::PgConnection,
    table: &str,
    pk: &str,
    cols: &[Col],
    id: &str,
    tenant: &str,
) -> Result<Option<Value>, ApiError> {
    let mut wh = vec![pk_cond(pk, cols, 1)];
    let mut params = vec![util::opt(id)];
    if has_col(cols, "tenant_id") {
        params.push(util::opt(tenant));
        wh.push(format!("tenant_id = CAST(${} AS varchar)", params.len()));
    }
    if has_col(cols, "del_flag") {
        wh.push("COALESCE(del_flag, '0') = '0'".into());
    }
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE {}) t",
        table,
        wh.join(" AND ")
    );
    util::one(&mut *conn, &sql, &params).await.map_err(ApiError::from)
}

async fn list_rows(
    conn: &mut sqlx::PgConnection,
    table: &str,
    pk: &str,
    cols: &[Col],
    query: &str,
    keyword_cols: &[&str],
    fixed: &[(&str, String)],
) -> Result<Value, ApiError> {
    let mut wh: Vec<String> = Vec::new();
    let mut params: Vec<Option<String>> = Vec::new();
    if has_col(cols, "tenant_id") {
        params.push(util::opt(tenant_from_fixed(fixed)));
        wh.push(format!("tenant_id = CAST(${} AS varchar)", params.len()));
    }
    if has_col(cols, "del_flag") {
        wh.push("COALESCE(del_flag, '0') = '0'".to_string());
    }
    for (c, v) in fixed {
        if *c == "__tenant__" || v.is_empty() || !has_col(cols, c) {
            continue;
        }
        params.push(util::opt(v));
        wh.push(format!("CAST({} AS text) = ${}", c, params.len()));
    }
    let skip = [
        "lang", "page", "pageNum", "pageNum", "pageSize", "page_size", "keyword", "sort", "sortBy", "orderBy",
        "orderDir", "order", "total", "ids", "__tenant__",
    ];
    for part in query.split('&') {
        let Some((k, v)) = part.split_once('=') else { continue };
        if v.is_empty() || skip.contains(&k) {
            continue;
        }
        let sn = snake_case(k);
        if !has_col(cols, &sn) || sn == "tenant_id" || sn == "del_flag" || sn == "create_time" {
            continue;
        }
        let val = percent_decode(&v.replace('+', " "));
        params.push(Some(val));
        wh.push(format!("CAST({} AS text) = ${}", sn, params.len()));
    }
    let kw = {
        let raw = qp(query, "keyword");
        percent_decode(&raw.replace('+', " ")).trim().to_string()
    };
    if !kw.is_empty() {
        let cand: Vec<&str> = keyword_cols.iter().copied().filter(|c| has_col(cols, c)).collect();
        if !cand.is_empty() {
            params.push(util::opt(&kw));
            let n = params.len();
            let ors: Vec<String> = cand
                .iter()
                .map(|c| format!("COALESCE({}::text, '') ILIKE '%' || ${} || '%'", c, n))
                .collect();
            wh.push(format!("({})", ors.join(" OR ")));
        }
    }
    let where_sql = if wh.is_empty() { "1=1".to_string() } else { wh.join(" AND ") };
    let page: i64 = qp(query, "pageNum").parse().ok().or_else(|| qp(query, "page").parse().ok()).unwrap_or(1).max(1);
    let size: i64 = qp(query, "pageSize").parse().ok().or_else(|| qp(query, "page_size").parse().ok()).unwrap_or(500).clamp(1, 500);
    let total_sql = format!("SELECT COUNT(*)::text FROM {} WHERE {}", table, where_sql);
    let total: i64 = util::scalar(&mut *conn, &total_sql, &params)
        .await
        .ok()
        .flatten()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut dparams = params.clone();
    dparams.push(util::opt(size));
    let limit_idx = dparams.len();
    dparams.push(util::opt((page - 1) * size));
    let offset_idx = dparams.len();
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE {} ORDER BY {} DESC LIMIT CAST(${} AS bigint) OFFSET CAST(${} AS bigint)) t",
        table, where_sql, pk, limit_idx, offset_idx
    );
    let items = util::rows(&mut *conn, &sql, &dparams).await.map_err(ApiError::from)?;
    Ok(json!({ "items": items, "total": total, "pageNum": page, "pageSize": size }))
}

fn tenant_from_fixed(fixed: &[(&str, String)]) -> String {
    fixed
        .iter()
        .find(|(c, _)| *c == "__tenant__")
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

async fn insert_row(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    table: &str,
    pk: &str,
    cols: &[Col],
    body: &Value,
) -> Result<Value, ApiError> {
    let obj = body.as_object().cloned().unwrap_or_default();
    let mut provided: Vec<(String, Value)> = Vec::new();
    for (k, v) in &obj {
        let sn = snake_case(k);
        if v.is_null() || sn == pk || !has_col(cols, &sn) {
            continue;
        }
        if matches!(sn.as_str(), "tenant_id" | "create_by" | "create_dept" | "create_time" | "update_by" | "update_time") {
            continue;
        }
        if provided.iter().any(|(n, _)| *n == sn) {
            continue;
        }
        provided.push((sn, v.clone()));
    }
    let pk_col = col_of(cols, pk).ok_or_else(|| util::bad(Locale::Zh, "gen.column_invalid"))?;
    let explicit_pk: Option<Value> = obj
        .iter()
        .find(|(k, _)| snake_case(k) == pk)
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_null());
    let auto_pk = pk_is_auto(pk_col) || pk_col.default.is_some();
    let mut pk_fetch: Option<String> = None;
    if explicit_pk.is_none() {
        if auto_pk {
            pk_fetch = Some("RETURNING".into());
        } else if is_numeric_dt(&pk_col.dt) {
            let id = util::next_id(&mut *conn, table, pk).await?;
            provided.push((pk.to_string(), json!(id)));
            pk_fetch = Some(id.to_string());
        } else {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", pk)));
        }
    } else if let Some(v) = &explicit_pk {
        if let Some(s) = sql_value(v, &pk_col.dt) {
            pk_fetch = Some(s);
            provided.push((pk.to_string(), v.clone()));
        }
    }
    for c in cols {
        if c.name == pk || c.identity || c.default.is_some() || provided.iter().any(|(n, _)| *n == c.name) {
            continue;
        }
        if matches!(c.name.as_str(), "tenant_id" | "create_by" | "create_dept" | "create_time" | "update_by" | "update_time" | "del_flag") {
            continue;
        }
        if c.dt.contains("timestamp") && (c.name == "create_time" || c.name == "update_time" || !c.nullable) {
            provided.push((c.name.clone(), json!("__NOW__")));
            continue;
        }
        if !c.nullable {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", c.name)));
        }
    }
    if has_col(cols, "del_flag") && !provided.iter().any(|(n, _)| n == "del_flag") {
        provided.push(("del_flag".into(), json!("0")));
    }
    let mut names: Vec<String> = Vec::new();
    let mut ph: Vec<String> = Vec::new();
    let mut binds: Vec<String> = Vec::new();
    for (name, v) in &provided {
        let dt = dt_of(cols, name);
        if v.as_str() == Some("__NOW__") {
            names.push(name.clone());
            ph.push("now()".into());
            continue;
        }
        if v.as_str() == Some("__TODAY__") {
            names.push(name.clone());
            ph.push("CURRENT_DATE".into());
            continue;
        }
        if let Some(s) = sql_value(v, dt) {
            names.push(name.clone());
            binds.push(s);
            ph.push(format!("CAST(${} AS {})", binds.len(), cast_type(dt)));
        }
    }
    if has_col(cols, "tenant_id") && !names.iter().any(|n| n == "tenant_id") {
        let idx = binds.len() + 1;
        let dt = cast_type(dt_of(cols, "tenant_id")).to_string();
        names.push("tenant_id".into());
        binds.push(auth.tenant_id.clone());
        ph.push(format!("CAST(${} AS {})", idx, dt));
    }
    let auto_cols: [(&str, Option<String>, bool); 4] = [
        ("create_by", Some(auth.user_id.to_string()), false),
        ("create_dept", Some(auth.user_id.to_string()), false),
        ("create_time", None, true),
        ("update_time", None, true),
    ];
    for (name, val, now) in auto_cols {
        if has_col(cols, name) && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
            if now {
                ph.push("now()".into());
            } else if let Some(v) = val {
                binds.push(v);
                ph.push(format!("CAST(${} AS {})", binds.len(), cast_type(dt_of(cols, name))));
            }
        }
    }
    if has_col(cols, "update_by") && !names.iter().any(|n| n == "update_by") {
        names.push("update_by".into());
        binds.push(auth.user_id.to_string());
        ph.push(format!("CAST(${} AS {})", binds.len(), cast_type(dt_of(cols, "update_by"))));
    }
    let sql = format!("INSERT INTO {} ({}) VALUES ({})", table, names.join(", "), ph.join(", "));
    if pk_fetch.as_deref() == Some("RETURNING") {
        let ret_sql = format!("{} RETURNING {}::text", sql, pk);
        let mut q = sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(ret_sql));
        for b in &binds {
            q = q.bind(b.clone());
        }
        let id = q.fetch_one(&mut *conn).await?;
        return fetch_pk(conn, table, pk, cols, &id, &auth.tenant_id)
            .await?
            .ok_or_else(|| ApiError::from(sqlx::Error::RowNotFound));
    }
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
    for b in &binds {
        q = q.bind(b.clone());
    }
    q.execute(&mut *conn).await?;
    let id = pk_fetch.unwrap_or_default();
    fetch_pk(conn, table, pk, cols, &id, &auth.tenant_id)
        .await?
        .ok_or_else(|| ApiError::from(sqlx::Error::RowNotFound))
}

async fn update_row(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    table: &str,
    pk: &str,
    cols: &[Col],
    id: &str,
    patch: &Value,
) -> Result<Value, ApiError> {
    let existing = fetch_pk(conn, table, pk, cols, id, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let obj = patch.as_object().cloned().unwrap_or_default();
    let mut sets: Vec<String> = Vec::new();
    let mut binds: Vec<String> = Vec::new();
    for (k, v) in &obj {
        let sn = snake_case(k);
        if sn == pk || !has_col(cols, &sn) {
            continue;
        }
        if matches!(sn.as_str(), "tenant_id" | "create_by" | "create_dept" | "create_time" | "update_by" | "update_time") {
            continue;
        }
        let dt = dt_of(cols, &sn);
        if v.is_null() {
            sets.push(format!("{} = NULL", sn));
        } else if v.as_str() == Some("__NOW__") {
            sets.push(format!("{} = now()", sn));
        } else if v.as_str() == Some("__TODAY__") {
            sets.push(format!("{} = CURRENT_DATE", sn));
        } else if let Some(s) = sql_value(v, dt) {
            binds.push(s);
            sets.push(format!("{} = CAST(${} AS {})", sn, binds.len(), cast_type(dt)));
        }
    }
    if has_col(cols, "update_by") {
        binds.push(auth.user_id.to_string());
        sets.push(format!(
            "update_by = CAST(${} AS {})",
            binds.len(),
            cast_type(dt_of(cols, "update_by"))
        ));
    }
    if has_col(cols, "update_time") {
        sets.push("update_time = now()".into());
    }
    if sets.is_empty() {
        return Ok(existing);
    }
    binds.push(id.to_string());
    let id_idx = binds.len();
    let mut wh = vec![pk_cond(pk, cols, id_idx)];
    if has_col(cols, "tenant_id") {
        binds.push(auth.tenant_id.clone());
        wh.push(format!("tenant_id = CAST(${} AS varchar)", binds.len()));
    }
    let sql = format!("UPDATE {} SET {} WHERE {}", table, sets.join(", "), wh.join(" AND "));
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
    for b in &binds {
        q = q.bind(b.clone());
    }
    q.execute(&mut *conn).await?;
    fetch_pk(conn, table, pk, cols, id, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn delete_row(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    table: &str,
    pk: &str,
    cols: &[Col],
    id: &str,
) -> Result<Value, ApiError> {
    let _ = fetch_pk(conn, table, pk, cols, id, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let mut binds: Vec<String> = vec![id.to_string()];
    let mut wh = vec![pk_cond(pk, cols, 1)];
    if has_col(cols, "tenant_id") {
        binds.push(auth.tenant_id.clone());
        wh.push(format!("tenant_id = CAST(${} AS varchar)", binds.len()));
    }
    let sql = if has_col(cols, "del_flag") {
        let sets = if has_col(cols, "update_time") {
            "del_flag = '1', update_time = now()"
        } else {
            "del_flag = '1'"
        };
        format!("UPDATE {} SET {} WHERE {}", table, sets, wh.join(" AND "))
    } else {
        format!("DELETE FROM {} WHERE {}", table, wh.join(" AND "))
    };
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
    for b in &binds {
        q = q.bind(b.clone());
    }
    q.execute(&mut *conn).await?;
    Ok(json!({ "deleted": 1, "id": id }))
}

fn obj_i64(body: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(v) = body.get(*k).and_then(util::value_as_i64) {
            return Some(v);
        }
    }
    None
}

fn obj_str(body: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = body.get(*k) {
            if let Some(s) = v.as_str() {
                if !s.trim().is_empty() {
                    return Some(s.trim().to_string());
                }
            }
        }
    }
    None
}

pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    if path.starts_with("/api/v1/app/pda/mes/") {
        let rel = path.trim_start_matches("/api/v1/app/pda/mes/");
        let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
        if segs.is_empty() {
            return None;
        }
        let mut conn = state.pool.acquire().await.ok()?;
        if segs[0] == "qc" {
            if segs.len() < 2 {
                return None;
            }
            return Some(pda_qc_handle(&mut conn, auth, method, &segs[1..], query, body).await);
        }
        return Some(pda_mes_handle(&mut conn, auth, method, &segs, query, body).await);
    }
    if !path.starts_with("/api/v1/mes/") {
        return None;
    }
    let rel = path.trim_start_matches("/api/v1/mes/");
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return None;
    }
    let mut conn = state.pool.acquire().await.ok()?;
    match segs[0] {
        "eq" => eq_handle(&mut conn, auth, method, &segs[1..], query, body).await,
        "dhr" => Some(dhr_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "dc" => Some(dc_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "flash" => Some(flash_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "label" => Some(label_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "lt" => Some(lt_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "ncr" => Some(ncr_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "release" => Some(release_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "sop" => Some(sop_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "tg" => Some(tg_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "spc" => Some(spc_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "pro" => Some(pro_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        "qc" => Some(qc_handle(&mut conn, auth, method, &segs[1..], query, body).await),
        _ => None,
    }
}

async fn eq_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    match segs.first().copied().unwrap_or("") {
        "equipment" => equipment_handle(conn, auth, method, segs, query, body).await,
        "incident" => incident_handle(conn, auth, method, segs, body).await,
        "maintenance-plan" => Some(maintenance_plan_handle(conn, auth, method, segs, query, body).await),
        "maintenance-record" => Some(maintenance_record_handle(conn, auth, method, segs, query, body).await),
        "patrol" => Some(patrol_handle(conn, auth, method, segs, query, body).await),
        "repair" => Some(repair_handle(conn, auth, method, segs, query, body).await),
        "repair-spare" => Some(repair_spare_handle(conn, auth, method, segs, query, body).await),
        "spare-part" => Some(spare_part_handle(conn, auth, method, segs, query, body).await),
        "spare-return" => Some(spare_return_handle(conn, auth, method, segs, query, body).await),
        "oee" => Some(oee_handle(conn, auth, method, segs, query, body).await),
        "health" => Some(health_handle(conn, auth, method, segs, query, body).await),
        _ => None,
    }
}

async fn equipment_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    Some(equipment_inner(conn, auth, method, segs, query, body).await)
}

async fn equipment_inner(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_equipment";
    let pk = "equipment_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.get(1).copied().unwrap_or("");
    // static collection routes
    if segs.len() == 2 && first == "list" && method == "GET" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["equipment_code", "equipment_name", "equipment_type", "location"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.len() == 2 && first == "summary" && method == "GET" {
        let rows = util::rows(
            conn,
            "SELECT json_build_object('status', COALESCE(status,'UNKNOWN'), 'count', COUNT(*))::text \
             FROM eq_equipment WHERE tenant_id = $1 AND COALESCE(del_flag,'0')='0' GROUP BY status ORDER BY status",
            &[util::opt(&auth.tenant_id)],
        )
        .await?;
        let total: i64 = rows
            .iter()
            .filter_map(|r| r.get("count").and_then(Value::as_i64))
            .sum();
        let by_status = rows;
        let active = by_status
            .iter()
            .find(|r| r.get("status").and_then(Value::as_str) == Some("ACTIVE"))
            .and_then(|r| r.get("count").and_then(Value::as_i64))
            .unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "total": total,
            "active": active,
            "byStatus": by_status
        }))));
    }
    if segs.len() == 2 && first == "workcenters" && method == "GET" {
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT DISTINCT workcenter_id, workcenter_code \
             FROM eq_equipment WHERE tenant_id = $1 AND COALESCE(del_flag,'0')='0' AND workcenter_id IS NOT NULL \
             ORDER BY workcenter_id) t",
            &[util::opt(&auth.tenant_id)],
        )
        .await?;
        let total = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total }))));
    }
    if segs.len() == 2 && first == "batchIotStatus" && method == "GET" {
        let bcols = load_cols(conn, "eq_iot_binding").await?;
        let data = list_rows(
            conn,
            "eq_iot_binding",
            "binding_id",
            &bcols,
            query,
            &["binding_id", "binding_state"],
            &[("__tenant__", auth.tenant_id.clone()), ("binding_state", "ACTIVE".into())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.len() == 2 && first == "export" && method == "POST" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            "pageSize=500",
            &["equipment_code", "equipment_name", "equipment_type", "location"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "fileName": "equipment.csv",
            "total": total,
            "items": data.get("items").cloned().unwrap_or_else(|| json!([]))
        }))));
    }
    // root /{equipmentId}
    if segs.len() == 2 && first == "list" {
        return Err(util::bad(Locale::Zh, "sys.bad_request"));
    }
    if segs.len() == 2 && first.chars().all(|c| c.is_ascii_digit()) && !first.is_empty() {
        match method {
            "GET" => {
                let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id)
                    .await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            "DELETE" => {
                let data = delete_row(conn, auth, table, pk, &cols, first).await?;
                return Ok(Json(ApiEnvelope::ok(data)));
            }
            _ => return Err(util::bad(Locale::Zh, "sys.bad_request")),
        }
    }
    if segs.len() == 1 {
        match method {
            "POST" => {
                let mut b = body.as_object().cloned().unwrap_or_default();
                if obj_str(body, &["equipmentName", "equipment_name"]).is_none() {
                    return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentName"));
                }
                if obj_str(body, &["equipmentCode", "equipment_code"]).is_none() {
                    let id = util::next_id(conn, table, pk).await?;
                    b.insert("equipmentCode".into(), json!(format!("EQ-{:05}", id)));
                }
                if obj_str(body, &["status"]).is_none() {
                    b.insert("status".into(), json!("ACTIVE"));
                }
                let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            "PUT" => {
                let id = obj_i64(body, &["equipmentId", "equipment_id", "id"])
                    .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"))?;
                let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            _ => return Err(util::bad(Locale::Zh, "sys.bad_request")),
        }
    }
    // /equipment/{equipmentId}/...
    if segs.len() >= 3 {
        let id = first;
        let action = segs[2];
        let existing = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if segs.len() == 3 && action == "iotStatus" && method == "GET" {
            let binding = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_iot_binding WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND binding_state='ACTIVE' ORDER BY create_time DESC NULLS LAST LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(id)],
            )
            .await?;
            let device = if let Some(dev_id) = binding
                .as_ref()
                .and_then(|b| b.get("iot_device_id").and_then(util::value_as_i64))
            {
                let dcols = load_cols(conn, "iot_device").await?;
                fetch_pk(conn, "iot_device", "device_id", &dcols, &dev_id.to_string(), &auth.tenant_id).await?
            } else {
                None
            };
            return Ok(Json(ApiEnvelope::ok(json!({
                "equipmentId": existing.get("equipment_id"),
                "bound": binding.is_some(),
                "binding": binding,
                "device": device
            }))));
        }
        if segs.len() == 3 && action == "iotLatest" && method == "GET" {
            let binding = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_iot_binding WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND binding_state='ACTIVE' ORDER BY create_time DESC NULLS LAST LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(id)],
            )
            .await?;
            let dev_id = binding
                .as_ref()
                .and_then(|b| b.get("iot_device_id"))
                .cloned()
                .unwrap_or(Value::Null);
            let latest = if let Some(n) = dev_id.as_i64() {
                util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT * FROM iot_device_data WHERE device_id=CAST($1 AS bigint) ORDER BY collect_time DESC NULLS LAST, data_id DESC LIMIT 1) t",
                    &[util::opt(n)],
                )
                .await?
            } else {
                None
            };
            return Ok(Json(ApiEnvelope::ok(json!({
                "equipmentId": existing.get("equipment_id"),
                "deviceId": dev_id,
                "latest": latest
            }))));
        }
        if segs.len() == 3 && action == "currentWorkOrder" && method == "GET" {
            let wo = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY mes_wo_id DESC LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(id)],
            )
            .await?;
            return Ok(Json(ApiEnvelope::ok(json!({
                "equipmentId": existing.get("equipment_id"),
                "workOrder": wo
            }))));
        }
        if segs.len() == 3 && action == "iotLink" && method == "PUT" {
            let dev = obj_i64(body, &["iotDeviceId", "iot_device_id", "deviceId"])
                .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing iotDeviceId"))?;
            let dcols = load_cols(conn, "iot_device").await?;
            let drow = fetch_pk(conn, "iot_device", "device_id", &dcols, &dev.to_string(), &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            util::exec(
                conn,
                "UPDATE eq_iot_binding SET binding_state='INACTIVE', effective_to=now(), update_time=now() \
                 WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND binding_state='ACTIVE'",
                &[util::opt(&auth.tenant_id), util::opt(id)],
            )
            .await?;
            let bcols = load_cols(conn, "eq_iot_binding").await?;
            let bid = format!("BND-{}-{}", id, stamp());
            let row = insert_row(
                conn,
                auth,
                "eq_iot_binding",
                "binding_id",
                &bcols,
                &json!({
                    "bindingId": bid,
                    "equipmentId": existing.get("equipment_id"),
                    "iotDeviceId": dev,
                    "bindingRole": obj_str(body, &["bindingRole", "binding_role"]).unwrap_or_else(|| "PRIMARY".into()),
                    "bindingState": "ACTIVE",
                    "effectiveFrom": null,
                    "version": 1,
                    "createdBy": auth.user_name,
                    "updatedBy": auth.user_name
                }),
            )
            .await?;
            let eq = update_row(conn, auth, table, pk, &cols, id, &json!({ "iotDeviceId": dev })).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "equipment": eq, "binding": row, "device": drow }))));
        }
        if segs.len() == 3 && action == "inspect" && method == "POST" {
            let icols = load_cols(conn, "eq_inspection_record").await?;
            let results = match body.get("results") {
                Some(v) if v.is_string() => v.as_str().unwrap().to_string(),
                Some(v) => v.to_string(),
                None => "{}".into(),
            };
            let record = insert_row(
                conn,
                auth,
                "eq_inspection_record",
                "record_id",
                &icols,
                &json!({
                    "equipmentId": existing.get("equipment_id"),
                    "stationCode": obj_str(body, &["stationCode", "station_code"]).unwrap_or_default(),
                    "inspectorId": auth.user_id,
                    "inspectorName": obj_str(body, &["inspectorName", "inspector_name"]).unwrap_or_else(|| auth.user_name.clone()),
                    "inspectTime": null,
                    "results": results,
                    "overallPass": obj_str(body, &["overallPass", "overall_pass"]).unwrap_or_else(|| "1".into()),
                    "remark": obj_str(body, &["remark"]).unwrap_or_default()
                }),
            )
            .await?;
            let _ = update_row(conn, auth, table, pk, &cols, id, &json!({ "lastInspection": body })).await?;
            return Ok(Json(ApiEnvelope::ok(record)));
        }
        if segs.len() == 3 && action == "finishMaintenance" && method == "PUT" {
            let rid = obj_i64(body, &["recordId", "record_id"]);
            let mcols = load_cols(conn, "eq_maintenance_record").await?;
            let rec = if let Some(r) = rid {
                update_row(
                    conn,
                    auth,
                    "eq_maintenance_record",
                    "record_id",
                    &mcols,
                    &r.to_string(),
                    &json!({
                        "result": obj_str(body, &["result"]).unwrap_or_else(|| "COMPLETED".into()),
                        "executeTime": null,
                        "remark": obj_str(body, &["remark"]).unwrap_or_default()
                    }),
                )
                .await?
            } else {
                let latest = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_maintenance_record WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY record_id DESC LIMIT 1) t",
                    &[util::opt(&auth.tenant_id), util::opt(id)],
                )
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                let ridv = latest.get("record_id").and_then(util::value_as_i64).unwrap_or(0);
                update_row(
                    conn,
                    auth,
                    "eq_maintenance_record",
                    "record_id",
                    &mcols,
                    &ridv.to_string(),
                    &json!({ "result": obj_str(body, &["result"]).unwrap_or_else(|| "COMPLETED".into()) }),
                )
                .await?
            };
            let eq = update_row(
                conn,
                auth,
                table,
                pk,
                &cols,
                id,
                &json!({ "status": "ACTIVE", "lastInspection": body }),
            )
            .await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "equipment": eq, "record": rec }))));
        }
        if segs.len() == 3 && action == "bindings" {
            let bcols = load_cols(conn, "eq_iot_binding").await?;
            if method == "GET" {
                let data = list_rows(
                    conn,
                    "eq_iot_binding",
                    "binding_id",
                    &bcols,
                    query,
                    &["binding_id", "binding_state"],
                    &[("__tenant__", auth.tenant_id.clone()), ("equipment_id", id.to_string())],
                )
                .await?;
                return Ok(Json(ApiEnvelope::ok(data)));
            }
            if method == "POST" {
                let dev = obj_i64(body, &["iotDeviceId", "iot_device_id", "deviceId"])
                    .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing iotDeviceId"))?;
                let bid = obj_str(body, &["bindingId", "binding_id"]).unwrap_or_else(|| format!("BND-{}-{}", id, stamp()));
                let row = insert_row(
                    conn,
                    auth,
                    "eq_iot_binding",
                    "binding_id",
                    &bcols,
                    &json!({
                        "bindingId": bid,
                        "equipmentId": existing.get("equipment_id"),
                        "iotDeviceId": dev,
                        "bindingRole": obj_str(body, &["bindingRole", "binding_role"]).unwrap_or_else(|| "PRIMARY".into()),
                        "bindingState": "ACTIVE",
                        "version": 1,
                        "createdBy": auth.user_name,
                        "updatedBy": auth.user_name
                    }),
                )
                .await?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
        }
        if segs.len() == 5 && action == "bindings" && segs[4] == "unbind" && method == "POST" {
            let bid = segs[3];
            let bcols = load_cols(conn, "eq_iot_binding").await?;
            let binding = fetch_pk(conn, "eq_iot_binding", "binding_id", &bcols, bid, &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let beq = binding.get("equipment_id").and_then(util::value_as_i64).unwrap_or(0);
            if beq != existing.get("equipment_id").and_then(util::value_as_i64).unwrap_or(-1) {
                return Err(util::not_found(Locale::Zh, "bill.not_found"));
            }
            let updated = update_row(
                conn,
                auth,
                "eq_iot_binding",
                "binding_id",
                &bcols,
                bid,
                &json!({ "bindingState": "UNBOUND", "effectiveTo": null, "updatedBy": auth.user_name }),
            )
            .await?;
            let acols = load_cols(conn, "eq_iot_binding_audit").await?;
            let audit = insert_row(
                conn,
                auth,
                "eq_iot_binding_audit",
                "audit_id",
                &acols,
                &json!({
                    "auditId": format!("AUD-B-{}", stamp()),
                    "requestId": format!("REQ-{}", stamp()),
                    "payloadHash": "manual",
                    "bindingId": bid,
                    "actionType": "UNBIND",
                    "operatorId": auth.user_id.to_string(),
                    "reason": obj_str(body, &["reason"]).unwrap_or_else(|| "manual unbind".into())
                }),
            )
            .await?;
            let dev_id = binding.get("iot_device_id").and_then(util::value_as_i64);
            if dev_id.is_some() && existing.get("iot_device_id").and_then(util::value_as_i64) == dev_id {
                let _ = update_row(conn, auth, table, pk, &cols, id, &json!({ "iotDeviceId": null })).await?;
            }
            return Ok(Json(ApiEnvelope::ok(json!({ "binding": updated, "audit": audit }))));
        }
        if segs.len() == 3 && action == "incidents" && method == "GET" {
            let icols = load_cols(conn, "eq_equipment_incident").await?;
            let data = list_rows(
                conn,
                "eq_equipment_incident",
                "incident_id",
                &icols,
                query,
                &["incident_id", "alert_message", "work_order_state", "recovery_state"],
                &[("__tenant__", auth.tenant_id.clone()), ("equipment_id", existing.get("equipment_id").and_then(util::value_as_i64).unwrap_or(0).to_string())],
            )
            .await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn incident_audit(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    incident: &str,
    action: &str,
    evidence: &str,
) -> Result<Value, ApiError> {
    let cols = load_cols(conn, "eq_equipment_recovery_audit").await?;
    insert_row(
        conn,
        auth,
        "eq_equipment_recovery_audit",
        "audit_id",
        &cols,
        &json!({
            "auditId": format!("AUD-I-{}-{}", stamp(), &action.chars().take(4).collect::<String>()),
            "incidentId": incident,
            "requestId": format!("REQ-{}", stamp()),
            "payloadHash": "manual",
            "actionType": action,
            "operatorId": auth.user_id.to_string(),
            "evidence": evidence
        }),
    )
    .await
}

async fn incident_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    body: &Value,
) -> Option<ApiResult<Value>> {
    Some(incident_inner(conn, auth, method, segs, body).await)
}

async fn incident_inner(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_equipment_incident";
    let pk = "incident_id";
    let cols = load_cols(conn, table).await?;
    let id = segs.get(1).copied().unwrap_or("");
    if id.is_empty() {
        return Err(util::bad(Locale::Zh, "sys.bad_request"));
    }
    let existing = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let action = segs.get(2).copied().unwrap_or("");
    if segs.len() == 2 && method == "GET" {
        return Ok(Json(ApiEnvelope::ok(existing)));
    }
    if method != "POST" || segs.len() != 3 {
        return Err(util::bad(Locale::Zh, "sys.bad_request"));
    }
    let version = existing.get("version").and_then(util::value_as_i64).unwrap_or(0) + 1;
    match action {
        "verify" => {
            if existing.get("verification_passed").and_then(Value::as_str) == Some("1") {
                return Ok(Json(ApiEnvelope::ok(existing)));
            }
            let evidence = obj_str(body, &["evidence", "verificationEvidence", "verification_evidence"])
                .unwrap_or_else(|| "verified".into());
            let row = update_row(
                conn,
                auth,
                table,
                pk,
                &cols,
                id,
                &json!({
                    "verificationPassed": "1",
                    "verificationEvidence": evidence,
                    "verifiedBy": auth.user_name,
                    "resumedBy": null,
                    "version": version
                }),
            )
            .await?;
            let audit = incident_audit(conn, auth, id, "VERIFY", &evidence).await?;
            Ok(Json(ApiEnvelope::ok(json!({ "incident": row, "audit": audit }))))
        }
        "resume" => {
            if existing.get("verification_passed").and_then(Value::as_str) != Some("1") {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "incident not verified"));
            }
            let row = update_row(
                conn,
                auth,
                table,
                pk,
                &cols,
                id,
                &json!({
                    "recoveryState": "RESUMED",
                    "resumedBy": auth.user_name,
                    "version": version
                }),
            )
            .await?;
            if let Some(eq) = existing.get("equipment_id").and_then(util::value_as_i64) {
                let ecols = load_cols(conn, "eq_equipment").await?;
                let _ = update_row(conn, auth, "eq_equipment", "equipment_id", &ecols, &eq.to_string(), &json!({ "status": "ACTIVE" })).await?;
            }
            let audit = incident_audit(conn, auth, id, "RESUME", &obj_str(body, &["evidence"]).unwrap_or_else(|| "resumed".into())).await?;
            Ok(Json(ApiEnvelope::ok(json!({ "incident": row, "audit": audit }))))
        }
        "work-order" => {
            if let Some(wid) = existing.get("mes_wo_id").and_then(util::value_as_i64) {
                if wid > 0 {
                    let wcols = load_cols(conn, "pro_work_order").await?;
                    let wo = fetch_pk(conn, "pro_work_order", "mes_wo_id", &wcols, &wid.to_string(), &auth.tenant_id).await?;
                    return Ok(Json(ApiEnvelope::ok(json!({ "incident": existing, "workOrder": wo, "created": false }))));
                }
            }
            let wcols = load_cols(conn, "pro_work_order").await?;
            let wo_id = util::next_id(conn, "pro_work_order", "mes_wo_id").await?;
            let wo_no = obj_str(body, &["woNo", "wo_no"]).unwrap_or_else(|| format!("WO-INC-{}", id));
            let mut wo_body = Map::new();
            wo_body.insert("mesWoId".into(), json!(wo_id));
            wo_body.insert("woNo".into(), json!(wo_no));
            wo_body.insert("equipmentId".into(), existing.get("equipment_id").cloned().unwrap_or(Value::Null));
            wo_body.insert("woStatus".into(), json!("DRAFT"));
            wo_body.insert("sourceType".into(), json!("EQ_INCIDENT"));
            wo_body.insert("remark".into(), json!(format!("incident {}", id)));
            for k in ["materialId", "materialCode", "materialName", "plannedQty"] {
                if let Some(v) = body.get(k) {
                    wo_body.insert(k.into(), v.clone());
                }
            }
            let wo = insert_row(conn, auth, "pro_work_order", "mes_wo_id", &wcols, &Value::Object(wo_body)).await?;
            let row = update_row(
                conn,
                auth,
                table,
                pk,
                &cols,
                id,
                &json!({
                    "mesWoId": wo_id,
                    "workOrderState": "CREATED",
                    "version": version
                }),
            )
            .await?;
            let audit = incident_audit(conn, auth, id, "WORK_ORDER", &wo_no).await?;
            Ok(Json(ApiEnvelope::ok(json!({ "incident": row, "workOrder": wo, "created": true, "audit": audit }))))
        }
        _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
    }
}

async fn maintenance_plan_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_maintenance_plan";
    let pk = "plan_id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    if segs.len() == 2 && action == "list" && method == "GET" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["plan_name", "maintenance_type", "responsible_name"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.len() == 2 && action == "export" && method == "POST" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            "pageSize=500",
            &["plan_name", "maintenance_type"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "fileName": "maintenance-plan.csv",
            "total": total,
            "items": data.get("items").cloned().unwrap_or_else(|| json!([]))
        }))));
    }
    if segs.len() == 2 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
        return match method {
            "GET" => {
                let row = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
                    .await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            "DELETE" => {
                let row = delete_row(conn, auth, table, pk, &cols, action).await?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
        };
    }
    if segs.len() == 1 {
        return match method {
            "POST" => {
                let mut b = body.as_object().cloned().unwrap_or_default();
                if obj_str(body, &["planName", "plan_name"]).is_none() {
                    return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing planName"));
                }
                if obj_i64(body, &["equipmentId", "equipment_id"]).is_none() {
                    return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"));
                }
                if obj_str(body, &["maintenanceType", "maintenance_type"]).is_none() {
                    b.insert("maintenanceType".into(), json!("ROUTINE"));
                }
                if obj_str(body, &["status"]).is_none() {
                    b.insert("status".into(), json!("ACTIVE"));
                }
                if obj_i64(body, &["cycleDays", "cycle_days"]).is_none() {
                    b.insert("cycleDays".into(), json!(30));
                }
                let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            "PUT" => {
                let id = obj_i64(body, &["planId", "plan_id", "id"])
                    .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing planId"))?;
                let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
        };
    }
    // POST /maintenance-plan/{planId}/complete
    if segs.len() == 3 && segs[2] == "complete" && method == "POST" {
        let plan = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let rcols = load_cols(conn, "eq_maintenance_record").await?;
        let record = insert_row(
            conn,
            auth,
            "eq_maintenance_record",
            "record_id",
            &rcols,
            &json!({
                "planId": plan.get("plan_id"),
                "equipmentId": plan.get("equipment_id"),
                "maintenanceType": obj_str(body, &["maintenanceType", "maintenance_type"])
                    .or_else(|| plan.get("maintenance_type").and_then(Value::as_str).map(|s| s.to_string()))
                    .unwrap_or_else(|| "ROUTINE".into()),
                "executorId": auth.user_id,
                "executorName": obj_str(body, &["executorName", "executor_name"]).unwrap_or_else(|| auth.user_name.clone()),
                "executeTime": obj_str(body, &["executeTime", "execute_time"]),
                "content": obj_str(body, &["content"]),
                "result": obj_str(body, &["result"]).unwrap_or_else(|| "COMPLETED".into()),
                "durationMinutes": obj_i64(body, &["durationMinutes", "duration_minutes"]),
                "remark": obj_str(body, &["remark"])
            }),
        )
        .await?;
        util::exec(
            conn,
            "UPDATE eq_maintenance_plan SET next_date = COALESCE(next_date, CURRENT_DATE) + COALESCE(cycle_days, 30), \
             update_by = CAST($1 AS bigint), update_time = now() WHERE plan_id = CAST($2 AS bigint) AND tenant_id = $3",
            &[util::opt(auth.user_id), util::opt(action), util::opt(&auth.tenant_id)],
        )
        .await?;
        let updated = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id).await?.unwrap_or(plan);
        return Ok(Json(ApiEnvelope::ok(json!({ "plan": updated, "record": record }))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn maintenance_record_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_maintenance_record";
    let pk = "record_id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    if segs.len() == 2 && action == "list" && method == "GET" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["executor_name", "content", "maintenance_type", "result"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.len() == 2 && action == "export" && method == "POST" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            "pageSize=500",
            &["executor_name", "content", "maintenance_type"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "fileName": "maintenance-record.csv",
            "total": total,
            "items": data.get("items").cloned().unwrap_or_else(|| json!([]))
        }))));
    }
    if segs.len() == 3 && action == "equipment" && method == "GET" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["executor_name", "content"],
            &[("__tenant__", auth.tenant_id.clone()), ("equipment_id", segs[2].to_string())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.len() == 2 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
        return match method {
            "GET" => {
                let row = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
                    .await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            "DELETE" => {
                let row = delete_row(conn, auth, table, pk, &cols, action).await?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
        };
    }
    if segs.len() == 1 && method == "POST" {
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_i64(body, &["equipmentId", "equipment_id"]).is_none() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"));
        }
        if obj_str(body, &["result"]).is_none() {
            b.insert("result".into(), json!("COMPLETED"));
        }
        if obj_i64(body, &["executorId", "executor_id"]).is_none() {
            b.insert("executorId".into(), json!(auth.user_id));
        }
        if obj_str(body, &["executorName", "executor_name"]).is_none() {
            b.insert("executorName".into(), json!(auth.user_name));
        }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn patrol_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let resource = segs.get(1).copied().unwrap_or("");
    let action = segs.get(2).copied().unwrap_or("");
    match resource {
        "route" => {
            let table = "eq_patrol_route";
            let pk = "route_id";
            let cols = load_cols(conn, table).await?;
            if method == "GET" && (action == "list" || action == "listAll") {
                let data = list_rows(
                    conn,
                    table,
                    pk,
                    &cols,
                    if action == "listAll" { "pageSize=500" } else { query },
                    &["route_name", "description", "status"],
                    &[("__tenant__", auth.tenant_id.clone())],
                )
                .await?;
                return Ok(Json(ApiEnvelope::ok(data)));
            }
            if segs.len() == 3 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
                return match method {
                    "GET" => {
                        let row = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
                            .await?
                            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                        Ok(Json(ApiEnvelope::ok(row)))
                    }
                    "DELETE" => Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, action).await?))),
                    _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
                };
            }
            if segs.len() == 2 {
                return match method {
                    "POST" => {
                        let mut b = body.as_object().cloned().unwrap_or_default();
                        if obj_str(body, &["routeName", "route_name"]).is_none() {
                            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing routeName"));
                        }
                        if obj_str(body, &["status"]).is_none() {
                            b.insert("status".into(), json!("ACTIVE"));
                        }
                        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
                        Ok(Json(ApiEnvelope::ok(row)))
                    }
                    "PUT" => {
                        let id = obj_i64(body, &["routeId", "route_id", "id"])
                            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing routeId"))?;
                        Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)))
                    }
                    _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
                };
            }
            Err(util::not_found(Locale::Zh, "bill.not_found"))
        }
        "task" => {
            let table = "eq_patrol_task";
            let pk = "task_id";
            let cols = load_cols(conn, table).await?;
            if method == "GET" && action == "list" {
                let data = list_rows(
                    conn,
                    table,
                    pk,
                    &cols,
                    query,
                    &["route_name", "assigned_to_name", "status"],
                    &[("__tenant__", auth.tenant_id.clone())],
                )
                .await?;
                return Ok(Json(ApiEnvelope::ok(data)));
            }
            if method == "PUT" && action == "complete" && segs.len() == 4 {
                let id = segs[3];
                let task = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id)
                    .await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                if task.get("status").and_then(Value::as_str) == Some("COMPLETED") {
                    return Ok(Json(ApiEnvelope::ok(task)));
                }
                let mut patch = Map::new();
                patch.insert("status".into(), json!("COMPLETED"));
                if let Some(v) = body.get("remark") {
                    patch.insert("remark".into(), v.clone());
                }
                let row = update_row(conn, auth, table, pk, &cols, id, &Value::Object(patch)).await?;
                util::exec(
                    conn,
                    "UPDATE eq_patrol_task SET actual_date = now() WHERE task_id = CAST($1 AS bigint) AND tenant_id = $2",
                    &[util::opt(id), util::opt(&auth.tenant_id)],
                )
                .await?;
                let row = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.unwrap_or(row);
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if segs.len() == 3 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
                return match method {
                    "GET" => {
                        let row = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
                            .await?
                            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                        Ok(Json(ApiEnvelope::ok(row)))
                    }
                    "DELETE" => Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, action).await?))),
                    _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
                };
            }
            if segs.len() == 2 {
                return match method {
                    "POST" => {
                        let mut b = body.as_object().cloned().unwrap_or_default();
                        let rid = obj_i64(body, &["routeId", "route_id"])
                            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing routeId"))?;
                        if obj_str(body, &["planDate", "plan_date"]).is_none() {
                            b.insert("planDate".into(), json!("__TODAY__"));
                        }
                        if obj_str(body, &["routeName", "route_name"]).is_none() {
                            let r = util::scalar(
                                conn,
                                "SELECT route_name FROM eq_patrol_route WHERE route_id=CAST($1 AS bigint) AND tenant_id=$2",
                                &[util::opt(rid), util::opt(&auth.tenant_id)],
                            )
                            .await
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                            b.insert("routeName".into(), json!(r));
                        }
                        if obj_str(body, &["status"]).is_none() {
                            b.insert("status".into(), json!("PENDING"));
                        }
                        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
                        Ok(Json(ApiEnvelope::ok(row)))
                    }
                    "PUT" => {
                        let id = obj_i64(body, &["taskId", "task_id", "id"])
                            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing taskId"))?;
                        Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)))
                    }
                    _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
                };
            }
            Err(util::not_found(Locale::Zh, "bill.not_found"))
        }
        "record" => {
            let table = "eq_patrol_record";
            let pk = "record_id";
            let cols = load_cols(conn, table).await?;
            if method == "GET" && action == "list" {
                let data = list_rows(
                    conn,
                    table,
                    pk,
                    &cols,
                    query,
                    &["equipment_code", "equipment_name", "check_item", "actual_value", "executor_name"],
                    &[("__tenant__", auth.tenant_id.clone())],
                )
                .await?;
                return Ok(Json(ApiEnvelope::ok(data)));
            }
            if method == "GET" && action == "task" && segs.len() == 4 {
                let data = list_rows(
                    conn,
                    table,
                    pk,
                    &cols,
                    query,
                    &["equipment_code", "equipment_name", "check_item"],
                    &[("__tenant__", auth.tenant_id.clone()), ("task_id", segs[3].to_string())],
                )
                .await?;
                return Ok(Json(ApiEnvelope::ok(data)));
            }
            if method == "POST" && action == "batch" && segs.len() == 3 {
                let items = body
                    .get("records")
                    .and_then(Value::as_array)
                    .cloned()
                    .or_else(|| body.as_array().cloned())
                    .unwrap_or_default();
                if items.is_empty() {
                    return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "empty records"));
                }
                let mut saved = Vec::new();
                for item in items {
                    let mut b = item.as_object().cloned().unwrap_or_default();
                    let eid = obj_i64(&item, &["equipmentId", "equipment_id"])
                        .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"))?;
                    if obj_str(&item, &["equipmentCode", "equipment_code"]).is_none() {
                        let eq = util::one(
                            conn,
                            "SELECT row_to_json(t)::text FROM (SELECT equipment_code, equipment_name FROM eq_equipment WHERE equipment_id=CAST($1 AS bigint) AND tenant_id=$2) t",
                            &[util::opt(eid), util::opt(&auth.tenant_id)],
                        )
                        .await?;
                        if let Some(e) = eq {
                            if let Some(c)=e.get("equipment_code") { b.entry("equipmentCode".to_string()).or_insert(c.clone()); }
                            if let Some(n)=e.get("equipment_name") { b.entry("equipmentName".to_string()).or_insert(n.clone()); }
                        }
                    }
                    b.entry("executorId".to_string()).or_insert(json!(auth.user_id));
                    b.entry("executorName".to_string()).or_insert(json!(auth.user_name));
                    b.entry("executeTime".to_string()).or_insert(json!("__NOW__"));
                    saved.push(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?);
                }
                return Ok(Json(ApiEnvelope::ok(json!({ "saved": saved.len(), "items": saved }))));
            }
            if method == "POST" && action == "export" && segs.len() == 3 {
                let data = list_rows(
                    conn,
                    table,
                    pk,
                    &cols,
                    "pageSize=500",
                    &["equipment_code", "equipment_name", "check_item"],
                    &[("__tenant__", auth.tenant_id.clone())],
                )
                .await?;
                let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
                return Ok(Json(ApiEnvelope::ok(json!({
                    "fileName": "patrol-record.csv",
                    "total": total,
                    "items": data.get("items").cloned().unwrap_or_else(|| json!([]))
                }))));
            }
            if segs.len() == 3 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
                return match method {
                    "GET" => {
                        let row = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
                            .await?
                            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                        Ok(Json(ApiEnvelope::ok(row)))
                    }
                    "DELETE" => Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, action).await?))),
                    _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
                };
            }
            if method == "POST" && segs.len() == 2 {
                let mut b = body.as_object().cloned().unwrap_or_default();
                let eid = obj_i64(body, &["equipmentId", "equipment_id"])
                    .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"))?;
                if obj_str(body, &["equipmentCode", "equipment_code"]).is_none() {
                    let eq = util::one(
                        conn,
                        "SELECT row_to_json(t)::text FROM (SELECT equipment_code, equipment_name FROM eq_equipment WHERE equipment_id=CAST($1 AS bigint) AND tenant_id=$2) t",
                        &[util::opt(eid), util::opt(&auth.tenant_id)],
                    )
                    .await?;
                    if let Some(e) = eq {
                        if let Some(c)=e.get("equipment_code") { b.insert("equipmentCode".into(), c.clone()); }
                        if let Some(n)=e.get("equipment_name") { b.insert("equipmentName".into(), n.clone()); }
                    }
                }
                b.entry("executorId".to_string()).or_insert(json!(auth.user_id));
                b.entry("executorName".to_string()).or_insert(json!(auth.user_name));
                b.entry("executeTime".to_string()).or_insert(json!("__NOW__"));
                b.entry("result".to_string()).or_insert(json!("NORMAL"));
                return Ok(Json(ApiEnvelope::ok(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?)));
            }
            Err(util::not_found(Locale::Zh, "bill.not_found"))
        }
        _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
    }
}


async fn repair_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_repair";
    let pk = "repair_id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    if segs.len() == 2 && action == "list" && method == "GET" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["repair_no", "fault_type", "fault_desc", "repairer_name", "status"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.len() == 2 && action == "export" && method == "POST" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            "pageSize=500",
            &["repair_no", "fault_type", "fault_desc", "repairer_name"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "fileName": "repair.csv",
            "total": total,
            "items": data.get("items").cloned().unwrap_or_else(|| json!([]))
        }))));
    }
    if segs.len() == 2 && action == "statistics" && method == "GET" {
        let by_status = util::rows(
            conn,
            "SELECT json_build_object('status', COALESCE(status,'UNKNOWN'), 'count', COUNT(*))::text              FROM eq_repair WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY status ORDER BY status",
            &[util::opt(&auth.tenant_id)],
        )
        .await?;
        let by_fault = util::rows(
            conn,
            "SELECT json_build_object('faultType', COALESCE(fault_type,'UNKNOWN'), 'count', COUNT(*))::text              FROM eq_repair WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY fault_type ORDER BY fault_type",
            &[util::opt(&auth.tenant_id)],
        )
        .await?;
        let totals = util::one(
            conn,
            "SELECT json_build_object('total', COUNT(*), 'totalCost', COALESCE(SUM(repair_cost),0),              'totalDowntimeHours', COALESCE(SUM(downtime_hours),0))::text              FROM eq_repair WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0'",
            &[util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| json!({}));
        return Ok(Json(ApiEnvelope::ok(json!({
            "total": totals.get("total"),
            "totalCost": totals.get("totalCost"),
            "totalDowntimeHours": totals.get("totalDowntimeHours"),
            "byStatus": by_status,
            "byFaultType": by_fault
        }))));
    }
    if segs.len() == 2 && action == "summary" && method == "GET" {
        let row = util::one(
            conn,
            "SELECT json_build_object('total', COUNT(*),              'reported', COUNT(*) FILTER (WHERE status='REPORTED'),              'repairing', COUNT(*) FILTER (WHERE status='REPAIRING'),              'completed', COUNT(*) FILTER (WHERE status='COMPLETED'),              'cancelled', COUNT(*) FILTER (WHERE status='CANCELLED'),              'open', COUNT(*) FILTER (WHERE status IN ('REPORTED','REPAIRING')))::text              FROM eq_repair WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0'",
            &[util::opt(&auth.tenant_id)],
        )
        .await?
        .unwrap_or_else(|| json!({}));
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && segs.len() == 3 && ["start", "complete", "cancel"].contains(&action) {
        let id = segs[2];
        let repair = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let status = repair.get("status").and_then(Value::as_str).unwrap_or("").to_string();
        if action == "start" {
            if status == "REPAIRING" {
                return Ok(Json(ApiEnvelope::ok(repair)));
            }
            if status != "REPORTED" {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "repair not REPORTED"));
            }
            let row = update_row(
                conn,
                auth,
                table,
                pk,
                &cols,
                id,
                &json!({
                    "status": "REPAIRING",
                    "repairStart": "__NOW__",
                    "repairerId": obj_i64(body, &["repairerId", "repairer_id"]).unwrap_or(auth.user_id),
                    "repairerName": obj_str(body, &["repairerName", "repairer_name"]).unwrap_or_else(|| auth.user_name.clone())
                }),
            )
            .await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if action == "complete" {
            if status == "COMPLETED" {
                return Ok(Json(ApiEnvelope::ok(repair)));
            }
            if status != "REPAIRING" {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "repair not REPAIRING"));
            }
            let mut patch = Map::new();
            patch.insert("status".into(), json!("COMPLETED"));
            patch.insert("repairEnd".into(), json!("__NOW__"));
            for k in ["downtimeHours", "repairCost", "remark", "repairerName"] {
                if let Some(v) = body.get(k) {
                    patch.insert(k.into(), v.clone());
                }
            }
            let row = update_row(conn, auth, table, pk, &cols, id, &Value::Object(patch)).await?;
            if let Some(eid) = repair.get("equipment_id").and_then(util::value_as_i64) {
                let ecols = load_cols(conn, "eq_equipment").await?;
                let _ = update_row(conn, auth, "eq_equipment", "equipment_id", &ecols, &eid.to_string(), &json!({ "status": "ACTIVE" })).await?;
            }
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if status == "COMPLETED" {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "repair already completed"));
        }
        let mut patch = Map::new();
        patch.insert("status".into(), json!("CANCELLED"));
        if let Some(v) = body.get("remark") {
            patch.insert("remark".into(), v.clone());
        }
        let row = update_row(conn, auth, table, pk, &cols, id, &Value::Object(patch)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segs.len() == 2 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() && method == "GET" {
        let row = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segs.len() == 1 && method == "POST" {
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_i64(body, &["equipmentId", "equipment_id"]).is_none() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"));
        }
        if obj_str(body, &["repairNo", "repair_no"]).is_none() {
            let nid = util::next_id(conn, table, pk).await?;
            b.insert("repairNo".into(), json!(format!("REP-{:06}", nid)));
        }
        if obj_str(body, &["status"]).is_none() {
            b.insert("status".into(), json!("REPORTED"));
        }
        if obj_i64(body, &["reporterId", "reporter_id"]).is_none() {
            b.insert("reporterId".into(), json!(auth.user_id));
        }
        if obj_str(body, &["reporterName", "reporter_name"]).is_none() {
            b.insert("reporterName".into(), json!(auth.user_name));
        }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn repair_spare_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_repair_spare";
    let pk = "id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    if method == "GET" && action == "repair" && segs.len() == 3 {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["spare_code", "spare_name", "spec"],
            &[("__tenant__", auth.tenant_id.clone()), ("repair_id", segs[2].to_string())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && action == "batch" && segs.len() == 2 {
        let repair_id = obj_i64(body, &["repairId", "repair_id"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing repairId"))?;
        let rcols = load_cols(conn, "eq_repair").await?;
        let _ = fetch_pk(conn, "eq_repair", "repair_id", &rcols, &repair_id.to_string(), &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let items = body.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        if items.is_empty() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "empty items"));
        }
        let mut saved = Vec::new();
        for item in items {
            let mut b = item.as_object().cloned().unwrap_or_default();
            if obj_i64(&item, &["spareId", "spare_id"]).is_none() {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing spareId"));
            }
            if item.get("quantity").and_then(Value::as_f64).unwrap_or(0.0) <= 0.0 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"));
            }
            b.insert("repairId".into(), json!(repair_id));
            saved.push(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?);
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "saved": saved.len(), "items": saved }))));
    }
    if method == "DELETE" && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
        let ids: Vec<&str> = action.split(',').filter(|s| !s.is_empty()).collect();
        let mut deleted = 0;
        let mut missing = Vec::new();
        for id in ids {
            match fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await? {
                Some(_) => {
                    delete_row(conn, auth, table, pk, &cols, id).await?;
                    deleted += 1;
                }
                None => missing.push(id.to_string()),
            }
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted, "missing": missing }))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


fn num_json(v: f64) -> Value {
    serde_json::Number::from_f64(v).map(Value::Number).unwrap_or_else(|| json!(0))
}

async fn spare_stock_move(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    spare_id: i64,
    delta: f64,
    tx_type: &str,
    ref_type: &str,
    ref_id: Option<i64>,
    remark: &str,
) -> Result<Value, ApiError> {
    let pcols = load_cols(conn, "eq_spare_part").await?;
    let spare = fetch_pk(conn, "eq_spare_part", "spare_id", &pcols, &spare_id.to_string(), &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let before = spare.get("current_stock").and_then(Value::as_f64).unwrap_or(0.0);
    let after = before + delta;
    if after < -0.000001 {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "insufficient spare stock"));
    }
    let updated = update_row(
        conn,
        auth,
        "eq_spare_part",
        "spare_id",
        &pcols,
        &spare_id.to_string(),
        &json!({ "currentStock": num_json(after) }),
    )
    .await?;
    let lcols = load_cols(conn, "eq_spare_stock_log").await?;
    let log = insert_row(
        conn,
        auth,
        "eq_spare_stock_log",
        "log_id",
        &lcols,
        &json!({
            "spareId": spare_id,
            "spareCode": spare.get("spare_code"),
            "spareName": spare.get("spare_name"),
            "transactionType": tx_type,
            "quantity": num_json(delta.abs()),
            "beforeQty": num_json(before),
            "afterQty": num_json(after),
            "refType": ref_type,
            "refId": ref_id,
            "operatorId": auth.user_id,
            "operatorName": auth.user_name,
            "operateTime": "__NOW__",
            "remark": remark
        }),
    )
    .await?;
    let log_id = log.get("log_id").and_then(util::value_as_i64).unwrap_or(0);
    let scols = load_cols(conn, "eq_spare_erp_sync").await?;
    let sync = insert_row(
        conn,
        auth,
        "eq_spare_erp_sync",
        "sync_id",
        &scols,
        &json!({
            "bizKey": format!("SP-{}-{}", spare_id, log_id),
            "spareId": spare_id,
            "spareCode": spare.get("spare_code"),
            "transactionType": tx_type,
            "quantity": num_json(delta),
            "refType": ref_type,
            "refId": ref_id,
            "logId": log_id,
            "syncStatus": "PENDING",
            "retryCount": 0,
            "remark": remark
        }),
    )
    .await?;
    Ok(json!({ "spare": updated, "log": log, "erpSync": sync }))
}

async fn spare_part_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_spare_part";
    let pk = "spare_id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    if segs.len() == 2 && action == "list" && method == "GET" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["spare_code", "spare_name", "spec", "model", "category"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.len() == 2 && action == "export" && method == "POST" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            "pageSize=500",
            &["spare_code", "spare_name", "spec", "category"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "fileName": "spare-part.csv",
            "total": total,
            "items": data.get("items").cloned().unwrap_or_else(|| json!([]))
        }))));
    }
    if method == "GET" && action == "lowStock" && segs.len() == 2 {
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_spare_part              WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND COALESCE(safety_stock,0) > 0              AND COALESCE(current_stock,0) <= COALESCE(safety_stock,0) ORDER BY spare_id) t",
            &[util::opt(&auth.tenant_id)],
        )
        .await?;
        let total = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total }))));
    }
    if method == "GET" && action == "stock-log" && segs.len() == 2 {
        let lcols = load_cols(conn, "eq_spare_stock_log").await?;
        let data = list_rows(
            conn,
            "eq_spare_stock_log",
            "log_id",
            &lcols,
            query,
            &["spare_code", "spare_name", "transaction_type", "operator_name"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && action == "stock-log" && segs.len() == 3 && segs[2] == "export" {
        let lcols = load_cols(conn, "eq_spare_stock_log").await?;
        let data = list_rows(
            conn,
            "eq_spare_stock_log",
            "log_id",
            &lcols,
            "pageSize=500",
            &["spare_code", "spare_name", "transaction_type"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "fileName": "spare-stock-log.csv",
            "total": total,
            "items": data.get("items").cloned().unwrap_or_else(|| json!([]))
        }))));
    }
    if method == "POST" && action == "stock" && segs.len() == 2 {
        let sid = obj_i64(body, &["spareId", "spare_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing spareId"))?;
        let qty = body.get("quantity").and_then(Value::as_f64).unwrap_or(0.0);
        if qty == 0.0 {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be non-zero"));
        }
        let tt = obj_str(body, &["transactionType", "transaction_type"]).unwrap_or_else(|| "IN".into()).to_uppercase();
        let delta = match tt.as_str() {
            "IN" | "RETURN_IN" => qty.abs(),
            "OUT" | "ISSUE" | "REPAIR_OUT" => -qty.abs(),
            "ADJUST" => qty,
            _ => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "invalid transactionType")),
        };
        let ref_id = obj_i64(body, &["refId", "ref_id"]);
        let res = spare_stock_move(
            conn,
            auth,
            sid,
            delta,
            &tt,
            &obj_str(body, &["refType", "ref_type"]).unwrap_or_else(|| "MANUAL".into()),
            ref_id,
            &obj_str(body, &["remark"]).unwrap_or_default(),
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(res)));
    }
    if method == "GET" && action == "erp-sync" && segs.len() == 2 {
        let scols = load_cols(conn, "eq_spare_erp_sync").await?;
        let data = list_rows(
            conn,
            "eq_spare_erp_sync",
            "sync_id",
            &scols,
            query,
            &["spare_code", "biz_key", "sync_status"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && action == "erp-sync" && segs.len() == 4 && segs[3] == "retry" {
        let id = segs[2];
        let scols = load_cols(conn, "eq_spare_erp_sync").await?;
        let row = fetch_pk(conn, "eq_spare_erp_sync", "sync_id", &scols, id, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let retry = row.get("retry_count").and_then(util::value_as_i64).unwrap_or(0) + 1;
        let updated = update_row(
            conn,
            auth,
            "eq_spare_erp_sync",
            "sync_id",
            &scols,
            id,
            &json!({
                "syncStatus": "SYNCED",
                "retryCount": retry,
                "lastPublishTime": "__NOW__",
                "lastError": null
            }),
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(updated)));
    }
    if method == "POST" && action == "backfill-warehouse" && segs.len() == 2 {
        let wid = obj_i64(body, &["warehouseId", "warehouse_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing warehouseId"))?;
        let n = util::exec(
            conn,
            "UPDATE eq_spare_part SET warehouse_id=CAST($1 AS bigint), update_by=CAST($2 AS bigint), update_time=now()              WHERE tenant_id=$3 AND COALESCE(del_flag,'0')='0' AND warehouse_id IS NULL",
            &[util::opt(wid), util::opt(auth.user_id), util::opt(&auth.tenant_id)],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "updated": n, "warehouseId": wid }))));
    }
    if method == "POST" && action == "purchase-request" && segs.len() == 2 {
        let mut rows = Vec::new();
        if let Some(arr) = body.get("spareIds").and_then(Value::as_array) {
            for sid in arr {
                if let Some(id) = util::value_as_i64(sid) {
                    if let Some(s) = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await? { rows.push(s); }
                }
            }
        } else if let Some(id) = obj_i64(body, &["spareId", "spare_id"]) {
            if let Some(s) = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await? { rows.push(s); }
        }
        if rows.is_empty() {
            let low = util::rows(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_spare_part                  WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND COALESCE(safety_stock,0) > 0                  AND COALESCE(current_stock,0) <= COALESCE(safety_stock,0) ORDER BY spare_id LIMIT 100) t",
                &[util::opt(&auth.tenant_id)],
            )
            .await?;
            rows = low;
        }
        if rows.is_empty() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "no low stock spare parts"));
        }
        let rcols = load_cols(conn, "pu_purchase_requisition").await?;
        let req_id = util::next_id(conn, "pu_purchase_requisition", "requisition_id").await?;
        let req_no = format!("PR-SP-{:06}", req_id);
        let req = insert_row(
            conn,
            auth,
            "pu_purchase_requisition",
            "requisition_id",
            &rcols,
            &json!({
                "requisitionId": req_id,
                "requisitionNo": req_no,
                "requisitionName": obj_str(body, &["requisitionName", "requisition_name"]).unwrap_or_else(|| "备件补货申请".into()),
                "applicantId": auth.user_id,
                "applicantName": auth.user_name,
                "requisitionDate": "__NOW__",
                "sourceType": "SPARE_PART",
                "status": "DRAFT",
                "remark": obj_str(body, &["remark"]).unwrap_or_default(),
                "version": 0
            }),
        )
        .await?;
        let lcols = load_cols(conn, "pu_purchase_requisition_line").await?;
        let mut lines = Vec::new();
        for s in rows {
            let stock = s.get("current_stock").and_then(Value::as_f64).unwrap_or(0.0);
            let safety = s.get("safety_stock").and_then(Value::as_f64).unwrap_or(0.0);
            let shortage = (safety - stock).max(1.0);
            let line_id = util::next_id(&mut *conn, "pu_purchase_requisition_line", "line_id").await?;
            let line = insert_row(
                conn,
                auth,
                "pu_purchase_requisition_line",
                "line_id",
                &lcols,
                &json!({
                    "lineId": line_id,
                    "requisitionId": req_id,
                    "materialId": s.get("material_id"),
                    "materialCode": s.get("spare_code"),
                    "materialName": s.get("spare_name"),
                    "materialSpec": s.get("spec"),
                    "unit": s.get("unit"),
                    "applyQuantity": num_json(shortage),
                    "shortageQuantity": num_json(shortage),
                    "sourceType": "SPARE_PART",
                    "sourceId": s.get("spare_id"),
                    "attr3": s.get("spare_id")
                }),
            )
            .await?;
            lines.push(line);
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "requisition": req, "lines": lines, "lineCount": lines.len() }))));
    }
    if method == "PUT" && segs.len() == 3 && segs[2] == "regenerate-code" {
        let sid = segs[1];
        let row = fetch_pk(conn, table, pk, &cols, sid, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let new_code = format!("SP-{:05}", row.get("spare_id").and_then(util::value_as_i64).unwrap_or(0));
        let updated = update_row(conn, auth, table, pk, &cols, sid, &json!({ "spareCode": new_code })).await?;
        return Ok(Json(ApiEnvelope::ok(updated)));
    }
    if method == "PUT" && segs.len() == 3 && segs[2] == "synchronize-code-snapshots" {
        let sid = segs[1];
        let _ = fetch_pk(conn, table, pk, &cols, sid, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let repair_n = util::exec(
            conn,
            "UPDATE eq_repair_spare rs SET spare_code=p.spare_code, spare_name=p.spare_name, spec=p.spec, unit=p.unit, update_time=now() FROM eq_spare_part p WHERE rs.spare_id=p.spare_id AND rs.spare_id=CAST($2 AS bigint) AND rs.tenant_id=$1 AND p.tenant_id=$1 AND COALESCE(rs.del_flag,'0')='0'",
            &[util::opt(&auth.tenant_id), util::opt(sid)],
        )
        .await?;
        let return_n = util::exec(
            conn,
            "UPDATE eq_spare_return_line rl SET spare_code=p.spare_code, spare_name=p.spare_name, update_time=now() FROM eq_spare_part p WHERE rl.spare_id=p.spare_id AND rl.spare_id=CAST($2 AS bigint) AND rl.tenant_id=$1 AND p.tenant_id=$1 AND COALESCE(rl.del_flag,'0')='0'",
            &[util::opt(&auth.tenant_id), util::opt(sid)],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "spareId": sid, "repairSpareUpdated": repair_n, "returnLineUpdated": return_n }))));
    }
    if segs.len() == 2 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
        return match method {
            "GET" => {
                let row = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
                    .await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            "DELETE" => Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, action).await?))),
            _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
        };
    }
    if segs.len() == 1 {
        return match method {
            "POST" => {
                let mut b = body.as_object().cloned().unwrap_or_default();
                if obj_str(body, &["spareName", "spare_name"]).is_none() {
                    return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing spareName"));
                }
                if obj_str(body, &["spareCode", "spare_code"]).is_none() {
                    let nid = util::next_id(conn, table, pk).await?;
                    b.insert("spareCode".into(), json!(format!("SP-{:05}", nid)));
                }
                for (k, v) in [("currentStock", 0.0), ("safetyStock", 0.0), ("unitCost", 0.0)] {
                    if body.get(k).is_none() {
                        b.insert(k.into(), num_json(v));
                    }
                }
                let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
                Ok(Json(ApiEnvelope::ok(row)))
            }
            "PUT" => {
                let id = obj_i64(body, &["spareId", "spare_id", "id"])
                    .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing spareId"))?;
                Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)))
            }
            _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
        };
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn spare_return_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_spare_return";
    let pk = "return_id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    if segs.len() == 2 && action == "list" && method == "GET" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["return_no", "return_type", "status", "remark"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "PUT" && segs.len() == 3 && segs[2] == "confirm" {
        let id = segs[1];
        let ret = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if ret.get("status").and_then(Value::as_str) == Some("CONFIRMED") {
            return Ok(Json(ApiEnvelope::ok(ret)));
        }
        if ret.get("status").and_then(Value::as_str).unwrap_or("DRAFT") != "DRAFT" {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "return not DRAFT"));
        }
        let lcols = load_cols(conn, "eq_spare_return_line").await?;
        let lines = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_spare_return_line              WHERE tenant_id=$1 AND return_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY line_id) t",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?;
        if lines.is_empty() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "return has no lines"));
        }
        let rid_i = id.parse::<i64>().unwrap_or(0);
        let mut moves = Vec::new();
        for line in lines {
            let sid = line.get("spare_id").and_then(util::value_as_i64).unwrap_or(0);
            let qty = line.get("return_qty").and_then(Value::as_f64).unwrap_or(0.0);
            if sid <= 0 || qty <= 0.0 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "invalid return line"));
            }
            let mv = spare_stock_move(conn, auth, sid, qty, "RETURN_IN", "SPARE_RETURN", Some(rid_i), &format!("return {}", rid_i)).await?;
            moves.push(mv);
        }
        let version = ret.get("version").and_then(util::value_as_i64).unwrap_or(0) + 1;
        let updated = update_row(
            conn,
            auth,
            table,
            pk,
            &cols,
            id,
            &json!({
                "status": "CONFIRMED",
                "confirmBy": auth.user_id,
                "confirmTime": "__NOW__",
                "version": version
            }),
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "return": updated, "moves": moves, "lineCount": moves.len() }))));
    }
    if segs.len() == 2 && action.chars().all(|c| c.is_ascii_digit()) && !action.is_empty() {
        return match method {
            "GET" => {
                let ret = fetch_pk(conn, table, pk, &cols, action, &auth.tenant_id)
                    .await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                let lines = util::rows(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_spare_return_line                      WHERE tenant_id=$1 AND return_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY line_id) t",
                    &[util::opt(&auth.tenant_id), util::opt(action)],
                )
                .await?;
                let n = lines.len();
                let mut obj = ret.as_object().cloned().unwrap_or_default();
                obj.insert("lines".into(), Value::Array(lines));
                obj.insert("lineCount".into(), json!(n));
                Ok(Json(ApiEnvelope::ok(Value::Object(obj))))
            }
            "DELETE" => Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, action).await?))),
            _ => Err(util::bad(Locale::Zh, "sys.bad_request")),
        };
    }
    if segs.len() == 1 && method == "POST" {
        let mut b = body.as_object().cloned().unwrap_or_default();
        let nid = util::next_id(conn, table, pk).await?;
        if obj_str(body, &["returnNo", "return_no"]).is_none() {
            b.insert("returnNo".into(), json!(format!("SR-{:06}", nid)));
        }
        if obj_str(body, &["returnType", "return_type"]).is_none() {
            b.insert("returnType".into(), json!("NORMAL"));
        }
        if obj_str(body, &["status"]).is_none() {
            b.insert("status".into(), json!("DRAFT"));
        }
        if body.get("version").is_none() {
            b.insert("version".into(), json!(0));
        }
        let items = body.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut total = 0.0;
        for it in &items {
            total += it.get("returnQty").or_else(|| it.get("return_qty")).and_then(Value::as_f64).unwrap_or(0.0);
        }
        b.insert("totalQty".into(), num_json(total));
        let ret = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        let rid = ret.get("return_id").and_then(util::value_as_i64).unwrap_or(0);
        let lcols = load_cols(conn, "eq_spare_return_line").await?;
        let mut lines = Vec::new();
        for it in items {
            let sid = obj_i64(&it, &["spareId", "spare_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing spareId"))?;
            let qty = it.get("returnQty").or_else(|| it.get("return_qty")).and_then(Value::as_f64).unwrap_or(0.0);
            if qty <= 0.0 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "returnQty must be > 0"));
            }
            let mut lb = it.as_object().cloned().unwrap_or_default();
            lb.insert("returnId".into(), json!(rid));
            lb.insert("spareId".into(), json!(sid));
            lb.insert("returnQty".into(), num_json(qty));
            lines.push(insert_row(conn, auth, "eq_spare_return_line", "line_id", &lcols, &Value::Object(lb)).await?);
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "return": ret, "lines": lines, "lineCount": lines.len() }))));
    }
    if segs.len() == 1 && method == "PUT" {
        let id = obj_i64(body, &["returnId", "return_id", "id"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing returnId"))?;
        let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


fn fv(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

async fn oee_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_oee_record";
    let pk = "record_id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    async fn filtered_items(
        conn: &mut sqlx::PgConnection,
        auth: &AuthContext,
        cols: &[Col],
        query: &str,
    ) -> Result<Vec<Value>, ApiError> {
        let mut q = query.to_string();
        if !q.contains("pageSize") {
            if !q.is_empty() { q.push('&'); }
            q.push_str("pageSize=500");
        }
        let data = list_rows(
            conn,
            "eq_oee_record",
            "record_id",
            cols,
            &q,
            &["equipment_code", "equipment_name", "equipment_type"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        let mut items = data.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        let df = qp(query, "dateFrom");
        let dto = qp(query, "dateTo");
        if !df.is_empty() || !dto.is_empty() {
            items.retain(|x| {
                let d = x.get("stat_date").and_then(Value::as_str).unwrap_or("").chars().take(10).collect::<String>();
                (df.is_empty() || d.as_str() >= df.as_str()) && (dto.is_empty() || d.as_str() <= dto.as_str())
            });
        }
        Ok(items)
    }
    if method == "GET" && segs.len() == 2 && action == "list" {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["equipment_code", "equipment_name", "equipment_type"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && segs.len() == 2 && action == "overview" {
        let items = filtered_items(conn, auth, &cols, query).await?;
        let n = items.len() as f64;
        let sum = |k: &str| items.iter().map(|x| fv(x.get(k))).sum::<f64>();
        let avg = |k: &str| if n > 0.0 { round4(sum(k) / n) } else { 0.0 };
        let data = json!({
            "totalRecords": items.len(),
            "totalPlannedMinutes": round4(sum("planned_minutes")),
            "totalDowntimeMinutes": round4(sum("downtime_minutes")),
            "totalMaintenanceMinutes": round4(sum("maintenance_minutes")),
            "totalRunMinutes": round4(sum("run_minutes")),
            "totalFaultCount": items.iter().map(|x| x.get("fault_count").and_then(util::value_as_i64).unwrap_or(0)).sum::<i64>(),
            "avgAvailability": avg("availability"),
            "avgPerformanceRate": avg("performance_rate"),
            "avgQualityRate": avg("quality_rate"),
            "avgOee": avg("oee")
        });
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && segs.len() == 2 && action == "trend" {
        let items = filtered_items(conn, auth, &cols, query).await?;
        let mut map: std::collections::BTreeMap<String, (f64, f64, f64, f64, i64)> = std::collections::BTreeMap::new();
        for x in &items {
            let d = x.get("stat_date").and_then(Value::as_str).unwrap_or("").chars().take(10).collect::<String>();
            let e = map.entry(d).or_insert((0.0, 0.0, 0.0, 0.0, 0));
            e.0 += fv(x.get("oee")); e.1 += fv(x.get("availability")); e.2 += fv(x.get("performance_rate")); e.3 += fv(x.get("quality_rate")); e.4 += 1;
        }
        let points: Vec<Value> = map.into_iter().map(|(d, (o, a, p, q, c))| {
            let c = c as f64;
            json!({ "date": d, "oee": round4(o / c), "availability": round4(a / c), "performanceRate": round4(p / c), "qualityRate": round4(q / c), "count": c as i64 })
        }).collect();
        let n = points.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "points": points, "total": n }))));
    }
    if method == "GET" && segs.len() == 2 && action == "distribution" {
        let items = filtered_items(conn, auth, &cols, query).await?;
        let mut b = [0i64; 4];
        for x in &items {
            let o = fv(x.get("oee"));
            if o >= 0.85 { b[0] += 1; } else if o >= 0.70 { b[1] += 1; } else if o >= 0.60 { b[2] += 1; } else { b[3] += 1; }
        }
        let total = items.len() as f64;
        let pct = |c: i64| if total > 0.0 { round4(c as f64 * 100.0 / total) } else { 0.0 };
        let data = json!({
            "total": items.len(),
            "buckets": [
                { "level": "EXCELLENT", "label": "优秀(>=85%)", "count": b[0], "percent": pct(b[0]) },
                { "level": "GOOD", "label": "良好(70%-85%)", "count": b[1], "percent": pct(b[1]) },
                { "level": "FAIR", "label": "一般(60%-70%)", "count": b[2], "percent": pct(b[2]) },
                { "level": "POOR", "label": "较差(<60%)", "count": b[3], "percent": pct(b[3]) }
            ]
        });
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && segs.len() == 2 && action == "topDowntime" {
        let mut items = filtered_items(conn, auth, &cols, query).await?;
        items.sort_by(|a, b| fv(b.get("downtime_minutes")).partial_cmp(&fv(a.get("downtime_minutes"))).unwrap_or(std::cmp::Ordering::Equal));
        let limit: usize = qp(query, "limit").parse().unwrap_or(5).clamp(1, 50);
        let out: Vec<Value> = items.into_iter().take(limit).map(|x| json!({
            "recordId": x.get("record_id"),
            "equipmentId": x.get("equipment_id"),
            "equipmentCode": x.get("equipment_code"),
            "equipmentName": x.get("equipment_name"),
            "statDate": x.get("stat_date"),
            "downtimeMinutes": x.get("downtime_minutes"),
            "faultCount": x.get("fault_count"),
            "oee": x.get("oee")
        })).collect();
        let n = out.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": out, "total": n }))));
    }
    if method == "POST" && segs.len() == 2 && action == "export" {
        let items = filtered_items(conn, auth, &cols, query).await?;
        let total = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "fileName": "oee.csv", "total": total, "items": items }))));
    }
    if method == "POST" && segs.len() == 2 && action == "aggregate" {
        let eid = obj_i64(body, &["equipmentId", "equipment_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"))?;
        let stat_date = obj_str(body, &["statDate", "stat_date"]).unwrap_or_else(|| {
            String::new()
        });
        let stat_date = if stat_date.is_empty() {
            util::scalar(&mut *conn, "SELECT CURRENT_DATE::text", &[]).await?.unwrap_or_default()
        } else { stat_date.chars().take(10).collect() };
        let planned = body.get("plannedMinutes").or_else(|| body.get("planned_minutes")).and_then(Value::as_f64).unwrap_or(480.0);
        if planned <= 0.0 {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "plannedMinutes must be > 0"));
        }
        let downtime = body.get("downtimeMinutes").or_else(|| body.get("downtime_minutes")).and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
        let maint = body.get("maintenanceMinutes").or_else(|| body.get("maintenance_minutes")).and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
        let run = body.get("runMinutes").or_else(|| body.get("run_minutes")).and_then(Value::as_f64).unwrap_or((planned - downtime - maint).max(0.0));
        let availability = body.get("availability").and_then(Value::as_f64).unwrap_or_else(|| ((planned - downtime).max(0.0) / planned).clamp(0.0, 1.0));
        let performance = body.get("performanceRate").or_else(|| body.get("performance_rate")).and_then(Value::as_f64).unwrap_or_else(|| (run / planned).clamp(0.0, 1.0));
        let quality = body.get("qualityRate").or_else(|| body.get("quality_rate")).and_then(Value::as_f64).unwrap_or(1.0);
        let oee = body.get("oee").and_then(Value::as_f64).unwrap_or_else(|| availability * performance * quality);
        let fault_count = obj_i64(body, &["faultCount", "fault_count"]).unwrap_or(0);
        let existing = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_oee_record WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND stat_date=CAST($3 AS date) AND COALESCE(del_flag,'0')='0' ORDER BY record_id LIMIT 1) t",
            &[util::opt(&auth.tenant_id), util::opt(eid), util::opt(&stat_date)],
        ).await?;
        let patch = json!({
            "equipmentCode": obj_str(body, &["equipmentCode", "equipment_code"]),
            "equipmentName": obj_str(body, &["equipmentName", "equipment_name"]),
            "equipmentType": obj_str(body, &["equipmentType", "equipment_type"]),
            "workcenterId": obj_i64(body, &["workcenterId", "workcenter_id"]),
            "statDate": stat_date,
            "plannedMinutes": round4(planned),
            "downtimeMinutes": round4(downtime),
            "maintenanceMinutes": round4(maint),
            "runMinutes": round4(run),
            "faultCount": fault_count,
            "availability": round4(availability),
            "performanceRate": round4(performance),
            "qualityRate": round4(quality),
            "oee": round4(oee),
            "remark": obj_str(body, &["remark"])
        });
        let row = if let Some(ex) = existing.first() {
            let rid = ex.get("record_id").and_then(util::value_as_i64).unwrap_or(0).to_string();
            update_row(conn, auth, table, pk, &cols, &rid, &patch).await?
        } else {
            let mut ins = patch.as_object().cloned().unwrap_or_default();
            ins.insert("equipmentId".into(), json!(eid));
            ins.insert("formulaVersion".into(), json!("V1"));
            ins.insert("sourceScope".into(), json!("AGGREGATE"));
            insert_row(conn, auth, table, pk, &cols, &Value::Object(ins)).await?
        };
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if action == "v2" {
        let sub = segs.get(2).copied().unwrap_or("");
        if sub == "shifts" && segs.len() == 3 && method == "POST" {
            let body_obj = body.as_object().cloned().unwrap_or_default();
            let eid = obj_i64(body, &["equipmentId", "equipment_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"))?;
            let shift_code = obj_str(body, &["shiftCode", "shift_code"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing shiftCode"))?;
            let scols = load_cols(conn, "eq_oee_shift_fact").await?;
            let sid = obj_i64(body, &["shiftId", "shift_id"]).unwrap_or(util::next_id(&mut *conn, "eq_oee_shift_fact", "shift_id").await?);
            let mut ins = serde_json::Map::new();
            ins.insert("shiftId".into(), json!(sid));
            ins.insert("commandId".into(), json!(obj_str(body, &["commandId", "command_id"]).unwrap_or_else(|| format!("CMD-{}", sid))));
            ins.insert("commandPayload".into(), json!(obj_str(body, &["commandPayload", "command_payload"]).unwrap_or_else(|| Value::Object(body_obj).to_string())));
            ins.insert("equipmentId".into(), json!(eid));
            ins.insert("shiftCode".into(), json!(shift_code));
            ins.insert("startAt".into(), json!(obj_str(body, &["startAt", "start_at"]).unwrap_or_else(|| "__NOW__".into())));
            ins.insert("endAt".into(), json!(obj_str(body, &["endAt", "end_at"]).unwrap_or_else(|| "__NOW__".into())));
            ins.insert("sourceRef".into(), json!(obj_str(body, &["sourceRef", "source_ref"]).unwrap_or_else(|| "API".into())));
            ins.insert("createdBy".into(), json!(auth.user_id));
            ins.insert("createdAt".into(), json!("__NOW__"));
            let row = if let Some(ex) = fetch_pk(conn, "eq_oee_shift_fact", "shift_id", &scols, &sid.to_string(), &auth.tenant_id).await? {
                let _ = ex;
                update_row(conn, auth, "eq_oee_shift_fact", "shift_id", &scols, &sid.to_string(), &Value::Object(ins)).await?
            } else {
                insert_row(conn, auth, "eq_oee_shift_fact", "shift_id", &scols, &Value::Object(ins)).await?
            };
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if sub == "shifts" && segs.len() == 3 && method == "GET" {
            let scols = load_cols(conn, "eq_oee_shift_fact").await?;
            let data = list_rows(
                conn,
                "eq_oee_shift_fact",
                "shift_id",
                &scols,
                query,
                &["shift_code", "command_id", "source_ref"],
                &[("__tenant__", auth.tenant_id.clone())],
            )
            .await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if sub == "shifts" && segs.len() == 4 && method == "GET" {
            let scols = load_cols(conn, "eq_oee_shift_fact").await?;
            let sid = segs[3];
            let shift = fetch_pk(conn, "eq_oee_shift_fact", "shift_id", &scols, sid, &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let facts = util::rows(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_oee_runtime_fact WHERE tenant_id=$1 AND shift_id=CAST($2 AS bigint) ORDER BY event_id) t",
                &[util::opt(&auth.tenant_id), util::opt(sid)],
            ).await?;
            let mut by_state: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
            for f in &facts {
                let st = f.get("state").and_then(Value::as_str).unwrap_or("UNKNOWN").to_string();
                *by_state.entry(st).or_insert(0) += 1;
            }
            return Ok(Json(ApiEnvelope::ok(json!({
                "shift": shift,
                "runtimeFacts": facts,
                "factCount": facts.len(),
                "stateCounts": by_state
            }))));
        }
        if sub == "runtime" && segs.len() == 3 && method == "POST" {
            let scols = load_cols(conn, "eq_oee_shift_fact").await?;
            let sid = obj_i64(body, &["shiftId", "shift_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing shiftId"))?;
            let _ = fetch_pk(conn, "eq_oee_shift_fact", "shift_id", &scols, &sid.to_string(), &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let state = obj_str(body, &["state"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing state"))?;
            let rcols = load_cols(conn, "eq_oee_runtime_fact").await?;
            let eid = util::next_id(&mut *conn, "eq_oee_runtime_fact", "event_id").await?;
            let row = insert_row(
                conn, auth, "eq_oee_runtime_fact", "event_id", &rcols,
                &json!({
                    "eventId": eid,
                    "commandId": obj_str(body, &["commandId", "command_id"]).unwrap_or_else(|| format!("EVT-{}", eid)),
                    "commandPayload": obj_str(body, &["commandPayload", "command_payload"]).unwrap_or_else(|| body.to_string()),
                    "shiftId": sid,
                    "state": state,
                    "startAt": obj_str(body, &["startAt", "start_at"]).unwrap_or_else(|| "__NOW__".into()),
                    "endAt": obj_str(body, &["endAt", "end_at"]).unwrap_or_else(|| "__NOW__".into()),
                    "reasonCode": obj_str(body, &["reasonCode", "reason_code"]),
                    "sourceRef": obj_str(body, &["sourceRef", "source_ref"]).unwrap_or_else(|| "API".into()),
                    "createdBy": auth.user_id,
                    "createdAt": "__NOW__"
                }),
            ).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if sub == "cycles" && segs.len() == 3 && method == "POST" {
            let scols = load_cols(conn, "eq_oee_shift_fact").await?;
            let sid = obj_i64(body, &["shiftId", "shift_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing shiftId"))?;
            let _ = fetch_pk(conn, "eq_oee_shift_fact", "shift_id", &scols, &sid.to_string(), &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let cycles = obj_i64(body, &["cycleCount", "cycle_count"]).unwrap_or(1).max(1);
            let good = obj_i64(body, &["goodCount", "good_count"]).unwrap_or(cycles).clamp(0, cycles);
            let rcols = load_cols(conn, "eq_oee_runtime_fact").await?;
            let eid = util::next_id(&mut *conn, "eq_oee_runtime_fact", "event_id").await?;
            let row = insert_row(
                conn, auth, "eq_oee_runtime_fact", "event_id", &rcols,
                &json!({
                    "eventId": eid,
                    "commandId": format!("CYC-{}", eid),
                    "commandPayload": json!({ "cycleCount": cycles, "goodCount": good }).to_string(),
                    "shiftId": sid,
                    "state": "CYCLE",
                    "startAt": obj_str(body, &["startAt", "start_at"]).unwrap_or_else(|| "__NOW__".into()),
                    "endAt": obj_str(body, &["endAt", "end_at"]).unwrap_or_else(|| "__NOW__".into()),
                    "reasonCode": "CYCLE",
                    "sourceRef": obj_str(body, &["sourceRef", "source_ref"]).unwrap_or_else(|| "API".into()),
                    "createdBy": auth.user_id,
                    "createdAt": "__NOW__"
                }),
            ).await?;
            return Ok(Json(ApiEnvelope::ok(json!({
                "eventId": eid, "shiftId": sid, "cycleCount": cycles, "goodCount": good,
                "qualityRate": round4(good as f64 / cycles as f64), "fact": row
            }))));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn health_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "eq_health_record";
    let pk = "record_id";
    let cols = load_cols(conn, table).await?;
    let action = segs.get(1).copied().unwrap_or("");
    if method == "GET" && action == "list" && segs.len() == 2 {
        let data = list_rows(
            conn,
            table,
            pk,
            &cols,
            query,
            &["equipment_code", "equipment_name", "grade"],
            &[("__tenant__", auth.tenant_id.clone())],
        )
        .await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && action == "trend" && segs.len() == 3 {
        let eid = segs[2];
        let _ = eid.parse::<i64>().map_err(|_| util::bad_msg(Locale::Zh, "sys.bad_request", "invalid equipmentId"))?;
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_health_record WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY record_date ASC, record_id ASC LIMIT 200) t",
            &[util::opt(&auth.tenant_id), util::opt(eid)],
        )
        .await?;
        let points: Vec<Value> = items.iter().map(|x| json!({
            "recordId": x.get("record_id"),
            "recordDate": x.get("record_date"),
            "score": x.get("score"),
            "grade": x.get("grade"),
            "prevScore": x.get("prev_score"),
            "scoreChange": x.get("score_change"),
            "anomalyPoints": x.get("anomaly_points"),
            "repairCount90d": x.get("repair_count_90d"),
            "openRepairCount": x.get("open_repair_count")
        })).collect();
        let n = points.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "equipmentId": segs[2], "points": points, "total": n }))));
    }
    if method == "POST" && action == "evaluate" && segs.len() == 2 {
        let eid = obj_i64(body, &["equipmentId", "equipment_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"))?;
        let ecols = load_cols(conn, "eq_equipment").await?;
        let eq = fetch_pk(conn, "eq_equipment", "equipment_id", &ecols, &eid.to_string(), &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let record_date = obj_str(body, &["recordDate", "record_date"]).filter(|s| !s.is_empty())
            .unwrap_or_else(|| String::new());
        let record_date = if record_date.is_empty() {
            util::scalar(&mut *conn, "SELECT CURRENT_DATE::text", &[]).await?.unwrap_or_default()
        } else { record_date.chars().take(10).collect() };
        let repair_90: i64 = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM eq_repair WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND COALESCE(create_time, now()) >= now() - interval '90 days'",
            &[util::opt(&auth.tenant_id), util::opt(eid)],
        ).await?.and_then(|s| s.parse().ok()).unwrap_or(0);
        let open_repairs: i64 = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM eq_repair WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND status IN ('REPORTED','REPAIRING')",
            &[util::opt(&auth.tenant_id), util::opt(eid)],
        ).await?.and_then(|s| s.parse().ok()).unwrap_or(0);
        let incidents_30: i64 = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM eq_equipment_incident WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND occurred_at >= now() - interval '30 days'",
            &[util::opt(&auth.tenant_id), util::opt(eid)],
        ).await?.and_then(|s| s.parse().ok()).unwrap_or(0);
        let anomaly_points = (incidents_30 * 5).clamp(0, 40) as i64;
        let score = (100 - anomaly_points - open_repairs * 8 - repair_90.min(10) * 2).clamp(0, 100) as i64;
        let grade = if score >= 90 { "A" } else if score >= 80 { "B" } else if score >= 70 { "C" } else if score >= 60 { "D" } else { "E" };
        let prev = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_health_record WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND record_date < CAST($3 AS date) AND COALESCE(del_flag,'0')='0' ORDER BY record_date DESC, record_id DESC LIMIT 1) t",
            &[util::opt(&auth.tenant_id), util::opt(eid), util::opt(&record_date)],
        ).await?;
        let prev_score = prev.first().and_then(|x| x.get("score")).and_then(util::value_as_i64).unwrap_or(score);
        let score_change = score - prev_score;
        let detail = json!({
            "anomalyPoints": anomaly_points,
            "incidents30d": incidents_30,
            "openRepairCount": open_repairs,
            "repairCount90d": repair_90,
            "score": score,
            "grade": grade,
            "evaluatedAt": util::scalar(&mut *conn, "SELECT now()::text", &[]).await?.unwrap_or_default()
        }).to_string();
        let existing = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_health_record WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND record_date=CAST($3 AS date) AND COALESCE(del_flag,'0')='0' ORDER BY record_id LIMIT 1) t",
            &[util::opt(&auth.tenant_id), util::opt(eid), util::opt(&record_date)],
        ).await?;
        let patch = json!({
            "equipmentCode": eq.get("equipment_code"),
            "equipmentName": eq.get("equipment_name"),
            "iotDeviceId": eq.get("iot_device_id"),
            "score": score,
            "grade": grade,
            "anomalyPoints": anomaly_points,
            "openRepairCount": open_repairs,
            "detailJson": detail,
            "prevScore": prev_score,
            "scoreChange": score_change,
            "recordDate": record_date,
            "repair_count_90d": repair_90
        });
        let row = if let Some(ex) = existing.first() {
            let rid = ex.get("record_id").and_then(util::value_as_i64).unwrap_or(0).to_string();
            update_row(conn, auth, table, pk, &cols, &rid, &patch).await?
        } else {
            let mut ins = patch.as_object().cloned().unwrap_or_default();
            ins.insert("equipmentId".into(), json!(eid));
            insert_row(conn, auth, table, pk, &cols, &Value::Object(ins)).await?
        };
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn dhr_sections(conn: &mut sqlx::PgConnection, auth: &AuthContext, dhr_id: &str) -> Result<Vec<Value>, ApiError> {
    util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM dhr_section WHERE tenant_id=$1 AND dhr_id=CAST($2 AS bigint) ORDER BY COALESCE(sort_order,0), section_id) t",
        &[util::opt(&auth.tenant_id), util::opt(dhr_id)],
    ).await.map_err(ApiError::from)
}

async fn dhr_rehash(conn: &mut sqlx::PgConnection, auth: &AuthContext, dhr_id: &str) -> Result<Value, ApiError> {
    util::exec(
        conn,
        "UPDATE dhr_section SET content_hash=md5(COALESCE(content_json,'')), coverage_status=CASE WHEN expected_item_count IS NULL THEN COALESCE(coverage_status,'PENDING') WHEN COALESCE(item_count,0) >= expected_item_count THEN 'COMPLETE' ELSE 'PARTIAL' END WHERE tenant_id=$1 AND dhr_id=CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(dhr_id)],
    ).await?;
    util::exec(
        conn,
        "UPDATE dhr_record SET snapshot_hash=md5(COALESCE((SELECT string_agg(section_code||':'||COALESCE(content_hash,''), '|' ORDER BY COALESCE(sort_order,0), section_id) FROM dhr_section WHERE tenant_id=$1 AND dhr_id=CAST($2 AS bigint)), '')), update_time=now(), update_by=CAST($3 AS bigint) WHERE tenant_id=$1 AND dhr_id=CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(dhr_id), util::opt(auth.user_id)],
    ).await?;
    let cols = load_cols(conn, "dhr_record").await?;
    fetch_pk(conn, "dhr_record", "dhr_id", &cols, dhr_id, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn dhr_insert_sections(conn: &mut sqlx::PgConnection, auth: &AuthContext, dhr_id: i64, sections: &[Value]) -> Result<(), ApiError> {
    let scols = load_cols(conn, "dhr_section").await?;
    for (i, sec) in sections.iter().enumerate() {
        let code = obj_str(sec, &["sectionCode", "section_code"]).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("S{}", i + 1));
        let item_count = obj_i64(sec, &["itemCount", "item_count"]).unwrap_or(0);
        let expected = obj_i64(sec, &["expectedItemCount", "expected_item_count"]);
        let content = sec.get("contentJson").or_else(|| sec.get("content_json")).cloned().unwrap_or_else(|| json!("{}"));
        let content_text = match content { Value::String(t) => t, v => v.to_string() };
        let cov = match expected { Some(e) if item_count >= e => "COMPLETE", Some(_) => "PARTIAL", None => "PENDING" };
        let section_id = util::next_id(&mut *conn, "dhr_section", "section_id").await?;
        let mut ins = json!({
            "sectionId": section_id,
            "dhrId": dhr_id,
            "sectionCode": code,
            "sectionName": obj_str(sec, &["sectionName", "section_name"]).unwrap_or_else(|| code.clone()),
            "itemCount": item_count,
            "contentJson": content_text,
            "contentHash": "",
            "sortOrder": obj_i64(sec, &["sortOrder", "sort_order"]).unwrap_or((i + 1) as i64),
            "createTime": "__NOW__",
            "expectedItemCount": expected,
            "coverageStatus": cov,
            "coverageReason": obj_str(sec, &["coverageReason", "coverage_reason"])
        });
        if let Some(obj) = ins.as_object_mut() {
            obj.remove("contentHash");
        }
        insert_row(conn, auth, "dhr_section", "section_id", &scols, &ins).await?;
    }
    Ok(())
}

async fn dhr_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let table = "dhr_record";
    let pk = "dhr_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" && segs.len() == 1 {
        let data = list_rows(
            conn, table, pk, &cols, query,
            &["dhr_no", "work_order_no", "material_code", "material_name", "lot_no", "sn", "status"],
            &[("__tenant__", auth.tenant_id.clone())],
        ).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "export" && segs.len() == 1 {
        let data = list_rows(
            conn, table, pk, &cols, "pageSize=500", &["dhr_no", "work_order_no", "sn"],
            &[("__tenant__", auth.tenant_id.clone())],
        ).await?;
        let total = data.get("total").and_then(Value::as_i64).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({ "fileName": "dhr.csv", "total": total, "items": data.get("items").cloned().unwrap_or_else(|| json!([])) }))));
    }
    if method == "POST" && first == "build" && segs.len() == 1 {
        let sn = obj_str(body, &["sn"]).filter(|s| !s.is_empty())
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing sn"))?;
        let did = util::next_id(&mut *conn, table, pk).await?;
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("dhrId".into(), json!(did));
        b.insert("dhrNo".into(), json!(obj_str(body, &["dhrNo", "dhr_no"]).unwrap_or_else(|| format!("DHR-{:06}", did))));
        b.insert("sn".into(), json!(sn));
        b.insert("status".into(), json!("DRAFT"));
        b.insert("version".into(), json!(1));
        b.insert("snapshotFormat".into(), json!(1));
        b.remove("sections");
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        let sections = body.get("sections").and_then(Value::as_array).cloned().unwrap_or_else(|| vec![json!({"sectionCode":"SUMMARY","sectionName":"汇总","contentJson":"{}","itemCount":0,"expectedItemCount":0})]);
        dhr_insert_sections(conn, auth, did, &sections).await?;
        let row = dhr_rehash(conn, auth, &did.to_string()).await?;
        let secs = dhr_sections(conn, auth, &did.to_string()).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "record": row, "sections": secs, "sectionCount": secs.len() }))));
    }
    if segs.len() == 1 && first.chars().all(|c| c.is_ascii_digit()) && !first.is_empty() {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let secs = dhr_sections(conn, auth, first).await?;
            let n = secs.len();
            let mut obj = row.as_object().cloned().unwrap_or_default();
            obj.insert("sections".into(), Value::Array(secs));
            obj.insert("sectionCount".into(), json!(n));
            return Ok(Json(ApiEnvelope::ok(Value::Object(obj))));
        }
        if method == "DELETE" {
            let _ = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let d = delete_row(conn, auth, table, pk, &cols, first).await?;
            return Ok(Json(ApiEnvelope::ok(d)));
        }
    }
    if segs.len() == 2 && first.chars().all(|c| c.is_ascii_digit()) && !first.is_empty() {
        let sub = segs[1];
        if method == "GET" && sub == "sections" {
            let _ = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let secs = dhr_sections(conn, auth, first).await?;
            let n = secs.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "dhrId": first, "sections": secs, "total": n }))));
        }
        if method == "GET" && sub == "signatures" {
            let r = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let mut items = Vec::new();
            for (kind, sig, at, by) in [
                ("SUBMIT", "submit_signature_id", "submitted_at", "submitted_by"),
                ("RELEASE", "release_signature_id", "released_at", "released_by"),
                ("REJECT", "reject_signature_id", "rejected_at", "rejected_by"),
            ] {
                if r.get(sig).map(|v| !v.is_null()).unwrap_or(false) || r.get(at).map(|v| !v.is_null()).unwrap_or(false) {
                    items.push(json!({ "type": kind, "signatureId": r.get(sig), "signedAt": r.get(at), "signedBy": r.get(by) }));
                }
            }
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "dhrId": first, "items": items, "signatures": items, "total": n }))));
        }
        if method == "GET" && sub == "verify" {
            let r = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let secs = dhr_sections(conn, auth, first).await?;
            let stored = r.get("snapshot_hash").and_then(Value::as_str).unwrap_or("").to_string();
            let expected: String = util::scalar(
                conn,
                "SELECT md5(COALESCE(string_agg(section_code||':'||COALESCE(md5(COALESCE(content_json,'')),''), '|' ORDER BY COALESCE(sort_order,0), section_id), '')) FROM dhr_section WHERE tenant_id=$1 AND dhr_id=CAST($2 AS bigint)",
                &[util::opt(&auth.tenant_id), util::opt(first)],
            ).await?.unwrap_or_default();
            let mut mismatches = Vec::new();
            for s in &secs {
                let actual: String = util::scalar(
                    conn,
                    "SELECT md5(COALESCE(content_json,'')) FROM dhr_section WHERE section_id=CAST($1 AS bigint)",
                    &[util::opt(s.get("section_id").and_then(util::value_as_i64).unwrap_or(0))],
                ).await?.unwrap_or_default();
                let recorded = s.get("content_hash").and_then(Value::as_str).unwrap_or("");
                if actual != recorded {
                    mismatches.push(json!({ "sectionId": s.get("section_id"), "sectionCode": s.get("section_code"), "recorded": recorded, "actual": actual }));
                }
            }
            let hash_matched = !stored.is_empty() && stored == expected;
            let verified = hash_matched && mismatches.is_empty();
            return Ok(Json(ApiEnvelope::ok(json!({
                "dhrId": first, "verified": verified, "hashMatched": hash_matched,
                "snapshotHash": stored, "expectedHash": expected,
                "sectionCount": secs.len(), "sectionsValid": mismatches.is_empty(), "mismatches": mismatches
            }))));
        }
        if method == "PUT" && sub == "rebuild" {
            let r = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if r.get("status").and_then(Value::as_str).unwrap_or("DRAFT") == "ARCHIVED" {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "archived DHR cannot rebuild"));
            }
            if let Some(arr) = body.get("sections").and_then(Value::as_array) {
                util::exec(conn, "DELETE FROM dhr_section WHERE tenant_id=$1 AND dhr_id=CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(first)]).await?;
                dhr_insert_sections(conn, auth, first.parse().unwrap_or(0), arr).await?;
            }
            let update_cols = load_cols(conn, table).await?;
            let mut patch = json!({ "version": r.get("version").and_then(util::value_as_i64).unwrap_or(1) + 1 });
            if let Some(obj) = patch.as_object_mut() {
                for (k, src) in [("workOrderNo","workOrderNo"),("materialCode","materialCode"),("materialName","materialName"),("lotNo","lotNo"),("sn","sn"),("remark","remark")] {
                    if let Some(v) = obj_str(body, &[src, &snake_case(src)]) { obj.insert(k.into(), json!(v)); }
                }
            }
            let _ = update_row(conn, auth, table, pk, &update_cols, first, &patch).await?;
            let row = dhr_rehash(conn, auth, first).await?;
            let secs = dhr_sections(conn, auth, first).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "record": row, "sections": secs, "sectionCount": secs.len() }))));
        }
        if method == "PUT" && matches!(sub, "submit" | "release" | "reject" | "archive") {
            let r = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let status = r.get("status").and_then(Value::as_str).unwrap_or("DRAFT");
            let version = r.get("version").and_then(util::value_as_i64).unwrap_or(1) + 1;
            let patch = match sub {
                "submit" => {
                    if status == "SUBMITTED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status != "DRAFT" && status != "REJECTED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "DHR cannot submit in current status")); }
                    if r.get("snapshot_hash").and_then(Value::as_str).unwrap_or("").is_empty() {
                        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "snapshot hash missing, rebuild first"));
                    }
                    json!({ "status": "SUBMITTED", "submittedAt": "__NOW__", "submittedBy": auth.user_id, "version": version })
                }
                "release" => {
                    if status == "RELEASED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status != "SUBMITTED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only SUBMITTED DHR can release")); }
                    json!({ "status": "RELEASED", "releasedAt": "__NOW__", "releasedBy": auth.user_id, "releaseSignatureId": obj_i64(body, &["signatureId", "signature_id"]).unwrap_or(auth.user_id), "version": version })
                }
                "reject" => {
                    if status == "REJECTED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status != "SUBMITTED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only SUBMITTED DHR can reject")); }
                    json!({ "status": "REJECTED", "rejectedAt": "__NOW__", "rejectedBy": auth.user_id, "rejectReason": obj_str(body, &["rejectReason", "reject_reason", "reason"]).unwrap_or_else(|| "REJECTED".into()), "rejectSignatureId": obj_i64(body, &["signatureId", "signature_id"]).unwrap_or(auth.user_id), "version": version })
                }
                _ => {
                    if status == "ARCHIVED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status != "RELEASED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only RELEASED DHR can archive")); }
                    json!({ "status": "ARCHIVED", "archivedAt": "__NOW__", "version": version })
                }
            };
            let row = update_row(conn, auth, table, pk, &cols, first, &patch).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn dc_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    if first == "collection-point" {
        let table = "dc_collection_point";
        let pk = "point_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && second == "list" && segs.len() == 2 {
            let data = list_rows(conn, table, pk, &cols, query, &["point_code", "point_name", "point_type", "unit"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if segs.len() == 2 && second.chars().all(|c| c.is_ascii_digit()) && !second.is_empty() {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                let d = delete_row(conn, auth, table, pk, &cols, second).await?;
                return Ok(Json(ApiEnvelope::ok(d)));
            }
        }
        if segs.len() == 1 && method == "POST" {
            let code = obj_str(body, &["pointCode", "point_code"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing pointCode"))?;
            let name = obj_str(body, &["pointName", "point_name"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing pointName"))?;
            let ptype = obj_str(body, &["pointType", "point_type"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing pointType"))?;
            let mut b = body.as_object().cloned().unwrap_or_default();
            b.insert("pointCode".into(), json!(code));
            b.insert("pointName".into(), json!(name));
            b.insert("pointType".into(), json!(ptype));
            if obj_str(body, &["status"]).is_none() { b.insert("status".into(), json!("ACTIVE")); }
            if obj_str(body, &["dataType", "data_type"]).is_none() { b.insert("dataType".into(), json!("NUMBER")); }
            let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if segs.len() == 1 && method == "PUT" {
            let id = obj_i64(body, &["pointId", "point_id", "id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing pointId"))?;
            let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if first == "data-record" {
        let table = "dc_data_record";
        let pk = "record_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && second == "list" && segs.len() == 2 {
            let data = list_rows(conn, table, pk, &cols, query, &["point_code", "property_code", "batch_code", "sn_code"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && segs.len() == 2 && second.chars().all(|c| c.is_ascii_digit()) && !second.is_empty() {
            let row = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "POST" && segs.len() == 1 {
            let pid = obj_i64(body, &["pointId", "point_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing pointId"))?;
            let pcols = load_cols(conn, "dc_collection_point").await?;
            let point = fetch_pk(conn, "dc_collection_point", "point_id", &pcols, &pid.to_string(), &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let mut b = body.as_object().cloned().unwrap_or_default();
            b.insert("pointId".into(), json!(pid));
            if obj_str(body, &["pointCode", "point_code"]).is_none() {
                b.insert("pointCode".into(), point.get("point_code").cloned().unwrap_or(Value::Null));
            }
            if obj_str(body, &["propertyCode", "property_code"]).is_none() {
                b.insert("propertyCode".into(), point.get("iot_property_code").cloned().unwrap_or(Value::Null));
            }
            if body.get("equipmentId").is_none() && body.get("equipment_id").is_none() && point.get("equipment_id").map(|v| !v.is_null()).unwrap_or(false) {
                b.insert("equipmentId".into(), point.get("equipment_id").cloned().unwrap_or(Value::Null));
            }
            if obj_str(body, &["collectTime", "collect_time"]).is_none() {
                b.insert("collectTime".into(), json!("__NOW__"));
            }
            if obj_str(body, &["source"]).is_none() { b.insert("source".into(), json!("MANUAL")); }
            if obj_str(body, &["dataQuality", "data_quality"]).is_none() { b.insert("dataQuality".into(), json!("GOOD")); }
            if let Some(bid) = obj_i64(body, &["contextBindingId", "context_binding_id"]) {
                let ccols = load_cols(conn, "dc_execution_context").await?;
                let bind = fetch_pk(conn, "dc_execution_context", "binding_id", &ccols, &bid.to_string(), &auth.tenant_id).await?
                    .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                if bind.get("valid_to").map(|v| !v.is_null()).unwrap_or(false) {
                    return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "execution context binding already closed"));
                }
                b.insert("contextState".into(), json!("BOUND"));
                b.insert("contextBindingId".into(), json!(bid));
                for (k, sk) in [("batchCode","batch_code"),("snCode","sn_code")] {
                    if obj_str(body, &[k, sk]).is_none() {
                        if let Some(v) = bind.get(sk) { if !v.is_null() { b.insert(k.into(), v.clone()); } }
                    }
                }
            }
            let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if first == "execution-context" {
        if method == "GET" && segs.len() == 1 {
            let ccols = load_cols(conn, "dc_execution_context").await?;
            let mut q = query.to_string();
            if !q.contains("pageSize") && !q.is_empty() { q.push('&'); }
            if !q.contains("pageSize") { q.push_str("pageSize=500"); }
            let data = list_rows(conn, "dc_execution_context", "binding_id", &ccols, &q, &["command_id"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            let include_closed = qp(query, "includeClosed") == "true";
            let bid = qp(query, "bindingId");
            let pid = qp(query, "pointId");
            let eid = qp(query, "equipmentId");
            let mut items = data.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
            items.retain(|x| {
                (include_closed || x.get("valid_to").map(|v| v.is_null()).unwrap_or(true))
                    && (bid.is_empty() || x.get("binding_id").map(|v| v.to_string().trim_matches('"') == bid).unwrap_or(false))
                    && (pid.is_empty() || x.get("point_id").and_then(util::value_as_i64).map(|v| v.to_string() == pid).unwrap_or(false))
                    && (eid.is_empty() || x.get("equipment_id").and_then(util::value_as_i64).map(|v| v.to_string() == eid).unwrap_or(false))
            });
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if method == "POST" && segs.len() == 1 {
            let pid = obj_i64(body, &["pointId", "point_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing pointId"))?;
            let eid = obj_i64(body, &["equipmentId", "equipment_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing equipmentId"))?;
            let wo = obj_i64(body, &["mesWoId", "mes_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mesWoId"))?;
            let card = obj_i64(body, &["cardId", "card_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing cardId"))?;
            let step = obj_i64(body, &["stepRecordId", "step_record_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing stepRecordId"))?;
            let pcols = load_cols(conn, "dc_collection_point").await?;
            let point = fetch_pk(conn, "dc_collection_point", "point_id", &pcols, &pid.to_string(), &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if point.get("equipment_id").and_then(util::value_as_i64).map(|v| v != eid).unwrap_or(false) {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "point equipment mismatch"));
            }
            let bid = obj_i64(body, &["bindingId", "binding_id"]).unwrap_or(util::next_id(&mut *conn, "dc_execution_context", "binding_id").await?);
            util::exec(conn, "UPDATE dc_execution_context SET valid_to=now() WHERE tenant_id=$1 AND point_id=CAST($2 AS bigint) AND valid_to IS NULL", &[util::opt(&auth.tenant_id), util::opt(pid)]).await?;
            let ccols = load_cols(conn, "dc_execution_context").await?;
            let payload = obj_str(body, &["commandPayload", "command_payload"]).unwrap_or_else(|| body.to_string());
            let row = insert_row(
                conn, auth, "dc_execution_context", "binding_id", &ccols,
                &json!({
                    "bindingId": bid,
                    "commandId": obj_str(body, &["commandId", "command_id"]).unwrap_or_else(|| format!("CTX-{}", bid)),
                    "commandPayload": payload,
                    "pointId": pid,
                    "equipmentId": eid,
                    "mesWoId": wo,
                    "cardId": card,
                    "stepRecordId": step,
                    "validFrom": "__NOW__",
                    "validTo": null,
                    "batchCode": obj_str(body, &["batchCode", "batch_code"]),
                    "snCode": obj_str(body, &["snCode", "sn_code"])
                }),
            ).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "POST" && segs.len() == 3 && segs[2] == "close" {
            let bid = segs[1];
            let ccols = load_cols(conn, "dc_execution_context").await?;
            let cur = fetch_pk(conn, "dc_execution_context", "binding_id", &ccols, bid, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if cur.get("valid_to").map(|v| !v.is_null()).unwrap_or(false) {
                return Ok(Json(ApiEnvelope::ok(json!({ "binding": cur, "closed": false, "alreadyClosed": true }))));
            }
            let updated = update_row(conn, auth, "dc_execution_context", "binding_id", &ccols, bid, &json!({ "validTo": "__NOW__" })).await?;
            let clcols = load_cols(conn, "dc_execution_context_close").await?;
            let cid = util::next_id(&mut *conn, "dc_execution_context_close", "close_id").await?;
            let reason = obj_str(body, &["reason"]).unwrap_or_else(|| "CLOSED".into());
            let close = insert_row(
                conn, auth, "dc_execution_context_close", "close_id", &clcols,
                &json!({
                    "closeId": cid,
                    "commandId": format!("CLOSE-{}", cid),
                    "commandPayload": json!({"bindingId": bid, "reason": reason}).to_string(),
                    "bindingId": bid.parse::<i64>().unwrap_or(0),
                    "closedAt": "__NOW__",
                    "reason": reason,
                    "createdAt": "__NOW__"
                }),
            ).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "binding": updated, "close": close, "closed": true }))));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn flash_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let res = segs.first().copied().unwrap_or("");
    let rest = if segs.len() > 1 { &segs[1..] } else { &[][..] };
    if res == "firmware" {
        return flash_asset_handle(conn, auth, method, rest, query, body, true).await;
    }
    if res == "content" {
        return flash_asset_handle(conn, auth, method, rest, query, body, false).await;
    }
    if res == "test-item" {
        return flash_test_item_handle(conn, auth, method, rest, query, body).await;
    }
    if res == "test-record" {
        return flash_test_record_handle(conn, auth, method, rest, query, body).await;
    }
    if res == "flash" {
        return flash_exec_handle(conn, auth, method, rest, query, body).await;
    }
    if res == "pool" {
        return flash_pool_handle(conn, auth, method, rest, query, body).await;
    }
    if res == "report" {
        return flash_report_handle(conn, auth, method, rest, query, body).await;
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn flash_asset_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
    firmware: bool,
) -> ApiResult<Value> {
    let (table, pk, code_col, code_prefix) = if firmware {
        ("mes_firmware", "firmware_id", "firmware_code", "FW")
    } else {
        ("mes_content_file", "content_file_id", "content_code", "CF")
    };
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    if method == "GET" && first == "list" && segs.len() == 1 {
        let keywords: &[&str] = if firmware { &["firmware_code", "firmware_name", "material_code", "material_name", "version"] } else { &["content_code", "content_name", "content_type", "material_code", "version"] };
        let data = list_rows(conn, table, pk, &cols, query, keywords, &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "flows" && segs.len() == 1 && firmware {
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT select_flow_id AS flow_id, COUNT(*)::bigint AS firmware_count FROM mes_firmware WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND select_flow_id IS NOT NULL GROUP BY select_flow_id ORDER BY select_flow_id) t",
            &[util::opt(&auth.tenant_id)],
        ).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "POST" && (first == "upload" || (first.is_empty() && segs.is_empty())) && firmware {
        return flash_asset_create(conn, auth, table, pk, &cols, body, true).await;
    }
    if method == "POST" && segs.is_empty() {
        return flash_asset_create(conn, auth, table, pk, &cols, body, firmware).await;
    }
    if method == "PUT" && segs.is_empty() {
        let id = if firmware { obj_i64(body, &["firmwareId", "firmware_id", "id"]) } else { obj_i64(body, &["contentFileId", "content_file_id", "id"]) }
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing id"))?;
        let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segs.len() == 1 && first.chars().all(|c| c.is_ascii_digit()) && !first.is_empty() {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            let d = delete_row(conn, auth, table, pk, &cols, first).await?;
            return Ok(Json(ApiEnvelope::ok(d)));
        }
    }
    if segs.len() == 2 && first.chars().all(|c| c.is_ascii_digit()) && !first.is_empty() && method == "GET" && second == "proc" && firmware {
        let id = first;
        let row = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let flow = row.get("select_flow_id").cloned().unwrap_or(Value::Null);
        let siblings: i64 = util::scalar(conn, "SELECT COUNT(*)::text FROM mes_firmware WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND select_flow_id IS NOT NULL AND select_flow_id = (SELECT select_flow_id FROM mes_firmware WHERE firmware_id=CAST($2 AS bigint))", &[util::opt(&auth.tenant_id), util::opt(id)]).await?.and_then(|s| s.parse().ok()).unwrap_or(0);
        return Ok(Json(ApiEnvelope::ok(json!({ "firmware": row, "flowId": flow, "flowFirmwareCount": siblings, "processes": [] }))));
    }
    if segs.len() == 2 {
        let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
        let (id, action) = if is_num(first) && !is_num(second) {
            (first, second)
        } else if is_num(second) && !is_num(first) {
            (second, first)
        } else {
            ("", "")
        };
        let valid = !id.is_empty() && if firmware {
            (action == "submit" && method == "POST") || (matches!(action, "approve" | "reject" | "archive" | "default") && method == "PUT")
        } else {
            action == "release" && method == "PUT"
        };
        if valid {
            let r = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let status = r.get("status").and_then(Value::as_str).unwrap_or("DRAFT");
            if action == "default" {
                if status != "APPROVED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only APPROVED firmware can be default")); }
                let mid = r.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
                util::exec(conn, "UPDATE mes_firmware SET is_default='f', update_time=now() WHERE tenant_id=$1 AND material_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND firmware_id<>CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(mid), util::opt(id)]).await?;
                let row = update_row(conn, auth, table, pk, &cols, id, &json!({ "isDefault": "t" })).await?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            let patch = match action {
                "submit" => {
                    if status == "SUBMITTED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status != "DRAFT" && status != "REJECTED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "cannot submit in current status")); }
                    json!({ "status": "SUBMITTED" })
                }
                "approve" => {
                    if status == "APPROVED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status != "SUBMITTED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only SUBMITTED can approve")); }
                    json!({ "status": "APPROVED", "publishedBy": auth.user_id, "publishTime": "__NOW__" })
                }
                "reject" => {
                    if status != "SUBMITTED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only SUBMITTED can reject")); }
                    json!({ "status": "REJECTED", "remark": obj_str(body, &["reason", "remark"]).unwrap_or_else(|| "REJECTED".into()) })
                }
                "archive" => {
                    if status == "ARCHIVED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status != "APPROVED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only APPROVED can archive")); }
                    json!({ "status": "ARCHIVED", "isDefault": "f" })
                }
                _ => {
                    if status == "RELEASED" { return Ok(Json(ApiEnvelope::ok(r))); }
                    if status == "ARCHIVED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "archived content cannot release")); }
                    json!({ "status": "RELEASED", "publishedBy": auth.user_id, "publishTime": "__NOW__" })
                }
            };
            let row = update_row(conn, auth, table, pk, &cols, id, &patch).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn flash_asset_create(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    table: &str,
    pk: &str,
    cols: &[Col],
    body: &Value,
    firmware: bool,
) -> ApiResult<Value> {
    let (code_col, code_keys, name_col, name_keys, prefix) = if firmware {
        ("firmware_code", vec!["firmwareCode", "firmware_code"], "firmware_name", vec!["firmwareName", "firmware_name"], "FW")
    } else {
        ("content_code", vec!["contentCode", "content_code"], "content_name", vec!["contentName", "content_name"], "CF")
    };
    if obj_str(body, &name_keys).filter(|s| !s.is_empty()).is_none() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", name_col)));
    }
    if obj_i64(body, &["materialId", "material_id"]).is_none() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing materialId"));
    }
    if obj_str(body, &["version"]).filter(|s| !s.is_empty()).is_none() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing version"));
    }
    if !firmware && obj_str(body, &["contentType", "content_type"]).filter(|s| !s.is_empty()).is_none() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing contentType"));
    }
    let mut b = body.as_object().cloned().unwrap_or_default();
    if obj_str(body, &code_keys).filter(|s| !s.is_empty()).is_none() {
        let nid = util::next_id(&mut *conn, table, pk).await?;
        b.insert(code_col.into(), json!(format!("{}-{:05}", prefix, nid)));
    }
    b.insert("status".into(), json!("DRAFT"));
    b.insert("isDefault".into(), json!("f"));
    let row = insert_row(conn, auth, table, pk, cols, &Value::Object(b)).await?;
    Ok(Json(ApiEnvelope::ok(row)))
}


async fn flash_test_item_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let table = "mes_test_item";
    let pk = "test_item_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["item_code", "item_name", "data_type"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "by-material" {
        let mid = qp(query, "materialId");
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_test_item WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND ($2 = '' OR material_id=CAST($2 AS bigint)) ORDER BY COALESCE(sort_order,0), test_item_id) t",
            &[util::opt(&auth.tenant_id), util::opt(&mid)],
        ).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        for (k, ks) in [("item_code", vec!["itemCode","item_code"]), ("item_name", vec!["itemName","item_name"]), ("data_type", vec!["dataType","data_type"])] {
            if obj_str(body, &ks).filter(|s| !s.is_empty()).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", k))); }
        }
        if obj_i64(body, &["materialId","material_id"]).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing materialId")); }
        if obj_i64(body, &["contentRefId","content_ref_id"]).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing contentRefId")); }
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_str(body, &["isRequired","is_required"]).is_none() { b.insert("isRequired".into(), json!("1")); }
        if obj_i64(body, &["sortOrder","sort_order"]).is_none() { b.insert("sortOrder".into(), json!(0)); }
        return Ok(Json(ApiEnvelope::ok(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?)));
    }
    if method == "PUT" && segs.is_empty() {
        let id = obj_i64(body, &["testItemId","test_item_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing testItemId"))?;
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn flash_create_test_record(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value, default_mode: &str,
) -> Result<Value, ApiError> {
    let table = "mes_test_record";
    let pk = "test_record_id";
    let cols = load_cols(conn, table).await?;
    let sn_id = obj_i64(body, &["snId","sn_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing snId"))?;
    let wo = obj_i64(body, &["mesWoId","mes_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mesWoId"))?;
    let sn = obj_str(body, &["snCode","sn_code"]).unwrap_or_else(|| format!("SN-{}", sn_id));
    let item_id = obj_i64(body, &["testItemId","test_item_id"]).unwrap_or(0);
    let (mut code, mut name, mut dtype) = (
        obj_str(body, &["itemCode","item_code"]),
        obj_str(body, &["itemName","item_name"]),
        obj_str(body, &["dataType","data_type"]),
    );
    let mut item_row: Option<Value> = None;
    if item_id > 0 {
        let icols = load_cols(conn, "mes_test_item").await?;
        item_row = fetch_pk(conn, "mes_test_item", "test_item_id", &icols, &item_id.to_string(), &auth.tenant_id).await?;
        if let Some(item) = &item_row {
            if code.is_none() { code = item.get("item_code").and_then(Value::as_str).map(String::from); }
            if name.is_none() { name = item.get("item_name").and_then(Value::as_str).map(String::from); }
            if dtype.is_none() { dtype = item.get("data_type").and_then(Value::as_str).map(String::from); }
        }
    }
    let item_unit = item_row.as_ref().and_then(|x| x.get("unit")).and_then(Value::as_str).map(String::from);
    let item_lo = item_row.as_ref().and_then(|x| x.get("lower_limit")).filter(|v| !v.is_null()).cloned();
    let item_hi = item_row.as_ref().and_then(|x| x.get("upper_limit")).filter(|v| !v.is_null()).cloned();
    let item_target = item_row.as_ref().and_then(|x| x.get("target_value")).filter(|v| !v.is_null()).cloned();
    let code = code.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing testItemId or itemCode"))?;
    let name = name.unwrap_or_else(|| code.clone());
    let dtype = dtype.unwrap_or_else(|| "NUMBER".into());
    let nid = match obj_i64(body, &["testRecordId","test_record_id"]) { Some(v) => v, None => util::next_id(&mut *conn, table, pk).await? };
    let test_no = obj_str(body, &["testNo","test_no"]).unwrap_or_else(|| format!("TR-{:06}", nid));
    let result = obj_str(body, &["result"]).unwrap_or_else(|| "PENDING".into());
    let row = insert_row(conn, auth, table, pk, &cols, &json!({
        "testRecordId": nid, "testNo": test_no, "snId": sn_id, "snCode": sn, "mesWoId": wo,
        "woNo": obj_str(body, &["woNo","wo_no"]), "cardId": obj_i64(body, &["cardId","card_id"]),
        "stepRecordId": obj_i64(body, &["stepRecordId","step_record_id"]), "processId": obj_i64(body, &["processId","process_id"]),
        "processCode": obj_str(body, &["processCode","process_code"]), "processName": obj_str(body, &["processName","process_name"]),
        "contentRefId": obj_i64(body, &["contentRefId","content_ref_id"]), "contentVersion": obj_str(body, &["contentVersion","content_version"]),
        "testItemId": item_id, "itemCode": code, "itemName": name, "dataType": dtype,
        "unit": obj_str(body, &["unit"]).or(item_unit), "numericValue": body.get("numericValue"), "textValue": obj_str(body, &["textValue","text_value"]),
        "upperLimit": body.get("upperLimit").or_else(|| body.get("upper_limit")).cloned().or(item_hi), "lowerLimit": body.get("lowerLimit").or_else(|| body.get("lower_limit")).cloned().or(item_lo),
        "targetValue": body.get("targetValue").or_else(|| body.get("target_value")).cloned().or(item_target), "passEnum": obj_str(body, &["passEnum","pass_enum"]),
        "result": result, "testerId": auth.user_id, "testerName": auth.user_name,
        "equipmentId": obj_i64(body, &["equipmentId","equipment_id"]), "equipmentCode": obj_str(body, &["equipmentCode","equipment_code"]),
        "testMode": obj_str(body, &["testMode","test_mode"]).unwrap_or_else(|| default_mode.into()), "testTime": "__NOW__", "remark": obj_str(body, &["remark"])
    })).await?;
    Ok(row)
}

async fn flash_test_record_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let table = "mes_test_record";
    let pk = "test_record_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["test_no", "sn_code", "item_code", "item_name", "result"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "summary" {
        let items = util::rows(
            conn, "SELECT row_to_json(t)::text FROM (SELECT COALESCE(NULLIF(result,''),'PENDING') AS result, COUNT(*)::bigint AS cnt FROM mes_test_record WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY 1) t",
            &[util::opt(&auth.tenant_id)],
        ).await?;
        let mut total = 0i64; let mut passed = 0i64; let mut failed = 0i64; let mut pending = 0i64;
        for x in &items {
            let c = x.get("cnt").and_then(util::value_as_i64).unwrap_or(0); let r = x.get("result").and_then(Value::as_str).unwrap_or("");
            total += c; if r == "PASS" { passed += c; } else if r == "FAIL" { failed += c; } else if r == "PENDING" { pending += c; }
        }
        let rate = if total > 0 { round4(passed as f64 * 100.0 / total as f64) } else { 0.0 };
        return Ok(Json(ApiEnvelope::ok(json!({ "total": total, "passed": passed, "failed": failed, "pending": pending, "passRate": rate, "byResult": items }))));
    }
    if method == "GET" && first == "test-no" && segs.len() == 2 {
        let items = util::rows(
            conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_test_record WHERE tenant_id=$1 AND test_no=$2 AND COALESCE(del_flag,'0')='0' ORDER BY test_record_id LIMIT 100) t",
            &[util::opt(&auth.tenant_id), util::opt(segs[1])],
        ).await?;
        let n = items.len();
        if n == 0 { return Err(util::not_found(Locale::Zh, "bill.not_found")); }
        return Ok(Json(ApiEnvelope::ok(json!({ "testNo": segs[1], "items": items, "total": n }))));
    }
    if method == "POST" && first == "begin" {
        let row = flash_create_test_record(conn, auth, body, "MANUAL").await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "POST" && first == "report" {
        let rid = obj_i64(body, &["testRecordId","test_record_id"]);
        let row = if let Some(id) = rid {
            let cur = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let result = obj_str(body, &["result"]).unwrap_or_else(|| {
                let nv = body.get("numericValue").and_then(Value::as_f64).or_else(|| cur.get("numeric_value").and_then(Value::as_f64));
                let lo = cur.get("lower_limit").and_then(Value::as_f64); let hi = cur.get("upper_limit").and_then(Value::as_f64);
                match nv { Some(v) => { if lo.map(|l| v < l).unwrap_or(false) || hi.map(|h| v > h).unwrap_or(false) { "FAIL".into() } else { "PASS".into() } } None => "PASS".into() }
            });
            let mut patch = json!({ "result": result, "testTime": "__NOW__", "testerId": auth.user_id, "testerName": auth.user_name });
            if let Some(o) = patch.as_object_mut() {
                if let Some(v) = body.get("numericValue").or_else(|| body.get("numeric_value")) { o.insert("numericValue".into(), v.clone()); }
                if let Some(v) = obj_str(body, &["textValue","text_value"]) { o.insert("textValue".into(), json!(v)); }
                if let Some(v) = obj_str(body, &["remark"]) { o.insert("remark".into(), json!(v)); }
            }
            update_row(conn, auth, table, pk, &cols, &id.to_string(), &patch).await?
        } else {
            let mut b = body.as_object().cloned().unwrap_or_default();
            if obj_str(body, &["result"]).is_none() { b.insert("result".into(), json!("PASS")); }
            flash_create_test_record(conn, auth, &Value::Object(b), "MANUAL").await?
        };
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn flash_create_flash_record(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value, default_mode: &str,
) -> Result<Value, ApiError> {
    let table = "mes_flash_record";
    let pk = "flash_record_id";
    let cols = load_cols(conn, table).await?;
    let sn_id = obj_i64(body, &["snId","sn_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing snId"))?;
    let wo = obj_i64(body, &["mesWoId","mes_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mesWoId"))?;
    let sn = obj_str(body, &["snCode","sn_code"]).unwrap_or_else(|| format!("SN-{}", sn_id));
    let result = obj_str(body, &["result"]).unwrap_or_else(|| "PENDING".into());
    let nid = match obj_i64(body, &["flashRecordId","flash_record_id"]) { Some(v) => v, None => util::next_id(&mut *conn, table, pk).await? };
    let row = insert_row(conn, auth, table, pk, &cols, &json!({
        "flashRecordId": nid, "flashNo": obj_str(body, &["flashNo","flash_no"]).unwrap_or_else(|| format!("FL-{:06}", nid)),
        "flashTypeId": obj_i64(body, &["flashTypeId","flash_type_id"]), "flashTypeCode": obj_str(body, &["flashTypeCode","flash_type_code"]),
        "snId": sn_id, "snCode": sn, "mesWoId": wo, "woNo": obj_str(body, &["woNo","wo_no"]),
        "cardId": obj_i64(body, &["cardId","card_id"]), "stepRecordId": obj_i64(body, &["stepRecordId","step_record_id"]),
        "processId": obj_i64(body, &["processId","process_id"]), "processCode": obj_str(body, &["processCode","process_code"]), "processName": obj_str(body, &["processName","process_name"]),
        "contentRefType": obj_str(body, &["contentRefType","content_ref_type"]), "contentRefId": obj_i64(body, &["contentRefId","content_ref_id"]),
        "contentVersion": obj_str(body, &["contentVersion","content_version"]), "contentPayload": obj_str(body, &["contentPayload","content_payload"]),
        "contentChecksum": obj_str(body, &["contentChecksum","content_checksum"]), "equipmentId": obj_i64(body, &["equipmentId","equipment_id"]),
        "equipmentCode": obj_str(body, &["equipmentCode","equipment_code"]), "operatorId": auth.user_id, "operatorName": auth.user_name,
        "flashTime": "__NOW__", "result": result, "failReason": obj_str(body, &["failReason","fail_reason"]),
        "retryCount": obj_i64(body, &["retryCount","retry_count"]).unwrap_or(0),
        "flashMode": obj_str(body, &["flashMode","flash_mode"]).unwrap_or_else(|| default_mode.into()), "remark": obj_str(body, &["remark"])
    })).await?;
    Ok(row)
}

async fn flash_exec_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let table = "mes_flash_record";
    let pk = "flash_record_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["flash_no", "sn_code", "wo_no", "result", "equipment_code"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "pending" {
        let data = list_rows(conn, table, pk, &cols, "pageSize=500", &[], &[("result", "PENDING".into()), ("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "sn-options" {
        let items = util::rows(
            conn, "SELECT row_to_json(t)::text FROM (SELECT DISTINCT sn_id, sn_code FROM mes_flash_record WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' ORDER BY sn_id LIMIT 500) t",
            &[util::opt(&auth.tenant_id)],
        ).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "POST" && first == "confirm" {
        let rid = obj_i64(body, &["flashRecordId","flash_record_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing flashRecordId"))?;
        let cur = fetch_pk(conn, table, pk, &cols, &rid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let result = obj_str(body, &["result"]).unwrap_or_else(|| cur.get("result").and_then(Value::as_str).unwrap_or("PASS").to_string());
        let patch = json!({ "result": result, "failReason": obj_str(body, &["failReason","fail_reason"]), "flashTime": "__NOW__", "operatorId": auth.user_id, "operatorName": auth.user_name });
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &rid.to_string(), &patch).await?)));
    }
    if method == "POST" && segs.is_empty() {
        let row = flash_create_flash_record(conn, auth, body, "MANUAL").await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && segs.is_empty() {
        let id = obj_i64(body, &["flashRecordId","flash_record_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing flashRecordId"))?;
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn flash_pool_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let table = "mes_resource_pool";
    let pk = "pool_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["pool_code", "pool_name", "resource_type", "source"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "allocate" {
        let pid = obj_i64(body, &["poolId","pool_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing poolId"))?;
        let count = obj_i64(body, &["count","quantity"]).unwrap_or(1).max(1);
        let cur = fetch_pk(conn, table, pk, &cols, &pid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let total = cur.get("total_count").and_then(util::value_as_i64).unwrap_or(0);
        let used = cur.get("used_count").and_then(util::value_as_i64).unwrap_or(0);
        if total - used < count { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "insufficient pool resources")); }
        let row = update_row(conn, auth, table, pk, &cols, &pid.to_string(), &json!({ "usedCount": used + count })).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "pool": row, "allocated": count, "remaining": total - used - count }))));
    }
    if segs.len() == 2 && first == "import" && method == "POST" {
        let pid = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, pid, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let add = obj_i64(body, &["count","quantity"]).unwrap_or(1).max(1);
        let total = cur.get("total_count").and_then(util::value_as_i64).unwrap_or(0) + add;
        let row = update_row(conn, auth, table, pk, &cols, pid, &json!({ "totalCount": total })).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "pool": row, "imported": add, "totalCount": total }))));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        for (k, ks) in [("pool_code", vec!["poolCode","pool_code"]), ("pool_name", vec!["poolName","pool_name"]), ("resource_type", vec!["resourceType","resource_type"])] {
            if obj_str(body, &ks).filter(|s| !s.is_empty()).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", k))); }
        }
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_str(body, &["allocStrategy","alloc_strategy"]).is_none() { b.insert("allocStrategy".into(), json!("FIFO")); }
        if obj_str(body, &["status"]).is_none() { b.insert("status".into(), json!("ENABLED")); }
        if obj_i64(body, &["usedCount","used_count"]).is_none() { b.insert("usedCount".into(), json!(0)); }
        if obj_i64(body, &["totalCount","total_count"]).is_none() { b.insert("totalCount".into(), json!(0)); }
        return Ok(Json(ApiEnvelope::ok(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?)));
    }
    if method == "PUT" && segs.is_empty() {
        let id = obj_i64(body, &["poolId","pool_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing poolId"))?;
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn flash_report_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    if method == "POST" && first == "flash" && second == "auto" {
        let row = flash_create_flash_record(conn, auth, body, "AUTO").await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "generated": true, "record": row }))));
    }
    if method == "POST" && first == "test" && second == "auto" {
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_str(body, &["result"]).is_none() { b.insert("result".into(), json!("PASS")); }
        let row = flash_create_test_record(conn, auth, &Value::Object(b), "AUTO").await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "generated": true, "record": row }))));
    }
    if method == "GET" && first == "station" && second == "pending" {
        let cols = load_cols(conn, "mes_flash_record").await?;
        let data = list_rows(conn, "mes_flash_record", "flash_record_id", &cols, "pageSize=500", &[], &[("result", "PENDING".into()), ("__tenant__", auth.tenant_id.clone())]).await?;
        let mut stations: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
        for x in data.get("items").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
            let k = x.get("equipment_code").and_then(Value::as_str).unwrap_or("UNASSIGNED").to_string();
            *stations.entry(k).or_insert(0) += 1;
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "items": data.get("items").cloned().unwrap_or_else(|| json!([])), "total": data.get("total"), "stations": stations }))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn md5_of(conn: &mut sqlx::PgConnection, s: &str) -> String {
    util::rows(conn, "SELECT to_json(md5($1::text))::text", &[util::opt(s)]).await.ok()
        .and_then(|v| v.first().and_then(Value::as_str).map(String::from)).unwrap_or_default()
}

async fn label_create_print(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, template: &Value, subject: &Value,
    print_source: &str, original_log_id: Option<i64>, reprint_reason: Option<String>,
) -> Result<Value, ApiError> {
    let tcols = load_cols(conn, "mes_label_template").await?;
    let lcols = load_cols(conn, "mes_label_print_log").await?;
    let kcols = load_cols(conn, "mes_label_print_task").await?;
    let tid = template.get("template_id").and_then(util::value_as_i64).unwrap_or(0);
    let tcode = template.get("template_code").and_then(Value::as_str).unwrap_or("").to_string();
    let tcontent = template.get("content").and_then(Value::as_str).unwrap_or("").to_string();
    let host = template.get("printer_host").and_then(Value::as_str).map(String::from);
    let port = template.get("printer_port").and_then(util::value_as_i64).unwrap_or(9100) as i32;
    let rev = template.get("template_revision").and_then(util::value_as_i64).unwrap_or(1);
    let stype = obj_str(subject, &["subjectType","subject_type"]).unwrap_or_else(|| "SN".into());
    let sid = obj_i64(subject, &["subjectId","subject_id"]).unwrap_or(0);
    let scode = obj_str(subject, &["subjectCode","subject_code"]).unwrap_or_default();
    let payload = tcontent.replace("{sn}", &scode).replace("{SN}", &scode).replace("{lot}", &scode).replace("{subject}", &scode);
    let fingerprint = md5_of(conn, &format!("{}|{}|{}|{}|{}", tid, stype, scode, print_source, original_log_id.unwrap_or(0))).await;
    let log_id = util::next_id(&mut *conn, "mes_label_print_log", "log_id").await?;
    let task_id = util::next_id(&mut *conn, "mes_label_print_task", "task_id").await?;
    let snapshot = json!({ "templateId": tid, "templateCode": tcode, "templateRevision": rev, "content": tcontent, "subjectType": stype, "subjectId": sid, "subjectCode": scode }).to_string();
    let content_hash = md5_of(conn, &tcontent).await;
    let payload_hash = md5_of(conn, &payload).await;
    let snapshot_hash = md5_of(conn, &snapshot).await;
    let log = insert_row(conn, auth, "mes_label_print_log", "log_id", &lcols, &json!({
        "logId": log_id, "snId": if stype == "SN" { Some(sid) } else { None }, "snCode": if stype == "SN" { Some(scode.clone()) } else { None },
        "templateId": tid, "templateCode": tcode, "printerHost": host, "printerPort": port, "printTime": "__NOW__", "result": "SUCCESS",
        "printSource": print_source, "operatorId": auth.user_id, "operatorName": auth.user_name, "templateRevision": rev,
        "originalPrintLogId": original_log_id, "templateSnapshot": tcontent.clone(), "fieldSnapshot": json!({ "subjectCode": scode, "subjectType": stype }).to_string(),
        "renderedPayload": payload.clone(), "contentHash": content_hash, "payloadHash": payload_hash,
        "payloadCharset": "UTF-8", "snapshotMode": "FROZEN", "reprintReason": reprint_reason, "subjectType": stype,
        "subjectId": sid, "subjectCode": scode, "remark": obj_str(subject, &["remark"])
    })).await?;
    let task = insert_row(conn, auth, "mes_label_print_task", "task_id", &kcols, &json!({
        "taskId": task_id, "taskKey": fingerprint.clone(), "requestFingerprint": fingerprint, "snId": if stype == "SN" { Some(sid) } else { None },
        "templateId": tid, "templateRevision": rev, "printSource": print_source, "originalPrintLogId": original_log_id,
        "reprintReason": reprint_reason, "frozenRecord": snapshot.clone(), "recordHash": snapshot_hash,
        "status": "SUCCESS", "attemptCount": 1, "completedAt": "__NOW__", "subjectType": stype, "subjectId": sid, "subjectCode": scode
    })).await?;
    Ok(json!({ "task": task, "log": log }))
}

async fn label_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let sub = segs.first().copied().unwrap_or("");
    let rest = if segs.is_empty() { &segs[..] } else { &segs[1..] };
    let ttable = "mes_label_template";
    let tpk = "template_id";
    let tcols = load_cols(conn, ttable).await?;
    if sub != "template" {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    let first = rest.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, ttable, tpk, &tcols, query, &["template_code", "template_name", "label_type"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "subject-history" {
        let cols = load_cols(conn, "mes_label_print_log").await?;
        let data = list_rows(conn, "mes_label_print_log", "log_id", &cols, query, &["subject_code", "sn_code", "template_code"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "print-subject" {
        let tid = obj_i64(body, &["templateId","template_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing templateId"))?;
        let t = fetch_pk(conn, ttable, tpk, &tcols, &tid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if t.get("enabled").and_then(Value::as_str) == Some("N") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "template disabled")); }
        let out = label_create_print(conn, auth, &t, body, "MANUAL", None, None).await?;
        return Ok(Json(ApiEnvelope::ok(out)));
    }
    if method == "POST" && first == "subject-reprint" {
        let tid = obj_i64(body, &["templateId","template_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing templateId"))?;
        let t = fetch_pk(conn, ttable, tpk, &tcols, &tid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let orig = obj_i64(body, &["originalPrintLogId","original_print_log_id"]);
        let out = label_create_print(conn, auth, &t, body, "REPRINT", orig, obj_str(body, &["reprintReason","reprint_reason","reason"])).await?;
        return Ok(Json(ApiEnvelope::ok(out)));
    }
    if method == "POST" && first == "reprint" {
        let lid = obj_i64(body, &["logId","log_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing logId"))?;
        let lcols = load_cols(conn, "mes_label_print_log").await?;
        let orig = fetch_pk(conn, "mes_label_print_log", "log_id", &lcols, &lid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let tid = orig.get("template_id").and_then(util::value_as_i64).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing templateId"))?;
        let t = fetch_pk(conn, ttable, tpk, &tcols, &tid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let subj = json!({ "subjectType": orig.get("subject_type").and_then(Value::as_str).unwrap_or("SN"), "subjectId": orig.get("subject_id").and_then(util::value_as_i64).unwrap_or(0), "subjectCode": orig.get("subject_code").or_else(|| orig.get("sn_code")).and_then(Value::as_str).unwrap_or(""), "remark": obj_str(body, &["remark"]) });
        let out = label_create_print(conn, auth, &t, &subj, "REPRINT", Some(lid), obj_str(body, &["reason","reprintReason","reprint_reason"])).await?;
        return Ok(Json(ApiEnvelope::ok(out)));
    }
    if method == "GET" && first == "print-task" && rest.len() == 2 {
        let cols = load_cols(conn, "mes_label_print_task").await?;
        let row = fetch_pk(conn, "mes_label_print_task", "task_id", &cols, rest[1], &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if rest.len() == 2 && rest[1] == "preview" && method == "GET" {
        let t = fetch_pk(conn, ttable, tpk, &tcols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let content = t.get("content").and_then(Value::as_str).unwrap_or("");
        let sample = "SN-DEMO-0001";
        let preview = content.replace("{sn}", sample).replace("{SN}", sample).replace("{lot}", sample).replace("{subject}", sample);
        return Ok(Json(ApiEnvelope::ok(json!({ "template": t, "preview": preview, "subjectCode": sample }))));
    }
    if rest.len() == 2 && rest[1] == "test-print" && method == "POST" {
        let t = fetch_pk(conn, ttable, tpk, &tcols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let subj = json!({ "subjectType": "SN", "subjectId": 0, "subjectCode": obj_str(body, &["subjectCode","subject_code"]).unwrap_or_else(|| "TEST-PRINT".into()) });
        let out = label_create_print(conn, auth, &t, &subj, "TEST", None, None).await?;
        return Ok(Json(ApiEnvelope::ok(out)));
    }
    if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, ttable, tpk, &tcols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, ttable, tpk, &tcols, first).await?)));
        }
    }
    if method == "POST" && rest.is_empty() {
        for (k, ks) in [("template_code", vec!["templateCode","template_code"]), ("template_name", vec!["templateName","template_name"])] {
            if obj_str(body, &ks).filter(|s| !s.is_empty()).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", k))); }
        }
        let mut b = body.as_object().cloned().unwrap_or_default();
        for (k, v) in [("labelType","SN"),("labelLang","TSPL")] {
            if obj_str(body, &[k, &snake_case(k)]).is_none() { b.insert(k.into(), json!(v)); }
        }
        if obj_i64(body, &["widthMm","width_mm"]).is_none() { b.insert("widthMm".into(), json!(60)); }
        if obj_i64(body, &["heightMm","height_mm"]).is_none() { b.insert("heightMm".into(), json!(40)); }
        if obj_i64(body, &["printerPort","printer_port"]).is_none() { b.insert("printerPort".into(), json!(9100)); }
        if obj_str(body, &["enabled"]).is_none() { b.insert("enabled".into(), json!("Y")); }
        return Ok(Json(ApiEnvelope::ok(insert_row(conn, auth, ttable, tpk, &tcols, &Value::Object(b)).await?)));
    }
    if method == "PUT" && rest.is_empty() {
        let id = obj_i64(body, &["templateId","template_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing templateId"))?;
        let cur = fetch_pk(conn, ttable, tpk, &tcols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_i64(body, &["templateRevision","template_revision"]).is_none() {
            b.insert("templateRevision".into(), json!(cur.get("template_revision").and_then(util::value_as_i64).unwrap_or(1) + 1));
        }
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, ttable, tpk, &tcols, &id.to_string(), &Value::Object(b)).await?)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn lt_lot_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let table = "lt_lot"; let pk = "lot_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["lot_code", "material_code", "material_name", "supplier_lot"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "by-code" && segs.len() == 2 {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_lot WHERE tenant_id=$1 AND lot_code=$2 AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(segs[1])]).await?;
        let row = items.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "GET" && first == "fefo" && segs.len() == 2 {
        let mid = segs[1];
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT *, (quantity - COALESCE(consumed_qty,0)) AS available_qty FROM lt_lot WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND material_id=CAST($2 AS bigint) AND COALESCE(status,'IN_STOCK')='IN_STOCK' AND COALESCE(qc_status,'PENDING') NOT IN ('FAIL','HOLD','QUARANTINE') AND (quantity - COALESCE(consumed_qty,0)) > 0 ORDER BY expiry_date NULLS LAST, produced_date NULLS LAST, lot_id) t", &[util::opt(&auth.tenant_id), util::opt(mid)]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "GET" && first == "trace" && segs.len() == 2 {
        let lot = fetch_pk(conn, table, pk, &cols, segs[1], &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let p = util::opt(&auth.tenant_id); let lid = util::opt(segs[1]);
        let bindings = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_sn_binding WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY binding_id) t", &[p.clone(), lid.clone()]).await?;
        let consumptions = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY consumption_id) t", &[p.clone(), lid.clone()]).await?;
        let allocations = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_lot_allocation WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) ORDER BY allocation_id) t", &[p.clone(), lid.clone()]).await?;
        let outputs = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_product_lot_output WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) ORDER BY output_id) t", &[p, lid]).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "lot": lot, "bindings": bindings, "consumptions": consumptions, "allocations": allocations, "outputs": outputs }))));
    }
    if method == "PUT" && segs.len() == 2 && !first.chars().all(|c| c.is_ascii_digit()) {
        let id = segs[1];
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) { return Err(util::not_found(Locale::Zh, "bill.not_found")); }
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let patch = match first {
            "quarantine" => json!({ "status": "QUARANTINE", "qcStatus": "HOLD", "remark": obj_str(body, &["remark","reason"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) }),
            "scrap" => json!({ "status": "SCRAPPED", "qcStatus": "FAIL", "remark": obj_str(body, &["remark","reason"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) }),
            "release" => json!({ "status": "IN_STOCK", "qcStatus": "PASS", "remark": obj_str(body, &["remark","reason"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) }),
            "qc-status" => {
                let q = obj_str(body, &["qcStatus","qc_status"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing qcStatus"))?;
                json!({ "qcStatus": q, "remark": obj_str(body, &["remark","reason"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) })
            }
            _ => return Err(util::not_found(Locale::Zh, "bill.not_found")),
        };
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &patch).await?)));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        if obj_str(body, &["lotCode","lot_code"]).filter(|s| !s.is_empty()).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing lotCode")); }
        if obj_i64(body, &["materialId","material_id"]).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing materialId")); }
        if body.get("quantity").and_then(Value::as_f64).map(|v| v > 0.0).unwrap_or(false) == false { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0")); }
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_str(body, &["status"]).is_none() { b.insert("status".into(), json!("IN_STOCK")); }
        if obj_str(body, &["qcStatus","qc_status"]).is_none() { b.insert("qcStatus".into(), json!("PENDING")); }
        if body.get("consumedQty").is_none() && body.get("consumed_qty").is_none() { b.insert("consumedQty".into(), json!(0)); }
        return Ok(Json(ApiEnvelope::ok(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?)));
    }
    if method == "PUT" && segs.is_empty() {
        let id = obj_i64(body, &["lotId","lot_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing lotId"))?;
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn lt_binding_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let table = "lt_sn_binding"; let pk = "binding_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["sn_code", "lot_code"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "by-sn" && segs.len() == 2 {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_sn_binding WHERE tenant_id=$1 AND sn_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY binding_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(segs[1])]).await?;
        let row = items.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "GET" && first == "by-lot" && segs.len() == 2 {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_sn_binding WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY binding_id) t", &[util::opt(&auth.tenant_id), util::opt(segs[1])]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        let sn_id = obj_i64(body, &["snId","sn_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing snId"))?;
        let lot_id = obj_i64(body, &["lotId","lot_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing lotId"))?;
        let scols = load_cols(conn, "pro_sn").await?;
        let sn = fetch_pk(conn, "pro_sn", "sn_id", &scols, &sn_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "sn not found"))?;
        let lcols = load_cols(conn, "lt_lot").await?;
        let lot = fetch_pk(conn, "lt_lot", "lot_id", &lcols, &lot_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "lot not found"))?;
        let dup = util::rows(conn, "SELECT to_json(binding_id)::text FROM lt_sn_binding WHERE tenant_id=$1 AND sn_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1", &[util::opt(&auth.tenant_id), util::opt(&sn_id.to_string())]).await?;
        if !dup.is_empty() && body.get("allowRebind").and_then(Value::as_bool) != Some(true) { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "sn already bound")); }
        let material_id = obj_i64(body, &["materialId","material_id"]).or_else(|| lot.get("material_id").and_then(util::value_as_i64)).unwrap_or(0);
        let sn_code = sn.get("sn_code").and_then(Value::as_str).map(String::from);
        let lot_code = lot.get("lot_code").and_then(Value::as_str).map(String::from);
        let row = insert_row(conn, auth, table, pk, &cols, &json!({
            "bindingId": obj_i64(body, &["bindingId","binding_id"]), "snId": sn_id, "snCode": sn_code, "lotId": lot_id, "lotCode": lot_code,
            "materialId": material_id, "boundTime": "__NOW__", "boundBy": auth.user_id
        })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn lt_lot_available(conn: &mut sqlx::PgConnection, tenant: &str, material_id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT *, (quantity - COALESCE(consumed_qty,0)) AS available_qty FROM lt_lot WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND material_id=CAST($2 AS bigint) AND COALESCE(status,'IN_STOCK')='IN_STOCK' AND COALESCE(qc_status,'PENDING') NOT IN ('FAIL','HOLD','QUARANTINE') AND (quantity - COALESCE(consumed_qty,0)) > 0 ORDER BY expiry_date NULLS LAST, produced_date NULLS LAST, lot_id) t", &[util::opt(tenant), util::opt(&material_id.to_string())]).await.map_err(ApiError::from)
}

async fn lt_consume_from_lot(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, lot: &Value, wo_id: i64, wo_no: Option<String>, qty: f64,
    remark: Option<String>, source_type: &str, command_id: &str, line_no: i64, process_id: Option<i64>,
) -> Result<Value, ApiError> {
    let ccols = load_cols(conn, "lt_wo_consumption").await?;
    let lot_id = lot.get("lot_id").and_then(util::value_as_i64).unwrap_or(0);
    let lot_code = lot.get("lot_code").and_then(Value::as_str).unwrap_or("").to_string();
    let material_id = lot.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
    let material_code = lot.get("material_code").and_then(Value::as_str).unwrap_or("").to_string();
    let cur_consumed = lot.get("consumed_qty").and_then(Value::as_f64).unwrap_or(0.0);
    let lcols2 = load_cols(conn, "lt_lot").await?;
    update_row(conn, auth, "lt_lot", "lot_id", &lcols2, &lot_id.to_string(), &json!({ "consumedQty": cur_consumed + qty })).await?;
    let cid = util::next_id(&mut *conn, "lt_wo_consumption", "consumption_id").await?;
    let cons = insert_row(conn, auth, "lt_wo_consumption", "consumption_id", &ccols, &json!({
        "consumptionId": cid, "woId": wo_id, "woNo": wo_no, "lotId": lot_id, "lotCode": lot_code, "materialId": material_id,
        "materialCode": material_code, "consumedQty": qty, "consumedTime": "__NOW__", "operatorId": auth.user_id,
        "operatorName": auth.user_name, "remark": remark
    })).await?;
    let acols = load_cols(conn, "lt_lot_allocation").await?;
    let aid = util::next_id(&mut *conn, "lt_lot_allocation", "allocation_id").await?;
    let evidence = json!({ "consumptionId": cid, "woId": wo_id, "lotId": lot_id, "quantity": qty }).to_string();
    let ev_hash = md5_of(conn, &evidence).await;
    let alloc = insert_row(conn, auth, "lt_lot_allocation", "allocation_id", &acols, &json!({
        "allocationId": aid, "commandId": command_id, "lineNo": line_no, "lotId": lot_id,
        "materialId": material_id, "quantity": qty, "sourceType": source_type, "sourceId": wo_id, "sourceLineId": 0,
        "allocationVersion": lot.get("allocation_version").and_then(util::value_as_i64).unwrap_or(1),
        "evidenceJson": evidence, "evidenceHash": ev_hash, "processId": process_id
    })).await?;
    let _ = alloc;
    let _ = aid;
    Ok(cons)
}

async fn lt_consumption_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let table = "lt_wo_consumption"; let pk = "consumption_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["wo_no", "lot_code", "material_code"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "by-wo" && segs.len() == 2 {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE tenant_id=$1 AND wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY consumption_id) t", &[util::opt(&auth.tenant_id), util::opt(segs[1])]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "GET" && first == "by-lot" && segs.len() == 2 {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY consumption_id) t", &[util::opt(&auth.tenant_id), util::opt(segs[1])]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "GET" && first == "fefo" && segs.len() == 3 {
        let items = lt_lot_available(conn, &auth.tenant_id, segs[2].parse().unwrap_or(0)).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "woId": segs[1], "materialId": segs[2], "items": items, "total": n }))));
    }
    if method == "GET" && first == "pick-sources" && segs.len() == 4 {
        let items = lt_lot_available(conn, &auth.tenant_id, segs[2].parse().unwrap_or(0)).await?;
        let total: f64 = items.iter().filter_map(|x| x.get("available_qty").and_then(Value::as_f64)).sum();
        return Ok(Json(ApiEnvelope::ok(json!({ "woId": segs[1], "materialId": segs[2], "processId": segs[3], "items": items, "total": items.len(), "totalAvailable": total }))));
    }
    if method == "POST" && first == "pick" {
        let wo_id = obj_i64(body, &["woId","wo_id","mesWoId","mes_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing woId"))?;
        let material_id = obj_i64(body, &["materialId","material_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing materialId"))?;
        let qty = body.get("quantity").or_else(|| body.get("qty")).and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"))?;
        let process_id = obj_i64(body, &["processId","process_id"]);
        let lots = lt_lot_available(conn, &auth.tenant_id, material_id).await?;
        let total: f64 = lots.iter().filter_map(|x| x.get("available_qty").and_then(Value::as_f64)).sum();
        if total + 1e-9 < qty { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "insufficient lot quantity")); }
        let cmd = obj_str(body, &["commandId","command_id"]).unwrap_or_else(|| format!("PICK-{}-{}-{}", wo_id, material_id, qty));
        let mut remain = qty; let mut picked = Vec::new(); let mut line_no = 1i64;
        for lot in &lots {
            if remain <= 1e-9 { break; }
            let avail = lot.get("available_qty").and_then(Value::as_f64).unwrap_or(0.0);
            let take = remain.min(avail);
            let cons = lt_consume_from_lot(conn, auth, lot, wo_id, obj_str(body, &["woNo","wo_no"]), take, obj_str(body, &["remark"]), "FEFO_PICK", &cmd, line_no, process_id).await?;
            picked.push(json!({ "lotId": lot.get("lot_id"), "lotCode": lot.get("lot_code"), "quantity": take, "consumptionId": cons.get("consumption_id") }));
            remain -= take; line_no += 1;
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "woId": wo_id, "materialId": material_id, "requested": qty, "pickedTotal": qty - remain, "shortfall": remain.max(0.0), "picked": picked }))));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        let wo_id = obj_i64(body, &["woId","wo_id","mesWoId","mes_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing woId"))?;
        let lot_id = obj_i64(body, &["lotId","lot_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing lotId"))?;
        let qty = body.get("consumedQty").or_else(|| body.get("consumed_qty")).or_else(|| body.get("quantity")).and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "consumedQty must be > 0"))?;
        let lcols = load_cols(conn, "lt_lot").await?;
        let lot = fetch_pk(conn, "lt_lot", "lot_id", &lcols, &lot_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "lot not found"))?;
        let qty_total = lot.get("quantity").and_then(Value::as_f64).unwrap_or(0.0);
        let consumed = lot.get("consumed_qty").and_then(Value::as_f64).unwrap_or(0.0);
        if qty > qty_total - consumed + 1e-9 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "insufficient lot quantity")); }
        let cmd = obj_str(body, &["commandId","command_id"]).unwrap_or_else(|| format!("CONSUME-{}-{}", wo_id, lot_id));
        let cons = lt_consume_from_lot(conn, auth, &lot, wo_id, obj_str(body, &["woNo","wo_no"]), qty, obj_str(body, &["remark"]), "MANUAL", &cmd, 1, obj_i64(body, &["processId","process_id"])).await?;
        return Ok(Json(ApiEnvelope::ok(cons)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn lt_trace_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], body: &Value,
) -> ApiResult<Value> {
    let first = segs.first().copied().unwrap_or(""); let second = segs.get(1).copied().unwrap_or("");
    if method != "POST" { return Err(util::not_found(Locale::Zh, "bill.not_found")); }
    if first == "product-output" {
        let lot_id = obj_i64(body, &["lotId","lot_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing lotId"))?;
        let lcols = load_cols(conn, "lt_lot").await?;
        let lot = fetch_pk(conn, "lt_lot", "lot_id", &lcols, &lot_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "lot not found"))?;
        let cols = load_cols(conn, "pro_product_lot_output").await?;
        let oid = obj_i64(body, &["outputId","output_id"]).unwrap_or(util::next_id(&mut *conn, "pro_product_lot_output", "output_id").await?);
        let qty = body.get("quantity").and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"))?;
        let row = insert_row(conn, auth, "pro_product_lot_output", "output_id", &cols, &json!({
            "outputId": oid, "commandId": obj_str(body, &["commandId","command_id"]).unwrap_or_else(|| format!("OUT-{}-{}", lot_id, oid)),
            "lineNo": obj_i64(body, &["lineNo","line_no"]).unwrap_or(1), "mesWoId": obj_i64(body, &["mesWoId","mes_wo_id","woId","wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mesWoId"))?,
            "cardId": obj_i64(body, &["cardId","card_id"]).unwrap_or(0), "stepRecordId": obj_i64(body, &["stepRecordId","step_record_id"]).unwrap_or(0),
            "lotId": lot_id, "sourceAllocationId": obj_i64(body, &["sourceAllocationId","source_allocation_id"]).unwrap_or(0),
            "materialId": obj_i64(body, &["materialId","material_id"]).or_else(|| lot.get("material_id").and_then(util::value_as_i64)).unwrap_or(0),
            "quantity": qty, "result": obj_str(body, &["result"]).unwrap_or_else(|| "OK".into()),
            "sourceVersion": obj_i64(body, &["sourceVersion","source_version"]).unwrap_or(1), "createdBy": auth.user_id
        })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if first == "lot-allocation" {
        let lot_id = obj_i64(body, &["lotId","lot_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing lotId"))?;
        let lcols = load_cols(conn, "lt_lot").await?;
        let lot = fetch_pk(conn, "lt_lot", "lot_id", &lcols, &lot_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "lot not found"))?;
        let cols = load_cols(conn, "lt_lot_allocation").await?;
        let qty = body.get("quantity").and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"))?;
        let aid = obj_i64(body, &["allocationId","allocation_id"]).unwrap_or(util::next_id(&mut *conn, "lt_lot_allocation", "allocation_id").await?);
        let evidence = body.get("evidenceJson").or_else(|| body.get("evidence_json")).and_then(Value::as_str).map(String::from).unwrap_or_else(|| json!({ "source": "lot-allocation" }).to_string());
        let ev_hash = body.get("evidenceHash").or_else(|| body.get("evidence_hash")).and_then(Value::as_str).map(String::from).unwrap_or(md5_of(conn, &evidence).await);
        let row = insert_row(conn, auth, "lt_lot_allocation", "allocation_id", &cols, &json!({
            "allocationId": aid, "commandId": obj_str(body, &["commandId","command_id"]).unwrap_or_else(|| format!("ALLOC-{}-{}", lot_id, aid)),
            "lineNo": obj_i64(body, &["lineNo","line_no"]).unwrap_or(1), "lotId": lot_id, "erpBatchId": obj_i64(body, &["erpBatchId","erp_batch_id"]),
            "materialId": obj_i64(body, &["materialId","material_id"]).or_else(|| lot.get("material_id").and_then(util::value_as_i64)).unwrap_or(0),
            "quantity": qty, "sourceType": obj_str(body, &["sourceType","source_type"]).unwrap_or_else(|| "TRACE".into()),
            "sourceId": obj_i64(body, &["sourceId","source_id"]).unwrap_or(0), "sourceLineId": obj_i64(body, &["sourceLineId","source_line_id"]).unwrap_or(0),
            "allocationVersion": obj_i64(body, &["allocationVersion","allocation_version"]).or_else(|| lot.get("allocation_version").and_then(util::value_as_i64)).unwrap_or(1),
            "evidenceJson": evidence, "evidenceHash": ev_hash
        })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if first == "sn-consumption" && second.is_empty() {
        let local_sn = obj_i64(body, &["localSnId","local_sn_id","snId","sn_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing localSnId"))?;
        let lot_id = obj_i64(body, &["componentLotId","component_lot_id","lotId","lot_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing componentLotId"))?;
        let lcols = load_cols(conn, "lt_lot").await?;
        let lot = fetch_pk(conn, "lt_lot", "lot_id", &lcols, &lot_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "lot not found"))?;
        let qty = body.get("quantity").and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"))?;
        let cols = load_cols(conn, "lt_sn_consumption").await?;
        let eid = obj_i64(body, &["entryId","entry_id"]).unwrap_or(util::next_id(&mut *conn, "lt_sn_consumption", "entry_id").await?);
        let row = insert_row(conn, auth, "lt_sn_consumption", "entry_id", &cols, &json!({
            "entryId": eid, "commandId": obj_str(body, &["commandId","command_id"]).unwrap_or_else(|| format!("SNC-{}-{}", local_sn, eid)),
            "lineNo": obj_i64(body, &["lineNo","line_no"]).unwrap_or(1), "identityId": obj_i64(body, &["identityId","identity_id"]).unwrap_or(local_sn),
            "localSnId": local_sn, "componentMaterialId": obj_i64(body, &["componentMaterialId","component_material_id"]).or_else(|| lot.get("material_id").and_then(util::value_as_i64)).unwrap_or(0),
            "componentLotId": lot_id, "quantity": qty, "woConsumptionId": obj_i64(body, &["woConsumptionId","wo_consumption_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing woConsumptionId"))?,
            "processId": obj_i64(body, &["processId","process_id"]), "operationRef": obj_str(body, &["operationRef","operation_ref"]).unwrap_or_else(|| "SN_CONSUME".into()),
            "entryType": obj_str(body, &["entryType","entry_type"]).unwrap_or_else(|| "CONSUME".into()), "originalEntryId": obj_i64(body, &["originalEntryId","original_entry_id"]),
            "policyVersion": obj_i64(body, &["policyVersion","policy_version"]).unwrap_or(1), "createdBy": auth.user_id
        })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if first == "sn-consumption" && (second == "reverse" || second == "correct") {
        let entry_id = obj_i64(body, &["entryId","entry_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing entryId"))?;
        let cols = load_cols(conn, "lt_sn_consumption").await?;
        let orig = fetch_pk(conn, "lt_sn_consumption", "entry_id", &cols, &entry_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let dup = util::rows(conn, "SELECT to_json(entry_id)::text FROM lt_sn_consumption WHERE tenant_id=$1 AND original_entry_id=CAST($2 AS bigint) AND entry_type IN ('REVERSE','CORRECT') LIMIT 1", &[util::opt(&auth.tenant_id), util::opt(&entry_id.to_string())]).await?;
        if !dup.is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "entry already adjusted")); }
        let oq = orig.get("quantity").and_then(Value::as_f64).unwrap_or(0.0);
        let (delta, etype) = if second == "reverse" { (-oq, "REVERSE") } else {
            let newq = body.get("quantity").or_else(|| body.get("newQuantity")).and_then(Value::as_f64).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing quantity"))?;
            let d = newq - oq;
            if d.abs() < 1e-9 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "quantity unchanged")); }
            (d, "CORRECT")
        };
        let eid = util::next_id(&mut *conn, "lt_sn_consumption", "entry_id").await?;
        let row = insert_row(conn, auth, "lt_sn_consumption", "entry_id", &cols, &json!({
            "entryId": eid, "commandId": obj_str(body, &["commandId","command_id"]).unwrap_or_else(|| format!("{}-{}", etype, entry_id)),
            "lineNo": 1, "identityId": orig.get("identity_id").and_then(util::value_as_i64).unwrap_or(0), "localSnId": orig.get("local_sn_id").and_then(util::value_as_i64).unwrap_or(0),
            "componentMaterialId": orig.get("component_material_id").and_then(util::value_as_i64).unwrap_or(0),
            "componentLotId": obj_i64(body, &["componentLotId","component_lot_id"]).or_else(|| orig.get("component_lot_id").and_then(util::value_as_i64)).unwrap_or(0),
            "quantity": delta, "woConsumptionId": orig.get("wo_consumption_id").and_then(util::value_as_i64).unwrap_or(0),
            "processId": orig.get("process_id").and_then(util::value_as_i64), "operationRef": obj_str(body, &["operationRef","operation_ref"]).or_else(|| orig.get("operation_ref").and_then(Value::as_str).map(String::from)).unwrap_or_else(|| "SN_CONSUME".into()),
            "entryType": etype, "originalEntryId": entry_id, "policyVersion": orig.get("policy_version").and_then(util::value_as_i64).unwrap_or(1), "createdBy": auth.user_id
        })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if first == "split-production-lot" {
        let src_id = obj_i64(body, &["sourceLotId","source_lot_id","lotId","lot_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing sourceLotId"))?;
        let qty = body.get("quantity").and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"))?;
        let lcols = load_cols(conn, "lt_lot").await?;
        let src = fetch_pk(conn, "lt_lot", "lot_id", &lcols, &src_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let total = src.get("quantity").and_then(Value::as_f64).unwrap_or(0.0);
        let consumed = src.get("consumed_qty").and_then(Value::as_f64).unwrap_or(0.0);
        if qty > total - consumed + 1e-9 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "insufficient lot quantity")); }
        let src_ver = src.get("allocation_version").and_then(util::value_as_i64).unwrap_or(1);
        let source_lot = update_row(conn, auth, "lt_lot", "lot_id", &lcols, &src_id.to_string(), &json!({ "quantity": total - qty, "allocationVersion": src_ver + 1 })).await?;
        let nid = util::next_id(&mut *conn, "lt_lot", "lot_id").await?;
        let new_code = obj_str(body, &["newLotCode","new_lot_code"]).unwrap_or_else(|| format!("{}-S{}", src.get("lot_code").and_then(Value::as_str).unwrap_or("LOT"), nid));
        let new_lot = insert_row(conn, auth, "lt_lot", "lot_id", &lcols, &json!({
            "lotId": nid, "lotCode": new_code,
            "materialId": src.get("material_id").and_then(util::value_as_i64).unwrap_or(0),
            "materialCode": src.get("material_code").and_then(Value::as_str), "materialName": src.get("material_name").and_then(Value::as_str),
            "supplierId": src.get("supplier_id").and_then(util::value_as_i64), "supplierName": src.get("supplier_name").and_then(Value::as_str),
            "supplierLot": src.get("supplier_lot").and_then(Value::as_str), "quantity": qty, "consumedQty": 0,
            "producedDate": src.get("produced_date").and_then(Value::as_str), "expiryDate": src.get("expiry_date").and_then(Value::as_str),
            "status": src.get("status").and_then(Value::as_str).unwrap_or("IN_STOCK"), "qcStatus": src.get("qc_status").and_then(Value::as_str).unwrap_or("PENDING"),
            "remark": obj_str(body, &["remark"]).or_else(|| Some(format!("split from lot {}", src_id))), "allocationVersion": 1
        })).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "sourceLot": source_lot, "newLot": new_lot }))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn lt_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    match segs.first().copied().unwrap_or("") {
        "lot" => lt_lot_handle(conn, auth, method, &segs[1..], query, body).await,
        "binding" => lt_binding_handle(conn, auth, method, &segs[1..], query, body).await,
        "consumption" => lt_consumption_handle(conn, auth, method, &segs[1..], query, body).await,
        "trace" => lt_trace_handle(conn, auth, method, &segs[1..], body).await,
        _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
    }
}


async fn ncr_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let sub = segs.first().copied().unwrap_or("");
    let rest = if segs.is_empty() { &segs[..] } else { &segs[1..] };
    let first = rest.first().copied().unwrap_or("");
    if sub == "defect-code" {
        let table = "ncr_defect_code"; let pk = "code_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["code", "name", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && first == "tree" {
            let flat = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM ncr_defect_code WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' ORDER BY COALESCE(parent_id,0), COALESCE(sort_order,0), code_id) t", &[util::opt(&auth.tenant_id)]).await?;
            let mut nodes: Vec<Value> = flat.iter().map(|x| { let mut m = x.clone(); if let Some(o)=m.as_object_mut(){ o.insert("children".into(), json!([])); } m }).collect();
            let mut roots: Vec<Value> = Vec::new();
            let all = nodes.clone();
            for n in nodes.iter_mut() {
                let pid = n.get("parent_id").and_then(util::value_as_i64).unwrap_or(0);
                if pid > 0 {
                    let mut attached = false;
                    for r in roots.iter_mut() { if attach_child(r, pid, n.clone()) { attached = true; break; } }
                    if !attached { /* orphan stays out of roots */ }
                }
            }
            fn attach_child(node: &mut Value, pid: i64, child: Value) -> bool {
                if node.get("code_id").and_then(util::value_as_i64) == Some(pid) {
                    if let Some(kids) = node.get_mut("children").and_then(Value::as_array_mut) { kids.push(child); }
                    return true;
                }
                if let Some(kids) = node.get_mut("children").and_then(Value::as_array_mut) {
                    for k in kids.iter_mut() { if attach_child(k, pid, child.clone()) { return true; } }
                }
                false
            }
            for n in nodes.iter() {
                let pid = n.get("parent_id").and_then(util::value_as_i64).unwrap_or(0);
                if pid == 0 || !all.iter().any(|p| p.get("code_id").and_then(util::value_as_i64) == Some(pid)) {
                    roots.push(n.clone());
                }
            }
            let total = all.len();
            // second pass: rebuild nested tree properly from roots
            fn build(flat: &[Value], parent: i64) -> Vec<Value> {
                let mut out = Vec::new();
                for x in flat {
                    let pid = x.get("parent_id").and_then(util::value_as_i64).unwrap_or(0);
                    if pid == parent {
                        let mut m = x.clone();
                        let kids = build(flat, x.get("code_id").and_then(util::value_as_i64).unwrap_or(0));
                        if let Some(o) = m.as_object_mut() { o.insert("children".into(), Value::Array(kids)); }
                        out.push(m);
                    }
                }
                out
            }
            let tree = build(&flat, 0);
            return Ok(Json(ApiEnvelope::ok(json!({ "items": tree, "tree": tree, "total": total }))));
        }
        if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
            }
        }
        if method == "POST" && rest.is_empty() {
            if obj_str(body, &["code"]).filter(|s| !s.is_empty()).is_none() || obj_str(body, &["name"]).filter(|s| !s.is_empty()).is_none() {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing code or name"));
            }
            let mut b = body.as_object().cloned().unwrap_or_default();
            if obj_i64(body, &["parentId","parent_id"]).is_none() { b.insert("parentId".into(), json!(0)); }
            if obj_i64(body, &["level"]).is_none() { b.insert("level".into(), json!(1)); }
            if obj_str(body, &["enabled"]).is_none() { b.insert("enabled".into(), json!("1")); }
            if obj_i64(body, &["sortOrder","sort_order"]).is_none() { b.insert("sortOrder".into(), json!(0)); }
            return Ok(Json(ApiEnvelope::ok(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?)));
        }
        if method == "PUT" && rest.is_empty() {
            let id = obj_i64(body, &["codeId","code_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing codeId"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if sub == "defect" {
        let table = "ncr_defect"; let pk = "defect_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["defect_code", "defect_name", "defect_cause", "root_cause_desc"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "POST" && rest.is_empty() {
            let ncr_id = obj_i64(body, &["ncrId","ncr_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing ncrId"))?;
            let ocols = load_cols(conn, "ncr_order").await?;
            fetch_pk(conn, "ncr_order", "ncr_id", &ocols, &ncr_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "ncr not found"))?;
            let qty = body.get("defectQty").or_else(|| body.get("defect_qty")).and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "defectQty must be > 0"))?;
            let mut code = obj_str(body, &["defectCode","defect_code"]);
            let mut name = obj_str(body, &["defectName","defect_name"]);
            if let Some(cid) = obj_i64(body, &["defectCodeId","defect_code_id"]) {
                let ccols = load_cols(conn, "ncr_defect_code").await?;
                if let Some(c) = fetch_pk(conn, "ncr_defect_code", "code_id", &ccols, &cid.to_string(), &auth.tenant_id).await? {
                    if code.is_none() { code = c.get("code").and_then(Value::as_str).map(String::from); }
                    if name.is_none() { name = c.get("name").and_then(Value::as_str).map(String::from); }
                }
            }
            let code = code.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing defectCode or defectCodeId"))?;
            let name = name.unwrap_or_else(|| code.clone());
            let row = insert_row(conn, auth, table, pk, &cols, &json!({
                "defectId": obj_i64(body, &["defectId","defect_id"]), "ncrId": ncr_id, "defectCodeId": obj_i64(body, &["defectCodeId","defect_code_id"]),
                "defectCode": code, "defectName": name, "defectQty": qty,
                "defectCause": obj_str(body, &["defectCause","defect_cause"]), "rootCauseDesc": obj_str(body, &["rootCauseDesc","root_cause_desc"])
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && rest.is_empty() {
            let id = obj_i64(body, &["defectId","defect_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing defectId"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if sub == "order" {
        let table = "ncr_order"; let pk = "ncr_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["ncr_code", "wo_no", "material_code", "material_name", "lot_code", "process_name"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "POST" && rest.is_empty() {
            let source_type = obj_str(body, &["sourceType","source_type"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing sourceType"))?;
            let qty = body.get("defectQty").or_else(|| body.get("defect_qty")).and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "defectQty must be > 0"))?;
            let explicit = obj_i64(body, &["ncrId","ncr_id","id"]);
            let nid = match explicit { Some(v) => v, None => util::next_id(&mut *conn, table, pk).await? };
            let code = obj_str(body, &["ncrCode","ncr_code"]).unwrap_or_else(|| format!("NCR-{:06}", nid));
            let row = insert_row(conn, auth, table, pk, &cols, &json!({
                "ncrId": nid, "ncrCode": code, "sourceType": source_type, "sourceId": obj_i64(body, &["sourceId","source_id"]),
                "woId": obj_i64(body, &["woId","wo_id"]), "woNo": obj_str(body, &["woNo","wo_no"]), "cardId": obj_i64(body, &["cardId","card_id"]),
                "stepRecordId": obj_i64(body, &["stepRecordId","step_record_id"]), "processId": obj_i64(body, &["processId","process_id"]),
                "processName": obj_str(body, &["processName","process_name"]), "materialId": obj_i64(body, &["materialId","material_id"]),
                "materialCode": obj_str(body, &["materialCode","material_code"]), "materialName": obj_str(body, &["materialName","material_name"]),
                "lotId": obj_i64(body, &["lotId","lot_id"]), "lotCode": obj_str(body, &["lotCode","lot_code"]),
                "defectQty": qty, "disposition": obj_str(body, &["disposition"]), "status": "OPEN", "createdTime": "__NOW__", "remark": obj_str(body, &["remark"])
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && rest.is_empty() {
            let id = obj_i64(body, &["ncrId","ncr_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing ncrId"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        if method == "PUT" && first == "review" && rest.len() == 2 {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if cur.get("status").and_then(Value::as_str) != Some("OPEN") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "order not OPEN")); }
            let mut patch = json!({ "status": "REVIEWED", "reviewBy": auth.user_id, "reviewTime": "__NOW__" });
            if let Some(v) = obj_str(body, &["remark"]) { patch["remark"] = json!(v); }
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &patch).await?)));
        }
        if method == "PUT" && first == "dispose" && rest.len() == 2 && rest[1].chars().all(|c| c.is_ascii_digit()) {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let status = cur.get("status").and_then(Value::as_str).unwrap_or("");
            if status != "REVIEWED" && status != "OPEN" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "order not reviewable for dispose")); }
            let disp = obj_str(body, &["disposition"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing disposition"))?;
            let mut patch = json!({ "status": "DISPOSED", "disposition": disp, "dispositionBy": auth.user_id, "dispositionTime": "__NOW__", "remark": obj_str(body, &["remark"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) });
            if let Some(sig) = obj_i64(body, &["dispositionSignatureId","disposition_signature_id","signatureId"]) { patch["dispositionSignatureId"] = json!(sig); }
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &patch).await?)));
        }
        if method == "PUT" && first == "dispose" && rest.len() == 3 && rest[2] == "sign" {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if cur.get("status").and_then(Value::as_str) != Some("DISPOSED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "order not DISPOSED")); }
            let sig = obj_i64(body, &["signatureId","signature_id"]).unwrap_or(auth.user_id);
            let patch = json!({ "status": "CLOSED", "dispositionSignatureId": sig, "closedTime": "__NOW__" });
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &patch).await?)));
        }
        if method == "PUT" && rest.len() == 2 && rest[1] == "isolation-lots" {
            let id: i64 = rest[0].parse().map_err(|_| util::bad_msg(Locale::Zh, "sys.bad_request", "bad ncrId"))?;
            fetch_pk(conn, table, pk, &cols, rest[0], &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let entries: Vec<Value> = if let Some(arr) = body.get("lots").and_then(Value::as_array) { arr.clone() }
                else if body.get("lotId").is_some() || body.get("lot_id").is_some() { vec![body.clone()] }
                else { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing lots or lotId")); };
            let lcols = load_cols(conn, "lt_lot").await?;
            let icols = load_cols(conn, "pro_ncr_isolated_lot").await?;
            let mut prepared: Vec<(i64, f64)> = Vec::new();
            for e in &entries {
                let lot_id = obj_i64(e, &["lotId","lot_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing lotId"))?;
                let qty = e.get("quantity").and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"))?;
                fetch_pk(conn, "lt_lot", "lot_id", &lcols, &lot_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "lot not found"))?;
                prepared.push((lot_id, qty));
            }
            sqlx::query("DELETE FROM pro_ncr_isolated_lot WHERE tenant_id=$1 AND ncr_id=$2").bind(&auth.tenant_id).bind(id).execute(&mut *conn).await.map_err(ApiError::from)?;
            let mut items = Vec::new();
            for (lot_id, qty) in prepared {
                update_row(conn, auth, "lt_lot", "lot_id", &lcols, &lot_id.to_string(), &json!({ "status": "QUARANTINE", "qcStatus": "HOLD" })).await?;
                let row = insert_row(conn, auth, "pro_ncr_isolated_lot", "lot_id", &icols, &json!({ "ncrId": id, "lotId": lot_id, "quantity": qty, "createBy": auth.user_id })).await?;
                items.push(row);
            }
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if method == "POST" && rest.len() == 2 && rest[0].chars().all(|c| c.is_ascii_digit()) && (rest[1] == "recover-production-scrap" || rest[1] == "settle-production-rework") {
            let id: i64 = rest[0].parse().unwrap_or(0);
            fetch_pk(conn, table, pk, &cols, rest[0], &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let qty = body.get("quantity").and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "quantity must be > 0"))?;
            let outcome = if rest[1] == "recover-production-scrap" { obj_str(body, &["outcome"]).unwrap_or_else(|| "SCRAP".into()) } else { obj_str(body, &["outcome"]).unwrap_or_else(|| "REWORK".into()) };
            let scols = load_cols(conn, "pro_ncr_disposition_settlement").await?;
            let sid = obj_i64(body, &["settlementId","settlement_id"]).unwrap_or(util::next_id(&mut *conn, "pro_ncr_disposition_settlement", "settlement_id").await?);
            let line_key = obj_str(body, &["dispositionLineKey","disposition_line_key"]).unwrap_or_else(|| format!("{}-{}-{}", outcome, id, sid));
            let row = insert_row(conn, auth, "pro_ncr_disposition_settlement", "settlement_id", &scols, &json!({
                "settlementId": sid, "ncrId": id, "dispositionLineKey": line_key,
                "mesWoId": obj_i64(body, &["mesWoId","mes_wo_id"]).or_else(|| body.get("woId").and_then(util::value_as_i64)).unwrap_or(0),
                "erpWoId": obj_i64(body, &["erpWoId","erp_wo_id"]).unwrap_or(0),
                "cardId": obj_i64(body, &["cardId","card_id"]).unwrap_or(0), "stepRecordId": obj_i64(body, &["stepRecordId","step_record_id"]).unwrap_or(0),
                "materialId": obj_i64(body, &["materialId","material_id"]).unwrap_or(0), "outcome": outcome, "quantity": qty,
                "lotId": obj_i64(body, &["lotId","lot_id"]), "batchLotClaimId": obj_i64(body, &["batchLotClaimId","batch_lot_claim_id"]),
                "allocationId": obj_i64(body, &["allocationId","allocation_id"]), "erpBatchId": obj_i64(body, &["erpBatchId","erp_batch_id"]),
                "snId": obj_i64(body, &["snId","sn_id"]), "identityId": obj_i64(body, &["identityId","identity_id"]),
                "signatureId": obj_i64(body, &["signatureId","signature_id"]), "reworkWoId": obj_i64(body, &["reworkWoId","rework_wo_id"]),
                "retestIpqcId": obj_i64(body, &["retestIpqcId","retest_ipqc_id"]), "sourceVersion": obj_i64(body, &["sourceVersion","source_version"]).unwrap_or(1),
                "createBy": auth.user_id
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
            }
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if sub == "rework" {
        let table = "ncr_rework_order"; let pk = "rework_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["rework_code", "rework_wo_no", "original_wo_no", "rework_reason"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "POST" && rest.is_empty() {
            let ncr_id = obj_i64(body, &["ncrId","ncr_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing ncrId"))?;
            let ocols = load_cols(conn, "ncr_order").await?;
            fetch_pk(conn, "ncr_order", "ncr_id", &ocols, &ncr_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "ncr not found"))?;
            let orig = obj_i64(body, &["originalWoId","original_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing originalWoId"))?;
            let rwo = obj_i64(body, &["reworkWoId","rework_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing reworkWoId"))?;
            let qty = body.get("reworkQty").or_else(|| body.get("rework_qty")).and_then(Value::as_f64).filter(|v| *v > 0.0).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "reworkQty must be > 0"))?;
            let explicit = obj_i64(body, &["reworkId","rework_id"]);
            let rid = match explicit { Some(v) => v, None => util::next_id(&mut *conn, table, pk).await? };
            let row = insert_row(conn, auth, table, pk, &cols, &json!({
                "reworkId": rid, "reworkCode": obj_str(body, &["reworkCode","rework_code"]).unwrap_or_else(|| format!("RW-{:06}", rid)),
                "ncrId": ncr_id, "originalWoId": orig, "originalWoNo": obj_str(body, &["originalWoNo","original_wo_no"]),
                "reworkWoId": rwo, "reworkWoNo": obj_str(body, &["reworkWoNo","rework_wo_no"]), "reworkQty": qty,
                "reworkReason": obj_str(body, &["reworkReason","rework_reason"]), "status": obj_str(body, &["status"]).unwrap_or_else(|| "OPEN".into())
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "PUT" {
                let id = obj_i64(body, &["reworkId","rework_id","id"]).unwrap_or(first.parse().unwrap_or(0));
                return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
            }
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if sub == "8d" {
        let table = "ncr_8d_report"; let pk = "report_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "by-code" {
            let code = qp(query, "ncrCode");
            let oc = load_cols(conn, "ncr_order").await?;
            let _ = oc;
            let orders = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM ncr_order WHERE tenant_id=$1 AND ncr_code=$2 AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&code)]).await?;
            let order = orders.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let nid = order.get("ncr_id").and_then(util::value_as_i64).unwrap_or(0);
            let reports = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM ncr_8d_report WHERE tenant_id=$1 AND ncr_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&nid.to_string())]).await?;
            let report = reports.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(json!({ "order": order, "report": report }))));
        }
        if method == "PUT" && first == "complete" && rest.len() == 2 {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if cur.get("status").and_then(Value::as_str) == Some("COMPLETED") { return Ok(Json(ApiEnvelope::ok(cur))); }
            for d in ["d1_team","d2_problem","d3_interim","d4_root_cause","d5_permanent","d6_implement","d7_prevent","d8_recognize"] {
                if cur.get(d).and_then(Value::as_str).unwrap_or("").trim().is_empty() {
                    return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", d)));
                }
            }
            let report = update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "COMPLETED", "completedBy": auth.user_id, "completedTime": "__NOW__" })).await?;
            if let Some(nid) = cur.get("ncr_id").and_then(util::value_as_i64) {
                let ocols = load_cols(conn, "ncr_order").await?;
                if let Some(order) = fetch_pk(conn, "ncr_order", "ncr_id", &ocols, &nid.to_string(), &auth.tenant_id).await? {
                    if order.get("status").and_then(Value::as_str) != Some("CLOSED") {
                        let _ = update_row(conn, auth, "ncr_order", "ncr_id", &ocols, &nid.to_string(), &json!({ "status": "CLOSED", "closedTime": "__NOW__" })).await?;
                    }
                }
            }
            return Ok(Json(ApiEnvelope::ok(report)));
        }
        if method == "PUT" && rest.is_empty() {
            if let Some(rid) = obj_i64(body, &["reportId","report_id"]).filter(|v| *v > 0) {
                if fetch_pk(conn, table, pk, &cols, &rid.to_string(), &auth.tenant_id).await?.is_some() {
                    return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &rid.to_string(), body).await?)));
                }
            }
            let ncr_id = obj_i64(body, &["ncrId","ncr_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing ncrId"))?;
            let ocols = load_cols(conn, "ncr_order").await?;
            fetch_pk(conn, "ncr_order", "ncr_id", &ocols, &ncr_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "ncr not found"))?;
            let dup = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM ncr_8d_report WHERE tenant_id=$1 AND ncr_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY report_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&ncr_id.to_string())]).await?;
            if let Some(cur) = dup.into_iter().next() {
                let rid = cur.get("report_id").and_then(util::value_as_i64).unwrap_or(0);
                return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &rid.to_string(), body).await?)));
            }
            let row = insert_row(conn, auth, table, pk, &cols, &json!({
                "reportId": obj_i64(body, &["reportId","report_id"]), "ncrId": ncr_id,
                "d1Team": obj_str(body, &["d1Team","d1_team"]), "d2Problem": obj_str(body, &["d2Problem","d2_problem"]),
                "d3Interim": obj_str(body, &["d3Interim","d3_interim"]), "d4RootCause": obj_str(body, &["d4RootCause","d4_root_cause"]),
                "d5Permanent": obj_str(body, &["d5Permanent","d5_permanent"]), "d6Implement": obj_str(body, &["d6Implement","d6_implement"]),
                "d7Prevent": obj_str(body, &["d7Prevent","d7_prevent"]), "d8Recognize": obj_str(body, &["d8Recognize","d8_recognize"]),
                "status": "DRAFT"
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && rest.is_empty() {
            let id = obj_i64(body, &["reportId","report_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing reportId"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            if method == "GET" {
                let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM ncr_8d_report WHERE tenant_id=$1 AND ncr_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY report_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?;
                let row = items.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
            }
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn release_children(conn: &mut sqlx::PgConnection, tenant: &str, pid: i64) -> Result<Value, ApiError> {
    let p = util::opt(tenant); let id = util::opt(&pid);
    let configs = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_release_pkg_config WHERE tenant_id=$1 AND package_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY config_group, sort_order, config_id) t", &[p.clone(), id.clone()]).await?;
    let firmware = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_release_pkg_firmware WHERE tenant_id=$1 AND package_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, mapping_id) t", &[p.clone(), id.clone()]).await?;
    let bom = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_release_pkg_bom_item WHERE tenant_id=$1 AND package_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, item_id) t", &[p, id]).await?;
    Ok(json!({ "configs": configs, "firmware": firmware, "bomItems": bom }))
}

fn validate_release_children(body: &Value) -> Result<(), ApiError> {
    if let Some(arr) = body.get("configs").and_then(Value::as_array) {
        for c in arr {
            if obj_str(c, &["configGroup","config_group"]).is_none() || obj_str(c, &["configKey","config_key"]).is_none() {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "config missing configGroup or configKey"));
            }
        }
    }
    if let Some(arr) = body.get("firmware").and_then(Value::as_array) {
        for f in arr {
            if obj_i64(f, &["firmwareId","firmware_id"]).is_none() {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "firmware missing firmwareId"));
            }
        }
    }
    if let Some(arr) = body.get("bomItems").or_else(|| body.get("bom_items")).and_then(Value::as_array) {
        for b in arr {
            if obj_str(b, &["actionType","action_type"]).is_none() {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "bom item missing actionType"));
            }
        }
    }
    Ok(())
}

async fn release_save_children(conn: &mut sqlx::PgConnection, auth: &AuthContext, pid: i64, body: &Value) -> Result<(), ApiError> {
    if let Some(arr) = body.get("configs").and_then(Value::as_array) {
        sqlx::query("DELETE FROM mes_release_pkg_config WHERE tenant_id=$1 AND package_id=$2").bind(&auth.tenant_id).bind(pid).execute(&mut *conn).await.map_err(ApiError::from)?;
        let cols = load_cols(conn, "mes_release_pkg_config").await?;
        for (i, c) in arr.iter().enumerate() {
            let group = obj_str(c, &["configGroup","config_group"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "config missing configGroup"))?;
            let key = obj_str(c, &["configKey","config_key"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "config missing configKey"))?;
            insert_row(conn, auth, "mes_release_pkg_config", "config_id", &cols, &json!({
                "configId": obj_i64(c, &["configId","config_id"]), "packageId": pid, "configGroup": group, "configKey": key,
                "configValue": c.get("configValue").or_else(|| c.get("config_value")).and_then(Value::as_str),
                "configType": obj_str(c, &["configType","config_type"]).unwrap_or_else(|| "STRING".into()),
                "processId": obj_i64(c, &["processId","process_id"]), "processCode": obj_str(c, &["processCode","process_code"]),
                "sortOrder": obj_i64(c, &["sortOrder","sort_order"]).unwrap_or(i as i64), "remark": obj_str(c, &["remark"])
            })).await?;
        }
    }
    if let Some(arr) = body.get("firmware").and_then(Value::as_array) {
        sqlx::query("DELETE FROM mes_release_pkg_firmware WHERE tenant_id=$1 AND package_id=$2").bind(&auth.tenant_id).bind(pid).execute(&mut *conn).await.map_err(ApiError::from)?;
        let cols = load_cols(conn, "mes_release_pkg_firmware").await?;
        let fcols = load_cols(conn, "mes_firmware").await?;
        for (i, f) in arr.iter().enumerate() {
            let fid = obj_i64(f, &["firmwareId","firmware_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "firmware missing firmwareId"))?;
            let fw = fetch_pk(conn, "mes_firmware", "firmware_id", &fcols, &fid.to_string(), &auth.tenant_id).await?;
            insert_row(conn, auth, "mes_release_pkg_firmware", "mapping_id", &cols, &json!({
                "mappingId": obj_i64(f, &["mappingId","mapping_id"]), "packageId": pid, "routingStepId": obj_i64(f, &["routingStepId","routing_step_id"]),
                "processId": obj_i64(f, &["processId","process_id"]), "processCode": obj_str(f, &["processCode","process_code"]), "processName": obj_str(f, &["processName","process_name"]),
                "pcbaMaterialId": obj_i64(f, &["pcbaMaterialId","pcba_material_id"]), "pcbaMaterialCode": obj_str(f, &["pcbaMaterialCode","pcba_material_code"]), "pcbaMaterialName": obj_str(f, &["pcbaMaterialName","pcba_material_name"]),
                "firmwareId": fid, "firmwareCode": obj_str(f, &["firmwareCode","firmware_code"]).or_else(|| fw.as_ref().and_then(|x| x.get("firmware_code")).and_then(Value::as_str).map(String::from)),
                "firmwareName": obj_str(f, &["firmwareName","firmware_name"]).or_else(|| fw.as_ref().and_then(|x| x.get("firmware_name")).and_then(Value::as_str).map(String::from)),
                "firmwareVersion": obj_str(f, &["firmwareVersion","firmware_version"]).or_else(|| fw.as_ref().and_then(|x| x.get("version")).and_then(Value::as_str).map(String::from)),
                "sortOrder": obj_i64(f, &["sortOrder","sort_order"]).unwrap_or(i as i64), "remark": obj_str(f, &["remark"])
            })).await?;
        }
    }
    if let Some(arr) = body.get("bomItems").or_else(|| body.get("bom_items")).and_then(Value::as_array) {
        sqlx::query("DELETE FROM mes_release_pkg_bom_item WHERE tenant_id=$1 AND package_id=$2").bind(&auth.tenant_id).bind(pid).execute(&mut *conn).await.map_err(ApiError::from)?;
        let cols = load_cols(conn, "mes_release_pkg_bom_item").await?;
        for (i, b) in arr.iter().enumerate() {
            let action = obj_str(b, &["actionType","action_type"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "bom item missing actionType"))?;
            insert_row(conn, auth, "mes_release_pkg_bom_item", "item_id", &cols, &json!({
                "itemId": obj_i64(b, &["itemId","item_id"]), "packageId": pid, "actionType": action,
                "childMaterialId": obj_i64(b, &["childMaterialId","child_material_id"]), "childMaterialCode": obj_str(b, &["childMaterialCode","child_material_code"]), "childMaterialName": obj_str(b, &["childMaterialName","child_material_name"]),
                "bomDetailId": obj_i64(b, &["bomDetailId","bom_detail_id"]), "targetMaterialId": obj_i64(b, &["targetMaterialId","target_material_id"]),
                "targetMaterialCode": obj_str(b, &["targetMaterialCode","target_material_code"]), "targetMaterialName": obj_str(b, &["targetMaterialName","target_material_name"]),
                "quantityPerParent": b.get("quantityPerParent").or_else(|| b.get("quantity_per_parent")).cloned(),
                "sortOrder": obj_i64(b, &["sortOrder","sort_order"]).unwrap_or(i as i64), "remark": obj_str(b, &["remark"])
            })).await?;
        }
    }
    Ok(())
}

async fn release_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    if segs.first().copied().unwrap_or("") != "package" { return Err(util::not_found(Locale::Zh, "bill.not_found")); }
    let segs = &segs[1..];
    let table = "mes_release_package"; let pk = "package_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["package_code", "material_code", "material_name", "client_name", "customer_product_code", "version"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "list-by-client-material" {
        let data = list_rows(conn, table, pk, &cols, query, &["package_code", "material_code", "version"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "flows" {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT select_flow_id AS flow_id, COUNT(*)::bigint AS package_count FROM mes_release_package WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND select_flow_id IS NOT NULL GROUP BY select_flow_id ORDER BY select_flow_id) t", &[util::opt(&auth.tenant_id)]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "GET" && first == "match" {
        let cid = qp(query, "clientId"); let mid = qp(query, "materialId");
        if cid.is_empty() || mid.is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing clientId or materialId")); }
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_release_package WHERE tenant_id=$1 AND client_id=CAST($2 AS bigint) AND material_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0' AND status='APPROVED' ORDER BY CASE WHEN is_default='t' THEN 0 ELSE 1 END, publish_time DESC NULLS LAST, package_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&cid), util::opt(&mid)]).await?;
        let pkg = items.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let pid = pkg.get("package_id").and_then(util::value_as_i64).unwrap_or(0);
        let ch = release_children(conn, &auth.tenant_id, pid).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "package": pkg, "configs": ch["configs"], "firmware": ch["firmware"], "bomItems": ch["bomItems"] }))));
    }
    if method == "POST" && first == "submit" && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let st = cur.get("status").and_then(Value::as_str).unwrap_or("");
        if st == "SUBMITTED" { return Ok(Json(ApiEnvelope::ok(cur))); }
        if st != "DRAFT" && st != "REJECTED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "package not submittable")); }
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "SUBMITTED" })).await?)));
    }
    if method == "PUT" && first == "approve" && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if cur.get("status").and_then(Value::as_str) != Some("SUBMITTED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "package not SUBMITTED")); }
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "APPROVED", "publishedBy": auth.user_id, "publishTime": "__NOW__", "remark": obj_str(body, &["remark"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) })).await?)));
    }
    if method == "PUT" && first == "reject" && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if cur.get("status").and_then(Value::as_str) != Some("SUBMITTED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "package not SUBMITTED")); }
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "REJECTED", "remark": obj_str(body, &["reason","remark"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) })).await?)));
    }
    if method == "PUT" && first == "archive" && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if cur.get("status").and_then(Value::as_str) != Some("APPROVED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "package not APPROVED")); }
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "ARCHIVED", "isDefault": "f" })).await?)));
    }
    if method == "PUT" && first == "default" && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if cur.get("status").and_then(Value::as_str) != Some("APPROVED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only APPROVED package can be default")); }
        let cid = cur.get("client_id").and_then(util::value_as_i64).unwrap_or(0);
        let mid = cur.get("material_id").and_then(util::value_as_i64).unwrap_or(0);
        sqlx::query("UPDATE mes_release_package SET is_default='f' WHERE tenant_id=$1 AND client_id=$2 AND material_id=$3 AND package_id<>$4 AND COALESCE(del_flag,'0')='0'").bind(&auth.tenant_id).bind(cid).bind(mid).bind(id.parse::<i64>().unwrap_or(0)).execute(&mut *conn).await.map_err(ApiError::from)?;
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "isDefault": "t" })).await?)));
    }
    if method == "GET" && segs.len() == 2 && segs[1] == "proc" {
        let id = segs[0];
        let pkg = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let pid = pkg.get("package_id").and_then(util::value_as_i64).unwrap_or(0);
        let flow_id = pkg.get("select_flow_id").and_then(util::value_as_i64);
        let flow_count = if let Some(f) = flow_id {
            psql_count(conn, "SELECT COUNT(*) FROM mes_release_package WHERE tenant_id=$1 AND select_flow_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0'", &[util::opt(&auth.tenant_id), util::opt(&f)]).await
        } else { 0 };
        let ch = release_children(conn, &auth.tenant_id, pid).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "package": pkg, "flowId": flow_id, "flowPackageCount": flow_count, "configs": ch["configs"], "firmware": ch["firmware"], "bomItems": ch["bomItems"] }))));
    }
    if segs.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        validate_release_children(body)?;
        let cid = obj_i64(body, &["clientId","client_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing clientId"))?;
        let mid = obj_i64(body, &["materialId","material_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing materialId"))?;
        let version = obj_str(body, &["version"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing version"))?;
        let explicit = obj_i64(body, &["packageId","package_id"]);
        let nid = match explicit { Some(v) => v, None => util::next_id(&mut *conn, table, pk).await? };
        let code = obj_str(body, &["packageCode","package_code"]).unwrap_or_else(|| format!("PKG-{:06}", nid));
        let row = insert_row(conn, auth, table, pk, &cols, &json!({
            "packageId": nid, "packageCode": code, "clientId": cid, "clientName": obj_str(body, &["clientName","client_name"]),
            "materialId": mid, "materialCode": obj_str(body, &["materialCode","material_code"]), "materialName": obj_str(body, &["materialName","material_name"]),
            "customerProductCode": obj_str(body, &["customerProductCode","customer_product_code"]), "customerProductName": obj_str(body, &["customerProductName","customer_product_name"]),
            "version": version, "releaseNotes": obj_str(body, &["releaseNotes","release_notes"]), "status": "DRAFT", "isDefault": "f",
            "effectiveDate": obj_str(body, &["effectiveDate","effective_date"]), "expiryDate": obj_str(body, &["expiryDate","expiry_date"]),
            "selectFlowId": obj_i64(body, &["selectFlowId","select_flow_id"]), "remark": obj_str(body, &["remark"])
        })).await?;
        release_save_children(conn, auth, nid, body).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && segs.is_empty() {
        validate_release_children(body)?;
        let id = obj_i64(body, &["packageId","package_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing packageId"))?;
        let cur = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
        release_save_children(conn, auth, id, body).await?;
        let _ = cur;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}


async fn psql_count(conn: &mut sqlx::PgConnection, sql: &str, binds: &[Option<String>]) -> i64 {
    let q = format!("SELECT to_json(({})::bigint)::text", sql);
    util::rows(conn, &q, binds).await.ok().and_then(|v| v.first().and_then(util::value_as_i64)).unwrap_or(0)
}

async fn sop_lookup_binding(conn: &mut sqlx::PgConnection, auth: &AuthContext, process_id: i64) -> Result<Option<Value>, ApiError> {
    let binds = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM sop_process_binding WHERE tenant_id=$1 AND process_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY CASE WHEN is_default='t' THEN 0 ELSE 1 END, binding_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&process_id.to_string())]).await?;
    let Some(binding) = binds.into_iter().next() else { return Ok(None); };
    let sop_id = binding.get("sop_id").and_then(util::value_as_i64).unwrap_or(0);
    let dcols = load_cols(conn, "sop_document").await?;
    let Some(doc) = fetch_pk(conn, "sop_document", "sop_id", &dcols, &sop_id.to_string(), &auth.tenant_id).await? else { return Ok(None); };
    let vcols = load_cols(conn, "sop_version").await?;
    let vno = binding.get("version_no").and_then(Value::as_str).map(String::from).filter(|x| !x.is_empty())
        .or_else(|| doc.get("current_version").and_then(Value::as_str).map(String::from)).unwrap_or_default();
    let vrows = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM sop_version WHERE tenant_id=$1 AND sop_id=CAST($2 AS bigint) AND version_no=$3 AND COALESCE(del_flag,'0')='0' ORDER BY version_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&sop_id.to_string()), util::opt(&vno)]).await?;
    let _ = vcols;
    let version = vrows.into_iter().next();
    Ok(Some(json!({ "binding": binding, "document": doc, "version": version })))
}

async fn sop_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let sub = segs.first().copied().unwrap_or("");
    let rest = if segs.is_empty() { &segs[..] } else { &segs[1..] };
    let first = rest.first().copied().unwrap_or("");
    if sub == "document" {
        let table = "sop_document"; let pk = "sop_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["sop_code", "sop_name", "description", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "POST" && first == "version" {
            let sop_id = obj_i64(body, &["sopId","sop_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing sopId"))?;
            let doc = fetch_pk(conn, table, pk, &cols, &sop_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "sop not found"))?;
            let vno = obj_str(body, &["versionNo","version_no"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing versionNo"))?;
            let oss = obj_i64(body, &["fileOssId","file_oss_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing fileOssId"))?;
            let dup = psql_count(conn, "SELECT COUNT(*) FROM sop_version WHERE tenant_id=$1 AND sop_id=CAST($2 AS bigint) AND version_no=$3 AND COALESCE(del_flag,'0')='0'", &[util::opt(&auth.tenant_id), util::opt(&sop_id.to_string()), util::opt(&vno)]).await;
            if dup > 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "version already exists")); }
            let vcols = load_cols(conn, "sop_version").await?;
            let vid = obj_i64(body, &["versionId","version_id"]).unwrap_or(util::next_id(&mut *conn, "sop_version", "version_id").await?);
            let row = insert_row(conn, auth, "sop_version", "version_id", &vcols, &json!({
                "versionId": vid, "sopId": sop_id, "versionNo": vno, "fileOssId": oss, "fileType": obj_str(body, &["fileType","file_type"]),
                "fileHash": obj_str(body, &["fileHash","file_hash"]), "changeLog": obj_str(body, &["changeLog","change_log"]), "status": "PENDING", "remark": obj_str(body, &["remark"])
            })).await?;
            let _ = update_row(conn, auth, table, pk, &cols, &sop_id.to_string(), &json!({ "currentVersion": vno })).await?;
            let _ = doc;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "POST" && first == "submit" && rest.len() == 2 {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let st = cur.get("status").and_then(Value::as_str).unwrap_or("");
            if st == "SUBMITTED" { return Ok(Json(ApiEnvelope::ok(cur))); }
            if st == "ARCHIVED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "archived sop cannot submit")); }
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "SUBMITTED" })).await?)));
        }
        if method == "PUT" && first == "approve" && rest.len() == 2 {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if cur.get("status").and_then(Value::as_str) != Some("SUBMITTED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "sop not SUBMITTED")); }
            let vno = cur.get("current_version").and_then(Value::as_str).unwrap_or("").to_string();
            let vcols = load_cols(conn, "sop_version").await?;
            if let Some(v) = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM sop_version WHERE tenant_id=$1 AND sop_id=CAST($2 AS bigint) AND version_no=$3 AND COALESCE(del_flag,'0')='0' ORDER BY version_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(id), util::opt(&vno)]).await?.into_iter().next() {
                let vid = v.get("version_id").and_then(util::value_as_i64).unwrap_or(0);
                update_row(conn, auth, "sop_version", "version_id", &vcols, &vid.to_string(), &json!({ "status": "PUBLISHED", "publishedBy": auth.user_id, "publishedTime": "__NOW__" })).await?;
            }
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "APPROVED", "approvalBy": auth.user_id, "approvalTime": "__NOW__", "approvalRemark": obj_str(body, &["remark","approvalRemark","approval_remark"]) })).await?)));
        }
        if method == "PUT" && first == "reject" && rest.len() == 2 {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if cur.get("status").and_then(Value::as_str) != Some("SUBMITTED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "sop not SUBMITTED")); }
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "REJECTED", "approvalRemark": obj_str(body, &["reason","remark","approvalRemark"]).or_else(|| Some("REJECTED".into())) })).await?)));
        }
        if method == "PUT" && first == "archive" && rest.len() == 2 {
            let id = rest[1];
            let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if cur.get("status").and_then(Value::as_str) != Some("APPROVED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "sop not APPROVED")); }
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, id, &json!({ "status": "ARCHIVED", "archiveReason": obj_str(body, &["reason","archiveReason","archive_reason"]) })).await?)));
        }
        if method == "GET" && first == "by-process" && rest.len() == 2 {
            let pid: i64 = rest[1].parse().map_err(|_| util::bad_msg(Locale::Zh, "sys.bad_request", "bad processId"))?;
            let out = sop_lookup_binding(conn, auth, pid).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(out)));
        }
        if method == "GET" && first == "by-step" && rest.len() == 2 {
            let scols = load_cols(conn, "pro_flow_card_step").await?;
            let step = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card_step WHERE tenant_id=$1 AND step_record_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(rest[1])]).await?.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let _ = scols;
            let pid = step.get("process_id").and_then(util::value_as_i64).unwrap_or(0);
            let out = sop_lookup_binding(conn, auth, pid).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let mut o = out.as_object().cloned().unwrap_or_default(); o.insert("step".into(), step);
            return Ok(Json(ApiEnvelope::ok(Value::Object(o))));
        }
        if method == "GET" && first == "by-material" && rest.len() == 2 {
            let mid = rest[1];
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT DISTINCT d.* FROM bd_routing r JOIN bd_routing_step rs ON rs.routing_id=r.routing_id JOIN sop_process_binding b ON b.process_id=rs.process_id AND COALESCE(b.del_flag,'0')='0' AND b.tenant_id=$1 JOIN sop_document d ON d.sop_id=b.sop_id AND COALESCE(d.del_flag,'0')='0' WHERE r.tenant_id=$1 AND r.material_id=CAST($2 AS bigint) AND COALESCE(r.del_flag,'0')='0' ORDER BY d.sop_id) t", &[util::opt(&auth.tenant_id), util::opt(mid)]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "materialId": mid, "items": items, "total": n }))));
        }
        if method == "POST" && first == "push" && rest.len() == 2 {
            let step = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card_step WHERE tenant_id=$1 AND step_record_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(rest[1])]).await?.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let pid = step.get("process_id").and_then(util::value_as_i64).unwrap_or(0);
            let found = sop_lookup_binding(conn, auth, pid).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let doc = found.get("document").cloned().unwrap_or(Value::Null);
            let sop_id = doc.get("sop_id").and_then(util::value_as_i64).unwrap_or(0);
            let vno = found.get("binding").and_then(|b| b.get("version_no")).and_then(Value::as_str).map(String::from).or_else(|| doc.get("current_version").and_then(Value::as_str).map(String::from));
            let vcols = load_cols(conn, "sop_view_log").await?;
            let lid = util::next_id(&mut *conn, "sop_view_log", "log_id").await?;
            let log = insert_row(conn, auth, "sop_view_log", "log_id", &vcols, &json!({
                "logId": lid, "sopId": sop_id, "versionNo": vno, "viewerId": auth.user_id, "viewerName": auth.user_name, "viewTime": "__NOW__",
                "woId": step.get("mes_wo_id").and_then(util::value_as_i64), "processId": pid,
                "processName": step.get("process_name").and_then(Value::as_str), "workstationId": step.get("workcenter_id").and_then(util::value_as_i64),
                "signatureId": obj_i64(body, &["signatureId","signature_id"]), "ipAddress": obj_str(body, &["ipAddress","ip_address"]), "userAgent": obj_str(body, &["userAgent","user_agent"])
            })).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "step": step, "document": doc, "binding": found.get("binding"), "version": found.get("version"), "viewLog": log }))));
        }
        if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
            }
        }
        if method == "POST" && rest.is_empty() {
            for (k, ks) in [("sop_code", vec!["sopCode","sop_code"]), ("sop_name", vec!["sopName","sop_name"]), ("sop_type", vec!["sopType","sop_type"])] {
                if obj_str(body, &ks).filter(|s| !s.is_empty()).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", k))); }
            }
            let mut b = body.as_object().cloned().unwrap_or_default();
            if obj_str(body, &["currentVersion","current_version"]).is_none() { b.insert("currentVersion".into(), json!("1.0")); }
            if obj_str(body, &["status"]).is_none() { b.insert("status".into(), json!("DRAFT")); }
            return Ok(Json(ApiEnvelope::ok(insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?)));
        }
        if method == "PUT" && rest.is_empty() {
            let id = obj_i64(body, &["sopId","sop_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing sopId"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if sub == "binding" {
        let table = "sop_process_binding"; let pk = "binding_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["process_code", "process_name", "version_no"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && first == "by-process" && rest.len() == 2 {
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM sop_process_binding WHERE tenant_id=$1 AND process_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY CASE WHEN is_default='t' THEN 0 ELSE 1 END, binding_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(rest[1])]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
            }
        }
        if method == "POST" && rest.is_empty() {
            let pid = obj_i64(body, &["processId","process_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing processId"))?;
            let sid = obj_i64(body, &["sopId","sop_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing sopId"))?;
            let dcols = load_cols(conn, "sop_document").await?;
            let doc = fetch_pk(conn, "sop_document", "sop_id", &dcols, &sid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "sop not found"))?;
            let vno = obj_str(body, &["versionNo","version_no"]).or_else(|| doc.get("current_version").and_then(Value::as_str).map(String::from));
            let is_def = match body.get("isDefault").or_else(|| body.get("is_default")) {
                Some(Value::Bool(true)) => "t", Some(Value::String(s)) if s == "t" || s == "1" || s == "true" => "t", _ => "f"
            };
            if is_def == "t" {
                sqlx::query("UPDATE sop_process_binding SET is_default='f' WHERE tenant_id=$1 AND process_id=$2 AND COALESCE(del_flag,'0')='0'").bind(&auth.tenant_id).bind(pid).execute(&mut *conn).await.map_err(ApiError::from)?;
            }
            let row = insert_row(conn, auth, table, pk, &cols, &json!({
                "bindingId": obj_i64(body, &["bindingId","binding_id"]), "processId": pid, "processCode": obj_str(body, &["processCode","process_code"]),
                "processName": obj_str(body, &["processName","process_name"]), "processCategory": obj_str(body, &["processCategory","process_category"]),
                "sopId": sid, "versionNo": vno, "isDefault": is_def, "sortOrder": obj_i64(body, &["sortOrder","sort_order"]).unwrap_or(0), "remark": obj_str(body, &["remark"])
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if sub == "version" {
        let table = "sop_version"; let pk = "version_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["version_no", "change_log", "file_type"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && first == "by-sop" && rest.len() == 2 {
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM sop_version WHERE tenant_id=$1 AND sop_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY version_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(rest[1])]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if rest.len() == 1 && !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
            }
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if sub == "view-log" {
        let table = "sop_view_log"; let pk = "log_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && first == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["viewer_name", "wo_no", "process_name", "version_no"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && first == "acknowledged" {
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM sop_view_log WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND signature_id IS NOT NULL ORDER BY log_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if method == "POST" && rest.is_empty() {
            let sid = obj_i64(body, &["sopId","sop_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing sopId"))?;
            let dcols = load_cols(conn, "sop_document").await?;
            let doc = fetch_pk(conn, "sop_document", "sop_id", &dcols, &sid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "sop not found"))?;
            let vid = obj_i64(body, &["viewerId","viewer_id"]).unwrap_or(auth.user_id);
            let vno = obj_str(body, &["versionNo","version_no"]).or_else(|| doc.get("current_version").and_then(Value::as_str).map(String::from));
            let row = insert_row(conn, auth, table, pk, &cols, &json!({
                "logId": obj_i64(body, &["logId","log_id"]), "sopId": sid, "versionNo": vno, "viewerId": vid,
                "viewerName": obj_str(body, &["viewerName","viewer_name"]).or_else(|| Some(auth.user_name.clone())), "viewTime": "__NOW__",
                "woId": obj_i64(body, &["woId","wo_id"]), "woNo": obj_str(body, &["woNo","wo_no"]), "processId": obj_i64(body, &["processId","process_id"]),
                "processName": obj_str(body, &["processName","process_name"]), "workstationId": obj_i64(body, &["workstationId","workstation_id"]),
                "signatureId": obj_i64(body, &["signatureId","signature_id"]), "ipAddress": obj_str(body, &["ipAddress","ip_address"]), "userAgent": obj_str(body, &["userAgent","user_agent"])
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" && rest.len() == 1 {
            let ids: Vec<i64> = rest[0].split(',').filter_map(|x| x.trim().parse::<i64>().ok()).collect();
            if ids.is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "bad ids")); }
            let list = ids.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
            let res = sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE sop_view_log SET del_flag='1' WHERE tenant_id=$1 AND log_id IN ({})", list))).bind(&auth.tenant_id).execute(&mut *conn).await.map_err(ApiError::from)?;
            return Ok(Json(ApiEnvelope::ok(json!({ "deleted": res.rows_affected(), "ids": ids }))));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

fn jf(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

async fn tg_log_event(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, tooling_id: i64, event_type: &str,
    prior: Option<&str>, new: Option<&str>, reason: Option<String>, operator_id: Option<i64>, operator_name: Option<String>,
    usage_id: Option<i64>, wo_id: Option<i64>, cycle_delta: Option<i64>,
) -> Result<Value, ApiError> {
    let cols = load_cols(conn, "tg_tooling_event").await?;
    let eid = util::next_id(&mut *conn, "tg_tooling_event", "event_id").await?;
    insert_row(conn, auth, "tg_tooling_event", "event_id", &cols, &json!({
        "eventId": eid, "toolingId": tooling_id, "eventType": event_type, "priorStatus": prior, "newStatus": new,
        "reason": reason, "operatorId": operator_id.unwrap_or(auth.user_id),
        "operatorName": operator_name.or_else(|| Some(auth.user_name.clone())),
        "occurredAt": "__NOW__", "usageId": usage_id, "woId": wo_id, "cycleDelta": cycle_delta
    })).await
}

async fn tg_fetch_tooling(conn: &mut sqlx::PgConnection, auth: &AuthContext, cols: &[Col], id: &str) -> Result<Value, ApiError> {
    fetch_pk(conn, "tg_tooling", "tooling_id", cols, id, &auth.tenant_id).await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn tg_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let third = segs.get(2).copied().unwrap_or("");
    let fourth = segs.get(3).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());

    if first == "maintenance-plan" {
        let table = "tg_maintenance_plan"; let pk = "plan_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && second == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["plan_name", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if is_num(second) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, second).await?)));
            }
        }
        if method == "POST" && segs.len() == 1 {
            let name = obj_str(body, &["planName","plan_name"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing planName"))?;
            let ttype = obj_str(body, &["triggerType","trigger_type"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing triggerType"))?;
            let tid = obj_i64(body, &["toolingId","tooling_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing toolingId"))?;
            let tcols = load_cols(conn, "tg_tooling").await?;
            let _ = tg_fetch_tooling(conn, auth, &tcols, &tid.to_string()).await?;
            let pid = obj_i64(body, &["planId","plan_id"]).unwrap_or(util::next_id(&mut *conn, table, pk).await?);
            let mut b = body.as_object().cloned().unwrap_or_default();
            b.insert("planId".into(), json!(pid));
            b.insert("planName".into(), json!(name));
            b.insert("triggerType".into(), json!(ttype));
            b.insert("toolingId".into(), json!(tid));
            if obj_str(body, &["enabled"]).is_none() { b.insert("enabled".into(), json!("1")); }
            let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && segs.len() == 1 {
            let id = obj_i64(body, &["planId","plan_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing planId"))?;
            let _ = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }

    if first == "maintenance-record" {
        let table = "tg_maintenance_record"; let pk = "record_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && second == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["maintainer_name", "description", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if is_num(second) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, second).await?)));
            }
        }
        if method == "POST" && segs.len() == 1 {
            let tid = obj_i64(body, &["toolingId","tooling_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing toolingId"))?;
            let tcols = load_cols(conn, "tg_tooling").await?;
            let tooling = tg_fetch_tooling(conn, auth, &tcols, &tid.to_string()).await?;
            let rid = obj_i64(body, &["recordId","record_id"]).unwrap_or(util::next_id(&mut *conn, table, pk).await?);
            let mtime = obj_str(body, &["maintainTime","maintain_time"]).unwrap_or_else(|| "__NOW__".to_string());
            let mtype = obj_str(body, &["maintainType","maintain_type"]).unwrap_or_else(|| "PREVENTIVE".to_string());
            let mc_before = obj_i64(body, &["usedCountBefore","used_count_before"]).or_else(|| tooling.get("used_count").and_then(util::value_as_i64));
            let mh_before = body.get("usedHoursBefore").or_else(|| body.get("used_hours_before")).cloned().or_else(|| tooling.get("used_hours").cloned());
            let mut rowb = body.as_object().cloned().unwrap_or_default();
            for (k, v) in [("recordId", json!(rid)), ("toolingId", json!(tid)), ("maintainTime", json!(mtime)), ("maintainType", json!(mtype))] {
                rowb.insert(k.into(), v);
            }
            if obj_i64(body, &["maintainerId","maintainer_id"]).is_none() { rowb.insert("maintainerId".into(), json!(auth.user_id)); }
            if obj_str(body, &["maintainerName","maintainer_name"]).is_none() { rowb.insert("maintainerName".into(), json!(auth.user_name)); }
            if mc_before.is_some() && obj_i64(body, &["usedCountBefore","used_count_before"]).is_none() { rowb.insert("usedCountBefore".into(), json!(mc_before)); }
            if let Some(v) = mh_before { if body.get("usedHoursBefore").is_none() && body.get("used_hours_before").is_none() { rowb.insert("usedHoursBefore".into(), v); } }
            let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(rowb)).await?;
            let _ = update_row(conn, auth, "tg_tooling", "tooling_id", &tcols, &tid.to_string(), &json!({ "lastMaintainTime": mtime.clone() })).await?;
            let plan_id = obj_i64(body, &["planId","plan_id"]);
            if let Some(plid) = plan_id {
                let pcols = load_cols(conn, "tg_maintenance_plan").await?;
                let mut pp = json!({ "lastMaintainTime": mtime });
                if let Some(v) = obj_str(body, &["nextMaintainTime","next_maintain_time"]) { pp["nextMaintainTime"] = json!(v); }
                if let Some(v) = obj_i64(body, &["nextMaintainCount","next_maintain_count"]) { pp["nextMaintainCount"] = json!(v); }
                if let Some(v) = body.get("nextMaintainHours").or_else(|| body.get("next_maintain_hours")) { pp["nextMaintainHours"] = v.clone(); }
                let _ = update_row(conn, auth, "tg_maintenance_plan", "plan_id", &pcols, &plid.to_string(), &pp).await?;
            }
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && segs.len() == 1 {
            let id = obj_i64(body, &["recordId","record_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing recordId"))?;
            let _ = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }

    if first == "usage-record" {
        let table = "tg_usage_record"; let pk = "usage_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && second == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["wo_no", "operator_name", "workstation_name", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if is_num(second) {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, second).await?)));
            }
        }
        if method == "POST" && segs.len() == 1 {
            let tid = obj_i64(body, &["toolingId","tooling_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing toolingId"))?;
            let tcols = load_cols(conn, "tg_tooling").await?;
            let _ = tg_fetch_tooling(conn, auth, &tcols, &tid.to_string()).await?;
            let uid = obj_i64(body, &["usageId","usage_id"]).unwrap_or(util::next_id(&mut *conn, table, pk).await?);
            let mut b = body.as_object().cloned().unwrap_or_default();
            b.insert("usageId".into(), json!(uid));
            b.insert("toolingId".into(), json!(tid));
            if obj_str(body, &["checkoutTime","checkout_time"]).is_none() { b.insert("checkoutTime".into(), json!("__NOW__")); }
            if obj_str(body, &["status"]).is_none() { b.insert("status".into(), json!("IN_USE")); }
            if obj_i64(body, &["usageCount","usage_count"]).is_none() { b.insert("usageCount".into(), json!(0)); }
            if body.get("usageHours").is_none() && body.get("usage_hours").is_none() { b.insert("usageHours".into(), json!(0)); }
            if obj_i64(body, &["operatorId","operator_id"]).is_none() { b.insert("operatorId".into(), json!(auth.user_id)); }
            if obj_str(body, &["operatorName","operator_name"]).is_none() { b.insert("operatorName".into(), json!(auth.user_name)); }
            let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && segs.len() == 1 {
            let id = obj_i64(body, &["usageId","usage_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing usageId"))?;
            let _ = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }

    if first == "tooling" {
        let table = "tg_tooling"; let pk = "tooling_id";
        let cols = load_cols(conn, table).await?;
        let ucols = load_cols(conn, "tg_usage_record").await?;
        if method == "GET" && second == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["tooling_code", "tooling_name", "spec", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && second == "summary" {
            let by_status = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT COALESCE(status,'UNKNOWN') AS status, COUNT(*)::bigint AS count FROM tg_tooling WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY COALESCE(status,'UNKNOWN') ORDER BY status) t", &[util::opt(&auth.tenant_id)]).await?;
            let by_type = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT COALESCE(tooling_type,'UNKNOWN') AS tooling_type, COUNT(*)::bigint AS count FROM tg_tooling WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY COALESCE(tooling_type,'UNKNOWN') ORDER BY tooling_type) t", &[util::opt(&auth.tenant_id)]).await?;
            let total: i64 = by_status.iter().filter_map(|r| r.get("count").and_then(util::value_as_i64)).sum();
            let cal_due = psql_count(conn, "SELECT COUNT(*) FROM tg_tooling WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND next_calibration_date IS NOT NULL AND next_calibration_date <= CURRENT_DATE AND COALESCE(status,'') NOT IN ('SCRAPPED','DISPOSED')", &[util::opt(&auth.tenant_id)]).await;
            let in_use = by_status.iter().find(|r| r.get("status").and_then(Value::as_str) == Some("IN_USE")).and_then(|r| r.get("count").and_then(util::value_as_i64)).unwrap_or(0);
            let maintenance = by_status.iter().find(|r| r.get("status").and_then(Value::as_str) == Some("MAINTENANCE")).and_then(|r| r.get("count").and_then(util::value_as_i64)).unwrap_or(0);
            return Ok(Json(ApiEnvelope::ok(json!({ "total": total, "byStatus": by_status, "byType": by_type, "calibrationDue": cal_due, "inUse": in_use, "maintenance": maintenance }))));
        }
        if method == "GET" && second == "locations" {
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT location_id, MAX(warehouse_id) AS warehouse_id, MAX(workshop_id) AS workshop_id, MAX(workshop_name) AS workshop_name, COUNT(*)::bigint AS tooling_count FROM tg_tooling WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY location_id ORDER BY location_id NULLS LAST) t", &[util::opt(&auth.tenant_id)]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if method == "GET" && second == "due" {
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT DISTINCT tl.* FROM tg_tooling tl LEFT JOIN tg_maintenance_plan p ON p.tooling_id=tl.tooling_id AND p.tenant_id=tl.tenant_id AND COALESCE(p.del_flag,'0')='0' AND COALESCE(p.enabled,'1')='1' WHERE tl.tenant_id=$1 AND COALESCE(tl.del_flag,'0')='0' AND COALESCE(tl.status,'') NOT IN ('SCRAPPED','DISPOSED') AND ((p.next_maintain_time IS NOT NULL AND p.next_maintain_time <= now()) OR (p.next_maintain_count IS NOT NULL AND COALESCE(tl.used_count,0) >= p.next_maintain_count) OR (p.next_maintain_hours IS NOT NULL AND COALESCE(tl.used_hours,0) >= p.next_maintain_hours) OR (tl.total_life_count IS NOT NULL AND COALESCE(tl.used_count,0) >= tl.total_life_count) OR (tl.total_life_hours IS NOT NULL AND COALESCE(tl.used_hours,0) >= tl.total_life_hours)) ORDER BY tl.tooling_id) t", &[util::opt(&auth.tenant_id)]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if second == "calibration" {
            if method == "GET" && third == "due" {
                let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_tooling WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND next_calibration_date IS NOT NULL AND next_calibration_date <= CURRENT_DATE AND COALESCE(status,'') NOT IN ('SCRAPPED','DISPOSED') ORDER BY next_calibration_date, tooling_id) t", &[util::opt(&auth.tenant_id)]).await?;
                let n = items.len();
                return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
            }
            if method == "PUT" && is_num(third) && segs.len() == 3 {
                let tooling = tg_fetch_tooling(conn, auth, &cols, third).await?;
                let cur_status = tooling.get("status").and_then(Value::as_str).unwrap_or("IN_STOCK").to_string();
                let result = obj_str(body, &["calibrationResult","calibration_result"]).unwrap_or_else(|| "PASS".to_string());
                let cycle = obj_i64(body, &["calibrationCycleDays","calibration_cycle_days"]).or_else(|| tooling.get("calibration_cycle_days").and_then(util::value_as_i64));
                let last = match obj_str(body, &["calibrationDate","calibration_date","lastCalibrationDate","last_calibration_date"]) {
                    Some(d) => d,
                    None => util::rows(conn, "SELECT to_json(CURRENT_DATE)::text", &[]).await?.first().cloned().and_then(|v| v.as_str().map(String::from)).unwrap_or_default(),
                };
                let next = match obj_str(body, &["nextCalibrationDate","next_calibration_date"]) {
                    Some(d) => Some(d),
                    None => match cycle {
                        Some(c) => util::rows(conn, "SELECT to_json((CAST($1 AS date) + CAST($2 AS integer))::date)::text", &[util::opt(&last), util::opt(&c.to_string())]).await?.first().and_then(Value::as_str).map(String::from),
                        None => None,
                    },
                };
                let mut patch = json!({
                    "lastCalibrationDate": last, "calibrationResult": result,
                    "calibrationRemark": obj_str(body, &["calibrationRemark","calibration_remark","remark"]),
                    "calibratedBy": obj_i64(body, &["calibratedBy","calibrated_by"]).unwrap_or(auth.user_id)
                });
                if let Some(nx) = next { patch["nextCalibrationDate"] = json!(nx); }
                if let Some(c) = cycle { patch["calibrationCycleDays"] = json!(c); }
                let upd = update_row(conn, auth, table, pk, &cols, third, &patch).await?;
                let ev = tg_log_event(conn, auth, third.parse().unwrap_or(0), "CALIBRATION", Some(&cur_status), Some(&cur_status), obj_str(body, &["calibrationRemark","remark"]), None, None, None, None, None).await?;
                return Ok(Json(ApiEnvelope::ok(json!({ "tooling": upd, "event": ev }))));
            }
        }
        if second == "checkout" && method == "PUT" && is_num(third) {
            let tooling = tg_fetch_tooling(conn, auth, &cols, third).await?;
            let cur = tooling.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            if cur != "IN_STOCK" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("tooling status {} cannot checkout", cur))); }
            let tid: i64 = third.parse().unwrap_or(0);
            let uid = obj_i64(body, &["usageId","usage_id"]).unwrap_or(util::next_id(&mut *conn, "tg_usage_record", "usage_id").await?);
            let usage = insert_row(conn, auth, "tg_usage_record", "usage_id", &ucols, &json!({
                "usageId": uid, "toolingId": tid, "woId": obj_i64(body, &["woId","wo_id"]), "woNo": obj_str(body, &["woNo","wo_no"]),
                "workstationId": obj_i64(body, &["workstationId","workstation_id"]), "workstationName": obj_str(body, &["workstationName","workstation_name"]),
                "operatorId": obj_i64(body, &["operatorId","operator_id"]).unwrap_or(auth.user_id),
                "operatorName": obj_str(body, &["operatorName","operator_name"]).or_else(|| Some(auth.user_name.clone())),
                "checkoutTime": "__NOW__", "usageCount": 0, "usageHours": 0, "status": "IN_USE", "remark": obj_str(body, &["remark"])
            })).await?;
            let upd = update_row(conn, auth, table, pk, &cols, third, &json!({ "status": "IN_USE", "blockReason": Value::Null })).await?;
            let ev = tg_log_event(conn, auth, tid, "CHECKOUT", Some(&cur), Some("IN_USE"), obj_str(body, &["reason","remark"]), None, None, Some(uid), obj_i64(body, &["woId","wo_id"]), None).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "tooling": upd, "usage": usage, "event": ev }))));
        }
        if second == "return" && method == "PUT" && is_num(third) {
            let tooling = tg_fetch_tooling(conn, auth, &cols, third).await?;
            let cur = tooling.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            if cur != "IN_USE" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("tooling status {} cannot return", cur))); }
            let tid: i64 = third.parse().unwrap_or(0);
            let usage_row: Option<Value> = match obj_i64(body, &["usageId","usage_id"]) {
                Some(uid) => fetch_pk(conn, "tg_usage_record", "usage_id", &ucols, &uid.to_string(), &auth.tenant_id).await?,
                None => util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_usage_record WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND COALESCE(status,'')='IN_USE' ORDER BY usage_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await?.into_iter().next(),
            };
            let Some(usage) = usage_row else { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "no active usage record")); };
            let uid = usage.get("usage_id").and_then(util::value_as_i64).unwrap_or(0);
            let cnt = obj_i64(body, &["usageCount","usage_count"]).unwrap_or(1).max(0);
            let hrs = jf(body.get("usageHours").or_else(|| body.get("usage_hours"))).unwrap_or(0.0);
            let usage_upd = update_row(conn, auth, "tg_usage_record", "usage_id", &ucols, &uid.to_string(), &json!({
                "returnTime": "__NOW__", "usageCount": cnt, "usageHours": hrs, "status": "RETURNED", "remark": obj_str(body, &["remark"])
            })).await?;
            let before_cnt = tooling.get("used_count").and_then(util::value_as_i64).unwrap_or(0);
            let before_hrs = jf(tooling.get("used_hours")).unwrap_or(0.0);
            let upd = update_row(conn, auth, table, pk, &cols, third, &json!({
                "status": "IN_STOCK", "usedCount": before_cnt + cnt, "usedHours": round4(before_hrs + hrs)
            })).await?;
            let ev = tg_log_event(conn, auth, tid, "RETURN", Some(&cur), Some("IN_STOCK"), obj_str(body, &["remark"]), None, None, Some(uid), None, Some(cnt)).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "tooling": upd, "usage": usage_upd, "event": ev }))));
        }
        if second == "maintain" && (third == "start" || third == "complete") && method == "PUT" && is_num(fourth) {
            let tooling = tg_fetch_tooling(conn, auth, &cols, fourth).await?;
            let cur = tooling.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            let tid: i64 = fourth.parse().unwrap_or(0);
            if third == "start" {
                if cur == "MAINTENANCE" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "already in maintenance")); }
                if cur == "SCRAPPED" || cur == "DISPOSED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "tooling scrapped")); }
                let upd = update_row(conn, auth, table, pk, &cols, fourth, &json!({ "status": "MAINTENANCE", "blockReason": obj_str(body, &["reason","remark"]) })).await?;
                let ev = tg_log_event(conn, auth, tid, "MAINTENANCE_START", Some(&cur), Some("MAINTENANCE"), obj_str(body, &["reason","remark"]), None, None, None, None, None).await?;
                return Ok(Json(ApiEnvelope::ok(json!({ "tooling": upd, "event": ev }))));
            }
            if cur != "MAINTENANCE" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "tooling not in MAINTENANCE")); }
            let rcols = load_cols(conn, "tg_maintenance_record").await?;
            let rid = obj_i64(body, &["recordId","record_id"]).unwrap_or(util::next_id(&mut *conn, "tg_maintenance_record", "record_id").await?);
            let before_cnt = tooling.get("used_count").and_then(util::value_as_i64).unwrap_or(0);
            let before_hrs = jf(tooling.get("used_hours")).unwrap_or(0.0);
            let reset = body.get("resetCount").and_then(Value::as_bool).unwrap_or(false);
            let after_cnt = obj_i64(body, &["usedCountAfter","used_count_after"]).unwrap_or(if reset { 0 } else { before_cnt });
            let after_hrs = jf(body.get("usedHoursAfter").or_else(|| body.get("used_hours_after"))).unwrap_or(if reset { 0.0 } else { before_hrs });
            let record = insert_row(conn, auth, "tg_maintenance_record", "record_id", &rcols, &json!({
                "recordId": rid, "toolingId": tid, "planId": obj_i64(body, &["planId","plan_id"]),
                "maintainType": obj_str(body, &["maintainType","maintain_type"]).unwrap_or_else(|| "PREVENTIVE".into()),
                "maintainTime": "__NOW__", "maintainerId": obj_i64(body, &["maintainerId","maintainer_id"]).unwrap_or(auth.user_id),
                "maintainerName": obj_str(body, &["maintainerName","maintainer_name"]).or_else(|| Some(auth.user_name.clone())),
                "usedCountBefore": before_cnt, "usedCountAfter": after_cnt, "usedHoursBefore": round4(before_hrs), "usedHoursAfter": round4(after_hrs),
                "description": obj_str(body, &["description"]), "cost": body.get("cost").cloned(), "remark": obj_str(body, &["remark"])
            })).await?;
            let upd = update_row(conn, auth, table, pk, &cols, fourth, &json!({
                "status": "IN_STOCK", "blockReason": Value::Null, "lastMaintainTime": "__NOW__", "usedCount": after_cnt, "usedHours": round4(after_hrs)
            })).await?;
            if let Some(plid) = obj_i64(body, &["planId","plan_id"]) {
                let pcols = load_cols(conn, "tg_maintenance_plan").await?;
                let mut pp = json!({ "lastMaintainTime": "__NOW__" });
                if let Some(v) = obj_str(body, &["nextMaintainTime","next_maintain_time"]) { pp["nextMaintainTime"] = json!(v); }
                if let Some(v) = obj_i64(body, &["nextMaintainCount","next_maintain_count"]) { pp["nextMaintainCount"] = json!(v); }
                if let Some(v) = body.get("nextMaintainHours").or_else(|| body.get("next_maintain_hours")) { pp["nextMaintainHours"] = v.clone(); }
                let _ = update_row(conn, auth, "tg_maintenance_plan", "plan_id", &pcols, &plid.to_string(), &pp).await?;
            }
            let ev = tg_log_event(conn, auth, tid, "MAINTENANCE_COMPLETE", Some(&cur), Some("IN_STOCK"), obj_str(body, &["description","remark"]), None, None, None, None, None).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "tooling": upd, "record": record, "event": ev }))));
        }
        if second == "scrap" && method == "PUT" && is_num(third) {
            let tooling = tg_fetch_tooling(conn, auth, &cols, third).await?;
            let cur = tooling.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            if cur == "SCRAPPED" || cur == "DISPOSED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "already scrapped")); }
            let tid: i64 = third.parse().unwrap_or(0);
            let reason = obj_str(body, &["reason","remark"]).unwrap_or_else(|| "SCRAPPED".into());
            let upd = update_row(conn, auth, table, pk, &cols, third, &json!({ "status": "SCRAPPED", "blockReason": reason })).await?;
            let ev = tg_log_event(conn, auth, tid, "SCRAP", Some(&cur), Some("SCRAPPED"), Some(reason), None, None, None, None, None).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "tooling": upd, "event": ev }))));
        }
        if second == "check" && method == "GET" && is_num(third) {
            let tooling = tg_fetch_tooling(conn, auth, &cols, third).await?;
            let tid: i64 = third.parse().unwrap_or(0);
            let cur = tooling.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            let active_usage = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_usage_record WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND COALESCE(status,'')='IN_USE' ORDER BY usage_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await?.into_iter().next();
            let cal_due = psql_count(conn, "SELECT COUNT(*) FROM tg_tooling WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND next_calibration_date IS NOT NULL AND next_calibration_date <= CURRENT_DATE", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await > 0;
            let due_cnt = psql_count(conn, &format!("SELECT COUNT(*) FROM tg_tooling tl WHERE tl.tenant_id=$1 AND tl.tooling_id=CAST($2 AS bigint) AND COALESCE(tl.del_flag,'0')='0' AND (EXISTS (SELECT 1 FROM tg_maintenance_plan p WHERE p.tooling_id=tl.tooling_id AND p.tenant_id=tl.tenant_id AND COALESCE(p.del_flag,'0')='0' AND COALESCE(p.enabled,'1')='1' AND ((p.next_maintain_time IS NOT NULL AND p.next_maintain_time <= now()) OR (p.next_maintain_count IS NOT NULL AND COALESCE(tl.used_count,0) >= p.next_maintain_count) OR (p.next_maintain_hours IS NOT NULL AND COALESCE(tl.used_hours,0) >= p.next_maintain_hours))) OR (tl.total_life_count IS NOT NULL AND COALESCE(tl.used_count,0) >= tl.total_life_count) OR (tl.total_life_hours IS NOT NULL AND COALESCE(tl.used_hours,0) >= tl.total_life_hours))"), &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await > 0;
            let mut issues: Vec<String> = Vec::new();
            if cal_due { issues.push("CALIBRATION_DUE".into()); }
            if due_cnt { issues.push("MAINTENANCE_DUE".into()); }
            if cur == "SCRAPPED" || cur == "DISPOSED" { issues.push("SCRAPPED".into()); }
            if cur == "MAINTENANCE" { issues.push("IN_MAINTENANCE".into()); }
            return Ok(Json(ApiEnvelope::ok(json!({
                "tooling": tooling, "canCheckout": cur == "IN_STOCK" && !cal_due, "canMaintain": cur != "SCRAPPED" && cur != "DISPOSED" && cur != "MAINTENANCE",
                "calibrationDue": cal_due, "maintenanceDue": due_cnt, "activeUsage": active_usage, "issues": issues, "result": if issues.is_empty() { "OK" } else { "ATTENTION" }
            }))));
        }
        if is_num(second) && segs.len() == 3 && third == "fits" {
            let tid: i64 = second.parse().unwrap_or(0);
            let _ = tg_fetch_tooling(conn, auth, &cols, second).await?;
            let fcols = load_cols(conn, "tg_tooling_fit").await?;
            if method == "GET" {
                let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_tooling_fit WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) ORDER BY fit_id) t", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await?;
                let n = items.len();
                return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
            }
            if method == "PUT" {
                let arr = body.get("items").or_else(|| body.get("fits")).and_then(Value::as_array).cloned().or_else(|| body.as_array().cloned()).unwrap_or_default();
                for f in &arr {
                    if obj_i64(f, &["materialId","material_id"]).is_none() || obj_i64(f, &["processId","process_id"]).is_none() || obj_i64(f, &["equipmentId","equipment_id"]).is_none() || jf(f.get("unitsPerCycle").or_else(|| f.get("units_per_cycle"))).unwrap_or(0.0) <= 0.0 {
                        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "fit requires materialId, processId, equipmentId and unitsPerCycle>0"));
                    }
                }
                sqlx::query("DELETE FROM tg_tooling_fit WHERE tenant_id=$1 AND tooling_id=$2").bind(&auth.tenant_id).bind(tid).execute(&mut *conn).await.map_err(ApiError::from)?;
                for f in &arr {
                    insert_row(conn, auth, "tg_tooling_fit", "fit_id", &fcols, &json!({
                        "fitId": obj_i64(f, &["fitId","fit_id"]), "toolingId": tid,
                        "materialId": obj_i64(f, &["materialId","material_id"]), "processId": obj_i64(f, &["processId","process_id"]),
                        "equipmentId": obj_i64(f, &["equipmentId","equipment_id"]), "unitsPerCycle": f.get("unitsPerCycle").or_else(|| f.get("units_per_cycle")).cloned()
                    })).await?;
                }
                let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_tooling_fit WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) ORDER BY fit_id) t", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await?;
                let n = items.len();
                return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
            }
        }
        if is_num(second) && segs.len() == 3 && third == "planned" && method == "GET" {
            let tooling = tg_fetch_tooling(conn, auth, &cols, second).await?;
            let tid: i64 = second.parse().unwrap_or(0);
            let plans = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_maintenance_plan WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND COALESCE(enabled,'1')='1' ORDER BY plan_id) t", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await?;
            let n = plans.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "tooling": tooling, "plans": plans, "total": n }))));
        }
        if is_num(second) && segs.len() == 3 && third == "events" && method == "GET" {
            let tid: i64 = second.parse().unwrap_or(0);
            let _ = tg_fetch_tooling(conn, auth, &cols, second).await?;
            let ev_type = qp(query, "eventType");
            let items = if ev_type.is_empty() {
                util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_tooling_event WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) ORDER BY occurred_at DESC, event_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())]).await?
            } else {
                util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_tooling_event WHERE tenant_id=$1 AND tooling_id=CAST($2 AS bigint) AND event_type=$3 ORDER BY occurred_at DESC, event_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id), util::opt(&tid.to_string()), util::opt(&ev_type)]).await?
            };
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
        }
        if is_num(second) && segs.len() == 3 && third == "disposition" && method == "PUT" {
            let tooling = tg_fetch_tooling(conn, auth, &cols, second).await?;
            let cur = tooling.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            let tid: i64 = second.parse().unwrap_or(0);
            let status = obj_str(body, &["status","disposition","targetStatus","target_status"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing status"))?;
            let allowed = ["IN_STOCK", "IN_USE", "MAINTENANCE", "CALIBRATION", "LOCKED", "SCRAPPED", "DISPOSED"];
            if !allowed.contains(&status.as_str()) { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "invalid disposition status")); }
            let reason = obj_str(body, &["reason","remark"]);
            let upd = update_row(conn, auth, table, pk, &cols, second, &json!({ "status": status, "blockReason": reason })).await?;
            let ev = tg_log_event(conn, auth, tid, "DISPOSITION", Some(&cur), Some(&status), reason, None, None, None, None, None).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "tooling": upd, "event": ev }))));
        }
        if is_num(second) && segs.len() == 2 {
            if method == "GET" {
                let row = tg_fetch_tooling(conn, auth, &cols, second).await?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, second).await?)));
            }
        }
        if method == "POST" && segs.len() == 1 {
            for (k, ks) in [("toolingCode", vec!["toolingCode","tooling_code"]), ("toolingName", vec!["toolingName","tooling_name"]), ("toolingType", vec!["toolingType","tooling_type"])] {
                if obj_str(body, &ks).filter(|s| !s.is_empty()).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", k))); }
            }
            let code = obj_str(body, &["toolingCode","tooling_code"]).unwrap_or_default();
            let dup = psql_count(conn, "SELECT COUNT(*) FROM tg_tooling WHERE tenant_id=$1 AND tooling_code=$2 AND COALESCE(del_flag,'0')='0'", &[util::opt(&auth.tenant_id), util::opt(&code)]).await;
            if dup > 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "toolingCode already exists")); }
            let mut b = body.as_object().cloned().unwrap_or_default();
            if obj_i64(body, &["controlEnabled","control_enabled"]).is_none() { b.insert("controlEnabled".into(), json!(0)); }
            if obj_str(body, &["status"]).is_none() { b.insert("status".into(), json!("IN_STOCK")); }
            if obj_i64(body, &["usedCount","used_count"]).is_none() { b.insert("usedCount".into(), json!(0)); }
            if body.get("usedHours").is_none() && body.get("used_hours").is_none() { b.insert("usedHours".into(), json!(0)); }
            if obj_i64(body, &["cycleTotal","cycle_total"]).is_none() { b.insert("cycleTotal".into(), json!(0)); }
            if obj_i64(body, &["cycleBaseline","cycle_baseline"]).is_none() { b.insert("cycleBaseline".into(), json!(0)); }
            let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && segs.len() == 1 {
            let id = obj_i64(body, &["toolingId","tooling_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing toolingId"))?;
            let _ = tg_fetch_tooling(conn, auth, &cols, &id.to_string()).await?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn spc_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let third = segs.get(2).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if first == "control-chart" {
        let table = "spc_control_chart"; let pk = "chart_id";
        let cols = load_cols(conn, table).await?;
        let pcols = load_cols(conn, "spc_data_point").await?;
        if method == "GET" && second == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["chart_name", "chart_type", "analysis_property_code", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && second == "analysis-properties" && is_num(third) {
            let items = json!([
                { "code": "XBAR_R", "name": "均值-极差控制图", "chartType": "XBAR_R", "minSamples": 2 },
                { "code": "XBAR_S", "name": "均值-标准差控制图", "chartType": "XBAR_S", "minSamples": 2 },
                { "code": "I_MR", "name": "单值-移动极差控制图", "chartType": "I_MR", "minSamples": 1 },
                { "code": "P", "name": "不合格品率控制图", "chartType": "P", "minSamples": 1 },
                { "code": "NP", "name": "不合格品数控制图", "chartType": "NP", "minSamples": 1 },
                { "code": "C", "name": "缺陷数控制图", "chartType": "C", "minSamples": 1 },
                { "code": "U", "name": "单位缺陷数控制图", "chartType": "U", "minSamples": 1 }
            ]);
            return Ok(Json(ApiEnvelope::ok(json!({ "pointId": third.parse::<i64>().unwrap_or(0), "items": items, "total": 7 }))));
        }
        if method == "POST" && second == "analyze" && is_num(third) {
            let chart = fetch_pk(conn, table, pk, &cols, third, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let cid: i64 = third.parse().unwrap_or(0);
            let points = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM spc_data_point WHERE tenant_id=$1 AND chart_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sample_group, sample_index, data_id) t", &[util::opt(&auth.tenant_id), util::opt(&cid.to_string())]).await?;
            let vals: Vec<f64> = points.iter().filter_map(|p| jf(p.get("value"))).collect();
            let n = vals.len();
            if n == 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "no data points to analyze")); }
            let mean = vals.iter().sum::<f64>() / n as f64;
            let var_s: f64 = if n > 1 { vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64 } else { 0.0 };
            let var_p: f64 = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n as f64;
            let sd = var_s.sqrt();
            let sdp = var_p.sqrt();
            let vmin = vals.iter().cloned().fold(f64::INFINITY, f64::min);
            let vmax = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let usl = jf(chart.get("usl"));
            let lsl = jf(chart.get("lsl"));
            let cp = match (usl, lsl) { (Some(u), Some(l)) if sd > 0.0 => Some((u - l) / (6.0 * sd)), _ => None };
            let cpk = match (usl, lsl) {
                (Some(u), Some(l)) if sd > 0.0 => Some(((u - mean).min(mean - l)) / (3.0 * sd)),
                (Some(u), None) if sd > 0.0 => Some((u - mean) / (3.0 * sd)),
                (None, Some(l)) if sd > 0.0 => Some((mean - l) / (3.0 * sd)),
                _ => None,
            };
            let pp = match (usl, lsl) { (Some(u), Some(l)) if sdp > 0.0 => Some((u - l) / (6.0 * sdp)), _ => None };
            let ppk = match (usl, lsl) {
                (Some(u), Some(l)) if sdp > 0.0 => Some(((u - mean).min(mean - l)) / (3.0 * sdp)),
                (Some(u), None) if sdp > 0.0 => Some((u - mean) / (3.0 * sdp)),
                (None, Some(l)) if sdp > 0.0 => Some((mean - l) / (3.0 * sdp)),
                _ => None,
            };
            let grade = match cpk.unwrap_or(0.0) {
                x if x >= 1.67 => "A+", x if x >= 1.33 => "A", x if x >= 1.0 => "B", x if x >= 0.67 => "C", _ => "D"
            };
            let ucl = round4(mean + 3.0 * sd);
            let cl = round4(mean);
            let lcl = round4(mean - 3.0 * sd);
            let ooc_up = jf(chart.get("ucl")).unwrap_or(mean + 3.0 * sd);
            let ooc_low = jf(chart.get("lcl")).unwrap_or(mean - 3.0 * sd);
            let mut ooc_count = 0i64;
            for p in &points {
                if let (Some(did), Some(v)) = (p.get("data_id").and_then(util::value_as_i64), jf(p.get("value"))) {
                    let is_ooc = v > ooc_up || v < ooc_low;
                    if is_ooc { ooc_count += 1; }
                    let patch_point = if is_ooc { json!({ "isOoc": "1", "oocRule": "RULE1_3SIGMA" }) } else { json!({ "isOoc": "0", "oocRule": Value::Null }) };
                    let _ = update_row(conn, auth, "spc_data_point", "data_id", &pcols, &did.to_string(), &patch_point).await?;
                }
            }
            let mut patch = json!({ "ucl": ucl, "cl": cl, "lcl": lcl });
            if let Some(v) = cp { patch["cp"] = json!(round4(v)); }
            if let Some(v) = cpk { patch["cpk"] = json!(round4(v)); patch["cpkGrade"] = json!(grade); }
            if let Some(v) = pp { patch["pp"] = json!(round4(v)); }
            if let Some(v) = ppk { patch["ppk"] = json!(round4(v)); }
            let updated = update_row(conn, auth, table, pk, &cols, third, &patch).await?;
            return Ok(Json(ApiEnvelope::ok(json!({
                "chartId": cid, "chart": updated, "count": n, "mean": round4(mean), "std": round4(sd), "min": round4(vmin), "max": round4(vmax),
                "ucl": ucl, "cl": cl, "lcl": lcl, "cp": cp.map(round4), "cpk": cpk.map(round4), "pp": pp.map(round4), "ppk": ppk.map(round4),
                "cpkGrade": if cpk.is_some() { Some(grade) } else { None }, "oocCount": ooc_count, "points": n
            }))));
        }
        if is_num(second) && segs.len() == 2 {
            if method == "GET" {
                let row = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "DELETE" {
                let cid: i64 = second.parse().unwrap_or(0);
                let _ = sqlx::query("UPDATE spc_data_point SET del_flag='1' WHERE tenant_id=$1 AND chart_id=$2 AND COALESCE(del_flag,'0')='0'").bind(&auth.tenant_id).bind(cid).execute(&mut *conn).await.map_err(ApiError::from)?;
                return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, second).await?)));
            }
        }
        if method == "POST" && segs.len() == 1 {
            let name = obj_str(body, &["chartName","chart_name"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing chartName"))?;
            let ctype = obj_str(body, &["chartType","chart_type"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing chartType"))?;
            let mut b = body.as_object().cloned().unwrap_or_default();
            b.insert("chartName".into(), json!(name)); b.insert("chartType".into(), json!(ctype));
            if obj_str(body, &["status"]).is_none() { b.insert("status".into(), json!("ACTIVE")); }
            if obj_i64(body, &["sampleSize","sample_size"]).is_none() { b.insert("sampleSize".into(), json!(5)); }
            let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "PUT" && segs.len() == 1 {
            let id = obj_i64(body, &["chartId","chart_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing chartId"))?;
            let _ = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if first == "data-point" {
        let table = "spc_data_point"; let pk = "data_id";
        let cols = load_cols(conn, table).await?;
        if method == "GET" && second == "list" {
            let data = list_rows(conn, table, pk, &cols, query, &["ooc_rule"], &[("__tenant__", auth.tenant_id.clone())]).await?;
            return Ok(Json(ApiEnvelope::ok(data)));
        }
        if method == "GET" && second == "by-chart" && is_num(third) {
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM spc_data_point WHERE tenant_id=$1 AND chart_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sample_group, sample_index, data_id) t", &[util::opt(&auth.tenant_id), util::opt(third)]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "chartId": third.parse::<i64>().unwrap_or(0), "items": items, "total": n }))));
        }
        if method == "GET" && is_num(second) && segs.len() == 2 {
            let row = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_handle(
    conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value,
) -> ApiResult<Value> {
    let first = segs.first().copied().unwrap_or("");
    match first {
        "mbom" => pro_mbom_handle(conn, auth, method, &segs[1..], query, body).await,
        "andon" => pro_andon_handle(conn, auth, method, &segs[1..], query, body).await,
        "trace" => pro_trace_handle(conn, auth, method, &segs[1..], query, body).await,
        "dispatch" => pro_dispatch_handle(conn, auth, method, &segs[1..], query, body).await,
        "operator-skills" => pro_skills_handle(conn, auth, method, &segs[1..], query, body).await,
        "parameter-limits" => pro_limits_handle(conn, auth, method, &segs[1..], query, body).await,
        "step-check-rule" => pro_check_rule_handle(conn, auth, method, &segs[1..], query, body).await,
        "step-guide" => pro_guide_handle(conn, auth, method, &segs[1..], query, body).await,
        "flow-card" => pro_flow_handle(conn, auth, method, &segs[1..], query, body).await,
        "sn" => pro_sn_handle(conn, auth, method, &segs[1..], query, body).await,
        "work" => pro_work_handle(conn, auth, method, &segs[1..], query, body).await,
        "wip" => pro_wip_handle(conn, auth, method, &segs[1..], query).await,
        "completion-manifest" => pro_manifest_handle(conn, auth, method, &segs[1..], body).await,
        _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
    }
}

async fn pro_mbom_lines(conn: &mut sqlx::PgConnection, tenant: &str, mbom_id: i64, cols: &[Col]) -> Result<Value, ApiError> {
    let lines = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_mbom_line WHERE tenant_id=$1 AND mbom_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, mbom_line_id) t", &[util::opt(tenant), util::opt(&mbom_id.to_string())]).await?;
    let n = lines.len();
    let _ = cols;
    Ok(json!({ "lines": lines, "lineCount": n }))
}

async fn pro_mbom_save_lines(conn: &mut sqlx::PgConnection, auth: &AuthContext, mbom_id: i64, bom_id: i64, line_cols: &[Col], arr: &[Value]) -> Result<(), ApiError> {
    sqlx::query("DELETE FROM mes_mbom_line WHERE tenant_id=$1 AND mbom_id=$2").bind(&auth.tenant_id).bind(mbom_id).execute(&mut *conn).await.map_err(ApiError::from)?;
    for (i, l) in arr.iter().enumerate() {
        let cm = obj_i64(l, &["childMaterialId","child_material_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "line missing childMaterialId"))?;
        let qp = jf(l.get("quantityPerParent").or_else(|| l.get("quantity_per_parent"))).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "line missing quantityPerParent"))?;
        if qp <= 0.0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "quantityPerParent must be > 0")); }
        let mut b = l.as_object().cloned().unwrap_or_default();
        b.insert("mbomId".into(), json!(mbom_id)); b.insert("bomId".into(), json!(bom_id)); b.insert("sortOrder".into(), json!(obj_i64(l, &["sortOrder","sort_order"]).unwrap_or(i as i64)));
        insert_row(conn, auth, "mes_mbom_line", "mbom_line_id", line_cols, &Value::Object(b)).await?;
    }
    Ok(())
}

async fn pro_mbom_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "mes_mbom"; let pk = "mbom_id";
    let cols = load_cols(conn, table).await?;
    let lcols = load_cols(conn, "mes_mbom_line").await?;
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["mbom_version", "mbom_status", "remark"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "erp-lines" {
        let bom_id = qp(query, "bomId");
        let kw = qp(query, "keyword");
        let mut items = if bom_id.is_empty() {
            util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom_detail WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, detail_id LIMIT 1000) t", &[util::opt(&auth.tenant_id)]).await?
        } else {
            util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM bd_bom_detail WHERE tenant_id=$1 AND bom_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, detail_id LIMIT 1000) t", &[util::opt(&auth.tenant_id), util::opt(&bom_id)]).await?
        };
        if !kw.is_empty() { items.retain(|x| x.get("child_material_id").is_some() && kw.chars().all(|c| c.is_ascii_digit()) && x.get("child_material_id").and_then(util::value_as_i64) == kw.parse::<i64>().ok()); }
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "GET" && first == "byBom" && is_num(second) {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_mbom WHERE tenant_id=$1 AND bom_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY CASE WHEN mbom_status='ACTIVE' THEN 0 ELSE 1 END, mbom_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "bomId": second.parse::<i64>().unwrap_or(0), "items": items, "total": n }))));
    }
    if method == "PUT" && first == "activate" && is_num(second) {
        let cur = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let bom_id = cur.get("bom_id").and_then(util::value_as_i64).unwrap_or(0);
        sqlx::query("UPDATE mes_mbom SET mbom_status='DRAFT' WHERE tenant_id=$1 AND bom_id=$2 AND mbom_id<>$3 AND COALESCE(del_flag,'0')='0'").bind(&auth.tenant_id).bind(bom_id).bind(second.parse::<i64>().unwrap_or(0)).execute(&mut *conn).await.map_err(ApiError::from)?;
        let row = update_row(conn, auth, table, pk, &cols, second, &json!({ "mbomStatus": "ACTIVE" })).await?;
        let mut out = row.as_object().cloned().unwrap_or_default();
        if let Value::Object(extra) = pro_mbom_lines(conn, &auth.tenant_id, second.parse().unwrap_or(0), &lcols).await? { for (k, v) in extra { out.insert(k, v); } }
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if method == "GET" && first == "verify" && is_num(second) {
        let mbom = fetch_pk(conn, table, pk, &cols, second, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let mid: i64 = second.parse().unwrap_or(0);
        let lines = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_mbom_line WHERE tenant_id=$1 AND mbom_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, mbom_line_id) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?;
        let mut issues: Vec<String> = Vec::new();
        if lines.is_empty() { issues.push("NO_LINES".into()); }
        let mut total_qty = 0.0f64;
        let mut seen = std::collections::HashSet::new();
        for l in &lines {
            let q = jf(l.get("quantity_per_parent")).unwrap_or(0.0);
            if q <= 0.0 { issues.push(format!("INVALID_QTY:{}", l.get("mbom_line_id").and_then(util::value_as_i64).unwrap_or(0))); }
            total_qty += q;
            if let Some(cid) = l.get("child_material_id").and_then(util::value_as_i64) {
                if !seen.insert(cid) { issues.push(format!("DUPLICATE_MATERIAL:{}", cid)); }
            }
        }
        return Ok(Json(ApiEnvelope::ok(json!({ "mbomId": mid, "bomId": mbom.get("bom_id"), "valid": issues.is_empty(), "issues": issues, "lineCount": lines.len(), "totalQuantity": round4(total_qty) }))));
    }
    if is_num(first) && segs.len() == 1 {
        if method == "GET" {
            let mid: i64 = first.parse().unwrap_or(0);
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let mut out = row.as_object().cloned().unwrap_or_default();
            if let Value::Object(extra) = pro_mbom_lines(conn, &auth.tenant_id, mid, &lcols).await? { for (k, v) in extra { out.insert(k, v); } }
            return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
        }
        if method == "DELETE" {
            let mid: i64 = first.parse().unwrap_or(0);
            let _ = sqlx::query("UPDATE mes_mbom_line SET del_flag='1' WHERE tenant_id=$1 AND mbom_id=$2 AND COALESCE(del_flag,'0')='0'").bind(&auth.tenant_id).bind(mid).execute(&mut *conn).await.map_err(ApiError::from)?;
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        let bom_id = obj_i64(body, &["bomId","bom_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing bomId"))?;
        let lines = body.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
        for l in &lines {
            if obj_i64(l, &["childMaterialId","child_material_id"]).is_none() || jf(l.get("quantityPerParent").or_else(|| l.get("quantity_per_parent"))).unwrap_or(0.0) <= 0.0 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "invalid mbom line"));
            }
        }
        let mid = obj_i64(body, &["mbomId","mbom_id"]).unwrap_or(util::next_id(&mut *conn, table, pk).await?);
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("mbomId".into(), json!(mid)); b.insert("bomId".into(), json!(bom_id));
        if obj_str(body, &["mbomVersion","mbom_version"]).is_none() { b.insert("mbomVersion".into(), json!("1.0")); }
        if obj_str(body, &["mbomStatus","mbom_status"]).is_none() { b.insert("mbomStatus".into(), json!("DRAFT")); }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        pro_mbom_save_lines(conn, auth, mid, bom_id, &lcols, &lines).await?;
        let mut out = row.as_object().cloned().unwrap_or_default();
        if let Value::Object(extra) = pro_mbom_lines(conn, &auth.tenant_id, mid, &lcols).await? { for (k, v) in extra { out.insert(k, v); } }
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if method == "PUT" && segs.is_empty() {
        let id = obj_i64(body, &["mbomId","mbom_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mbomId"))?;
        let cur = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let bom_id = obj_i64(body, &["bomId","bom_id"]).or_else(|| cur.get("bom_id").and_then(util::value_as_i64)).unwrap_or(0);
        let row = update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?;
        if let Some(arr) = body.get("lines").and_then(Value::as_array) {
            pro_mbom_save_lines(conn, auth, id, bom_id, &lcols, arr).await?;
        }
        let mut out = row.as_object().cloned().unwrap_or_default();
        if let Value::Object(extra) = pro_mbom_lines(conn, &auth.tenant_id, id, &lcols).await? { for (k, v) in extra { out.insert(k, v); } }
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_andon_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_andon"; let pk = "andon_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["andon_no", "station_code", "call_reason", "wo_no", "caller_name"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "stats" {
        let by_status = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT COALESCE(andon_status,'UNKNOWN') AS andon_status, COUNT(*)::bigint AS count FROM pro_andon WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY COALESCE(andon_status,'UNKNOWN') ORDER BY andon_status) t", &[util::opt(&auth.tenant_id)]).await?;
        let by_type = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT COALESCE(call_type,'UNKNOWN') AS call_type, COUNT(*)::bigint AS count FROM pro_andon WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' GROUP BY COALESCE(call_type,'UNKNOWN') ORDER BY call_type) t", &[util::opt(&auth.tenant_id)]).await?;
        let total: i64 = by_status.iter().filter_map(|r| r.get("count").and_then(util::value_as_i64)).sum();
        let open = psql_count(conn, "SELECT COUNT(*) FROM pro_andon WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND COALESCE(andon_status,'') IN ('OPEN','RESPONDING')", &[util::opt(&auth.tenant_id)]).await;
        let resolved = psql_count(conn, "SELECT COUNT(*) FROM pro_andon WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND andon_status='RESOLVED'", &[util::opt(&auth.tenant_id)]).await;
        let avg = util::rows(conn, "SELECT to_json(COALESCE(ROUND(AVG(duration_minutes)::numeric,2),0))::text FROM pro_andon WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND duration_minutes IS NOT NULL", &[util::opt(&auth.tenant_id)]).await?.first().and_then(|v| jf(Some(v))).unwrap_or(0.0);
        return Ok(Json(ApiEnvelope::ok(json!({ "total": total, "open": open, "resolved": resolved, "avgDurationMinutes": avg, "byStatus": by_status, "byType": by_type }))));
    }
    if method == "POST" && first == "call" {
        let ctype = obj_str(body, &["callType","call_type"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing callType"))?;
        let aid = obj_i64(body, &["andonId","andon_id"]).unwrap_or(util::next_id(&mut *conn, table, pk).await?);
        let no = obj_str(body, &["andonNo","andon_no"]).unwrap_or_else(|| format!("AND-{:06}", aid));
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("andonId".into(), json!(aid)); b.insert("andonNo".into(), json!(no)); b.insert("callType".into(), json!(ctype));
        if obj_str(body, &["andonStatus","andon_status"]).is_none() { b.insert("andonStatus".into(), json!("OPEN")); }
        if obj_str(body, &["callTime","call_time"]).is_none() { b.insert("callTime".into(), json!("__NOW__")); }
        if obj_i64(body, &["callerId","caller_id"]).is_none() { b.insert("callerId".into(), json!(auth.user_id)); }
        if obj_str(body, &["callerName","caller_name"]).is_none() { b.insert("callerName".into(), json!(auth.user_name)); }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && first == "respond" && is_num(segs.get(1).copied().unwrap_or("")) && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let st = cur.get("andon_status").and_then(Value::as_str).unwrap_or("");
        if st != "OPEN" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("andon status {} cannot respond", st))); }
        let row = update_row(conn, auth, table, pk, &cols, id, &json!({ "andonStatus": "RESPONDING", "responderId": obj_i64(body, &["responderId","responder_id"]).unwrap_or(auth.user_id), "responderName": obj_str(body, &["responderName","responder_name"]).or_else(|| Some(auth.user_name.clone())), "respondTime": "__NOW__" })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && first == "resolve" && is_num(segs.get(1).copied().unwrap_or("")) && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let st = cur.get("andon_status").and_then(Value::as_str).unwrap_or("");
        if st != "OPEN" && st != "RESPONDING" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("andon status {} cannot resolve", st))); }
        let dur = util::rows(conn, "SELECT to_json(COALESCE(CAST(EXTRACT(EPOCH FROM (now() - COALESCE(call_time, now()))) / 60 AS integer), 0))::text FROM pro_andon WHERE andon_id=CAST($1 AS bigint)", &[util::opt(id)]).await?.first().and_then(util::value_as_i64).unwrap_or(0);
        let row = update_row(conn, auth, table, pk, &cols, id, &json!({ "andonStatus": "RESOLVED", "resolveTime": "__NOW__", "durationMinutes": dur, "remark": obj_str(body, &["remark","resolveRemark","resolve_remark"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && first == "cancel" && is_num(segs.get(1).copied().unwrap_or("")) && segs.len() == 2 {
        let id = segs[1];
        let cur = fetch_pk(conn, table, pk, &cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let st = cur.get("andon_status").and_then(Value::as_str).unwrap_or("");
        if st == "RESOLVED" || st == "CANCELLED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "andon already closed")); }
        let row = update_row(conn, auth, table, pk, &cols, id, &json!({ "andonStatus": "CANCELLED", "resolveTime": "__NOW__", "remark": obj_str(body, &["reason","remark"]).or_else(|| cur.get("remark").and_then(Value::as_str).map(String::from)) })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "GET" && is_num(first) && segs.len() == 1 {
        let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_trace_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let _ = body;
    if method == "GET" && segs.first().copied() == Some("backward") {
        return Ok(Json(ApiEnvelope::ok(pro_trace_backward(conn, auth, query).await?)));
    }
    if method == "GET" && segs.first().copied() == Some("forward") {
        return Ok(Json(ApiEnvelope::ok(pro_trace_forward(conn, auth, query).await?)));
    }
    if method == "GET" && segs.first().copied() == Some("consumptions") {
        let mut wh = vec!["tenant_id = $1".to_string(), "COALESCE(del_flag,'0')='0'".to_string()];
        let mut binds: Vec<Option<String>> = vec![util::opt(&auth.tenant_id)];
        for (qk, col, cast) in [("woId","wo_id","bigint"),("lotId","lot_id","bigint"),("materialId","material_id","bigint"),("stepRecordId","step_record_id","bigint")] {
            let v = qp(query, qk);
            if !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()) {
                binds.push(util::opt(&v)); wh.push(format!("{} = CAST(${} AS {})", col, binds.len(), cast));
            }
        }
        let kw = qp(query, "lotCode");
        if !kw.is_empty() { binds.push(util::opt(&kw)); wh.push(format!("lot_code = ${}", binds.len())); }
        let sql = format!("SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE {} ORDER BY consumed_time DESC, consumption_id DESC LIMIT 500) t", wh.join(" AND "));
        let items = util::rows(conn, &sql, &binds).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_dispatch_fetch(conn: &mut sqlx::PgConnection, auth: &AuthContext, cols: &[Col], id: &str) -> Result<Value, ApiError> {
    fetch_pk(conn, "pro_dispatch", "dispatch_id", cols, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_dispatch_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_dispatch"; let pk = "dispatch_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let third = segs.get(2).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    let dcols = load_cols(conn, "tg_dispatch_tooling").await?;
    let tcols = load_cols(conn, "tg_tooling").await?;
    let rcols = load_cols(conn, "pro_dispatch_report").await?;

    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["dispatch_no", "wo_no", "process_name", "operator_name", "card_no"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "GET" && first == "tooling" && second == "options" {
        let kw = qp(query, "keyword");
        let items = if kw.is_empty() {
            util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_tooling WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND COALESCE(status,'') NOT IN ('SCRAPPED','DISPOSED') ORDER BY tooling_id) t", &[util::opt(&auth.tenant_id)]).await?
        } else {
            util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_tooling WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND COALESCE(status,'') NOT IN ('SCRAPPED','DISPOSED') AND (tooling_code ILIKE $2 OR tooling_name ILIKE $2) ORDER BY tooling_id) t", &[util::opt(&auth.tenant_id), util::opt(&format!("%{}%", kw))]).await?
        };
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "GET" && first == "by-step" && is_num(second) && segs.len() == 2 {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch WHERE tenant_id=$1 AND step_record_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY dispatch_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "stepRecordId": second.parse::<i64>().unwrap_or(0), "items": items, "total": n }))));
    }
    if method == "GET" && first == "by-operator" && is_num(second) && segs.len() == 2 {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch WHERE tenant_id=$1 AND operator_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY dispatch_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "operatorId": second.parse::<i64>().unwrap_or(0), "items": items, "total": n }))));
    }
    if method == "PUT" && (first == "start" || first == "complete" || first == "cancel") && is_num(second) && segs.len() == 2 {
        let cur = pro_dispatch_fetch(conn, auth, &cols, second).await?;
        let st = cur.get("dispatch_status").and_then(Value::as_str).unwrap_or("").to_string();
        if first == "start" {
            if st != "PENDING" && st != "CREATED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("dispatch status {} cannot start", st))); }
            let row = update_row(conn, auth, table, pk, &cols, second, &json!({ "dispatchStatus": "IN_PROGRESS", "actualStartTime": "__NOW__" })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if first == "complete" {
            if st != "IN_PROGRESS" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("dispatch status {} cannot complete", st))); }
            let good = jf(body.get("goodQty").or_else(|| body.get("good_qty")));
            let defect = jf(body.get("defectQty").or_else(|| body.get("defect_qty"))).unwrap_or(0.0);
            let scrap = jf(body.get("scrapQty").or_else(|| body.get("scrap_qty"))).unwrap_or(0.0);
            let base_good = jf(cur.get("good_qty")).unwrap_or(0.0);
            let base_def = jf(cur.get("defect_qty")).unwrap_or(0.0);
            let base_scrap = jf(cur.get("scrap_qty")).unwrap_or(0.0);
            let g = good.unwrap_or(base_good + 0.0);
            let d = if body.get("defectQty").is_some() || body.get("defect_qty").is_some() { base_def + defect } else { base_def };
            let s = if body.get("scrapQty").is_some() || body.get("scrap_qty").is_some() { base_scrap + scrap } else { base_scrap };
            let completed = jf(body.get("completedQty").or_else(|| body.get("completed_qty"))).unwrap_or(g + d);
            let row = update_row(conn, auth, table, pk, &cols, second, &json!({
                "dispatchStatus": "COMPLETED", "actualEndTime": "__NOW__", "goodQty": g, "defectQty": d, "scrapQty": s, "completedQty": completed, "completionPending": 0
            })).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if st == "COMPLETED" || st == "CANCELLED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("dispatch status {} cannot cancel", st))); }
        let row = update_row(conn, auth, table, pk, &cols, second, &json!({ "dispatchStatus": "CANCELLED", "completionReason": obj_str(body, &["reason","remark"]) })).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "GET" && is_num(first) && segs.len() == 1 {
        let row = pro_dispatch_fetch(conn, auth, &cols, first).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "POST" && segs.is_empty() {
        let wo_id = obj_i64(body, &["mesWoId","mes_wo_id","woId","wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mesWoId"))?;
        let process_id = obj_i64(body, &["processId","process_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing processId"))?;
        let did = obj_i64(body, &["dispatchId","dispatch_id"]).unwrap_or(util::next_id(&mut *conn, table, pk).await?);
        let no = obj_str(body, &["dispatchNo","dispatch_no"]).unwrap_or_else(|| format!("DSP-{:06}", did));
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("dispatchId".into(), json!(did)); b.insert("dispatchNo".into(), json!(no)); b.insert("mesWoId".into(), json!(wo_id)); b.insert("processId".into(), json!(process_id));
        if obj_str(body, &["dispatchStatus","dispatch_status"]).is_none() { b.insert("dispatchStatus".into(), json!("PENDING")); }
        if obj_i64(body, &["reportVersion","report_version"]).is_none() { b.insert("reportVersion".into(), json!(0)); }
        if obj_i64(body, &["completionPending","completion_pending"]).is_none() { b.insert("completionPending".into(), json!(0)); }
        if obj_str(body, &["operatorName","operator_name"]).is_none() { b.insert("operatorName".into(), json!(auth.user_name)); }
        if let Some(step_id) = obj_i64(body, &["stepRecordId","step_record_id"]) {
            if let Some(step) = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card_step WHERE tenant_id=$1 AND step_record_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&step_id.to_string())]).await?.into_iter().next() {
                for (bk, sk) in [("cardId","card_id"),("cardNo","card_no"),("woNo","wo_no"),("stepRecordId","step_record_id"),("sequenceNum","sequence_num"),("processCode","process_code"),("processName","process_name"),("workcenterId","workcenter_id"),("workcenterCode","workcenter_code")] {
                    if b.get(bk).map(|v| v.is_null()).unwrap_or(true) { if let Some(v) = step.get(sk) { b.insert(bk.into(), v.clone()); } }
                }
            }
        }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "GET" && is_num(first) && second == "preconditions" && segs.len() == 2 {
        let d = pro_dispatch_fetch(conn, auth, &cols, first).await?;
        let st = d.get("dispatch_status").and_then(Value::as_str).unwrap_or("");
        let did: i64 = first.parse().unwrap_or(0);
        let active = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_dispatch_tooling WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND ended_at IS NULL ORDER BY binding_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?;
        let mut checks = vec![
            json!({ "code": "DISPATCH_STATUS", "passed": st == "PENDING" || st == "CREATED", "message": format!("status={}", st) }),
        ];
        let ok = checks.iter().all(|c| c.get("passed").and_then(Value::as_bool).unwrap_or(false));
        checks.push(json!({ "code": "TOOLING_MOUNTED", "passed": true, "message": format!("activeToolingBindings={}", active.len()) }));
        return Ok(Json(ApiEnvelope::ok(json!({ "dispatchId": did, "status": st, "canStart": ok, "canComplete": st == "IN_PROGRESS", "checks": checks, "activeTooling": active }))));
    }
    if is_num(first) && second == "tooling" {
        let did: i64 = first.parse().unwrap_or(0);
        if segs.len() == 2 && method == "GET" {
            let d = pro_dispatch_fetch(conn, auth, &cols, first).await?;
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT b.*, tl.tooling_code, tl.tooling_name, tl.tooling_type, tl.status AS tooling_status FROM tg_dispatch_tooling b JOIN tg_tooling tl ON tl.tooling_id=b.tooling_id AND tl.tenant_id=b.tenant_id WHERE b.tenant_id=$1 AND b.dispatch_id=CAST($2 AS bigint) AND b.ended_at IS NULL ORDER BY b.binding_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "dispatch": d, "items": items, "total": n }))));
        }
        if segs.len() == 2 && method == "PUT" {
            let _ = pro_dispatch_fetch(conn, auth, &cols, first).await?;
            let tid = obj_i64(body, &["toolingId","tooling_id"]);
            sqlx::query("UPDATE tg_dispatch_tooling SET ended_at=now(), open_tooling_id=NULL, active_dispatch_tooling_id=NULL WHERE tenant_id=$1 AND dispatch_id=$2 AND ended_at IS NULL").bind(&auth.tenant_id).bind(did).execute(&mut *conn).await.map_err(ApiError::from)?;
            let Some(tid) = tid else { return Ok(Json(ApiEnvelope::ok(json!({ "dispatchId": did, "binding": Value::Null })))); };
            let tooling = tg_fetch_tooling(conn, auth, &tcols, &tid.to_string()).await?;
            let bid = util::next_id(&mut *conn, "tg_dispatch_tooling", "binding_id").await?;
            let wo_mid = obj_i64(body, &["materialId","material_id"]).or_else(|| { let _ = &tooling; None }).unwrap_or(0);
            let binding = insert_row(conn, auth, "tg_dispatch_tooling", "binding_id", &dcols, &json!({
                "bindingId": bid, "dispatchId": did, "toolingId": tid, "equipmentId": obj_i64(body, &["equipmentId","equipment_id"]).unwrap_or(0),
                "materialId": wo_mid, "processId": obj_i64(body, &["processId","process_id"]).unwrap_or(0), "usageId": obj_i64(body, &["usageId","usage_id"]),
                "mountedAt": "__NOW__", "openToolingId": tid, "activeDispatchToolingId": bid
            })).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "dispatchId": did, "binding": binding, "tooling": tooling }))));
        }
        if segs.len() == 3 && second == "tooling" && third == "mount" && method == "PUT" {
            let _ = pro_dispatch_fetch(conn, auth, &cols, first).await?;
            let tid = obj_i64(body, &["toolingId","tooling_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing toolingId"))?;
            let tooling = tg_fetch_tooling(conn, auth, &tcols, &tid.to_string()).await?;
            let st = tooling.get("status").and_then(Value::as_str).unwrap_or("");
            if st != "IN_STOCK" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("tooling status {} cannot mount", st))); }
            let bid = util::next_id(&mut *conn, "tg_dispatch_tooling", "binding_id").await?;
            let binding = insert_row(conn, auth, "tg_dispatch_tooling", "binding_id", &dcols, &json!({
                "bindingId": bid, "dispatchId": did, "toolingId": tid, "equipmentId": obj_i64(body, &["equipmentId","equipment_id"]).unwrap_or(0),
                "materialId": obj_i64(body, &["materialId","material_id"]).unwrap_or(0), "processId": obj_i64(body, &["processId","process_id"]).unwrap_or(0),
                "usageId": obj_i64(body, &["usageId","usage_id"]), "mountedAt": "__NOW__", "openToolingId": tid, "activeDispatchToolingId": bid
            })).await?;
            let upd = update_row(conn, auth, "tg_tooling", "tooling_id", &tcols, &tid.to_string(), &json!({ "status": "IN_USE" })).await?;
            let ev = tg_log_event(conn, auth, tid, "MOUNT", Some(st), Some("IN_USE"), obj_str(body, &["remark","reason"]), None, None, None, None, None).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "dispatchId": did, "binding": binding, "tooling": upd, "event": ev }))));
        }
        if segs.len() == 3 && second == "tooling" && third == "unmount" && method == "PUT" {
            let _ = pro_dispatch_fetch(conn, auth, &cols, first).await?;
            let active: Option<Value> = match obj_i64(body, &["toolingId","tooling_id"]) {
                Some(tid) => util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_dispatch_tooling WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND tooling_id=CAST($3 AS bigint) AND ended_at IS NULL ORDER BY binding_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first), util::opt(&tid.to_string())]).await?.into_iter().next(),
                None => util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_dispatch_tooling WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND ended_at IS NULL ORDER BY binding_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?.into_iter().next(),
            };
            let Some(b) = active else { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "no active tooling binding")); };
            let bid = b.get("binding_id").and_then(util::value_as_i64).unwrap_or(0);
            let tid = b.get("tooling_id").and_then(util::value_as_i64).unwrap_or(0);
            let binding = update_row(conn, auth, "tg_dispatch_tooling", "binding_id", &dcols, &bid.to_string(), &json!({ "endedAt": "__NOW__", "openToolingId": Value::Null, "activeDispatchToolingId": Value::Null })).await?;
            let tooling = tg_fetch_tooling(conn, auth, &tcols, &tid.to_string()).await?;
            let st = tooling.get("status").and_then(Value::as_str).unwrap_or("");
            let upd = if st == "IN_USE" { update_row(conn, auth, "tg_tooling", "tooling_id", &tcols, &tid.to_string(), &json!({ "status": "IN_STOCK" })).await? } else { tooling.clone() };
            let ev = tg_log_event(conn, auth, tid, "UNMOUNT", Some(st), Some("IN_STOCK"), obj_str(body, &["remark","reason"]), None, None, None, None, None).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "dispatchId": did, "binding": binding, "tooling": upd, "event": ev }))));
        }
        if segs.len() == 3 && second == "tooling" && third == "cycles" && method == "POST" {
            let _ = pro_dispatch_fetch(conn, auth, &cols, first).await?;
            let tid_req = obj_i64(body, &["toolingId","tooling_id"]);
            let active: Option<Value> = match tid_req {
                Some(tid) => util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_dispatch_tooling WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND tooling_id=CAST($3 AS bigint) AND ended_at IS NULL ORDER BY binding_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first), util::opt(&tid.to_string())]).await?.into_iter().next(),
                None => util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM tg_dispatch_tooling WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND ended_at IS NULL ORDER BY binding_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?.into_iter().next(),
            };
            let Some(b) = active else { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "no active tooling binding")); };
            let tid = b.get("tooling_id").and_then(util::value_as_i64).unwrap_or(0);
            let delta = obj_i64(body, &["cycles","cycleCount","cycleDelta","cycle_delta"]).unwrap_or(1);
            if delta <= 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "cycles must be > 0")); }
            let tooling = tg_fetch_tooling(conn, auth, &tcols, &tid.to_string()).await?;
            let before = tooling.get("cycle_total").and_then(util::value_as_i64).unwrap_or(0);
            let after = before + delta;
            let upd = update_row(conn, auth, "tg_tooling", "tooling_id", &tcols, &tid.to_string(), &json!({ "cycleTotal": after })).await?;
            let ev = tg_log_event(conn, auth, tid, "CYCLE", tooling.get("status").and_then(Value::as_str), tooling.get("status").and_then(Value::as_str), obj_str(body, &["remark"]), None, None, None, None, Some(delta)).await?;
            let ecols = load_cols(conn, "tg_tooling_event").await?;
            let eid_s = ev.get("event_id").and_then(util::value_as_i64).unwrap_or(0).to_string();
            let _ = update_row(conn, auth, "tg_tooling_event", "event_id", &ecols, &eid_s, &json!({ "cycleBefore": before, "cycleAfter": after })).await;
            let ev2 = fetch_pk(conn, "tg_tooling_event", "event_id", &ecols, &eid_s, &auth.tenant_id).await?.unwrap_or(ev);
            return Ok(Json(ApiEnvelope::ok(json!({ "dispatchId": did, "tooling": upd, "event": ev2, "cycleDelta": delta }))));
        }
    }
    if is_num(first) && second == "reports" {
        let did: i64 = first.parse().unwrap_or(0);
        let dispatch = pro_dispatch_fetch(conn, auth, &cols, first).await?;
        if segs.len() == 2 && method == "GET" {
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch_report WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) ORDER BY report_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?;
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "dispatchId": did, "items": items, "total": n }))));
        }
        if segs.len() == 2 && method == "POST" {
            let cur_ver = dispatch.get("report_version").and_then(util::value_as_i64).unwrap_or(0);
            if let Some(ev) = obj_i64(body, &["expectedVersion","expected_version"]) { if ev != cur_ver { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "report version conflict")); } }
            let good = jf(body.get("goodQty").or_else(|| body.get("good_qty"))).unwrap_or(0.0);
            let defect = jf(body.get("defectQty").or_else(|| body.get("defect_qty"))).unwrap_or(0.0);
            let scrap = jf(body.get("scrapQty").or_else(|| body.get("scrap_qty"))).unwrap_or(0.0);
            if good < 0.0 || defect < 0.0 || scrap < 0.0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "negative quantity")); }
            if good + defect + scrap <= 0.0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "report quantity must be positive")); }
            let eq_id = obj_str(body, &["equipmentId","equipment_id"]);
            let shift_id = obj_str(body, &["shiftId","shift_id"]);
            if eq_id.is_some() != shift_id.is_some() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "equipmentId and shiftId must be provided together")); }
            let rid = util::next_id(&mut *conn, "pro_dispatch_report", "report_id").await?;
            let new_ver = cur_ver + 1;
            let cmd = obj_str(body, &["commandId","command_id"]).unwrap_or_else(|| format!("CMD-{}-{}", did, rid));
            let payload = body.get("payloadHash").or_else(|| body.get("payload_hash")).and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("{}|{:.4}|{:.4}|{:.4}", did, good, defect, scrap));
            let phash = md5_of(conn, &payload).await;
            let result_json = body.get("resultJson").or_else(|| body.get("result_json")).and_then(Value::as_str).map(String::from).unwrap_or_else(|| "{}".into());
            let report = insert_row(conn, auth, "pro_dispatch_report", "report_id", &rcols, &json!({
                "reportId": rid, "dispatchId": did, "mesWoId": dispatch.get("mes_wo_id"), "cardId": dispatch.get("card_id").and_then(util::value_as_i64).unwrap_or(0),
                "stepRecordId": dispatch.get("step_record_id").and_then(util::value_as_i64).unwrap_or(0), "commandId": cmd, "eventType": "REPORT",
                "protocolVersion": "2", "expectedVersion": cur_ver, "reportVersion": new_ver,
                "operatorId": obj_i64(body, &["operatorId","operator_id"]).unwrap_or(auth.user_id), "equipmentId": eq_id, "shiftId": shift_id,
                "batchCode": obj_str(body, &["batchCode","batch_code"]), "containerCode": obj_str(body, &["containerCode","container_code"]),
                "goodQty": good, "defectQty": defect, "scrapQty": scrap, "occurredAt": obj_str(body, &["occurredAt","occurred_at"]).unwrap_or_else(|| "__NOW__".into()),
                "reportedAt": "__NOW__", "payloadHash": phash, "resultJson": result_json, "remark": obj_str(body, &["remark"])
            })).await?;
            let bg = jf(dispatch.get("good_qty")).unwrap_or(0.0);
            let bd = jf(dispatch.get("defect_qty")).unwrap_or(0.0);
            let bs = jf(dispatch.get("scrap_qty")).unwrap_or(0.0);
            let bc = jf(dispatch.get("completed_qty")).unwrap_or(0.0);
            let upd = update_row(conn, auth, table, pk, &cols, first, &json!({
                "reportVersion": new_ver, "completedQty": round4(bc + good + defect), "goodQty": round4(bg + good), "defectQty": round4(bd + defect), "scrapQty": round4(bs + scrap)
            })).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "report": report, "dispatch": upd }))));
        }
        if segs.len() == 4 && second == "reports" && third.chars().all(|c| c.is_ascii_digit()) && segs[3] == "reverse" && method == "POST" {
            let rid: i64 = third.parse().unwrap_or(0);
            let report = fetch_pk(conn, "pro_dispatch_report", "report_id", &rcols, &rid.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if report.get("dispatch_id").and_then(util::value_as_i64) != Some(did) { return Err(util::not_found(Locale::Zh, "bill.not_found")); }
            let already = psql_count(conn, "SELECT COUNT(*) FROM pro_dispatch_report WHERE tenant_id=$1 AND source_report_id=CAST($2 AS bigint) AND event_type='REVERSE'", &[util::opt(&auth.tenant_id), util::opt(&rid.to_string())]).await;
            if already > 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "report already reversed")); }
            let good = -jf(report.get("good_qty")).unwrap_or(0.0);
            let defect = -jf(report.get("defect_qty")).unwrap_or(0.0);
            let scrap = -jf(report.get("scrap_qty")).unwrap_or(0.0);
            let cur_ver = dispatch.get("report_version").and_then(util::value_as_i64).unwrap_or(0);
            let new_ver = cur_ver + 1;
            let nrid = util::next_id(&mut *conn, "pro_dispatch_report", "report_id").await?;
            let cmd = format!("REV-{}-{}", did, nrid);
            let phash = md5_of(conn, &format!("REVERSE|{}|{}", rid, rid)).await;
            let rev = insert_row(conn, auth, "pro_dispatch_report", "report_id", &rcols, &json!({
                "reportId": nrid, "dispatchId": did, "mesWoId": dispatch.get("mes_wo_id"), "cardId": dispatch.get("card_id").and_then(util::value_as_i64).unwrap_or(0),
                "stepRecordId": dispatch.get("step_record_id").and_then(util::value_as_i64).unwrap_or(0), "commandId": cmd, "eventType": "REVERSE",
                "sourceReportId": rid, "protocolVersion": "2", "expectedVersion": cur_ver, "reportVersion": new_ver, "operatorId": auth.user_id,
                "goodQty": good, "defectQty": defect, "scrapQty": scrap, "occurredAt": "__NOW__", "reportedAt": "__NOW__", "payloadHash": phash,
                "resultJson": format!(r#"{{"reversedReportId":{}}}"#, rid), "remark": obj_str(body, &["reason","remark"])
            })).await?;
            let bg = jf(dispatch.get("good_qty")).unwrap_or(0.0);
            let bd = jf(dispatch.get("defect_qty")).unwrap_or(0.0);
            let bs = jf(dispatch.get("scrap_qty")).unwrap_or(0.0);
            let bc = jf(dispatch.get("completed_qty")).unwrap_or(0.0);
            let upd = update_row(conn, auth, table, pk, &cols, first, &json!({
                "reportVersion": new_ver, "completedQty": round4(bc + good + defect), "goodQty": round4(bg + good), "defectQty": round4(bd + defect), "scrapQty": round4(bs + scrap)
            })).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "report": rev, "dispatch": upd }))));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_skills_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "sch_worker_skill"; let pk = "skill_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    if method == "GET" && first == "processes" {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT process_id, process_code, process_name, process_category, is_key_process, quality_required FROM bd_process WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' ORDER BY process_id) t", &[util::opt(&auth.tenant_id)]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if segs.is_empty() && method == "GET" {
        let data = list_rows(conn, table, pk, &cols, query, &["worker_name", "process_code", "process_name", "skill_level"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if segs.is_empty() && method == "POST" {
        let wid = obj_i64(body, &["workerId","worker_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing workerId"))?;
        let pid = obj_i64(body, &["processId","process_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing processId"))?;
        let dup = psql_count(conn, "SELECT COUNT(*) FROM sch_worker_skill WHERE tenant_id=$1 AND worker_id=CAST($2 AS bigint) AND process_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0'", &[util::opt(&auth.tenant_id), util::opt(&wid.to_string()), util::opt(&pid.to_string())]).await;
        if dup > 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "worker skill already exists")); }
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_str(body, &["skillLevel","skill_level"]).is_none() { b.insert("skillLevel".into(), json!("JUNIOR")); }
        if obj_i64(body, &["skillScore","skill_score"]).is_none() { b.insert("skillScore".into(), json!(0)); }
        if obj_i64(body, &["certified"]).is_none() { b.insert("certified".into(), json!(0)); }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_limits_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_parameter_limit"; let pk = "limit_id";
    let cols = load_cols(conn, table).await?;
    if method == "GET" && segs.is_empty() {
        let data = list_rows(conn, table, pk, &cols, query, &[], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && segs.is_empty() {
        let pid = obj_i64(body, &["processId","process_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing processId"))?;
        let point = obj_i64(body, &["pointId","point_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing pointId"))?;
        let lo = jf(body.get("lowerLimit").or_else(|| body.get("lower_limit")));
        let hi = jf(body.get("upperLimit").or_else(|| body.get("upper_limit")));
        if let (Some(l), Some(h)) = (lo, hi) { if l > h { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "lowerLimit > upperLimit")); } }
        let existing = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_parameter_limit WHERE tenant_id=$1 AND process_id=CAST($2 AS bigint) AND point_id=CAST($3 AS bigint) ORDER BY limit_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&pid.to_string()), util::opt(&point.to_string())]).await?.into_iter().next();
        if let Some(cur) = existing {
            let lid = cur.get("limit_id").and_then(util::value_as_i64).unwrap_or(0);
            let mut patch = json!({ "processId": pid, "pointId": point });
            if let Some(v) = body.get("lowerLimit").or_else(|| body.get("lower_limit")) { patch["lowerLimit"] = v.clone(); }
            if let Some(v) = body.get("upperLimit").or_else(|| body.get("upper_limit")) { patch["upperLimit"] = v.clone(); }
            if let Some(v) = body.get("maxAgeSeconds").or_else(|| body.get("max_age_seconds")) { patch["maxAgeSeconds"] = v.clone(); }
            if let Some(v) = body.get("enabled") { patch["enabled"] = v.clone(); }
            let row = update_row(conn, auth, table, pk, &cols, &lid.to_string(), &patch).await?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_i64(body, &["maxAgeSeconds","max_age_seconds"]).is_none() { b.insert("maxAgeSeconds".into(), json!(3600)); }
        if obj_i64(body, &["enabled"]).is_none() { b.insert("enabled".into(), json!(1)); }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_check_rule_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_step_check_rule"; let pk = "rule_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["check_type", "check_stage", "error_msg"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "export" {
        let mut filters: Vec<(&str, String)> = vec![("__tenant__", auth.tenant_id.clone())];
        for (qk, col) in [("processId","process_id"),("checkType","check_type"),("checkStage","check_stage"),("enabled","enabled")] {
            let v = qp(query, qk);
            if v.is_empty() { if let Some(s) = obj_str(body, &[qk]) { filters.push((col, s)); } }
            else { filters.push((col, v)); }
        }
        let data = list_rows(conn, table, pk, &cols, "page=1&pageSize=1000", &[], &filters).await?;
        let mut out = data.as_object().cloned().unwrap_or_default();
        out.insert("exported".into(), json!(true));
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if is_num(first) && segs.len() == 1 {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        for (k, ks) in [("processId", vec!["processId","process_id"]), ("checkType", vec!["checkType","check_type"]), ("checkStage", vec!["checkStage","check_stage"])] {
            if obj_i64(body, &ks).is_none() && obj_str(body, &ks).filter(|s| !s.is_empty()).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("missing {}", k))); }
        }
        let mut b = body.as_object().cloned().unwrap_or_default();
        if obj_str(body, &["enabled"]).is_none() { b.insert("enabled".into(), json!("1")); }
        if obj_i64(body, &["sortOrder","sort_order"]).is_none() { b.insert("sortOrder".into(), json!(0)); }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && segs.is_empty() {
        let id = obj_i64(body, &["ruleId","rule_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing ruleId"))?;
        let _ = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_guide_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_step_guide"; let pk = "guide_id";
    let cols = load_cols(conn, table).await?;
    let first = segs.first().copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["guide_title", "guide_content", "guide_type"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "export" {
        let mut filters: Vec<(&str, String)> = vec![("__tenant__", auth.tenant_id.clone())];
        for (qk, col) in [("processId","process_id"),("guideType","guide_type"),("enabled","enabled")] {
            let v = qp(query, qk);
            if v.is_empty() { if let Some(s) = obj_str(body, &[qk]) { filters.push((col, s)); } }
            else { filters.push((col, v)); }
        }
        let data = list_rows(conn, table, pk, &cols, "page=1&pageSize=1000", &[], &filters).await?;
        let mut out = data.as_object().cloned().unwrap_or_default();
        out.insert("exported".into(), json!(true));
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if is_num(first) && segs.len() == 1 {
        if method == "GET" {
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(row)));
        }
        if method == "DELETE" {
            return Ok(Json(ApiEnvelope::ok(delete_row(conn, auth, table, pk, &cols, first).await?)));
        }
    }
    if method == "POST" && segs.is_empty() {
        let pid = obj_i64(body, &["processId","process_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing processId"))?;
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("processId".into(), json!(pid));
        if obj_str(body, &["guideType","guide_type"]).is_none() { b.insert("guideType".into(), json!("TEXT")); }
        if obj_str(body, &["guideTitle","guide_title"]).is_none() { b.insert("guideTitle".into(), json!("作业指引")); }
        if obj_str(body, &["enabled"]).is_none() { b.insert("enabled".into(), json!("1")); }
        if obj_i64(body, &["sortOrder","sort_order"]).is_none() { b.insert("sortOrder".into(), json!(0)); }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "PUT" && segs.is_empty() {
        let id = obj_i64(body, &["guideId","guide_id","id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing guideId"))?;
        let _ = fetch_pk(conn, table, pk, &cols, &id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(update_row(conn, auth, table, pk, &cols, &id.to_string(), body).await?)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

// ================= Day 156: PRO flow-card & SN =================

async fn pro_flow_steps(conn: &mut sqlx::PgConnection, tenant: &str, card_id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card_step WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sequence_num, step_record_id) t", &[util::opt(tenant), util::opt(&card_id.to_string())]).await.map_err(ApiError::from)
}

async fn pro_flow_card_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, cols: &[Col], card_id: i64) -> Result<Value, ApiError> {
    fetch_pk(conn, "pro_flow_card", "card_id", cols, &card_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_flow_step_get(conn: &mut sqlx::PgConnection, tenant: &str, card_id: i64, step_id: i64) -> Result<Value, ApiError> {
    util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card_step WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) AND step_record_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(tenant), util::opt(&card_id.to_string()), util::opt(&step_id.to_string())]).await?.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_flow_card_detail(conn: &mut sqlx::PgConnection, auth: &AuthContext, cols: &[Col], card_id: i64) -> Result<Value, ApiError> {
    let mut card = pro_flow_card_get(conn, auth, cols, card_id).await?;
    let steps = pro_flow_steps(conn, &auth.tenant_id, card_id).await?;
    let n = steps.len();
    if let Some(o) = card.as_object_mut() { o.insert("steps".into(), json!(steps)); o.insert("stepCount".into(), json!(n)); }
    Ok(card)
}

async fn pro_flow_recount(conn: &mut sqlx::PgConnection, tenant: &str, card_id: i64) -> Result<(f64, f64), ApiError> {
    let row = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT COALESCE(SUM(good_qty),0)::text AS g, COALESCE(SUM(scrap_qty),0)::text AS s FROM pro_flow_card_step WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0') t", &[util::opt(tenant), util::opt(&card_id.to_string())]).await?.into_iter().next().unwrap_or_else(|| json!({}));
    let g = jf(row.get("g")).unwrap_or(0.0);
    let s = jf(row.get("s")).unwrap_or(0.0);
    Ok((round4(g), round4(s)))
}

async fn pro_flow_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_flow_card"; let pk = "card_id";
    let cols = load_cols(conn, table).await?;
    let scols = load_cols(conn, "pro_flow_card_step").await?;
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let third = segs.get(2).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["card_no", "wo_no", "material_name", "barcode"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "export" {
        let mut q = String::from("page=1&pageSize=1000");
        if let Some(v) = obj_i64(body, &["mesWoId","mes_wo_id"]) { q.push_str(&format!("&mesWoId={}", v)); }
        if let Some(v) = obj_str(body, &["cardStatus","card_status"]) { if !v.is_empty() { q.push_str(&format!("&cardStatus={}", v)); } }
        if let Some(v) = obj_str(body, &["keyword"]) { if !v.is_empty() { q.push_str(&format!("&keyword={}", v.replace('&', "%26").replace(' ', "+"))); } }
        let data = list_rows(conn, table, pk, &cols, &q, &["card_no", "wo_no", "material_name", "barcode"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        let mut out = data.as_object().cloned().unwrap_or_default();
        out.insert("exported".into(), json!(true));
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if method == "GET" && first == "by-wo" && is_num(second) {
        let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY card_id DESC LIMIT 500) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?;
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": n }))));
    }
    if method == "GET" && first == "by-barcode" && !second.is_empty() {
        let row = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card WHERE tenant_id=$1 AND (barcode=$2 OR card_no=$2) AND COALESCE(del_flag,'0')='0' ORDER BY card_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let cid = row.get("card_id").and_then(util::value_as_i64).unwrap_or(0);
        let steps = pro_flow_steps(conn, &auth.tenant_id, cid).await?;
        let mut out = row.as_object().cloned().unwrap_or_default();
        out.insert("steps".into(), json!(steps));
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if is_num(first) {
        let card_id: i64 = first.parse().unwrap_or(0);
        if segs.len() == 1 && method == "GET" {
            return Ok(Json(ApiEnvelope::ok(pro_flow_card_detail(conn, auth, &cols, card_id).await?)));
        }
        if segs.len() == 2 && second == "label" && method == "GET" {
            let mut card = pro_flow_card_detail(conn, auth, &cols, card_id).await?;
            let code = card.get("barcode").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from)
                .or_else(|| card.get("card_no").and_then(Value::as_str).map(String::from)).unwrap_or_else(|| format!("FC-{}", card_id));
            let qr = format!("CARD:{}|WO:{}|QTY:{}", card.get("card_no").and_then(Value::as_str).unwrap_or(""), card.get("mes_wo_id").and_then(util::value_as_i64).unwrap_or(0), jf(card.get("planned_qty")).unwrap_or(0.0));
            if let Some(o) = card.as_object_mut() { o.insert("barcode".into(), json!(code)); o.insert("qrText".into(), json!(qr)); o.insert("labelTitle".into(), json!("流转卡")); }
            return Ok(Json(ApiEnvelope::ok(card)));
        }
        if segs.len() == 4 && second == "steps" && is_num(third) && segs[3] == "operators" && method == "GET" {
            let _card = pro_flow_card_get(conn, auth, &cols, card_id).await?;
            let step_id: i64 = third.parse().unwrap_or(0);
            let step = pro_flow_step_get(conn, &auth.tenant_id, card_id, step_id).await?;
            let pid = step.get("process_id").and_then(util::value_as_i64);
            let items = if let Some(pid) = pid {
                util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT w.worker_id, w.worker_code, w.user_name, w.skill_level, w.work_status, s.skill_level AS process_skill_level, s.skill_score, s.certified FROM sch_worker_skill s JOIN sch_worker w ON w.worker_id=s.worker_id AND w.tenant_id=s.tenant_id WHERE s.tenant_id=$1 AND s.process_id=CAST($2 AS bigint) AND COALESCE(s.del_flag,'0')='0' AND COALESCE(w.del_flag,'0')='0' ORDER BY w.worker_id) t", &[util::opt(&auth.tenant_id), util::opt(&pid.to_string())]).await?
            } else {
                util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT worker_id, worker_code, user_name, skill_level, work_status FROM sch_worker WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' ORDER BY worker_id LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await?
            };
            let n = items.len();
            return Ok(Json(ApiEnvelope::ok(json!({ "cardId": card_id, "stepId": step_id, "processId": pid, "items": items, "total": n }))));
        }
        if segs.len() == 2 && second == "stage-release" {
            let _card = pro_flow_card_get(conn, auth, &cols, card_id).await?;
            if method == "GET" {
                let row = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT tenant_id, card_id, mes_wo_id, trim(content_hash) AS content_hash, payload, event_id, created_at FROM pro_stage_release WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?.into_iter().next().unwrap_or(Value::Null);
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "POST" {
                let card = pro_flow_card_get(conn, auth, &cols, card_id).await?;
                let mes_wo_id = obj_i64(body, &["mesWoId","mes_wo_id"]).or_else(|| card.get("mes_wo_id").and_then(util::value_as_i64)).unwrap_or(0);
                let payload_val = body.get("payload").cloned().unwrap_or_else(|| body.clone());
                let payload = payload_val.to_string();
                let hash = match obj_str(body, &["contentHash","content_hash"]) { Some(h) if !h.is_empty() => h, _ => md5_of(conn, &payload).await };
                let ev: i64 = psql_count(conn, "SELECT COALESCE(MAX(CAST(event_id AS bigint)),0)+1 FROM pro_stage_release WHERE tenant_id=$1 AND event_id ~ '^[0-9]+$'", &[util::opt(&auth.tenant_id)]).await;
                let event_id = ev.to_string();
                sqlx::query("INSERT INTO pro_stage_release (tenant_id, card_id, mes_wo_id, content_hash, payload, event_id, created_at) VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), $4, CAST($5 AS jsonb), $6, now()) ON CONFLICT (tenant_id, card_id) DO UPDATE SET mes_wo_id=EXCLUDED.mes_wo_id, content_hash=EXCLUDED.content_hash, payload=EXCLUDED.payload, event_id=EXCLUDED.event_id, created_at=now()")
                    .bind(&auth.tenant_id).bind(first).bind(mes_wo_id.to_string()).bind(&hash).bind(&payload).bind(&event_id).execute(&mut *conn).await.map_err(ApiError::from)?;
                let row = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT tenant_id, card_id, mes_wo_id, trim(content_hash) AS content_hash, payload, event_id, created_at FROM pro_stage_release WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first)]).await?.into_iter().next().unwrap_or(Value::Null);
                let mut out = row.as_object().cloned().unwrap_or_default();
                out.insert("released".into(), json!(true));
                return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
            }
        }
    }
    if method == "POST" && segs.is_empty() {
        let wo_id = obj_i64(body, &["mesWoId","mes_wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mesWoId"))?;
        let wo = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await?.into_iter().next();
        let cid = match obj_i64(body, &["cardId","card_id"]) { Some(v) => v, None => util::next_id(&mut *conn, table, pk).await? };
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("cardId".into(), json!(cid));
        b.insert("mesWoId".into(), json!(wo_id));
        let card_no = obj_str(body, &["cardNo","card_no"]).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("FC-{:06}", cid));
        b.insert("cardNo".into(), json!(card_no.clone()));
        if obj_str(body, &["barcode"]).filter(|s| !s.is_empty()).is_none() { b.insert("barcode".into(), json!(card_no)); }
        if obj_i64(body, &["aggregatedFlag","aggregated_flag"]).is_none() { b.insert("aggregatedFlag".into(), json!(0)); }
        if obj_str(body, &["cardStatus","card_status"]).is_none() { b.insert("cardStatus".into(), json!("CREATED")); }
        if let Some(w) = &wo {
            let fill_str = |b: &mut serde_json::Map<String, Value>, key: &str, wkey: &str| {
                if obj_str(body, &[key]).is_none() { if let Some(v) = w.get(wkey) { if !v.is_null() { b.insert(key.into(), v.clone()); } } }
            };
            fill_str(&mut b, "woNo", "wo_no");
            fill_str(&mut b, "materialCode", "material_code");
            fill_str(&mut b, "materialName", "material_name");
            if obj_i64(body, &["materialId","material_id"]).is_none() { if let Some(v) = w.get("material_id") { if !v.is_null() { b.insert("materialId".into(), v.clone()); } } }
            if jf(body.get("plannedQty").or_else(|| body.get("planned_qty"))).is_none() { if let Some(v) = w.get("planned_qty") { b.insert("plannedQty".into(), v.clone()); } }
        }
        let card = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        let mut step_specs: Vec<Value> = body.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
        if step_specs.is_empty() {
            let w_steps = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order_step WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sequence_num, step_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await?;
            for ws in w_steps {
                step_specs.push(json!({
                    "woStepId": ws.get("step_id"), "sequenceNum": ws.get("sequence_num"), "processId": ws.get("process_id"),
                    "processCode": ws.get("process_code"), "processName": ws.get("process_name"), "workcenterId": ws.get("workcenter_id"),
                    "workcenterCode": ws.get("workcenter_code"), "isKeyProcess": ws.get("is_key_process"), "qualityRequired": ws.get("quality_required"),
                    "toolingRequired": ws.get("tooling_required"), "plannedQty": ws.get("planned_qty")
                }));
            }
        }
        let default_qty = jf(card.get("planned_qty")).unwrap_or(0.0);
        for (i, sp) in step_specs.iter().enumerate() {
            let seq = obj_i64(sp, &["sequenceNum","sequence_num"]).unwrap_or((i + 1) as i64);
            let pq = jf(sp.get("plannedQty").or_else(|| sp.get("planned_qty"))).unwrap_or(default_qty);
            let mut sb = sp.as_object().cloned().unwrap_or_default();
            sb.insert("cardId".into(), json!(cid));
            sb.insert("cardNo".into(), json!(card_no));
            sb.insert("mesWoId".into(), json!(wo_id));
            sb.insert("sequenceNum".into(), json!(seq));
            if obj_i64(sp, &["stepStatus","step_status"]).is_none() && obj_str(sp, &["stepStatus","step_status"]).is_none() { sb.insert("stepStatus".into(), json!("PENDING")); }
            if jf(sp.get("plannedQty").or_else(|| sp.get("planned_qty"))).is_none() { sb.insert("plannedQty".into(), json!(pq)); }
            sb.insert("stepRecordId".into(), sp.get("stepRecordId").cloned().unwrap_or(Value::Null));
            let mut sbj = Value::Object(sb);
            if let Some(o) = sbj.as_object_mut() { o.remove("stepRecordId"); }
            insert_row(conn, auth, "pro_flow_card_step", "step_record_id", &scols, &sbj).await?;
        }
        return Ok(Json(ApiEnvelope::ok(pro_flow_card_detail(conn, auth, &cols, cid).await?)));
    }
    if method == "PUT" && first == "release" && is_num(second) {
        let card = pro_flow_card_get(conn, auth, &cols, second.parse().unwrap_or(0)).await?;
        let st = card.get("card_status").and_then(Value::as_str).unwrap_or("");
        if st != "CREATED" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only CREATED card can be released")); }
        let upd = update_row(conn, auth, table, pk, &cols, second, &json!({ "cardStatus": "RELEASED" })).await?;
        return Ok(Json(ApiEnvelope::ok(upd)));
    }
    if (method == "PUT" && (first == "start-step" || first == "complete-step")) || (method == "POST" && first == "skip") {
        let cid = obj_i64(body, &["cardId","card_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing cardId"))?;
        let sid = obj_i64(body, &["stepId","stepId","stepRecordId","step_record_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing stepId"))?;
        let card = pro_flow_card_get(conn, auth, &cols, cid).await?;
        let step = pro_flow_step_get(conn, &auth.tenant_id, cid, sid).await?;
        let st = step.get("step_status").and_then(Value::as_str).unwrap_or("");
        let cst = card.get("card_status").and_then(Value::as_str).unwrap_or("");
        if first == "start-step" {
            if st != "PENDING" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only PENDING step can start")); }
            if matches!(cst, "CLOSED" | "CANCELLED" | "COMPLETED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "card is not startable")); }
            let mut patch = json!({ "stepStatus": "IN_PROGRESS", "actualStartTime": "__NOW__" });
            if let Some(v) = obj_i64(body, &["operatorId","operator_id"]) { patch["operatorId"] = json!(v); }
            if let Some(v) = obj_str(body, &["operatorName","operator_name"]) { patch["operatorName"] = json!(v); }
            let upd_step = update_row(conn, auth, "pro_flow_card_step", "step_record_id", &scols, sid.to_string().as_str(), &patch).await?;
            let upd_card = update_row(conn, auth, table, pk, &cols, &cid.to_string(), &json!({ "currentStepId": sid, "currentStepSeq": step.get("sequence_num").cloned().unwrap_or(json!(0)), "cardStatus": "IN_PROGRESS" })).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "step": upd_step, "card": upd_card }))));
        }
        if first == "skip" {
            if st != "PENDING" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only PENDING step can skip")); }
            let reason = obj_str(body, &["skipReason","skip_reason","reason"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing skipReason"))?;
            let upd_step = update_row(conn, auth, "pro_flow_card_step", "step_record_id", &scols, sid.to_string().as_str(), &json!({ "stepStatus": "SKIPPED", "skipReason": reason, "actualEndTime": "__NOW__" })).await?;
            return Ok(Json(ApiEnvelope::ok(json!({ "step": upd_step, "card": card }))));
        }
        if st != "IN_PROGRESS" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only IN_PROGRESS step can complete")); }
        let good = match jf(body.get("goodQty").or_else(|| body.get("good_qty"))) { Some(v) => v, None => jf(step.get("planned_qty")).unwrap_or(0.0) };
        let defect = jf(body.get("defectQty").or_else(|| body.get("defect_qty"))).unwrap_or(0.0);
        let scrap = jf(body.get("scrapQty").or_else(|| body.get("scrap_qty"))).unwrap_or(0.0);
        if good < 0.0 || defect < 0.0 || scrap < 0.0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "negative quantity")); }
        let mut patch = json!({ "stepStatus": "COMPLETED", "actualEndTime": "__NOW__", "goodQty": good, "defectQty": defect, "scrapQty": scrap });
        if let Some(v) = obj_i64(body, &["operatorId","operator_id"]) { patch["operatorId"] = json!(v); }
        if let Some(v) = obj_str(body, &["operatorName","operator_name"]) { patch["operatorName"] = json!(v); }
        let upd_step = update_row(conn, auth, "pro_flow_card_step", "step_record_id", &scols, sid.to_string().as_str(), &patch).await?;
        let (g, s) = pro_flow_recount(conn, &auth.tenant_id, cid).await?;
        let upd_card = update_row(conn, auth, table, pk, &cols, &cid.to_string(), &json!({ "completedQty": g, "scrapQty": s })).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "step": upd_step, "card": upd_card }))));
    }
    if method == "POST" && (first == "entry" || first == "exit") {
        let cid = obj_i64(body, &["cardId","card_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing cardId"))?;
        let sid = obj_i64(body, &["stepId","stepId","stepRecordId","step_record_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing stepId"))?;
        let _card = pro_flow_card_get(conn, auth, &cols, cid).await?;
        let _step = pro_flow_step_get(conn, &auth.tenant_id, cid, sid).await?;
        let result = obj_str(body, &["result"]).unwrap_or_else(|| "PASS".into()).to_uppercase();
        if result != "PASS" && result != "FAIL" { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "result must be PASS/FAIL")); }
        let remark = obj_str(body, &["remark","checkRemark","check_remark"]);
        let patch = if first == "entry" { json!({ "entryCheckResult": result, "entryCheckRemark": remark }) } else { json!({ "exitCheckResult": result, "exitCheckRemark": remark }) };
        let upd_step = update_row(conn, auth, "pro_flow_card_step", "step_record_id", &scols, sid.to_string().as_str(), &patch).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "step": upd_step, "action": first, "result": result }))));
    }
    if method == "PUT" && first == "complete" && is_num(second) {
        let cid: i64 = second.parse().unwrap_or(0);
        let _card = pro_flow_card_get(conn, auth, &cols, cid).await?;
        let steps = pro_flow_steps(conn, &auth.tenant_id, cid).await?;
        if steps.is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "card has no steps")); }
        let mut done = 0;
        for s in &steps {
            match s.get("step_status").and_then(Value::as_str).unwrap_or("") {
                "COMPLETED" => done += 1,
                "SKIPPED" => {}
                _ => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "step not finished")),
            }
        }
        if done == 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "no completed step")); }
        let (g, sc) = pro_flow_recount(conn, &auth.tenant_id, cid).await?;
        let upd = update_row(conn, auth, table, pk, &cols, second, &json!({ "cardStatus": "COMPLETED", "completedQty": g, "scrapQty": sc })).await?;
        let steps = pro_flow_steps(conn, &auth.tenant_id, cid).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "card": upd, "steps": steps, "stepCount": steps.len() }))));
    }
    if method == "PUT" && first == "close" && is_num(second) {
        let card = pro_flow_card_get(conn, auth, &cols, second.parse().unwrap_or(0)).await?;
        if card.get("card_status").and_then(Value::as_str) == Some("CLOSED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "card already closed")); }
        let upd = update_row(conn, auth, table, pk, &cols, second, &json!({ "cardStatus": "CLOSED" })).await?;
        return Ok(Json(ApiEnvelope::ok(upd)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_sn_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, cols: &[Col], sn_id: i64) -> Result<Value, ApiError> {
    fetch_pk(conn, "pro_sn", "sn_id", cols, &sn_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_sn_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_sn"; let pk = "sn_id";
    let cols = load_cols(conn, table).await?;
    let fcols = load_cols(conn, "pro_flow_card").await?;
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["sn_code", "material_name", "wo_no", "card_no", "material_code"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "export" {
        let mut q = String::from("page=1&pageSize=1000");
        if let Some(v) = obj_str(body, &["snStatus","sn_status"]) { if !v.is_empty() { q.push_str(&format!("&snStatus={}", v)); } }
        if let Some(v) = obj_i64(body, &["mesWoId","mes_wo_id"]) { q.push_str(&format!("&mesWoId={}", v)); }
        if let Some(v) = obj_i64(body, &["cardId","card_id"]) { q.push_str(&format!("&cardId={}", v)); }
        if let Some(v) = obj_str(body, &["keyword"]) { if !v.is_empty() { q.push_str(&format!("&keyword={}", v.replace('&', "%26").replace(' ', "+"))); } }
        let data = list_rows(conn, table, pk, &cols, &q, &["sn_code", "material_name", "wo_no", "card_no", "material_code"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        let mut out = data.as_object().cloned().unwrap_or_default();
        out.insert("exported".into(), json!(true));
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if method == "GET" && first == "by-code" && !second.is_empty() {
        let row = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_sn WHERE tenant_id=$1 AND sn_code=$2 AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "GET" && first == "generate-options" && is_num(second) {
        let cid: i64 = second.parse().unwrap_or(0);
        let card = pro_flow_card_get(conn, auth, &&fcols, cid).await?;
        let generated = psql_count(conn, "SELECT COUNT(*) FROM pro_sn WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0'", &[util::opt(&auth.tenant_id), util::opt(second)]).await;
        let planned = jf(card.get("planned_qty")).unwrap_or(0.0);
        let remaining = (planned - generated as f64).max(0.0);
        return Ok(Json(ApiEnvelope::ok(json!({
            "cardId": cid, "cardNo": card.get("card_no"), "mesWoId": card.get("mes_wo_id"), "woNo": card.get("wo_no"),
            "materialId": card.get("material_id"), "materialCode": card.get("material_code"), "materialName": card.get("material_name"),
            "plannedQty": planned, "generatedCount": generated, "remainingQty": remaining, "suggestedCount": remaining, "canGenerate": remaining > 0.0
        }))));
    }
    if method == "GET" && first == "trace" && is_num(second) {
        let sn_id: i64 = second.parse().unwrap_or(0);
        let sn = pro_sn_get(conn, auth, &cols, sn_id).await?;
        let card_id = sn.get("card_id").and_then(util::value_as_i64).unwrap_or(0);
        let wo_id = sn.get("mes_wo_id").and_then(util::value_as_i64).unwrap_or(0);
        let card = if card_id > 0 { fetch_pk(conn, "pro_flow_card", "card_id", &&fcols, &card_id.to_string(), &auth.tenant_id).await?.unwrap_or(Value::Null) } else { Value::Null };
        let steps = if card_id > 0 { json!(pro_flow_steps(conn, &auth.tenant_id, card_id).await?) } else { json!([]) };
        let consumptions = if wo_id > 0 { json!(util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE tenant_id=$1 AND wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY consumption_id LIMIT 500) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await?) } else { json!([]) };
        let children = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, sn_status FROM pro_sn WHERE tenant_id=$1 AND parent_sn_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sn_id) t", &[util::opt(&auth.tenant_id), util::opt(second)]).await?;
        return Ok(Json(ApiEnvelope::ok(json!({ "sn": sn, "card": card, "steps": steps, "consumptions": consumptions, "children": children }))));
    }
    if method == "POST" && first == "generate" {
        let cid = obj_i64(body, &["cardId","card_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing cardId"))?;
        let card = pro_flow_card_get(conn, auth, &&fcols, cid).await?;
        let generated = psql_count(conn, "SELECT COUNT(*) FROM pro_sn WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0'", &[util::opt(&auth.tenant_id), util::opt(&cid.to_string())]).await;
        let planned = jf(card.get("planned_qty")).unwrap_or(0.0);
        let remaining = (planned - generated as f64).max(0.0);
        let count = obj_i64(body, &["count","quantity","qty"]).unwrap_or(remaining.round() as i64);
        if count <= 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "count must be > 0")); }
        if (count as f64) > remaining { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "count exceeds remaining planned qty")); }
        if obj_i64(body, &["materialId","material_id"]).is_none() && card.get("material_id").and_then(util::value_as_i64).is_none() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing materialId")); }
        let prefix = obj_str(body, &["snPrefix","sn_prefix"]).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{}-", card.get("card_no").and_then(Value::as_str).unwrap_or("SN")));
        let mut seq = generated + 1;
        let mut items: Vec<Value> = Vec::new();
        for _ in 0..count {
            let mut code = format!("{}{:05}", prefix, seq);
            loop {
                let exists = psql_count(conn, "SELECT COUNT(*) FROM pro_sn WHERE tenant_id=$1 AND sn_code=$2", &[util::opt(&auth.tenant_id), util::opt(&code)]).await;
                if exists == 0 { break; }
                seq += 1; code = format!("{}{:05}", prefix, seq);
            }
            seq += 1;
            let mut sb = json!({
                "snCode": code, "mesWoId": card.get("mes_wo_id"), "woNo": card.get("wo_no"), "cardId": cid, "cardNo": card.get("card_no"),
                "materialId": card.get("material_id"), "materialCode": card.get("material_code"), "materialName": card.get("material_name"),
                "currentStepSeq": 0, "snStatus": "IN_PRODUCTION", "source": obj_str(body, &["source"]).unwrap_or_else(|| "GENERATE".into()),
                "productionDate": obj_str(body, &["productionDate","production_date"]).unwrap_or_else(|| "__TODAY__".into()),
                "identityVersion": 1, "handoffStatus": "NONE"
            });
            if let Some(v) = obj_i64(body, &["materialId","material_id"]) { sb["materialId"] = json!(v); }
            if let Some(v) = obj_str(body, &["materialCode","material_code"]) { sb["materialCode"] = json!(v); }
            if let Some(v) = obj_str(body, &["materialName","material_name"]) { sb["materialName"] = json!(v); }
            if let Some(v) = obj_i64(body, &["parentSnId","parent_sn_id"]) { sb["parentSnId"] = json!(v); }
            if let Some(v) = obj_str(body, &["parentSnCode","parent_sn_code"]) { sb["parentSnCode"] = json!(v); }
            let row = insert_row(conn, auth, table, pk, &cols, &sb).await?;
            items.push(row);
        }
        let n = items.len();
        return Ok(Json(ApiEnvelope::ok(json!({ "cardId": cid, "generated": n, "items": items }))));
    }
    if method == "POST" && segs.is_empty() {
        let sn_code = obj_str(body, &["snCode","sn_code"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing snCode"))?;
        let dup = psql_count(conn, "SELECT COUNT(*) FROM pro_sn WHERE tenant_id=$1 AND sn_code=$2 AND COALESCE(del_flag,'0')='0'", &[util::opt(&auth.tenant_id), util::opt(&sn_code)]).await;
        if dup > 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "snCode already exists")); }
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("snCode".into(), json!(sn_code));
        if obj_i64(body, &["cardId","card_id"]).is_some() {
            let cid = obj_i64(body, &["cardId","card_id"]).unwrap_or(0);
            let card = pro_flow_card_get(conn, auth, &&fcols, cid).await?;
            if obj_i64(body, &["mesWoId","mes_wo_id"]).is_none() { b.insert("mesWoId".into(), card.get("mes_wo_id").cloned().unwrap_or(Value::Null)); }
            if obj_str(body, &["woNo","wo_no"]).is_none() { b.insert("woNo".into(), card.get("wo_no").cloned().unwrap_or(Value::Null)); }
            if obj_str(body, &["cardNo","card_no"]).is_none() { b.insert("cardNo".into(), card.get("card_no").cloned().unwrap_or(Value::Null)); }
            if obj_i64(body, &["materialId","material_id"]).is_none() { b.insert("materialId".into(), card.get("material_id").cloned().unwrap_or(Value::Null)); }
            if obj_str(body, &["materialCode","material_code"]).is_none() { b.insert("materialCode".into(), card.get("material_code").cloned().unwrap_or(Value::Null)); }
            if obj_str(body, &["materialName","material_name"]).is_none() { b.insert("materialName".into(), card.get("material_name").cloned().unwrap_or(Value::Null)); }
        }
        if b.get("materialId").map(|v| v.is_null()).unwrap_or(true) { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing materialId")); }
        if obj_str(body, &["snStatus","sn_status"]).is_none() { b.insert("snStatus".into(), json!("IN_PRODUCTION")); }
        if obj_str(body, &["source"]).is_none() { b.insert("source".into(), json!("MANUAL")); }
        if obj_i64(body, &["currentStepSeq","current_step_seq"]).is_none() { b.insert("currentStepSeq".into(), json!(0)); }
        if obj_str(body, &["productionDate","production_date"]).is_none() { b.insert("productionDate".into(), json!("__TODAY__")); }
        if obj_i64(body, &["identityVersion","identity_version"]).is_none() { b.insert("identityVersion".into(), json!(1)); }
        if obj_str(body, &["handoffStatus","handoff_status"]).is_none() { b.insert("handoffStatus".into(), json!("NONE")); }
        let row = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if is_num(first) && segs.len() == 1 && method == "GET" {
        return Ok(Json(ApiEnvelope::ok(pro_sn_get(conn, auth, &cols, first.parse().unwrap_or(0)).await?)));
    }
    if method == "PUT" && is_num(second) {
        let sid: i64 = second.parse().unwrap_or(0);
        let sn = pro_sn_get(conn, auth, &cols, sid).await?;
        let st = sn.get("sn_status").and_then(Value::as_str).unwrap_or("");
        let (next, allowed): (&str, bool) = match first {
            "complete" => ("COMPLETED", st == "IN_PRODUCTION"),
            "scrap" => ("SCRAPPED", st == "IN_PRODUCTION" || st == "COMPLETED"),
            "ship" => ("SHIPPED", st == "COMPLETED"),
            _ => ("", false),
        };
        if next.is_empty() { return Err(util::not_found(Locale::Zh, "bill.not_found")); }
        if !allowed { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("invalid sn status transition from {}", st))); }
        let mut patch = json!({ "snStatus": next });
        if let Some(v) = obj_i64(body, &["currentStepSeq","current_step_seq"]) { patch["currentStepSeq"] = json!(v); }
        if let Some(v) = obj_str(body, &["remark"]) { patch["remark"] = json!(v); }
        if let Some(v) = obj_str(body, &["handoffStatus","handoff_status"]) { patch["handoffStatus"] = json!(v); }
        let upd = update_row(conn, auth, table, pk, &cols, second, &patch).await?;
        return Ok(Json(ApiEnvelope::ok(upd)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

// ================= Day 157: PRO work order / wip / trace / completion-manifest =================

async fn pro_wo_get(conn: &mut sqlx::PgConnection, auth: &AuthContext, cols: &[Col], wo_id: i64) -> Result<Value, ApiError> {
    fetch_pk(conn, "pro_work_order", "mes_wo_id", cols, &wo_id.to_string(), &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_wo_steps(conn: &mut sqlx::PgConnection, tenant: &str, wo_id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order_step WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sequence_num, step_id) t", &[util::opt(tenant), util::opt(&wo_id.to_string())]).await.map_err(ApiError::from)
}

async fn pro_wo_bom_lines(conn: &mut sqlx::PgConnection, tenant: &str, wo_id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order_bom_line WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, wo_bom_line_id) t", &[util::opt(tenant), util::opt(&wo_id.to_string())]).await.map_err(ApiError::from)
}

async fn pro_wo_detail(conn: &mut sqlx::PgConnection, auth: &AuthContext, cols: &[Col], wo_id: i64) -> Result<Value, ApiError> {
    let mut wo = pro_wo_get(conn, auth, cols, wo_id).await?;
    let steps = pro_wo_steps(conn, &auth.tenant_id, wo_id).await?;
    let bom = pro_wo_bom_lines(conn, &auth.tenant_id, wo_id).await?;
    let cards = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT card_id, card_no, card_status, planned_qty, completed_qty, scrap_qty, barcode FROM pro_flow_card WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY card_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await?;
    let manifests = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT manifest_id, revision, status, line_count, good_qty, scrap_qty, material_line_count, created_at FROM pro_completion_manifest WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) ORDER BY revision DESC, manifest_id DESC) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await?;
    if let Some(o) = wo.as_object_mut() {
        o.insert("steps".into(), json!(steps)); o.insert("stepCount".into(), json!(steps.len()));
        o.insert("bomLines".into(), json!(bom)); o.insert("bomLineCount".into(), json!(bom.len()));
        o.insert("cards".into(), json!(cards)); o.insert("manifests".into(), json!(manifests));
    }
    Ok(wo)
}

async fn pro_work_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str, body: &Value) -> ApiResult<Value> {
    let table = "pro_work_order"; let pk = "mes_wo_id";
    let cols = load_cols(conn, table).await?;
    let scols = load_cols(conn, "pro_work_order_step").await?;
    let bcols = load_cols(conn, "pro_work_order_bom_line").await?;
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let third = segs.get(2).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "GET" && first == "list" {
        let data = list_rows(conn, table, pk, &cols, query, &["wo_no", "material_name", "material_code", "workshop_name"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && first == "export" {
        let mut q = String::from("page=1&pageSize=1000");
        if let Some(v) = obj_str(body, &["woStatus","wo_status"]) { if !v.is_empty() { q.push_str(&format!("&woStatus={}", v)); } }
        if let Some(v) = obj_i64(body, &["workshopId","workshop_id"]) { q.push_str(&format!("&workshopId={}", v)); }
        if let Some(v) = obj_str(body, &["keyword"]) { if !v.is_empty() { q.push_str(&format!("&keyword={}", v.replace('&', "%26").replace(' ', "+"))); } }
        let data = list_rows(conn, table, pk, &cols, &q, &["wo_no", "material_name", "material_code", "workshop_name"], &[("__tenant__", auth.tenant_id.clone())]).await?;
        let mut out = data.as_object().cloned().unwrap_or_default();
        out.insert("exported".into(), json!(true));
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    if is_num(first) {
        let wo_id: i64 = first.parse().unwrap_or(0);
        if segs.len() == 1 && method == "GET" {
            return Ok(Json(ApiEnvelope::ok(pro_wo_detail(conn, auth, &cols, wo_id).await?)));
        }
        if segs.len() == 1 && method == "DELETE" {
            let wo = pro_wo_get(conn, auth, &cols, wo_id).await?;
            let st = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
            if !matches!(st, "CREATED" | "CANCELLED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only CREATED/CANCELLED work order can be deleted")); }
            let del = delete_row(conn, auth, table, pk, &cols, first).await?;
            let _ = sqlx::query("UPDATE pro_work_order_step SET del_flag='1', update_time=now() WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint)").bind(&auth.tenant_id).bind(first).execute(&mut *conn).await;
            let _ = sqlx::query("UPDATE pro_work_order_bom_line SET del_flag='1', update_time=now() WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint)").bind(&auth.tenant_id).bind(first).execute(&mut *conn).await;
            return Ok(Json(ApiEnvelope::ok(json!({ "deleted": true, "mesWoId": wo_id, "wo": del }))));
        }
        if segs.len() == 2 && second == "proc" && method == "GET" {
            let _wo = pro_wo_get(conn, auth, &cols, wo_id).await?;
            let items = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_my_business WHERE tenant_id=$1 AND data_id=$2 ORDER BY create_time DESC NULLS LAST LIMIT 50) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await.unwrap_or_default();
            return Ok(Json(ApiEnvelope::ok(json!({ "mesWoId": wo_id, "items": items, "total": items.len(), "processInstanceId": items.first().and_then(|x| x.get("process_instance_id")).cloned().unwrap_or(Value::Null) }))));
        }
        if segs.len() == 2 && second == "submit" && method == "POST" {
            let wo = pro_wo_get(conn, auth, &cols, wo_id).await?;
            let st = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
            if !matches!(st, "RELEASED" | "IN_PROGRESS" | "COMPLETED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "work order not submittable")); }
            let steps = pro_wo_steps(conn, &auth.tenant_id, wo_id).await?;
            if steps.is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "work order has no steps")); }
            let mut good = 0.0; let mut scrap = 0.0; let mut done = 0;
            for s in &steps {
                match s.get("step_status").and_then(Value::as_str).unwrap_or("") {
                    "COMPLETED" => { done += 1; good += jf(s.get("completed_qty")).unwrap_or(0.0); scrap += jf(s.get("scrap_qty")).unwrap_or(0.0); }
                    "SKIPPED" => {}
                    _ => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "work order has unfinished step")),
                }
            }
            if done == 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "no completed step")); }
            if let Some(v) = jf(body.get("completedQty").or_else(|| body.get("completed_qty"))) { good = v; }
            if let Some(v) = jf(body.get("scrapQty").or_else(|| body.get("scrap_qty"))) { scrap = v; }
            let _ = update_row(conn, auth, table, pk, &cols, first, &json!({ "woStatus": "COMPLETED", "completedQty": round4(good), "scrapQty": round4(scrap), "actualEndDate": "__NOW__" })).await?;
            return Ok(Json(ApiEnvelope::ok(pro_wo_detail(conn, auth, &cols, wo_id).await?)));
        }
        if segs.len() == 3 && second == "progress" && third == "rebuild" && method == "POST" {
            let _wo = pro_wo_get(conn, auth, &cols, wo_id).await?;
            let steps = pro_wo_steps(conn, &auth.tenant_id, wo_id).await?;
            let mut updated = 0i64; let mut total_good = 0.0; let mut total_scrap = 0.0; let mut all_done = !steps.is_empty();
            for s in &steps {
                let sid = s.get("step_id").and_then(util::value_as_i64).unwrap_or(0);
                let seq = s.get("sequence_num").and_then(util::value_as_i64).unwrap_or(0);
                let agg = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT COALESCE(SUM(good_qty),0)::text AS g, COALESCE(SUM(scrap_qty),0)::text AS s, COUNT(*) FILTER (WHERE step_status='IN_PROGRESS')::text AS ip FROM pro_flow_card_step WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND (wo_step_id=CAST($3 AS bigint) OR (wo_step_id IS NULL AND sequence_num=CAST($4 AS integer)))) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string()), util::opt(&sid.to_string()), util::opt(&seq.to_string())]).await?.into_iter().next().unwrap_or_else(|| json!({}));
                let g = jf(agg.get("g")).unwrap_or(0.0); let sc = jf(agg.get("s")).unwrap_or(0.0); let ip = agg.get("ip").and_then(Value::as_i64).unwrap_or(0);
                let planned = jf(s.get("planned_qty")).unwrap_or(0.0);
                let mut patch = json!({ "completedQty": round4(g), "scrapQty": round4(sc) });
                let new_st = if g + sc > 0.0 && (planned <= 0.0 || g + sc >= planned) { Some("COMPLETED") } else if g + sc > 0.0 || ip > 0 { Some("IN_PROGRESS") } else { None };
                if let Some(ns) = new_st {
                    patch["stepStatus"] = json!(ns);
                    if ns == "COMPLETED" { patch["endTime"] = json!("__NOW__"); }
                    if ns == "IN_PROGRESS" { patch["startTime"] = json!("__NOW__"); }
                }
                let _ = update_row(conn, auth, "pro_work_order_step", "step_id", &scols, &sid.to_string(), &patch).await?;
                updated += 1; total_good += g; total_scrap += sc;
                if new_st != Some("COMPLETED") { all_done = false; }
            }
            let wo = pro_wo_get(conn, auth, &cols, wo_id).await?;
            let cur_st = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
            let next_st = if all_done { "COMPLETED" } else if total_good + total_scrap > 0.0 && !matches!(cur_st, "COMPLETED" | "CLOSED" | "CANCELLED") { "IN_PROGRESS" } else { cur_st };
            let mut patch = json!({ "completedQty": round4(total_good), "scrapQty": round4(total_scrap) });
            if next_st != cur_st { patch["woStatus"] = json!(next_st); if next_st == "IN_PROGRESS" { patch["actualStartDate"] = json!("__NOW__"); } if next_st == "COMPLETED" { patch["actualEndDate"] = json!("__NOW__"); } }
            let _ = update_row(conn, auth, table, pk, &cols, first, &patch).await?;
            let mut out = pro_wo_detail(conn, auth, &cols, wo_id).await?;
            if let Some(o) = out.as_object_mut() { o.insert("rebuilt".into(), json!(true)); o.insert("updatedSteps".into(), json!(updated)); }
            return Ok(Json(ApiEnvelope::ok(out)));
        }
        if segs.len() == 4 && second == "step" && is_num(third) && segs[3] == "firmware" && method == "PUT" {
            let _wo = pro_wo_get(conn, auth, &cols, wo_id).await?;
            let step_id: i64 = third.parse().unwrap_or(0);
            let step = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order_step WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND step_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(first), util::opt(third)]).await?.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let _ = step;
            let fs = obj_str(body, &["firmwareSource","firmware_source","firmwareVersion","firmware_version"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing firmwareSource"))?;
            let mut patch = json!({ "firmwareSource": fs });
            if let Some(v) = obj_str(body, &["stepFlashConfig","step_flash_config"]) { patch["stepFlashConfig"] = json!(v); }
            let upd = update_row(conn, auth, "pro_work_order_step", "step_id", &scols, &step_id.to_string(), &patch).await?;
            return Ok(Json(ApiEnvelope::ok(upd)));
        }
    }
    if method == "POST" && segs.is_empty() {
        let wo_no = obj_str(body, &["woNo","wo_no"]).filter(|s| !s.is_empty()).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing woNo"))?;
        let wid = match obj_i64(body, &["mesWoId","mes_wo_id"]) { Some(v) => v, None => util::next_id(&mut *conn, table, pk).await? };
        let mut b = body.as_object().cloned().unwrap_or_default();
        b.insert("mesWoId".into(), json!(wid)); b.insert("woNo".into(), json!(wo_no));
        if jf(body.get("plannedQty").or_else(|| body.get("planned_qty"))).is_none() { b.insert("plannedQty".into(), json!(0)); }
        if jf(body.get("completedQty").or_else(|| body.get("completed_qty"))).is_none() { b.insert("completedQty".into(), json!(0)); }
        if jf(body.get("scrapQty").or_else(|| body.get("scrap_qty"))).is_none() { b.insert("scrapQty".into(), json!(0)); }
        if obj_str(body, &["woStatus","wo_status"]).is_none() { b.insert("woStatus".into(), json!("CREATED")); }
        if obj_str(body, &["sourceType","source_type"]).is_none() { b.insert("sourceType".into(), json!("MANUAL")); }
        let wo = insert_row(conn, auth, table, pk, &cols, &Value::Object(b)).await?;
        let planned = jf(wo.get("planned_qty")).unwrap_or(0.0);
        let steps: Vec<Value> = body.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
        for (i, sp) in steps.iter().enumerate() {
            let seq = obj_i64(sp, &["sequenceNum","sequence_num"]).unwrap_or((i + 1) as i64);
            let mut sb = sp.as_object().cloned().unwrap_or_default();
            sb.insert("mesWoId".into(), json!(wid)); sb.insert("sequenceNum".into(), json!(seq));
            if jf(sp.get("plannedQty").or_else(|| sp.get("planned_qty"))).is_none() { sb.insert("plannedQty".into(), json!(planned)); }
            if obj_str(sp, &["stepStatus","step_status"]).is_none() { sb.insert("stepStatus".into(), json!("PENDING")); }
            if let Some(o) = sb.get_mut("stepId") { if o.is_null() { sb.remove("stepId"); } }
            insert_row(conn, auth, "pro_work_order_step", "step_id", &scols, &Value::Object(sb)).await?;
        }
        let bom: Vec<Value> = body.get("bomLines").and_then(Value::as_array).cloned().unwrap_or_default();
        if !bom.is_empty() {
            for (i, lp) in bom.iter().enumerate() {
                let mut lb = lp.as_object().cloned().unwrap_or_default();
                lb.insert("mesWoId".into(), json!(wid));
                if obj_i64(lp, &["sortOrder","sort_order"]).is_none() { lb.insert("sortOrder".into(), json!(i as i64)); }
                if obj_i64(lp, &["backflushFlag","backflush_flag"]).is_none() { lb.insert("backflushFlag".into(), json!(0)); }
                if let Some(o) = lb.get_mut("woBomLineId") { if o.is_null() { lb.remove("woBomLineId"); } }
                insert_row(conn, auth, "pro_work_order_bom_line", "wo_bom_line_id", &bcols, &Value::Object(lb)).await?;
            }
        } else if let Some(bom_id) = obj_i64(body, &["bomId","bom_id"]) {
            let lines = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM mes_mbom_line WHERE tenant_id=$1 AND bom_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sort_order, mbom_line_id) t", &[util::opt(&auth.tenant_id), util::opt(&bom_id.to_string())]).await?;
            for (i, l) in lines.iter().enumerate() {
                let qpp = jf(l.get("quantity_per_parent")).unwrap_or(0.0);
                let lr = jf(l.get("loss_rate")).unwrap_or(0.0);
                let total = qpp * planned * (1.0 + lr);
                let lb = json!({ "mesWoId": wid, "bomId": bom_id, "mbomLineId": l.get("mbom_line_id"), "childMaterialId": l.get("child_material_id"), "quantityPerParent": qpp, "lossRate": lr, "totalQuantity": round4(total), "processId": l.get("process_id"), "sequenceNum": i as i64 + 1, "sortOrder": i as i64, "backflushFlag": 0 });
                insert_row(conn, auth, "pro_work_order_bom_line", "wo_bom_line_id", &bcols, &lb).await?;
            }
        }
        return Ok(Json(ApiEnvelope::ok(pro_wo_detail(conn, auth, &cols, wid).await?)));
    }
    if method == "PUT" && segs.is_empty() {
        let wid = obj_i64(body, &["mesWoId","mes_wo_id","woId","wo_id"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing mesWoId"))?;
        let wo = pro_wo_get(conn, auth, &cols, wid).await?;
        let st = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
        if !matches!(st, "CREATED" | "RELEASED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "work order not editable")); }
        let upd = update_row(conn, auth, table, pk, &cols, &wid.to_string(), body).await?;
        return Ok(Json(ApiEnvelope::ok(upd)));
    }
    if method == "PUT" && first == "release" && is_num(second) {
        let wid: i64 = second.parse().unwrap_or(0);
        let wo = pro_wo_get(conn, auth, &cols, wid).await?;
        if wo.get("wo_status").and_then(Value::as_str) != Some("CREATED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only CREATED work order can be released")); }
        let steps = pro_wo_steps(conn, &auth.tenant_id, wid).await?;
        if steps.is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "work order has no steps")); }
        let mut patch = json!({ "woStatus": "RELEASED" });
        if let Some(v) = obj_i64(body, &["releasePackageId","release_package_id"]) { patch["releasePackageId"] = json!(v); }
        if let Some(v) = obj_str(body, &["releasePackageCode","release_package_code"]) { patch["releasePackageCode"] = json!(v); }
        if let Some(v) = obj_str(body, &["releasePackageVer","release_package_ver"]) { patch["releasePackageVer"] = json!(v); }
        if let Some(v) = obj_str(body, &["releaseConfig","release_config"]) { patch["releaseConfig"] = json!(v); }
        let _ = update_row(conn, auth, table, pk, &cols, second, &patch).await?;
        return Ok(Json(ApiEnvelope::ok(pro_wo_detail(conn, auth, &cols, wid).await?)));
    }
    if method == "PUT" && first == "cancel" && is_num(second) {
        let wo = pro_wo_get(conn, auth, &cols, second.parse().unwrap_or(0)).await?;
        let st = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
        if matches!(st, "COMPLETED" | "CLOSED" | "CANCELLED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "work order not cancellable")); }
        let _ = update_row(conn, auth, table, pk, &cols, second, &json!({ "woStatus": "CANCELLED", "actualEndDate": "__NOW__" })).await?;
        return Ok(Json(ApiEnvelope::ok(pro_wo_detail(conn, auth, &cols, second.parse().unwrap_or(0)).await?)));
    }
    if method == "PUT" && first == "close" && is_num(second) {
        let wo = pro_wo_get(conn, auth, &cols, second.parse().unwrap_or(0)).await?;
        if wo.get("wo_status").and_then(Value::as_str) != Some("COMPLETED") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only COMPLETED work order can be closed")); }
        let _ = update_row(conn, auth, table, pk, &cols, second, &json!({ "woStatus": "CLOSED" })).await?;
        return Ok(Json(ApiEnvelope::ok(pro_wo_detail(conn, auth, &cols, second.parse().unwrap_or(0)).await?)));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pro_wip_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], query: &str) -> ApiResult<Value> {
    if method != "GET" || segs.first().copied() != Some("v2") {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    let mut wh = vec!["tenant_id = $1".to_string(), "COALESCE(del_flag,'0')='0'".to_string()];
    let mut binds: Vec<Option<String>> = vec![util::opt(&auth.tenant_id)];
    let ws = qp(query, "workshopId");
    if !ws.is_empty() && ws.chars().all(|c| c.is_ascii_digit()) { binds.push(util::opt(&ws)); wh.push(format!("workshop_id=CAST(${} AS bigint)", binds.len())); }
    let where_sql = wh.join(" AND ");
    let summary_sql = format!("SELECT row_to_json(t)::text FROM (SELECT COUNT(*) AS \"woCount\", COUNT(*) FILTER (WHERE wo_status IN ('RELEASED','IN_PROGRESS','PAUSED')) AS \"activeWoCount\", COALESCE(SUM(planned_qty),0)::text AS \"plannedQty\", COALESCE(SUM(completed_qty),0)::text AS \"completedQty\", COALESCE(SUM(scrap_qty),0)::text AS \"scrapQty\" FROM pro_work_order WHERE {}) t", where_sql);
    let summary = util::rows(conn, &summary_sql, &binds).await?.into_iter().next().unwrap_or_else(|| json!({}));
    let status_sql = format!("SELECT row_to_json(t)::text FROM (SELECT wo_status AS \"woStatus\", COUNT(*) AS \"count\", COALESCE(SUM(planned_qty),0)::text AS \"plannedQty\", COALESCE(SUM(completed_qty),0)::text AS \"completedQty\" FROM pro_work_order WHERE {} GROUP BY wo_status ORDER BY wo_status) t", where_sql);
    let by_status = util::rows(conn, &status_sql, &binds).await?;
    let ws_sql = format!("SELECT row_to_json(t)::text FROM (SELECT COALESCE(workshop_name,'未分配') AS \"workshopName\", COUNT(*) AS \"count\", COALESCE(SUM(planned_qty),0)::text AS \"plannedQty\", COALESCE(SUM(completed_qty),0)::text AS \"completedQty\" FROM pro_work_order WHERE {} GROUP BY COALESCE(workshop_name,'未分配') ORDER BY COUNT(*) DESC) t", where_sql);
    let by_workshop = util::rows(conn, &ws_sql, &binds).await?;
    let items_sql = format!("SELECT row_to_json(t)::text FROM (SELECT w.*, (SELECT COUNT(*) FROM pro_work_order_step s WHERE s.tenant_id=w.tenant_id AND s.mes_wo_id=w.mes_wo_id AND COALESCE(s.del_flag,'0')='0') AS step_count, (SELECT COUNT(*) FROM pro_work_order_step s WHERE s.tenant_id=w.tenant_id AND s.mes_wo_id=w.mes_wo_id AND COALESCE(s.del_flag,'0')='0' AND s.step_status='COMPLETED') AS completed_step_count, (SELECT COUNT(*) FROM pro_work_order_step s WHERE s.tenant_id=w.tenant_id AND s.mes_wo_id=w.mes_wo_id AND COALESCE(s.del_flag,'0')='0' AND s.step_status='IN_PROGRESS') AS in_progress_step_count FROM pro_work_order w WHERE w.tenant_id=$1 AND COALESCE(w.del_flag,'0')='0' AND w.wo_status IN ('RELEASED','IN_PROGRESS','PAUSED') {} ORDER BY w.mes_wo_id DESC LIMIT 500) t", if ws.chars().all(|c| c.is_ascii_digit()) && !ws.is_empty() { "AND w.workshop_id=CAST($2 AS bigint)" } else { "" });
    let items = util::rows(conn, &items_sql, &binds).await?;
    let n = items.len();
    Ok(Json(ApiEnvelope::ok(json!({ "summary": summary, "byStatus": by_status, "byWorkshop": by_workshop, "items": items, "total": n }))))
}

async fn pro_trace_sn_by_query(conn: &mut sqlx::PgConnection, tenant: &str, query: &str) -> Result<Value, ApiError> {
    let sid = qp(query, "snId"); let code = qp(query, "snCode");
    let row = if !sid.is_empty() && sid.chars().all(|c| c.is_ascii_digit()) {
        util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_sn WHERE tenant_id=$1 AND sn_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(tenant), util::opt(&sid)]).await?
    } else if !code.is_empty() {
        util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_sn WHERE tenant_id=$1 AND sn_code=$2 AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(tenant), util::opt(&code)]).await?
    } else { vec![] };
    row.into_iter().next().ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "missing or unknown snId/snCode"))
}

async fn pro_trace_backward(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let fcols = load_cols(conn, "pro_flow_card").await?;
    let sncols = load_cols(conn, "pro_sn").await?;
    let sn = pro_trace_sn_by_query(conn, &auth.tenant_id, query).await?;
    let sn_id = sn.get("sn_id").and_then(util::value_as_i64).unwrap_or(0);
    let card_id = sn.get("card_id").and_then(util::value_as_i64).unwrap_or(0);
    let wo_id = sn.get("mes_wo_id").and_then(util::value_as_i64).unwrap_or(0);
    let card = if card_id > 0 { fetch_pk(conn, "pro_flow_card", "card_id", &fcols, &card_id.to_string(), &auth.tenant_id).await?.unwrap_or(Value::Null) } else { Value::Null };
    let steps = if card_id > 0 { json!(pro_flow_steps(conn, &auth.tenant_id, card_id).await?) } else { json!([]) };
    let consumptions = if wo_id > 0 { util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE tenant_id=$1 AND wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY consumption_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await? } else { vec![] };
    let lots = if wo_id > 0 { util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT l.* FROM lt_lot l WHERE l.tenant_id=$1 AND l.lot_id IN (SELECT c.lot_id FROM lt_wo_consumption c WHERE c.tenant_id=$1 AND c.wo_id=CAST($2 AS bigint) AND COALESCE(c.del_flag,'0')='0') ORDER BY l.lot_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await? } else { vec![] };
    let sn_cons = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_sn_consumption WHERE tenant_id=$1 AND local_sn_id=CAST($2 AS bigint) ORDER BY entry_id) t", &[util::opt(&auth.tenant_id), util::opt(&sn_id.to_string())]).await?;
    let mut parents: Vec<Value> = Vec::new();
    let mut cur = sn.get("parent_sn_id").and_then(util::value_as_i64).unwrap_or(0);
    let mut guard = 0;
    while cur > 0 && guard < 10 {
        if let Some(p) = fetch_pk(conn, "pro_sn", "sn_id", &sncols, &cur.to_string(), &auth.tenant_id).await? {
            let next = p.get("parent_sn_id").and_then(util::value_as_i64).unwrap_or(0);
            parents.push(p); cur = next;
        } else { break; }
        guard += 1;
    }
    Ok(json!({ "sn": sn, "card": card, "steps": steps, "consumptions": consumptions, "lots": lots, "snConsumptions": sn_cons, "parents": parents }))
}

async fn pro_trace_forward(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let fcols = load_cols(conn, "pro_flow_card").await?;
    let sid = qp(query, "snId"); let code = qp(query, "snCode");
    if (!sid.is_empty() && sid.chars().all(|c| c.is_ascii_digit())) || !code.is_empty() {
        let sn = pro_trace_sn_by_query(conn, &auth.tenant_id, query).await?;
        let root_id = sn.get("sn_id").and_then(util::value_as_i64).unwrap_or(0);
        let mut all: Vec<Value> = Vec::new(); let mut queue: Vec<i64> = vec![root_id];
        let mut guard = 0;
        while !queue.is_empty() && guard < 500 {
            let cur = queue.remove(0);
            let kids = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_sn WHERE tenant_id=$1 AND parent_sn_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sn_id LIMIT 200) t", &[util::opt(&auth.tenant_id), util::opt(&cur.to_string())]).await?;
            for k in kids { if let Some(id) = k.get("sn_id").and_then(util::value_as_i64) { queue.push(id); } all.push(k); guard += 1; }
        }
        let card_id = sn.get("card_id").and_then(util::value_as_i64).unwrap_or(0);
        let card = if card_id > 0 { fetch_pk(conn, "pro_flow_card", "card_id", &fcols, &card_id.to_string(), &auth.tenant_id).await?.unwrap_or(Value::Null) } else { Value::Null };
        let steps = if card_id > 0 { json!(pro_flow_steps(conn, &auth.tenant_id, card_id).await?) } else { json!([]) };
        return Ok(json!({ "source": "SN", "sn": sn, "children": all, "card": card, "steps": steps }));
    }
    let lid = qp(query, "lotId"); let lcode = qp(query, "lotCode");
    if !lid.is_empty() || !lcode.is_empty() {
        let lot = if !lid.is_empty() && lid.chars().all(|c| c.is_ascii_digit()) {
            util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_lot WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&lid)]).await?
        } else {
            util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_lot WHERE tenant_id=$1 AND lot_code=$2 AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&lcode)]).await?
        }.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let lot_id = lot.get("lot_id").and_then(util::value_as_i64).unwrap_or(0);
        let consumptions = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE tenant_id=$1 AND lot_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY consumption_id) t", &[util::opt(&auth.tenant_id), util::opt(&lot_id.to_string())]).await?;
        let work_orders = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT w.* FROM pro_work_order w WHERE w.tenant_id=$1 AND COALESCE(w.del_flag,'0')='0' AND w.mes_wo_id IN (SELECT c.wo_id FROM lt_wo_consumption c WHERE c.tenant_id=$1 AND c.lot_id=CAST($2 AS bigint) AND COALESCE(c.del_flag,'0')='0') ORDER BY w.mes_wo_id) t", &[util::opt(&auth.tenant_id), util::opt(&lot_id.to_string())]).await?;
        let output_lots = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT o.*, l.lot_code, l.material_id AS lot_material_id FROM pro_product_lot_output o LEFT JOIN lt_lot l ON l.lot_id=o.lot_id AND l.tenant_id=o.tenant_id WHERE o.tenant_id=$1 AND o.mes_wo_id IN (SELECT c.wo_id FROM lt_wo_consumption c WHERE c.tenant_id=$1 AND c.lot_id=CAST($2 AS bigint) AND COALESCE(c.del_flag,'0')='0') ORDER BY o.output_id) t", &[util::opt(&auth.tenant_id), util::opt(&lot_id.to_string())]).await?;
        let sn_cons = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_sn_consumption WHERE tenant_id=$1 AND component_lot_id=CAST($2 AS bigint) ORDER BY entry_id) t", &[util::opt(&auth.tenant_id), util::opt(&lot_id.to_string())]).await?;
        let sns = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT DISTINCT s.* FROM pro_sn s WHERE s.tenant_id=$1 AND COALESCE(s.del_flag,'0')='0' AND (s.product_lot_id IN (SELECT o.lot_id FROM pro_product_lot_output o WHERE o.tenant_id=$1 AND o.mes_wo_id IN (SELECT c.wo_id FROM lt_wo_consumption c WHERE c.tenant_id=$1 AND c.lot_id=CAST($2 AS bigint) AND COALESCE(c.del_flag,'0')='0')) OR s.sn_id IN (SELECT e.local_sn_id FROM lt_sn_consumption e WHERE e.tenant_id=$1 AND e.component_lot_id=CAST($2 AS bigint))) ORDER BY s.sn_id) t", &[util::opt(&auth.tenant_id), util::opt(&lot_id.to_string())]).await?;
        return Ok(json!({ "source": "LOT", "lot": lot, "consumptions": consumptions, "workOrders": work_orders, "outputLots": output_lots, "sns": sns, "snConsumptions": sn_cons }));
    }
    let wo = qp(query, "woId"); let wo = if wo.is_empty() { qp(query, "mesWoId") } else { wo };
    if !wo.is_empty() && wo.chars().all(|c| c.is_ascii_digit()) {
        let work_order = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&wo)]).await?.into_iter().next().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let cards = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY card_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo)]).await?;
        let sns = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_sn WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sn_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo)]).await?;
        let consumptions = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_wo_consumption WHERE tenant_id=$1 AND wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY consumption_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo)]).await?;
        return Ok(json!({ "source": "WO", "workOrder": work_order, "cards": cards, "sns": sns, "consumptions": consumptions }));
    }
    Err(util::bad_msg(Locale::Zh, "sys.bad_request", "missing snId/snCode/lotId/lotCode/woId"))
}

async fn pro_manifest_handle(conn: &mut sqlx::PgConnection, auth: &AuthContext, method: &str, segs: &[&str], body: &Value) -> ApiResult<Value> {
    let table = "pro_completion_manifest"; let pk = "manifest_id";
    let cols = load_cols(conn, table).await?;
    let _ = body;
    let first = segs.first().copied().unwrap_or("");
    let second = segs.get(1).copied().unwrap_or("");
    let is_num = |x: &str| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit());
    if method == "POST" && is_num(first) && segs.len() == 2 {
        let mid: i64 = first.parse().unwrap_or(0);
        let m = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let st = m.get("status").and_then(Value::as_str).unwrap_or("");
        if second == "retry-posting" {
            if !matches!(st, "FAILED" | "POSTING") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "only FAILED/POSTING manifest can retry posting")); }
            let _ = update_row(conn, auth, table, pk, &cols, first, &json!({ "status": "POSTED" })).await?;
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.unwrap_or(Value::Null);
            let mut out = row.as_object().cloned().unwrap_or_default(); out.insert("retried".into(), json!(true));
            return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
        }
        if second == "request-cancel" {
            if matches!(st, "POSTED" | "CANCELLED" | "CANCEL_REQUESTED" | "CANCELLING") { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "manifest cannot request cancel")); }
            let _ = update_row(conn, auth, table, pk, &cols, first, &json!({ "status": "CANCEL_REQUESTED" })).await?;
            let row = fetch_pk(conn, table, pk, &cols, first, &auth.tenant_id).await?.unwrap_or(Value::Null);
            let mut out = row.as_object().cloned().unwrap_or_default(); out.insert("cancelRequested".into(), json!(true));
            return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if method == "POST" && first == "work-order" && is_num(second) && segs.get(2) == Some(&"refreeze") {
        let wo_id: i64 = second.parse().unwrap_or(0);
        let wcols = load_cols(conn, "pro_work_order").await?;
        let wo = pro_wo_get(conn, auth, &wcols, wo_id).await?;
        let material_id = wo.get("material_id").and_then(util::value_as_i64).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "work order missing materialId"))?;
        let sns = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_sn WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sn_id) t", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await?;
        let bom = pro_wo_bom_lines(conn, &auth.tenant_id, wo_id).await?;
        let rev: i64 = psql_count(conn, "SELECT COALESCE(MAX(revision),0)+1 FROM pro_completion_manifest WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())]).await;
        let mid = util::next_id(&mut *conn, table, pk).await?;
        let good = jf(wo.get("completed_qty")).unwrap_or(0.0);
        let scrap = jf(wo.get("scrap_qty")).unwrap_or(0.0);
        let line_src = json!({ "woId": wo_id, "revision": rev, "goodQty": good, "scrapQty": scrap, "sns": sns.iter().map(|s| s.get("sn_code").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>(), "bom": bom.iter().map(|b| b.get("child_material_id").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>() }).to_string();
        let hash = md5_of(conn, &line_src).await;
        let mat_hash = md5_of(conn, &json!(bom).to_string()).await;
        let manifest = insert_row(conn, auth, table, pk, &cols, &json!({
            "manifestId": mid, "revision": rev, "mesWoId": wo_id, "erpWoId": wo.get("erp_wo_id"), "materialId": material_id,
            "lineCount": sns.len(), "goodQty": good, "scrapQty": scrap, "contentHash": hash,
            "materialLineCount": bom.len(), "materialHash": mat_hash, "status": "FROZEN"
        })).await?;
        let mut line_no = 0i64;
        for s in &sns {
            line_no += 1;
            let sid = s.get("sn_id").and_then(util::value_as_i64).unwrap_or(0);
            let smat = s.get("material_id").and_then(util::value_as_i64).unwrap_or(material_id);
            sqlx::query("INSERT INTO pro_completion_manifest_line (tenant_id, manifest_id, revision, line_no, identity_id, local_sn_id, sn_code, material_id, quantity, result, source_version) VALUES ($1, CAST($2 AS bigint), CAST($3 AS integer), CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS bigint), $7, CAST($8 AS bigint), 1, 'OK', 1)")
                .bind(&auth.tenant_id).bind(mid.to_string()).bind(rev.to_string()).bind(line_no.to_string())
                .bind(s.get("identity_id").and_then(util::value_as_i64).unwrap_or(sid).to_string()).bind(sid.to_string())
                .bind(s.get("sn_code").and_then(Value::as_str).unwrap_or("")).bind(smat.to_string())
                .execute(&mut *conn).await.map_err(ApiError::from)?;
        }
        let mut alloc_no = 0i64;
        let planned = jf(wo.get("planned_qty")).unwrap_or(0.0);
        for bl in &bom {
            alloc_no += 1;
            let cm = bl.get("child_material_id").and_then(util::value_as_i64).unwrap_or(0);
            let qty = jf(bl.get("total_quantity")).unwrap_or_else(|| jf(bl.get("quantity_per_parent")).unwrap_or(0.0) * planned);
            let ev = md5_of(conn, &format!("{}:{}:{}:{}", mid, alloc_no, cm, qty)).await;
            sqlx::query("INSERT INTO pro_completion_material_allocation (tenant_id, manifest_id, revision, allocation_id, material_id, quantity, source_version, evidence_hash, source_event_id) VALUES ($1, CAST($2 AS bigint), CAST($3 AS integer), CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS numeric), 1, $7, $8)")
                .bind(&auth.tenant_id).bind(mid.to_string()).bind(rev.to_string()).bind(alloc_no.to_string())
                .bind(cm.to_string()).bind(qty.to_string()).bind(&ev).bind(format!("REFREEZE-{}-{}", mid, alloc_no))
                .execute(&mut *conn).await.map_err(ApiError::from)?;
        }
        let lines = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_completion_manifest_line WHERE tenant_id=$1 AND manifest_id=CAST($2 AS bigint) ORDER BY line_no) t", &[util::opt(&auth.tenant_id), util::opt(&mid.to_string())]).await?;
        let allocs = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_completion_material_allocation WHERE tenant_id=$1 AND manifest_id=CAST($2 AS bigint) ORDER BY allocation_id) t", &[util::opt(&auth.tenant_id), util::opt(&mid.to_string())]).await?;
        let mut out = manifest.as_object().cloned().unwrap_or_default();
        out.insert("lines".into(), json!(lines)); out.insert("materialAllocations".into(), json!(allocs)); out.insert("refrozen".into(), json!(true));
        return Ok(Json(ApiEnvelope::ok(Value::Object(out))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

// ==================== Day 158 / 159: QC 质量域（模板 / IPQC / IQC / OQC / 证据复核 / PDA） ====================

fn qcv<'a>(body: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    for k in keys {
        if let Some(v) = body.get(*k) {
            if v.is_null() {
                continue;
            }
            if let Some(s) = v.as_str() {
                if s.trim().is_empty() {
                    continue;
                }
            }
            return Some(v);
        }
    }
    None
}

fn qc_s(body: &Value, keys: &[&str]) -> Option<String> {
    qcv(body, keys).and_then(|v| match v {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    })
}

fn qc_i(body: &Value, keys: &[&str]) -> Option<i64> {
    qcv(body, keys).and_then(util::value_as_i64)
}

fn qc_f(body: &Value, keys: &[&str]) -> Option<f64> {
    qcv(body, keys).and_then(|v| jf(Some(v)))
}

fn qc_param_f(query: &str, body: &Value, keys: &[&str]) -> Option<f64> {
    if let Some(v) = qcv(body, keys) {
        if let Some(x) = jf(Some(v)) {
            return Some(x);
        }
    }
    for k in keys {
        let s = qp(query, k);
        if !s.trim().is_empty() {
            if let Ok(x) = s.trim().parse::<f64>() {
                return Some(x);
            }
        }
    }
    None
}

fn qc_param_s(query: &str, body: &Value, keys: &[&str]) -> Option<String> {
    if let Some(v) = qc_s(body, keys) {
        return Some(v);
    }
    for k in keys {
        let s = qp(query, k);
        if !s.trim().is_empty() {
            return Some(s.trim().to_string());
        }
    }
    None
}

fn qc_page(query: &str) -> (i64, i64) {
    let page: i64 = qp(query, "pageNum")
        .parse::<i64>()
        .ok()
        .or_else(|| qp(query, "page").parse::<i64>().ok())
        .unwrap_or(1)
        .max(1);
    let size: i64 = qp(query, "pageSize")
        .parse::<i64>()
        .ok()
        .or_else(|| qp(query, "page_size").parse::<i64>().ok())
        .unwrap_or(20)
        .clamp(1, 500);
    (page, size)
}

fn qc_round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn qc_is_num(s: &str) -> bool {
    s.parse::<i64>().is_ok()
}

async fn qc_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    match segs.first().copied().unwrap_or("") {
        "template" => qc_template_handle(conn, auth, method, &segs[1..], query, body).await,
        "ipqc" => qc_inspection_handle(conn, auth, method, "IPQC", &segs[1..], query, body).await,
        "iqc" => qc_inspection_handle(conn, auth, method, "IQC", &segs[1..], query, body).await,
        "oqc" => qc_inspection_handle(conn, auth, method, "OQC", &segs[1..], query, body).await,
        _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
    }
}

fn qc_template_items_validate(items: &[Value]) -> Result<(), ApiError> {
    if items.is_empty() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验模板至少需要一个检验项目"));
    }
    let mut codes = std::collections::HashSet::new();
    let mut any_enabled = false;
    for item in items {
        let enabled = qc_s(item, &["enabled"]).unwrap_or_else(|| "1".to_string());
        if enabled == "0" {
            continue;
        }
        any_enabled = true;
        let code = qc_s(item, &["itemCode", "item_code"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "检验项目编码不能为空"))?;
        if !codes.insert(code) {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验项目编码存在重复"));
        }
        if qc_s(item, &["itemName", "item_name"]).is_none() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验项目名称不能为空"));
        }
        let data_type = qc_s(item, &["dataType", "data_type"]).unwrap_or_else(|| "QUANTITATIVE".to_string());
        if data_type == "QUANTITATIVE" {
            let st = qc_s(item, &["standardType", "standard_type"])
                .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "定量项目必须指定标准类型(NOMINAL/LSL_ONLY/USL_ONLY/LSL_USL)"))?;
            match st.as_str() {
                "LSL_USL" => {
                    if qc_f(item, &["lslValue", "lsl_value"]).is_none() || qc_f(item, &["uslValue", "usl_value"]).is_none() {
                        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "LSL_USL 需要上限和下限"));
                    }
                }
                "LSL_ONLY" => {
                    if qc_f(item, &["lslValue", "lsl_value"]).is_none() {
                        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "LSL_ONLY 需要下限"));
                    }
                }
                "USL_ONLY" => {
                    if qc_f(item, &["uslValue", "usl_value"]).is_none() {
                        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "USL_ONLY 需要上限"));
                    }
                }
                "NOMINAL" => {
                    let nominal = qc_f(item, &["nominalValue", "nominal_value"]);
                    let tu = qc_f(item, &["tolUpper", "tol_upper"]);
                    let tl = qc_f(item, &["tolLower", "tol_lower"]);
                    if nominal.is_none() || tu.is_none() || tl.is_none() {
                        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "NOMINAL 需要名义值、上公差和下公差"));
                    }
                    if tu.unwrap_or(0.0) < 0.0 || tl.unwrap_or(0.0) < 0.0 {
                        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "上/下公差请填正值（下公差按名义值减）"));
                    }
                }
                _ => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "未知标准类型")),
            }
        }
    }
    if !any_enabled {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验模板至少需要一个启用的检验项目"));
    }
    Ok(())
}

async fn qc_insert_template_items(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    template_id: i64,
    items: &[Value],
) -> Result<(), ApiError> {
    let cols = load_cols(conn, "qc_inspect_item").await?;
    for (idx, item) in items.iter().enumerate() {
        let mut obj = item.as_object().cloned().unwrap_or_default();
        obj.remove("itemId");
        obj.remove("item_id");
        obj.insert("templateId".into(), json!(template_id));
        if !obj.contains_key("seqNum") && !obj.contains_key("seq_num") {
            obj.insert("seqNum".into(), json!(idx as i64 + 1));
        }
        if !obj.contains_key("enabled") {
            obj.insert("enabled".into(), json!("1"));
        }
        insert_row(conn, auth, "qc_inspect_item", "item_id", &cols, &Value::Object(obj)).await?;
    }
    Ok(())
}

async fn qc_template_detail(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    id: &str,
) -> Result<Value, ApiError> {
    let cols = load_cols(conn, "qc_inspect_template").await?;
    let mut row = fetch_pk(conn, "qc_inspect_template", "template_id", &cols, id, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let items = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_inspect_item WHERE tenant_id=$1 AND template_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY seq_num, item_id) t",
        &[util::opt(&auth.tenant_id), util::opt(id)],
    ).await?;
    if let Some(o) = row.as_object_mut() {
        o.insert("items".into(), json!(items));
    }
    Ok(row)
}

async fn qc_template_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let cols = load_cols(conn, "qc_inspect_template").await?;
    if method == "GET" && segs == ["list"] {
        return Ok(Json(ApiEnvelope::ok(list_rows(
            conn, "qc_inspect_template", "template_id", &cols, query,
            &["template_code", "template_name", "template_type", "material_code", "material_name"],
            &[("__tenant__", auth.tenant_id.clone())],
        ).await?)));
    }
    if method == "POST" && segs.is_empty() {
        if qc_s(body, &["templateCode", "template_code"]).is_none()
            || qc_s(body, &["templateName", "template_name"]).is_none()
            || qc_s(body, &["templateType", "template_type"]).is_none()
        {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "templateCode/templateName/templateType 不能为空"));
        }
        let items = body.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        qc_template_items_validate(&items)?;
        let mut row = body.clone();
        if let Some(o) = row.as_object_mut() {
            o.remove("items");
            o.insert("status".into(), json!("DRAFT"));
            if !o.contains_key("versionNo") && !o.contains_key("version_no") {
                o.insert("versionNo".into(), json!(1));
            }
        }
        let created = insert_row(conn, auth, "qc_inspect_template", "template_id", &cols, &row).await?;
        let tid = util::value_as_i64(created.get("template_id").unwrap_or(&Value::Null)).unwrap_or(0);
        qc_insert_template_items(conn, auth, tid, &items).await?;
        return Ok(Json(ApiEnvelope::ok(qc_template_detail(conn, auth, &tid.to_string()).await?)));
    }
    if method == "PUT" && segs.is_empty() {
        let tid = qc_i(body, &["templateId", "template_id"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "templateId 不能为空"))?;
        let _exist = fetch_pk(conn, "qc_inspect_template", "template_id", &cols, &tid.to_string(), &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let items_opt = body.get("items").and_then(Value::as_array).cloned();
        if let Some(items) = &items_opt {
            qc_template_items_validate(items)?;
        }
        let mut patch = body.clone();
        if let Some(o) = patch.as_object_mut() {
            o.remove("items");
            o.remove("templateId");
            o.remove("template_id");
            o.insert("status".into(), json!("DRAFT"));
        }
        let _ = update_row(conn, auth, "qc_inspect_template", "template_id", &cols, &tid.to_string(), &patch).await?;
        if let Some(items) = items_opt {
            util::exec(
                conn,
                "DELETE FROM qc_inspect_item WHERE tenant_id=$1 AND template_id=CAST($2 AS bigint)",
                &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())],
            ).await.map_err(ApiError::from)?;
            qc_insert_template_items(conn, auth, tid, &items).await?;
        }
        return Ok(Json(ApiEnvelope::ok(qc_template_detail(conn, auth, &tid.to_string()).await?)));
    }
    if method == "PUT" && segs.len() == 2 && segments_status(segs[0]) {
        let tid = segs[1];
        let exist = fetch_pk(conn, "qc_inspect_template", "template_id", &cols, tid, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if segs[0] == "activate" {
            let status = exist.get("status").and_then(Value::as_str).unwrap_or("");
            if status != "DRAFT" {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "仅草稿状态可启用"));
            }
            let enabled = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM qc_inspect_item WHERE tenant_id=$1 AND template_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND COALESCE(enabled,'1')='1'",
                &[util::opt(&auth.tenant_id), util::opt(tid)],
            ).await.ok().flatten().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
            if enabled == 0 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "模板没有启用的检验项目，无法启用"));
            }
            let updated = update_row(conn, auth, "qc_inspect_template", "template_id", &cols, tid, &json!({"status": "ACTIVE"})).await?;
            return Ok(Json(ApiEnvelope::ok(updated)));
        }
        let updated = update_row(conn, auth, "qc_inspect_template", "template_id", &cols, tid, &json!({"status": "DRAFT"})).await?;
        return Ok(Json(ApiEnvelope::ok(updated)));
    }
    if method == "POST" && segs.len() == 2 && segs[0] == "copy" {
        let src_id = segs[1];
        let src = fetch_pk(conn, "qc_inspect_template", "template_id", &cols, src_id, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let old_ver = src.get("version_no").and_then(util::value_as_i64).unwrap_or(1);
        let new_ver = old_ver + 1;
        let code = format!("{}-V{}", src.get("template_code").and_then(Value::as_str).unwrap_or(""), new_ver);
        let mut obj = src.as_object().cloned().unwrap_or_default();
        for k in ["template_id", "tenant_id", "create_by", "create_dept", "create_time", "update_by", "update_time", "del_flag", "items"] {
            obj.remove(k);
        }
        obj.insert("template_code".into(), json!(code));
        obj.insert("version_no".into(), json!(new_ver));
        obj.insert("status".into(), json!("DRAFT"));
        let created = insert_row(conn, auth, "qc_inspect_template", "template_id", &cols, &Value::Object(obj)).await?;
        let new_id = util::value_as_i64(created.get("template_id").unwrap_or(&Value::Null)).unwrap_or(0);
        let old_items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_inspect_item WHERE tenant_id=$1 AND template_id=CAST($2 AS bigint) ORDER BY seq_num, item_id) t",
            &[util::opt(&auth.tenant_id), util::opt(src_id)],
        ).await?;
        let mut copies: Vec<Value> = Vec::new();
        for it in old_items {
            let mut io = it.as_object().cloned().unwrap_or_default();
            for k in ["item_id", "tenant_id", "create_by", "create_dept", "create_time", "update_by", "update_time", "del_flag"] {
                io.remove(k);
            }
            copies.push(Value::Object(io));
        }
        qc_insert_template_items(conn, auth, new_id, &copies).await?;
        return Ok(Json(ApiEnvelope::ok(json!(new_id))));
    }
    if segs.len() == 1 && qc_is_num(segs[0]) {
        let id = segs[0];
        if method == "GET" {
            return Ok(Json(ApiEnvelope::ok(qc_template_detail(conn, auth, id).await?)));
        }
        if method == "DELETE" {
            let _exist = fetch_pk(conn, "qc_inspect_template", "template_id", &cols, id, &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let refs = util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM qc_inspect_detail WHERE tenant_id=$1 AND template_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0'",
                &[util::opt(&auth.tenant_id), util::opt(id)],
            ).await.ok().flatten().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
            if refs > 0 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("所选模板已被{}条检验明细引用，无法删除；可停用代替。", refs)));
            }
            util::exec(
                conn,
                "DELETE FROM qc_inspect_item WHERE tenant_id=$1 AND template_id=CAST($2 AS bigint)",
                &[util::opt(&auth.tenant_id), util::opt(id)],
            ).await.map_err(ApiError::from)?;
            let deleted = delete_row(conn, auth, "qc_inspect_template", "template_id", &cols, id).await?;
            return Ok(Json(ApiEnvelope::ok(deleted)));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

fn segments_status(s: &str) -> bool {
    s == "activate" || s == "deactivate"
}

fn qc_meta(domain: &str) -> (&'static str, &'static str, &'static str) {
    match domain {
        "IPQC" => ("qc_ipqc", "ipqc_id", "ipqc_no"),
        "IQC" => ("qc_iqc", "iqc_id", "iqc_no"),
        _ => ("qc_oqc", "oqc_id", "oqc_no"),
    }
}

fn qc_std_desc(item: &Value) -> String {
    let st = item.get("standard_type").and_then(Value::as_str).unwrap_or("");
    let unit = item.get("unit").and_then(Value::as_str).unwrap_or("");
    let u = if unit.is_empty() { String::new() } else { format!(" {}", unit) };
    match st {
        "LSL_USL" => format!("{} ~ {}{}", jf(item.get("lsl_value")).unwrap_or(0.0), jf(item.get("usl_value")).unwrap_or(0.0), u),
        "LSL_ONLY" => format!("≥ {}{}", jf(item.get("lsl_value")).unwrap_or(0.0), u),
        "USL_ONLY" => format!("≤ {}{}", jf(item.get("usl_value")).unwrap_or(0.0), u),
        "NOMINAL" => format!("{} ± {}{}", jf(item.get("nominal_value")).unwrap_or(0.0), jf(item.get("tol_upper")).unwrap_or(0.0), u),
        "" => "OK/NG".to_string(),
        other => other.to_string(),
    }
}

async fn qc_details_for(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    check_type: &str,
    check_id: i64,
) -> Result<Vec<Value>, ApiError> {
    util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_inspect_detail WHERE tenant_id=$1 AND check_type=$2 AND check_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY seq_num, detail_id) t",
        &[util::opt(&auth.tenant_id), util::opt(check_type), util::opt(&check_id.to_string())],
    ).await.map_err(ApiError::from)
}

async fn qc_generate_details(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    check_type: &str,
    check_id: i64,
    material_id: i64,
    process_id: Option<i64>,
) -> Result<Vec<Value>, ApiError> {
    let tpl = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_inspect_template WHERE tenant_id=$1 AND template_type=$2 AND status='ACTIVE' AND COALESCE(del_flag,'0')='0' AND (material_id=CAST($3 AS bigint) OR material_id IS NULL) AND process_id IS NOT DISTINCT FROM CAST($4 AS bigint) ORDER BY (material_id IS NOT NULL) DESC, (process_id IS NOT NULL) DESC, version_no DESC, template_id DESC LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(check_type), util::opt(&material_id.to_string()), process_id.map(|v| v.to_string())],
    ).await?;
    util::exec(
        conn,
        "DELETE FROM qc_inspect_basis WHERE tenant_id=$1 AND check_type=$2 AND check_id=CAST($3 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(check_type), util::opt(&check_id.to_string())],
    ).await.map_err(ApiError::from)?;
    let Some(t) = tpl else {
        util::exec(
            conn,
            "INSERT INTO qc_inspect_basis (tenant_id, check_type, check_id, template_id, detail_count) VALUES ($1, $2, CAST($3 AS bigint), NULL, 0)",
            &[util::opt(&auth.tenant_id), util::opt(check_type), util::opt(&check_id.to_string())],
        ).await.map_err(ApiError::from)?;
        return Ok(Vec::new());
    };
    let tid = t.get("template_id").and_then(util::value_as_i64).unwrap_or(0);
    let items = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_inspect_item WHERE tenant_id=$1 AND template_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND COALESCE(enabled,'1')='1' ORDER BY seq_num, item_id) t",
        &[util::opt(&auth.tenant_id), util::opt(&tid.to_string())],
    ).await?;
    let dcols = load_cols(conn, "qc_inspect_detail").await?;
    let mut seq = 0i64;
    for it in &items {
        seq += 1;
        let row = json!({
            "checkId": check_id, "checkType": check_type, "templateId": tid,
            "itemId": it.get("item_id"), "itemCode": it.get("item_code"), "itemName": it.get("item_name"),
            "dataType": it.get("data_type").cloned().unwrap_or(json!("QUANTITATIVE")),
            "standardType": it.get("standard_type"), "standardDesc": qc_std_desc(it), "unit": it.get("unit"),
            "criticality": it.get("criticality").cloned().unwrap_or(json!("MAJOR")),
            "sampleQty": it.get("sample_qty"), "requiredSampleQty": it.get("required_sample_qty"),
            "nominalValue": it.get("nominal_value"), "lslValue": it.get("lsl_value"), "uslValue": it.get("usl_value"),
            "tolUpper": it.get("tol_upper"), "tolLower": it.get("tol_lower"),
            "judgeResult": "PENDING", "seqNum": it.get("seq_num").cloned().unwrap_or(json!(seq)), "remark": Value::Null
        });
        insert_row(conn, auth, "qc_inspect_detail", "detail_id", &dcols, &qc_clean_nulls(row)).await?;
    }
    util::exec(
        conn,
        "INSERT INTO qc_inspect_basis (tenant_id, check_type, check_id, template_id, detail_count) VALUES ($1, $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint))",
        &[util::opt(&auth.tenant_id), util::opt(check_type), util::opt(&check_id.to_string()), util::opt(&tid.to_string()), util::opt(&items.len().to_string())],
    ).await.map_err(ApiError::from)?;
    qc_details_for(conn, auth, check_type, check_id).await
}

fn qc_norm_defect_info(body: &Value, defect_qty: f64) -> String {
    if let Some(v) = qcv(body, &["defectInfo", "defect_info"]) {
        if let Some(s) = v.as_str() {
            let t = s.trim();
            if (t.starts_with('{') || t.starts_with('[')) && serde_json::from_str::<Value>(t).is_ok() {
                return t.to_string();
            }
            return json!({ "text": t }).to_string();
        }
        return v.to_string();
    }
    json!({ "defectQty": defect_qty }).to_string()
}

async fn qc_complete_inspection(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    domain: &str,
    id: i64,
    result: &str,
    body: &Value,
    sample_qty: Option<f64>,
    defect_qty: Option<f64>,
    remark: Option<String>,
) -> Result<Value, ApiError> {
    if !matches!(result, "QUALIFIED" | "UNQUALIFIED" | "PARTIAL") {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验结果须为 QUALIFIED/UNQUALIFIED"));
    }
    let (table, pk, _) = qc_meta(domain);
    let cols = load_cols(conn, table).await?;
    let id_s = id.to_string();
    let row = fetch_pk(conn, table, pk, &cols, &id_s, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let status = row.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "COMPLETED" {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验单已完成，不能重复提交"));
    }
    let lot_qty = if domain == "IPQC" { jf(row.get("inspection_qty")).unwrap_or(0.0) } else { jf(row.get("quantity")).unwrap_or(0.0) };
    let sq = sample_qty.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "抽样数量须大于零"))?;
    if sq <= 0.0 || (lot_qty > 0.0 && sq > lot_qty + 1e-9) {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "抽样数量须大于零且不超过送检量"));
    }
    let qualified = result == "QUALIFIED";
    let dq = match defect_qty {
        Some(v) => v,
        None if qualified => 0.0,
        None => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "不合格时须登记实际不良数量")),
    };
    if dq < 0.0 || dq > sq + 1e-9 || (!qualified && dq <= 0.0) {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "不良数量须在抽样范围内，不合格时须登记实际不良数量"));
    }
    let rate = qc_round2(dq * 100.0 / sq);
    let defect_info = qc_norm_defect_info(body, dq);
    let mut patch = Map::new();
    patch.insert("inspectResult".into(), json!(result));
    patch.insert("defectInfo".into(), json!(defect_info));
    patch.insert("sampleQty".into(), json!(sq));
    patch.insert("defectQty".into(), json!(dq));
    patch.insert("defectRate".into(), json!(rate));
    if let Some(r) = remark {
        patch.insert("remark".into(), json!(r));
    } else if let Some(r) = qc_s(body, &["remark"]) {
        patch.insert("remark".into(), json!(r));
    }
    if let Some(p) = qc_s(body, &["photoOssIds", "photo_oss_ids"]) {
        if has_col(&cols, "photo_oss_ids") {
            patch.insert("photoOssIds".into(), json!(p));
        }
    }
    patch.insert("inspectorId".into(), json!(auth.user_id));
    patch.insert("inspectorName".into(), json!(qc_s(body, &["inspectorName", "inspector_name"]).unwrap_or_else(|| auth.user_name.clone())));
    patch.insert("inspectTime".into(), json!("__NOW__"));
    patch.insert("status".into(), json!("COMPLETED"));
    update_row(conn, auth, table, pk, &cols, &id_s, &Value::Object(patch)).await
}

fn qc_detail_judge(detail: &Value, measured: &str, sample_qty: f64) -> Result<bool, ApiError> {
    let m = measured.trim();
    if m.is_empty() || m.chars().count() > 200 {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "实测值不能为空且不超过200字符"));
    }
    let dtype = detail.get("data_type").and_then(Value::as_str).unwrap_or("QUANTITATIVE");
    if dtype == "QUALITATIVE" {
        let up = m.to_uppercase();
        let pass = ["OK", "PASS", "合格", "良好", "正常", "NG-NO", "是"];
        let fail = ["NG", "FAIL", "不合格", "不良", "异常", "否"];
        if pass.iter().any(|x| up == *x) {
            return Ok(true);
        }
        if fail.iter().any(|x| up == *x) {
            return Ok(false);
        }
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "定性实测值须使用检验结果选项"));
    }
    let samples: Vec<&str> = m.split(|c: char| c == ',' || c == ';' || c == '，' || c == '；' || c.is_whitespace())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim())
        .collect();
    if samples.is_empty() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "请录入定量测量值"));
    }
    if samples.len() as f64 > sample_qty + 1e-9 {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "实测值数量不能超过实际抽样数量"));
    }
    let mut vals: Vec<f64> = Vec::new();
    for s in samples {
        let v: f64 = s.parse().map_err(|_| util::bad_msg(Locale::Zh, "sys.bad_request", "定量实测值必须为数字"))?;
        vals.push(v);
    }
    let st = detail.get("standard_type").and_then(Value::as_str).unwrap_or("");
    let lsl = jf(detail.get("lsl_value"));
    let usl = jf(detail.get("usl_value"));
    let nominal = jf(detail.get("nominal_value"));
    let tol_u = jf(detail.get("tol_upper"));
    let tol_l = jf(detail.get("tol_lower"));
    let ok = |v: f64| -> bool {
        match st {
            "LSL_USL" => lsl.map(|l| v >= l - 1e-9).unwrap_or(false) && usl.map(|u| v <= u + 1e-9).unwrap_or(false),
            "LSL_ONLY" => lsl.map(|l| v >= l - 1e-9).unwrap_or(false),
            "USL_ONLY" => usl.map(|u| v <= u + 1e-9).unwrap_or(false),
            "NOMINAL" => match (nominal, tol_u, tol_l) {
                (Some(n), Some(tu), Some(tl)) => v >= n - tl - 1e-9 && v <= n + tu + 1e-9,
                _ => false,
            },
            _ => false,
        }
    };
    Ok(vals.into_iter().all(ok))
}

async fn qc_inspect_by_details(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    domain: &str,
    id: i64,
    body: &Value,
) -> Result<Value, ApiError> {
    let (table, pk, _) = qc_meta(domain);
    let cols = load_cols(conn, table).await?;
    let id_s = id.to_string();
    let main = fetch_pk(conn, table, pk, &cols, &id_s, &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    if main.get("status").and_then(Value::as_str).unwrap_or("") == "COMPLETED" {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验单已完成，不能重复提交"));
    }
    let details = qc_details_for(conn, auth, domain, id).await?;
    if details.is_empty() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "该检验单未匹配模板，请输入人工判定依据"));
    }
    let entries = body.get("details").and_then(Value::as_array)
        .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "请录入全部检验项目的实测值"))?;
    if entries.is_empty() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "请录入全部检验项目的实测值"));
    }
    let mut by_id: std::collections::HashMap<i64, &Value> = std::collections::HashMap::new();
    for e in entries {
        let did = qc_i(e, &["detailId", "detail_id"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "明细ID不能为空"))?;
        if by_id.insert(did, e).is_some() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "每个检验项目须提交一条有效实测记录"));
        }
    }
    let lot_qty = if domain == "IPQC" { jf(main.get("inspection_qty")).unwrap_or(0.0) } else { jf(main.get("quantity")).unwrap_or(0.0) };
    let body_sample = qc_f(body, &["sampleQty", "sample_qty"]);
    let dcols = load_cols(conn, "qc_inspect_detail").await?;
    let mut max_sample = 0.0f64;
    let mut any_fail = false;
    for d in &details {
        let did = d.get("detail_id").and_then(util::value_as_i64).unwrap_or(0);
        let Some(e) = by_id.get(&did) else {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", &format!("仍有{}项未录入实测值", details.len())));
        };
        let measured = qc_s(e, &["measuredValue", "measured_value"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "仍有检验项目未录入实测值"))?;
        let required = jf(d.get("required_sample_qty"));
        let detail_sample = jf(d.get("sample_qty"));
        let sq = qc_f(e, &["sampleQty", "sample_qty"])
            .or(required)
            .or(detail_sample)
            .or(body_sample)
            .unwrap_or(lot_qty);
        if sq <= 0.0 || (lot_qty > 0.0 && sq > lot_qty + 1e-9) {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "抽样数量须大于零且不超过送检量"));
        }
        if let Some(req) = required {
            if sq < req - 1e-9 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "项目抽样数量低于冻结要求"));
            }
        }
        let judged = qc_detail_judge(d, &measured, sq)?;
        if !judged {
            any_fail = true;
        }
        let mut patch = Map::new();
        patch.insert("measuredValue".into(), json!(measured));
        patch.insert("sampleQty".into(), json!(sq));
        patch.insert("judgeResult".into(), json!(if judged { "PASS" } else { "FAIL" }));
        if let Some(r) = qc_s(e, &["remark"]) {
            patch.insert("remark".into(), json!(r));
        }
        update_row(conn, auth, "qc_inspect_detail", "detail_id", &dcols, &did.to_string(), &Value::Object(patch)).await?;
        if sq > max_sample {
            max_sample = sq;
        }
    }
    if by_id.len() != details.len() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "实测记录包含其他检验单的项目"));
    }
    let result = if any_fail { "UNQUALIFIED" } else { "QUALIFIED" };
    let defect_qty = qc_f(body, &["defectQty", "defect_qty"]);
    let remark = qc_s(body, &["remark"]);
    qc_complete_inspection(conn, auth, domain, id, result, body, Some(max_sample), defect_qty, remark).await
}

async fn qc_inspection_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    domain: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let (table, pk, no_col) = qc_meta(domain);
    let cols = load_cols(conn, table).await?;
    if method == "GET" && segs == ["list"] {
        let kw_cols: &[&str] = if domain == "IPQC" {
            &["ipqc_no", "wo_no", "material_code", "material_name", "process_name"]
        } else if domain == "IQC" {
            &["iqc_no", "material_code", "material_name", "vendor_name"]
        } else {
            &["oqc_no", "material_code", "material_name", "batch_code"]
        };
        let data = list_rows(conn, table, pk, &cols, query, kw_cols, &[("__tenant__", auth.tenant_id.clone())]).await?;
        return Ok(Json(ApiEnvelope::ok(data)));
    }
    if method == "POST" && segs.is_empty() {
        if domain == "IPQC" {
            let step_id = qc_i(body, &["stepRecordId", "step_record_id"])
                .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "请先选择工单、流转卡和具体工序"))?;
            let wo_id = qc_i(body, &["mesWoId", "mes_wo_id"])
                .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "请先选择工单、流转卡和具体工序"))?;
            let card_id = qc_i(body, &["cardId", "card_id"])
                .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "请先选择工单、流转卡和具体工序"))?;
            let step = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card_step WHERE tenant_id=$1 AND step_record_id=CAST($2 AS bigint) AND card_id=CAST($3 AS bigint) AND mes_wo_id=CAST($4 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(&step_id.to_string()), util::opt(&card_id.to_string()), util::opt(&wo_id.to_string())],
            ).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "IPQC的工单、流转卡、工序或物料不属于同一生产来源"))?;
            let card = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(&card_id.to_string())],
            ).await?;
            let wo = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(&wo_id.to_string())],
            ).await?;
            let material_id = qc_i(body, &["materialId", "material_id"])
                .or_else(|| card.as_ref().and_then(|c| c.get("material_id").and_then(util::value_as_i64)))
                .or_else(|| wo.as_ref().and_then(|w| w.get("material_id").and_then(util::value_as_i64)))
                .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "materialId 不能为空"))?;
            let process_id = qc_i(body, &["processId", "process_id"])
                .or_else(|| step.get("process_id").and_then(util::value_as_i64));
            let qty = qc_f(body, &["inspectionQty", "inspection_qty"])
                .or_else(|| jf(step.get("good_qty")))
                .or_else(|| card.as_ref().and_then(|c| jf(c.get("planned_qty"))))
                .or_else(|| wo.as_ref().and_then(|w| jf(w.get("planned_qty"))))
                .unwrap_or(0.0);
            if qty <= 0.0 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "该工序尚无有效送检数量"));
            }
            let scope_key = qc_s(body, &["inspectScopeKey", "inspect_scope_key"]).unwrap_or_else(|| {
                match qc_i(body, &["reportScopeId", "report_scope_id"]) {
                    Some(r) => format!("ROUND:{}:{}", step_id, r),
                    None => format!("STEP:{}", step_id),
                }
            });
            let exist = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc WHERE tenant_id=$1 AND step_record_id=CAST($2 AS bigint) AND inspect_scope_key=$3 AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(&step_id.to_string()), util::opt(&scope_key)],
            ).await?;
            if let Some(e) = exist {
                let eid = e.get("ipqc_id").and_then(util::value_as_i64).unwrap_or(0);
                let mut out = e;
                if let Some(o) = out.as_object_mut() {
                    o.insert("details".into(), json!(qc_details_for(conn, auth, "IPQC", eid).await?));
                }
                return Ok(Json(ApiEnvelope::ok(out)));
            }
            let id = util::next_id(&mut *conn, table, pk).await.map_err(ApiError::from)?;
            let no = qc_s(body, &["ipqcNo", "ipqc_no"]).unwrap_or_else(|| format!("IPQC{:06}", id));
            let row = json!({
                "ipqcId": id, "ipqcNo": no, "mesWoId": wo_id, "woNo": wo.as_ref().and_then(|w| w.get("wo_no").cloned()),
                "cardId": card_id, "stepRecordId": step_id, "inspectScopeKey": scope_key, "inspectionQty": qty,
                "processId": process_id, "processCode": qc_s(body, &["processCode", "process_code"]).or_else(|| step.get("process_code").and_then(Value::as_str).map(String::from)),
                "processName": qc_s(body, &["processName", "process_name"]).or_else(|| step.get("process_name").and_then(Value::as_str).map(String::from)),
                "materialId": material_id,
                "materialCode": qc_s(body, &["materialCode", "material_code"]).or_else(|| card.as_ref().and_then(|c| c.get("material_code").and_then(Value::as_str).map(String::from))).or_else(|| wo.as_ref().and_then(|w| w.get("material_code").and_then(Value::as_str).map(String::from))),
                "materialName": qc_s(body, &["materialName", "material_name"]).or_else(|| card.as_ref().and_then(|c| c.get("material_name").and_then(Value::as_str).map(String::from))).or_else(|| wo.as_ref().and_then(|w| w.get("material_name").and_then(Value::as_str).map(String::from))),
                "sampleQty": qc_f(body, &["sampleQty", "sample_qty"]),
                "defectQty": 0, "inspectResult": "PENDING", "status": "PENDING", "remark": qc_s(body, &["remark"])
            });
            let created = insert_row(conn, auth, table, pk, &cols, &qc_clean_nulls(row)).await?;
            let details = qc_generate_details(conn, auth, "IPQC", id, material_id, process_id).await?;
            let mut out = created;
            if let Some(o) = out.as_object_mut() {
                o.insert("details".into(), json!(details));
            }
            return Ok(Json(ApiEnvelope::ok(out)));
        }
        let material_id = qc_i(body, &["materialId", "material_id"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "materialId 不能为空"))?;
        let qty = qc_f(body, &["quantity"]).unwrap_or(0.0);
        if qty <= 0.0 {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "送检数量须大于零"));
        }
        let sample_opt = qc_f(body, &["sampleQty", "sample_qty"]);
        if let Some(s) = sample_opt {
            if s <= 0.0 || s > qty + 1e-9 {
                return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "抽样数量须大于零且不超过送检量"));
            }
        }
        let id = util::next_id(&mut *conn, table, pk).await.map_err(ApiError::from)?;
        let no = qc_s(body, &[if domain == "IQC" { "iqcNo" } else { "oqcNo" }, no_col])
            .unwrap_or_else(|| format!("{}{:06}", domain, id));
        let row = if domain == "IQC" {
            json!({
                "iqcId": id, "iqcNo": no, "receiveId": qc_i(body, &["receiveId", "receive_id"]), "materialId": material_id,
                "materialCode": qc_s(body, &["materialCode", "material_code"]), "materialName": qc_s(body, &["materialName", "material_name"]),
                "vendorId": qc_i(body, &["vendorId", "vendor_id"]), "vendorName": qc_s(body, &["vendorName", "vendor_name"]),
                "quantity": qty, "sampleQty": sample_opt, "inspectResult": "PENDING", "status": "PENDING", "remark": qc_s(body, &["remark"])
            })
        } else {
            json!({
                "oqcId": id, "oqcNo": no, "soId": qc_i(body, &["soId", "so_id"]), "materialId": material_id,
                "materialCode": qc_s(body, &["materialCode", "material_code"]), "materialName": qc_s(body, &["materialName", "material_name"]),
                "quantity": qty, "sampleQty": sample_opt, "inspectResult": "PENDING", "status": "PENDING", "remark": qc_s(body, &["remark"])
            })
        };
        let created = insert_row(conn, auth, table, pk, &cols, &qc_clean_nulls(row)).await?;
        let details = qc_generate_details(conn, auth, domain, id, material_id, None).await?;
        let mut out = created;
        if let Some(o) = out.as_object_mut() {
            o.insert("details".into(), json!(details));
        }
        return Ok(Json(ApiEnvelope::ok(out)));
    }
    if method == "GET" && segs.len() == 1 && qc_is_num(segs[0]) {
        let row = fetch_pk(conn, table, pk, &cols, segs[0], &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(row)));
    }
    if method == "GET" && segs.len() == 2 && segs[1] == "details" && qc_is_num(segs[0]) {
        let id: i64 = segs[0].parse().unwrap_or(0);
        let _main = fetch_pk(conn, table, pk, &cols, segs[0], &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(json!(qc_details_for(conn, auth, domain, id).await?))));
    }
    if method == "PUT" && segs.len() == 2 && segs[0] == "inspect" && qc_is_num(segs[1]) {
        let id: i64 = segs[1].parse().unwrap_or(0);
        let result = qc_param_s(query, body, &["inspectResult", "inspect_result"])
            .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "inspectResult 不能为空"))?;
        let sample_qty = qc_param_f(query, body, &["sampleQty", "sample_qty"]);
        let defect_qty = qc_param_f(query, body, &["defectQty", "defect_qty"]);
        let remark = qc_param_s(query, body, &["remark"]);
        let mut b = body.clone();
        if let Some(di) = qc_param_s(query, body, &["defectInfo", "defect_info"]) {
            if let Some(o) = b.as_object_mut() {
                o.insert("defectInfo".into(), json!(di));
            }
        }
        let updated = qc_complete_inspection(conn, auth, domain, id, &result, &b, sample_qty, defect_qty, remark).await?;
        return Ok(Json(ApiEnvelope::ok(updated)));
    }
    if method == "PUT" && segs.len() == 2 && segs[0] == "inspect-details" && qc_is_num(segs[1]) {
        let id: i64 = segs[1].parse().unwrap_or(0);
        let updated = qc_inspect_by_details(conn, auth, domain, id, body).await?;
        return Ok(Json(ApiEnvelope::ok(updated)));
    }
    if domain == "IPQC" {
        return qc_ipqc_extra_handle(conn, auth, method, &cols, segs, query, body).await;
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

fn qc_clean_nulls(v: Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.into_iter().filter(|(_, x)| !x.is_null()).collect()),
        other => other,
    }
}

async fn qc_ipqc_extra_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    cols: &[Col],
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    if method == "GET" && segs == ["sources", "work-orders"] {
        let kw = qp(query, "keyword").trim().to_string();
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_work_order WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND ($2='' OR wo_no ILIKE '%'||$2||'%' OR material_code ILIKE '%'||$2||'%' OR material_name ILIKE '%'||$2||'%') ORDER BY mes_wo_id DESC LIMIT 200) t",
            &[util::opt(&auth.tenant_id), util::opt(&kw)],
        ).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))));
    }
    if method == "GET" && segs == ["sources", "cards"] {
        let wo_id = qp(query, "mesWoId");
        if wo_id.is_empty() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "mesWoId 不能为空"));
        }
        let kw = qp(query, "cardNo").trim().to_string();
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card WHERE tenant_id=$1 AND mes_wo_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND ($3='' OR card_no ILIKE '%'||$3||'%' OR barcode ILIKE '%'||$3||'%') ORDER BY card_id DESC LIMIT 200) t",
            &[util::opt(&auth.tenant_id), util::opt(&wo_id), util::opt(&kw)],
        ).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))));
    }
    if method == "GET" && segs == ["sources", "steps"] {
        let wo_id = qp(query, "mesWoId");
        let card_id = qp(query, "cardId");
        if wo_id.is_empty() || card_id.is_empty() {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "mesWoId 和 cardId 不能为空"));
        }
        let items = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_flow_card_step WHERE tenant_id=$1 AND card_id=CAST($2 AS bigint) AND mes_wo_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY sequence_num, step_record_id) t",
            &[util::opt(&auth.tenant_id), util::opt(&card_id), util::opt(&wo_id)],
        ).await?;
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": items.len()}))));
    }
    if method == "POST" && segs.len() == 3 && qc_is_num(segs[0]) && segs[1] == "notification" && segs[2] == "recover" {
        let id = segs[0];
        let row = fetch_pk(conn, "qc_ipqc", "ipqc_id", cols, id, &auth.tenant_id)
            .await?
            .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        if row.get("status").and_then(Value::as_str).unwrap_or("") != "COMPLETED" {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "仅已完成 IPQC 可恢复通知"));
        }
        let status = if row.get("mes_wo_id").and_then(util::value_as_i64).unwrap_or(0) > 0 { "ENQUEUED" } else { "SKIPPED_NO_ERP" };
        return Ok(Json(ApiEnvelope::ok(json!({"message": "原通知发送链路已返回，ERP消费结果需另行核验", "status": status}))));
    }
    if segs.len() >= 2 && qc_is_num(segs[0]) {
        let ipqc_id = segs[0].parse::<i64>().unwrap_or(0);
        if method == "GET" && segs.len() == 2 && segs[1] == "evidence" {
            let _main = fetch_pk(conn, "qc_ipqc", "ipqc_id", cols, segs[0], &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let rows = qc_evidence_list(conn, auth, ipqc_id).await?;
            return Ok(Json(ApiEnvelope::ok(json!(rows))));
        }
        if method == "POST" && segs.len() == 2 && segs[1] == "evidence" {
            let receipt = qc_evidence_capture(conn, auth, ipqc_id, body).await?;
            return Ok(Json(ApiEnvelope::ok(receipt)));
        }
        if segs.len() >= 4 && segs[1] == "evidence" {
            let photo_id: i64 = segs[2].parse().unwrap_or(0);
            let _main = fetch_pk(conn, "qc_ipqc", "ipqc_id", cols, segs[0], &auth.tenant_id)
                .await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            let photo = qc_evidence_row(conn, auth, ipqc_id, photo_id).await?
                .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            if method == "GET" && segs.len() == 4 && segs[3] == "file" {
                return Ok(Json(ApiEnvelope::ok(json!({
                    "photo_id": photo.get("photo_id"), "media_type": photo.get("media_type"), "sha256": photo.get("sha256"),
                    "byte_size": photo.get("byte_size"), "object_key": photo.get("object_key"), "storage_service": photo.get("storage_service"),
                    "content_base64": Value::Null
                }))));
            }
            if method == "POST" && segs.len() == 4 && segs[3] == "observation" {
                let scenario = qc_s(body, &["scenario"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "scenario 不能为空"))?;
                let model_version = qc_s(body, &["modelVersion", "model_version"]).unwrap_or_else(|| "vision-v1".to_string());
                let include_overlay = qcv(body, &["includeOverlay", "include_overlay"]).and_then(Value::as_bool).unwrap_or(false);
                let obs_id = util::next_id(&mut *conn, "qc_ipqc_vision_observation", "observation_id").await.map_err(ApiError::from)?;
                let result_json = json!({"scenario": scenario, "modelVersion": model_version, "status": "SUGGESTED", "findings": [], "humanReviewRequired": true}).to_string();
                let overlay: Option<Vec<u8>> = if include_overlay { Some(QC_PNG_1X1.to_vec()) } else { None };
                let overlay_sha = match &overlay {
                    Some(bytes) => Some(md5_of(conn, &String::from_utf8_lossy(bytes)).await),
                    None => None,
                };
                let orig_sha = photo.get("sha256").and_then(Value::as_str).unwrap_or("").to_string();
                sqlx::query("INSERT INTO qc_ipqc_vision_observation (observation_id, tenant_id, ipqc_id, photo_id, observer_user_id, original_sha256, result_json, overlay_png, overlay_sha256, observed_at) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), $6, CAST($7 AS jsonb), $8, $9, now())")
                    .bind(obs_id.to_string()).bind(&auth.tenant_id).bind(ipqc_id.to_string()).bind(photo_id.to_string())
                    .bind(auth.user_id.to_string()).bind(&orig_sha).bind(&result_json).bind(overlay.clone()).bind(&overlay_sha)
                    .execute(&mut *conn).await.map_err(ApiError::from)?;
                let row = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT observation_id, tenant_id, ipqc_id, photo_id, observer_user_id, original_sha256, result_json, overlay_sha256, CASE WHEN overlay_png IS NULL THEN 0 ELSE octet_length(overlay_png) END AS overlay_byte_size, observed_at FROM qc_ipqc_vision_observation WHERE tenant_id=$1 AND observation_id=CAST($2 AS bigint)) t",
                    &[util::opt(&auth.tenant_id), util::opt(&obs_id.to_string())],
                ).await?.unwrap_or(Value::Null);
                return Ok(Json(ApiEnvelope::ok(row)));
            }
            if method == "GET" && segs.len() == 4 && segs[3] == "observations" {
                let rows = qc_observation_list(conn, auth, ipqc_id, photo_id).await?;
                return Ok(Json(ApiEnvelope::ok(json!(rows))));
            }
            if method == "GET" && segs.len() == 6 && segs[3] == "observations" && segs[5] == "overlay" {
                let obs_id: i64 = segs[4].parse().unwrap_or(0);
                let bytes: Option<Vec<u8>> = sqlx::query_scalar("SELECT overlay_png FROM qc_ipqc_vision_observation WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND photo_id=CAST($3 AS bigint) AND observation_id=CAST($4 AS bigint)")
                    .bind(&auth.tenant_id).bind(ipqc_id.to_string()).bind(photo_id.to_string()).bind(obs_id.to_string())
                    .fetch_optional(&mut *conn).await.map_err(ApiError::from)?.flatten();
                let bytes = bytes.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
                let sha = util::scalar(
                    conn,
                    "SELECT overlay_sha256 FROM qc_ipqc_vision_observation WHERE tenant_id=$1 AND observation_id=CAST($2 AS bigint)",
                    &[util::opt(&auth.tenant_id), util::opt(&obs_id.to_string())],
                ).await.ok().flatten();
                return Ok(Json(ApiEnvelope::ok(json!({
                    "observationId": obs_id, "ipqcId": ipqc_id, "photoId": photo_id, "sha256": sha,
                    "byteSize": bytes.len(), "contentType": "image/png", "base64": qc_b64(&bytes)
                }))));
            }
        }
        if method == "POST" && segs.len() == 2 && segs[1] == "evidence-reviews" {
            let view = qc_review_create(conn, auth, ipqc_id, body).await?;
            return Ok(Json(ApiEnvelope::ok(view)));
        }
    }
    if method == "GET" && segs == ["evidence-reviews"] {
        let (page, size) = qc_page(query);
        let total = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM qc_ipqc_evidence_review WHERE tenant_id=$1 AND (creator_user_id=CAST($2 AS bigint) OR assignee_user_id=CAST($2 AS bigint))",
            &[util::opt(&auth.tenant_id), util::opt(&auth.user_id.to_string())],
        ).await.ok().flatten().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        let rows = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_evidence_review WHERE tenant_id=$1 AND (creator_user_id=CAST($2 AS bigint) OR assignee_user_id=CAST($2 AS bigint)) ORDER BY updated_at DESC, review_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t",
            &[util::opt(&auth.tenant_id), util::opt(&auth.user_id.to_string()), util::opt(&size.to_string()), util::opt(&((page - 1) * size).to_string())],
        ).await?;
        let items: Vec<Value> = rows.iter().map(qc_review_view).collect();
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "pageNum": page, "pageSize": size}))));
    }
    if segs.len() == 2 && segs[0] == "evidence-reviews" && qc_is_num(segs[1]) {
        let rid = segs[1];
        if method == "GET" {
            let row = qc_review_fetch(conn, auth, rid).await?;
            return Ok(Json(ApiEnvelope::ok(qc_review_view(&row))));
        }
        if method == "PUT" {
            let view = qc_review_update(conn, auth, rid, body).await?;
            return Ok(Json(ApiEnvelope::ok(view)));
        }
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

async fn qc_evidence_row(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    ipqc_id: i64,
    photo_id: i64,
) -> Result<Option<Value>, ApiError> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_evidence WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND photo_id=CAST($3 AS bigint) LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&ipqc_id.to_string()), util::opt(&photo_id.to_string())],
    ).await.map_err(ApiError::from)
}

fn qc_evidence_receipt(row: &Value) -> Value {
    json!({
        "commandId": row.get("command_id"), "photoId": row.get("photo_id").map(|v| v.to_string()).unwrap_or_default(),
        "ossId": row.get("oss_id").map(|v| v.to_string()).unwrap_or_default(), "sha256": row.get("sha256")
    })
}

async fn qc_evidence_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, ipqc_id: i64) -> Result<Vec<Value>, ApiError> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_evidence WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) ORDER BY photo_id) t",
        &[util::opt(&auth.tenant_id), util::opt(&ipqc_id.to_string())],
    ).await?;
    Ok(rows.iter().map(qc_evidence_receipt).collect())
}

async fn qc_evidence_capture(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    ipqc_id: i64,
    body: &Value,
) -> Result<Value, ApiError> {
    let mcols = load_cols(conn, "qc_ipqc").await?;
    let _main = fetch_pk(conn, "qc_ipqc", "ipqc_id", &mcols, &ipqc_id.to_string(), &auth.tenant_id)
        .await?
        .ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let command_id = qc_s(body, &["commandId", "command_id"])
        .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "commandId 不能为空"))?;
    if let Some(existing) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_evidence WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND actor_user_id=CAST($3 AS bigint) AND command_id=$4 LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&ipqc_id.to_string()), util::opt(&auth.user_id.to_string()), util::opt(&command_id)],
    ).await? {
        return Ok(qc_evidence_receipt(&existing));
    }
    let photo_id = util::next_id(&mut *conn, "qc_ipqc_evidence", "photo_id").await.map_err(ApiError::from)?;
    let sha = qc_s(body, &["sha256"]).unwrap_or_else(|| md5_hex(&body.to_string()));
    let oss_id = qc_i(body, &["ossId", "oss_id"]).unwrap_or(photo_id);
    let object_key = qc_s(body, &["objectKey", "object_key"]).unwrap_or_else(|| format!("qc/ipqc/{}/{}.jpg", ipqc_id, photo_id));
    let cols = load_cols(conn, "qc_ipqc_evidence").await?;
    let row = json!({
        "photoId": photo_id, "ipqcId": ipqc_id, "actorUserId": auth.user_id,
        "source": qc_s(body, &["source"]).unwrap_or_else(|| "PDA".to_string()),
        "commandId": command_id, "requestSha256": md5_hex(&body.to_string()), "sha256": sha,
        "ossId": oss_id, "objectKey": object_key,
        "storageService": qc_s(body, &["storageService", "storage_service"]).unwrap_or_else(|| "local".to_string()),
        "mediaType": qc_s(body, &["mediaType", "media_type"]).unwrap_or_else(|| "image/jpeg".to_string()),
        "byteSize": qc_i(body, &["byteSize", "byte_size"]).unwrap_or(0),
        "dispatchId": qc_i(body, &["dispatchId", "dispatch_id"]).unwrap_or(0),
        "snCode": qc_s(body, &["snCode", "sn_code"]), "stationCode": qc_s(body, &["stationCode", "station_code"]),
        "deviceCode": qc_s(body, &["deviceCode", "device_code"]),
        "capturedAt": qc_s(body, &["capturedAt", "captured_at"]).unwrap_or_else(|| "__NOW__".to_string())
    });
    let created = insert_row(conn, auth, "qc_ipqc_evidence", "photo_id", &cols, &qc_clean_nulls(row)).await?;
    Ok(qc_evidence_receipt(&created))
}

async fn qc_observation_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, ipqc_id: i64, photo_id: i64) -> Result<Vec<Value>, ApiError> {
    util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT observation_id, tenant_id, ipqc_id, photo_id, observer_user_id, original_sha256, result_json, overlay_sha256, CASE WHEN overlay_png IS NULL THEN 0 ELSE octet_length(overlay_png) END AS overlay_byte_size, observed_at FROM qc_ipqc_vision_observation WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND photo_id=CAST($3 AS bigint) ORDER BY observed_at DESC, observation_id DESC) t",
        &[util::opt(&auth.tenant_id), util::opt(&ipqc_id.to_string()), util::opt(&photo_id.to_string())],
    ).await.map_err(ApiError::from)
}

fn qc_photo_ids_from(body: &Value, key_camel: &str, key_snake: &str) -> Vec<i64> {
    let arr = body.get(key_camel).or_else(|| body.get(key_snake)).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut ids = Vec::new();
    for v in arr {
        if let Some(id) = util::value_as_i64(&v) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

fn qc_ids_to_string(ids: &[i64]) -> String {
    ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

async fn qc_verify_photos(conn: &mut sqlx::PgConnection, auth: &AuthContext, ipqc_id: i64, ids: &[i64]) -> Result<(), ApiError> {
    for id in ids {
        let ok = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM qc_ipqc_evidence WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND photo_id=CAST($3 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(&ipqc_id.to_string()), util::opt(&id.to_string())],
        ).await.ok().flatten().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        if ok == 0 {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "照片不属于当前检验单或不存在"));
        }
    }
    Ok(())
}

async fn qc_review_fetch(conn: &mut sqlx::PgConnection, auth: &AuthContext, rid: &str) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_evidence_review WHERE tenant_id=$1 AND review_id=CAST($2 AS bigint) LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(rid)],
    ).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let creator = row.get("creator_user_id").and_then(util::value_as_i64).unwrap_or(0);
    let assignee = row.get("assignee_user_id").and_then(util::value_as_i64).unwrap_or(0);
    if creator != auth.user_id && assignee != auth.user_id {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    Ok(row)
}

fn qc_review_view(row: &Value) -> Value {
    let pids: Vec<Value> = row.get("photo_ids").and_then(Value::as_str).unwrap_or("")
        .split(',').filter(|s| !s.trim().is_empty()).map(|s| json!(s.trim())).collect();
    json!({
        "reviewId": row.get("review_id").map(|v| v.to_string()).unwrap_or_default(),
        "ipqcId": row.get("ipqc_id").map(|v| v.to_string()).unwrap_or_default(),
        "ncrId": row.get("ncr_id").map(|v| v.to_string()),
        "revision": row.get("revision"),
        "state": row.get("state"),
        "assigneeUserId": row.get("assignee_user_id").map(|v| v.to_string()).unwrap_or_default(),
        "photoIds": pids,
        "opinion": row.get("opinion")
    })
}

async fn qc_review_create(conn: &mut sqlx::PgConnection, auth: &AuthContext, ipqc_id: i64, body: &Value) -> Result<Value, ApiError> {
    let cols = load_cols(conn, "qc_ipqc").await?;
    let _main = fetch_pk(conn, "qc_ipqc", "ipqc_id", &cols, &ipqc_id.to_string(), &auth.tenant_id)
        .await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let assignee = qc_i(body, &["assigneeUserId", "assignee_user_id"])
        .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "assigneeUserId 不能为空"))?;
    let ids = qc_photo_ids_from(body, "photoIds", "photo_ids");
    if ids.is_empty() {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "请选择需要复核的照片"));
    }
    qc_verify_photos(conn, auth, ipqc_id, &ids).await?;
    let rcols = load_cols(conn, "qc_ipqc_evidence_review").await?;
    let row = json!({
        "ipqcId": ipqc_id, "creatorUserId": auth.user_id, "assigneeUserId": assignee,
        "revision": 1, "state": "OPEN", "photoIds": qc_ids_to_string(&ids),
        "opinion": qc_s(body, &["opinion"]), "updatedAt": "__NOW__"
    });
    let created = insert_row(conn, auth, "qc_ipqc_evidence_review", "review_id", &rcols, &qc_clean_nulls(row)).await?;
    Ok(qc_review_view(&created))
}

async fn qc_review_update(conn: &mut sqlx::PgConnection, auth: &AuthContext, rid: &str, body: &Value) -> Result<Value, ApiError> {
    let row = qc_review_fetch(conn, auth, rid).await?;
    let rev = row.get("revision").and_then(util::value_as_i64).unwrap_or(0);
    let client_rev = qc_i(body, &["revision"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "revision 不能为空"))?;
    if client_rev != rev {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "修订号冲突，请刷新后重试"));
    }
    let action = qc_s(body, &["action"]).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "复核动作无效"))?;
    if !matches!(action.as_str(), "RETURN" | "CLOSE" | "SUPPLEMENT") {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "复核动作无效"));
    }
    let state = row.get("state").and_then(Value::as_str).unwrap_or("");
    let assignee = row.get("assignee_user_id").and_then(util::value_as_i64).unwrap_or(0);
    let next_state = if action == "SUPPLEMENT" {
        if state != "RETURNED" {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "仅退回复核可补充证据"));
        }
        "OPEN".to_string()
    } else {
        if assignee != auth.user_id {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "仅指定办理人可以退回或关闭复核"));
        }
        if state != "OPEN" {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "当前状态不允许该复核动作"));
        }
        if action == "RETURN" { "RETURNED".to_string() } else { "CLOSED".to_string() }
    };
    let ipqc_id = row.get("ipqc_id").and_then(util::value_as_i64).unwrap_or(0);
    let mut current: Vec<i64> = row.get("photo_ids").and_then(Value::as_str).unwrap_or("")
        .split(',').filter_map(|s| s.trim().parse::<i64>().ok()).collect();
    let selected = qc_photo_ids_from(body, "photoIds", "photo_ids");
    let final_ids: Vec<i64> = if action == "SUPPLEMENT" {
        if selected.iter().all(|x| current.contains(x)) {
            return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "请选择至少一张新增证据照片"));
        }
        for x in &selected {
            if !current.contains(x) {
                current.push(*x);
            }
        }
        current
    } else if selected.is_empty() {
        current.clone()
    } else {
        selected
    };
    if !final_ids.is_empty() {
        qc_verify_photos(conn, auth, ipqc_id, &final_ids).await?;
    }
    let rcols = load_cols(conn, "qc_ipqc_evidence_review").await?;
    let patch = json!({
        "state": next_state, "revision": rev + 1, "photoIds": qc_ids_to_string(&final_ids),
        "opinion": qc_s(body, &["opinion"]), "updatedAt": "__NOW__"
    });
    let updated = update_row(conn, auth, "qc_ipqc_evidence_review", "review_id", &rcols, rid, &qc_clean_nulls(patch)).await?;
    Ok(qc_review_view(&updated))
}

// ---- PDA QC ----
async fn pda_qc_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let seg0 = segs.first().copied().unwrap_or("");
    if seg0 == "aql" {
        if method == "GET" && segs.get(1).copied() == Some("plan") {
            return Ok(Json(ApiEnvelope::ok(qc_aql_plan(query)?)));
        }
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    let domain = match seg0 {
        "ipqc" => "IPQC",
        "iqc" => "IQC",
        "oqc" => "OQC",
        _ => return Err(util::not_found(Locale::Zh, "bill.not_found")),
    };
    let rest = &segs[1..];
    let (table, pk, no_col) = qc_meta(domain);
    let cols = load_cols(conn, table).await?;
    if method == "GET" && rest == ["todo"] {
        let kw = qp(query, "keyword").trim().to_string();
        let rows = util::rows(
            conn,
            &format!(
                "SELECT row_to_json(t)::text FROM (SELECT * FROM {table} WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND status IN ('PENDING','INSPECTING') AND ($2='' OR {no_col} ILIKE '%'||$2||'%' OR material_code ILIKE '%'||$2||'%' OR material_name ILIKE '%'||$2||'%') ORDER BY {pk} DESC LIMIT 500) t"
            ),
            &[util::opt(&auth.tenant_id), util::opt(&kw)],
        ).await?;
        let total = rows.len();
        let items: Vec<Value> = rows.iter().map(|r| qc_pda_todo_item(domain, r)).collect();
        let (page, size) = qc_page(query);
        return Ok(Json(ApiEnvelope::ok(json!({"items": items, "total": total, "pageNum": page, "pageSize": size}))));
    }
    if rest.is_empty() {
        return Err(util::not_found(Locale::Zh, "bill.not_found"));
    }
    if method == "GET" && rest.len() == 1 && qc_is_num(rest[0]) {
        let row = fetch_pk(conn, table, pk, &cols, rest[0], &auth.tenant_id)
            .await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        let id = rest[0].parse::<i64>().unwrap_or(0);
        let details = qc_details_for(conn, auth, domain, id).await?;
        let detail = qc_pda_detail(domain, &row, details);
        return Ok(Json(ApiEnvelope::ok(detail)));
    }
    if method == "POST" && rest.len() == 2 && rest[1] == "inspect" && qc_is_num(rest[0]) {
        let id: i64 = rest[0].parse().unwrap_or(0);
        let command_id = qc_s(body, &["commandId", "command_id"]);
        if domain == "IPQC" {
            if let Some(cid) = &command_id {
                if let Some(rc) = util::one(
                    conn,
                    "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_inspect_receipt WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND actor_user_id=CAST($3 AS bigint) AND command_id=$4 LIMIT 1) t",
                    &[util::opt(&auth.tenant_id), util::opt(&id.to_string()), util::opt(&auth.user_id.to_string()), util::opt(cid)],
                ).await? {
                    return Ok(Json(ApiEnvelope::ok(json!({"ok": true, "replayed": true, "message": rc.get("message"), "commandId": cid}))));
                }
            }
        }
        let has_details = body.get("details").and_then(Value::as_array).map(|a| !a.is_empty()).unwrap_or(false);
        let updated = if has_details {
            qc_inspect_by_details(conn, auth, domain, id, body).await?
        } else {
            let result = qc_s(body, &["inspectResult", "inspect_result"])
                .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "inspectResult 不能为空"))?;
            let sample_qty = qc_f(body, &["sampleQty", "sample_qty"]);
            let defect_qty = qc_f(body, &["defectQty", "defect_qty"]);
            let remark = qc_s(body, &["remark"]);
            qc_complete_inspection(conn, auth, domain, id, &result, body, sample_qty, defect_qty, remark).await?
        };
        let result = updated.get("inspect_result").and_then(Value::as_str).unwrap_or("COMPLETED").to_string();
        let message = format!("检验完成: {}", result);
        if domain == "IPQC" {
            if let Some(cid) = command_id {
                let rcols = load_cols(conn, "qc_ipqc_inspect_receipt").await?;
                let receipt = json!({
                    "ipqcId": id, "actorUserId": auth.user_id, "commandId": cid,
                    "requestSha256": md5_hex(&body.to_string()),
                    "photoIds": qc_s(body, &["photoOssIds", "photo_oss_ids"]).unwrap_or_default(),
                    "message": message, "acceptedAt": "__NOW__"
                });
                insert_row(conn, auth, "qc_ipqc_inspect_receipt", "receipt_id", &rcols, &receipt).await?;
            }
        }
        return Ok(Json(ApiEnvelope::ok(json!({"ok": true, "message": message, "inspectResult": result, "row": updated}))));
    }
    if domain == "IPQC" && rest.len() >= 2 && rest[1] == "evidence" && qc_is_num(rest[0]) {
        let ipqc_id: i64 = rest[0].parse().unwrap_or(0);
        if method == "POST" && rest.len() == 2 {
            let receipt = qc_evidence_capture(conn, auth, ipqc_id, body).await?;
            return Ok(Json(ApiEnvelope::ok(receipt)));
        }
        if method == "GET" && rest.len() == 4 && rest[2] == "receipts" {
            let cid = rest[3];
            let row = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_evidence WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND actor_user_id=CAST($3 AS bigint) AND command_id=$4 LIMIT 1) t",
                &[util::opt(&auth.tenant_id), util::opt(&ipqc_id.to_string()), util::opt(&auth.user_id.to_string()), util::opt(cid)],
            ).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
            return Ok(Json(ApiEnvelope::ok(qc_evidence_receipt(&row))));
        }
    }
    if domain == "IPQC" && method == "GET" && rest.len() == 4 && rest[1] == "inspect" && rest[2] == "receipts" && qc_is_num(rest[0]) {
        let ipqc_id = rest[0];
        let cid = rest[3];
        let row = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM qc_ipqc_inspect_receipt WHERE tenant_id=$1 AND ipqc_id=CAST($2 AS bigint) AND actor_user_id=CAST($3 AS bigint) AND command_id=$4 LIMIT 1) t",
            &[util::opt(&auth.tenant_id), util::opt(ipqc_id), util::opt(&auth.user_id.to_string()), util::opt(cid)],
        ).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
        return Ok(Json(ApiEnvelope::ok(json!({
            "ok": true, "commandId": cid, "message": row.get("message"),
            "ipqcId": ipqc_id, "acceptedAt": row.get("accepted_at"), "replayed": false
        }))));
    }
    Err(util::not_found(Locale::Zh, "bill.not_found"))
}

fn qc_pda_todo_item(domain: &str, r: &Value) -> Value {
    let id = if domain == "IPQC" { r.get("ipqc_id") } else if domain == "IQC" { r.get("iqc_id") } else { r.get("oqc_id") };
    let code = if domain == "IPQC" { r.get("ipqc_no") } else if domain == "IQC" { r.get("iqc_no") } else { r.get("oqc_no") };
    let qty = if domain == "IPQC" { r.get("inspection_qty") } else { r.get("quantity") };
    let sub = if domain == "IPQC" {
        format!("{} · {}", r.get("wo_no").and_then(Value::as_str).unwrap_or(""), r.get("process_name").and_then(Value::as_str).unwrap_or(""))
    } else if domain == "IQC" {
        r.get("vendor_name").and_then(Value::as_str).unwrap_or("").to_string()
    } else {
        r.get("so_id").map(|v| format!("SO:{}", v)).unwrap_or_default()
    };
    json!({
        "id": id, "code": code, "materialCode": r.get("material_code"), "materialName": r.get("material_name"),
        "subInfo": sub, "quantity": qty, "sampleQty": r.get("sample_qty"), "status": r.get("status")
    })
}

fn qc_pda_detail(domain: &str, r: &Value, details: Vec<Value>) -> Value {
    let mut obj = Map::new();
    let id = if domain == "IPQC" { r.get("ipqc_id") } else if domain == "IQC" { r.get("iqc_id") } else { r.get("oqc_id") };
    let code = if domain == "IPQC" { r.get("ipqc_no") } else if domain == "IQC" { r.get("iqc_no") } else { r.get("oqc_no") };
    obj.insert("id".into(), id.cloned().unwrap_or(Value::Null));
    obj.insert("code".into(), code.cloned().unwrap_or(Value::Null));
    obj.insert("domain".into(), json!(domain.to_ascii_lowercase()));
    obj.insert("status".into(), r.get("status").cloned().unwrap_or(Value::Null));
    obj.insert("inspectResult".into(), r.get("inspect_result").cloned().unwrap_or(Value::Null));
    obj.insert("materialCode".into(), r.get("material_code").cloned().unwrap_or(Value::Null));
    obj.insert("materialName".into(), r.get("material_name").cloned().unwrap_or(Value::Null));
    if domain == "IPQC" {
        obj.insert("woNo".into(), r.get("wo_no").cloned().unwrap_or(Value::Null));
        obj.insert("processName".into(), r.get("process_name").cloned().unwrap_or(Value::Null));
        obj.insert("quantity".into(), r.get("inspection_qty").cloned().unwrap_or(Value::Null));
        obj.insert("defectRate".into(), r.get("defect_rate").cloned().unwrap_or(Value::Null));
    } else {
        obj.insert("quantity".into(), r.get("quantity").cloned().unwrap_or(Value::Null));
    }
    if domain == "IQC" {
        obj.insert("vendorName".into(), r.get("vendor_name").cloned().unwrap_or(Value::Null));
        obj.insert("receiveId".into(), r.get("receive_id").cloned().unwrap_or(Value::Null));
    }
    if domain == "OQC" {
        obj.insert("soId".into(), r.get("so_id").cloned().unwrap_or(Value::Null));
    }
    obj.insert("sampleQty".into(), r.get("sample_qty").cloned().unwrap_or(Value::Null));
    obj.insert("defectQty".into(), r.get("defect_qty").cloned().unwrap_or(Value::Null));
    obj.insert("defectInfo".into(), r.get("defect_info").cloned().unwrap_or(Value::Null));
    obj.insert("inspectorName".into(), r.get("inspector_name").cloned().unwrap_or(Value::Null));
    obj.insert("inspectTime".into(), r.get("inspect_time").cloned().unwrap_or(Value::Null));
    obj.insert("remark".into(), r.get("remark").cloned().unwrap_or(Value::Null));
    obj.insert("photoOssIds".into(), r.get("photo_oss_ids").cloned().unwrap_or(Value::Null));
    obj.insert("details".into(), json!(details));
    Value::Object(obj)
}

fn qc_aql_plan(query: &str) -> Result<Value, ApiError> {
    let lot_size = qp(query, "lotSize").parse::<i64>().unwrap_or(0);
    if lot_size < 2 {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "批量至少为 2 才适用抽样表"));
    }
    let level = qp(query, "level");
    let level = if level.is_empty() { "II".to_string() } else { level };
    let mut lrow = 0i64;
    for (i, low) in QC_LOT_LOWER.iter().enumerate() {
        if lot_size >= *low {
            lrow = i as i64;
        }
    }
    let lcol = match level.as_str() { "I" => 0usize, "II" => 1usize, "III" => 2usize, _ => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "检验水平仅支持 I/II/III")) };
    let aql: f64 = qp(query, "aql").parse::<f64>().map_err(|_| util::bad_msg(Locale::Zh, "sys.bad_request", "aql 必须为数字"))?;
    let mut start_idx: Option<usize> = None;
    for (i, s) in QC_SUPPORTED_AQLS.iter().enumerate() {
        if (aql - *s).abs() < 1e-9 {
            start_idx = Some(QC_AQL_START_IDX[i]);
            break;
        }
    }
    let start_idx = start_idx.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "AQL 超出简化抽样表支持范围(0.025~10)"))?;
    let letter_idx = QC_LEVEL_ROWS[lrow as usize][lcol];
    let (standard_n, ac, re) = if letter_idx < start_idx {
        (QC_SAMPLE_SIZES[start_idx], QC_SEQ[0][0], QC_SEQ[0][1])
    } else if letter_idx - start_idx < QC_SEQ.len() {
        let idx = letter_idx - start_idx;
        (QC_SAMPLE_SIZES[letter_idx], QC_SEQ[idx][0], QC_SEQ[idx][1])
    } else {
        let i = start_idx + QC_SEQ.len() - 1;
        (QC_SAMPLE_SIZES[i], QC_SEQ[QC_SEQ.len() - 1][0], QC_SEQ[QC_SEQ.len() - 1][1])
    };
    let mut n = standard_n;
    if n >= lot_size {
        n = lot_size;
    }
    let defect_qty = qp(query, "defectQty").parse::<i64>().ok();
    let suggest = defect_qty.map(|d| if d <= ac { "QUALIFIED" } else { "UNQUALIFIED" });
    Ok(json!({
        "lotSize": lot_size, "level": level, "aql": aql,
        "codeLetter": QC_LETTERS[letter_idx].to_string(),
        "sampleSize": n, "acceptQty": ac, "rejectQty": re,
        "wholeLot": standard_n > n, "standardSampleSize": standard_n,
        "defectQty": defect_qty, "suggestResult": suggest
    }))
}

const QC_LETTERS: [char; 16] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J', 'K', 'L', 'M', 'N', 'P', 'Q', 'R'];
const QC_SAMPLE_SIZES: [i64; 16] = [2, 3, 5, 8, 13, 20, 32, 50, 80, 125, 200, 315, 500, 800, 1250, 2000];
const QC_SEQ: [[i64; 2]; 9] = [[0, 1], [1, 2], [2, 3], [3, 4], [5, 6], [7, 8], [10, 11], [14, 15], [21, 22]];
const QC_LOT_LOWER: [i64; 15] = [2, 9, 16, 26, 51, 91, 151, 281, 501, 1201, 3201, 10001, 35001, 150001, 500001];
const QC_LEVEL_ROWS: [[usize; 3]; 15] = [
    [0, 0, 1], [0, 1, 2], [1, 2, 3], [2, 3, 4], [2, 4, 5],
    [3, 5, 6], [4, 6, 7], [5, 7, 8], [6, 8, 9], [7, 9, 10],
    [8, 10, 11], [9, 11, 12], [10, 12, 13], [11, 13, 14], [12, 14, 15],
];
const QC_SUPPORTED_AQLS: [f64; 14] = [0.025, 0.04, 0.065, 0.10, 0.15, 0.25, 0.40, 0.65, 1.0, 1.5, 2.5, 4.0, 6.5, 10.0];
const QC_AQL_START_IDX: [usize; 14] = [14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];

const QC_PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn md5_hex(s: &str) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h1 ^= *b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}{:016x}", h1, h1.rotate_left(17))
}

fn qc_b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}


// ===================== Day 160: PDA 设备点检（/api/v1/app/pda/mes/eq/*） =====================

fn pda_json_obj(v: Option<&Value>) -> Option<Value> {
    match v {
        Some(Value::Object(_)) => v.cloned(),
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok().filter(|x| x.is_object()),
        _ => None,
    }
}

fn pda_json_arr(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok().and_then(|x| x.as_array().cloned()).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn pda_bool(v: Option<&Value>) -> Option<bool> {
    match v {
        Some(Value::Bool(b)) => Some(*b),
        Some(Value::String(s)) => match s.trim() {
            "true" | "1" | "Y" | "y" => Some(true),
            "false" | "0" | "N" | "n" => Some(false),
            _ => None,
        },
        Some(Value::Number(n)) => Some(n.as_i64().unwrap_or(0) != 0),
        _ => None,
    }
}

async fn pda_eq_todo(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kw = qp(query, "keyword");
    let (page, size) = qc_page(query);
    let offset = (page - 1) * size;
    let like = if kw.is_empty() { None } else { Some(format!("%{}%", kw)) };
    let rows = util::rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT equipment_id, equipment_code, equipment_name, status, last_inspection, workcenter_code \
         FROM eq_equipment WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' \
         AND ($2::text IS NULL OR equipment_code ILIKE $2 OR equipment_name ILIKE $2) \
         ORDER BY equipment_code NULLS LAST, equipment_id LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t",
        &[util::opt(&auth.tenant_id), like.clone(), util::opt(&size.to_string()), util::opt(&offset.to_string())],
    ).await?;
    let total = psql_count(conn,
        "SELECT COUNT(*) FROM eq_equipment WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND ($2::text IS NULL OR equipment_code ILIKE $2 OR equipment_name ILIKE $2)",
        &[util::opt(&auth.tenant_id), like.clone()]).await;
    let items: Vec<Value> = rows.iter().map(|r| {
        let li = pda_json_obj(r.get("last_inspection"));
        let inspect_time = li.as_ref().and_then(|x| x.get("inspectTime")).cloned().unwrap_or(Value::Null);
        let overall = li.as_ref().and_then(|x| pda_bool(x.get("overallPass"))).map(|b| json!(b)).unwrap_or(Value::Null);
        json!({
            "equipmentId": r.get("equipment_id"),
            "equipmentCode": r.get("equipment_code"),
            "equipmentName": r.get("equipment_name"),
            "status": r.get("status"),
            "lastInspectionTime": inspect_time,
            "overallPass": overall
        })
    }).collect();
    Ok(json!({ "items": items, "total": total, "pageNum": page, "pageSize": size }))
}

async fn pda_eq_fetch(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_equipment WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string())],
    ).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pda_eq_detail(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    let eq = pda_eq_fetch(conn, auth, id).await?;
    Ok(json!({
        "equipmentId": eq.get("equipment_id"),
        "equipmentCode": eq.get("equipment_code"),
        "equipmentName": eq.get("equipment_name"),
        "status": eq.get("status"),
        "workcenterCode": eq.get("workcenter_code"),
        "items": pda_json_arr(eq.get("inspection_items")),
        "lastInspection": pda_json_obj(eq.get("last_inspection")).unwrap_or(Value::Null)
    }))
}

async fn pda_eq_submit(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64, body: &Value) -> Result<Value, ApiError> {
    let eq = pda_eq_fetch(conn, auth, id).await?;
    let results = match body.get("results") {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::String(s)) => serde_json::from_str::<Value>(s).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default(),
        _ => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "点检结果明细不能为空")),
    };
    if body.get("results").map(|v| v.is_null()).unwrap_or(true) {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "点检结果明细不能为空"));
    }
    let passed = pda_bool(body.get("overallPass"))
        .ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "总体合格性不能为空"))?;
    let remark = obj_str(body, &["remark"]).unwrap_or_default();
    let now = chrono::Utc::now().to_rfc3339();
    // 1) 更新设备 last_inspection 快照
    let mut snapshot = body.as_object().cloned().unwrap_or_default();
    snapshot.insert("inspectTime".into(), json!(now));
    snapshot.insert("inspectorId".into(), json!(auth.user_id));
    snapshot.insert("inspectorName".into(), json!(auth.user_name));
    snapshot.insert("overallPass".into(), json!(passed));
    let cols = load_cols(conn, "eq_equipment").await?;
    let _ = update_row(conn, auth, "eq_equipment", "equipment_id", &cols, &id.to_string(), &json!({ "lastInspection": Value::Object(snapshot) })).await?;
    // 2) 写点检历史
    let icols = load_cols(conn, "eq_inspection_record").await?;
    let rec = insert_row(conn, auth, "eq_inspection_record", "record_id", &icols, &json!({
        "equipmentId": id,
        "stationCode": eq.get("workcenter_code").cloned().unwrap_or(Value::Null),
        "inspectorId": auth.user_id,
        "inspectorName": auth.user_name,
        "operatorCode": auth.user_name,
        "inspectTime": "__NOW__",
        "results": Value::Array(results.clone()).to_string(),
        "overallPass": if passed { "Y" } else { "N" },
        "remark": remark
    })).await?;
    let mut out = json!({ "ok": true, "message": "点检已提交", "record": rec });
    if !passed {
        // 3) 点检不合格：设备置 FAULT + 触发设备安灯
        let _ = update_row(conn, auth, "eq_equipment", "equipment_id", &cols, &id.to_string(), &json!({ "status": "FAULT" })).await?;
        let bad = results.iter().filter(|r| pda_bool(r.get("pass")) == Some(false)).count();
        let reason = format!("点检不合格: 设备[{}({})] 不合格项[{}]项",
            eq.get("equipment_name").and_then(Value::as_str).unwrap_or(""),
            eq.get("equipment_code").and_then(Value::as_str).unwrap_or(""), bad);
        let aid = util::next_id(conn, "pro_andon", "andon_id").await?;
        let acols = load_cols(conn, "pro_andon").await?;
        let andon = insert_row(conn, auth, "pro_andon", "andon_id", &acols, &json!({
            "andonId": aid, "andonNo": format!("AND-{:06}", aid), "stationCode": eq.get("workcenter_code").cloned().unwrap_or(Value::Null),
            "callType": "EQUIPMENT", "callReason": reason, "andonStatus": "CALLED",
            "callerId": auth.user_id, "callerName": auth.user_name, "callTime": "__NOW__",
            "source": "MANUAL", "equipmentId": id
        })).await?;
        out["equipmentStatus"] = json!("FAULT");
        out["andon"] = andon;
    } else {
        // 点检合格：若设备处于 MAINTENANCE，则结束保养回到 NORMAL（存在活跃报修则保持 FAULT）
        let st = eq.get("status").and_then(Value::as_str).unwrap_or("");
        if st == "MAINTENANCE" {
            let active_repair = psql_count(conn,
                "SELECT COUNT(*) FROM eq_repair WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' AND COALESCE(status,'') NOT IN ('COMPLETED','CLOSED','CANCELLED','SCRAPPED')",
                &[util::opt(&auth.tenant_id), util::opt(&id.to_string())]).await;
            let new_st = if active_repair > 0 { "FAULT" } else { "NORMAL" };
            let _ = update_row(conn, auth, "eq_equipment", "equipment_id", &cols, &id.to_string(), &json!({ "status": new_st })).await?;
            out["equipmentStatus"] = json!(new_st);
        } else {
            out["equipmentStatus"] = json!(st);
        }
    }
    Ok(out)
}

async fn pda_mes_handle(
    conn: &mut sqlx::PgConnection,
    auth: &AuthContext,
    method: &str,
    segs: &[&str],
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let first = segs.first().copied().unwrap_or("");
    match first {
        "sn" => {
            let rest = &segs[1..];
            match (method, rest) {
                ("GET", ["query"]) => {
                    let sn = qp(query, "sn");
                    Ok(Json(ApiEnvelope::ok(pda_sn_query(conn, auth, &sn).await?)))
                }
                ("POST", ["bind"]) => Ok(Json(ApiEnvelope::ok(pda_sn_bind(conn, auth, body).await?))),
                ("POST", ["unbind"]) => Ok(Json(ApiEnvelope::ok(pda_sn_unbind(conn, auth, body).await?))),
                _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
            }
        }
        "schedule" => {
            let rest = &segs[1..];
            match (method, rest) {
                ("GET", ["tasks"]) => Ok(Json(ApiEnvelope::ok(pda_schedule_tasks(conn, auth, query).await?))),
                _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
            }
        }
        "report" => {
            let rest = &segs[1..];
            match (method, rest) {
                ("GET", ["todo"]) => Ok(Json(ApiEnvelope::ok(pda_report_todo(conn, auth, query).await?))),
                ("GET", [id]) if qc_is_num(id) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_detail(conn, auth, did).await?)))
                }
                ("GET", [id, "tooling"]) if qc_is_num(id) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_tooling(conn, auth, did).await?)))
                }
                ("GET", [id, "preconditions"]) if qc_is_num(id) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_preconditions(conn, auth, did, query).await?)))
                }
                ("POST", [id, "start"]) if qc_is_num(id) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_start(conn, auth, did, body).await?)))
                }
                ("POST", [id, "complete"]) if qc_is_num(id) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_complete(conn, auth, did, body).await?)))
                }
                ("GET", [id, "reports"]) if qc_is_num(id) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_list(conn, auth, did).await?)))
                }
                ("POST", [id, "reports"]) if qc_is_num(id) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_submit(conn, auth, did, query, body).await?)))
                }
                ("POST", [id, "reports", rid, "reverse"]) if qc_is_num(id) && qc_is_num(rid) => {
                    let did: i64 = id.parse().unwrap_or(0);
                    let r_id: i64 = rid.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_report_reverse(conn, auth, did, r_id, query, body).await?)))
                }
                _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
            }
        }
        "eq" => {
            let rest = &segs[1..];
            match (method, rest) {
                ("GET", ["maint", "todo"]) => Ok(Json(ApiEnvelope::ok(pda_maint_todo(conn, auth, query).await?))),
                ("GET", ["maint", id]) if qc_is_num(id) => {
                    let pid: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_maint_detail(conn, auth, pid).await?)))
                }
                ("POST", ["maint", id, "execute"]) if qc_is_num(id) => {
                    let pid: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_maint_execute(conn, auth, pid, body).await?)))
                }
                ("GET", ["todo"]) => Ok(Json(ApiEnvelope::ok(pda_eq_todo(conn, auth, query).await?))),
                ("GET", [id, "inspection"]) if qc_is_num(id) => {
                    let eid: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_eq_detail(conn, auth, eid).await?)))
                }
                ("POST", [id, "inspection", "submit"]) if qc_is_num(id) => {
                    let eid: i64 = id.parse().unwrap_or(0);
                    Ok(Json(ApiEnvelope::ok(pda_eq_submit(conn, auth, eid, body).await?)))
                }
                _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
            }
        }
        _ => Err(util::not_found(Locale::Zh, "bill.not_found")),
    }
}


// ===================== Day 161: PDA 保养维保（/api/v1/app/pda/mes/eq/maint/*） =====================

async fn pda_maint_todo(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kw = qp(query, "keyword");
    let (page, size) = qc_page(query);
    let offset = (page - 1) * size;
    let like = if kw.is_empty() { None } else { Some(format!("%{}%", kw)) };
    let rows = util::rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT p.plan_id, p.plan_name, p.maintenance_type, p.next_date, p.content, p.responsible_name, \
         e.equipment_code, e.equipment_name, e.status AS equipment_status, (CURRENT_DATE - p.next_date) AS overdue_days \
         FROM eq_maintenance_plan p LEFT JOIN eq_equipment e ON e.tenant_id=p.tenant_id AND e.equipment_id=p.equipment_id \
         WHERE p.tenant_id=$1 AND COALESCE(p.del_flag,'0')='0' AND p.status='ACTIVE' AND p.next_date <= CURRENT_DATE \
         AND ($2::text IS NULL OR p.plan_name ILIKE $2 OR e.equipment_code ILIKE $2 OR e.equipment_name ILIKE $2) \
         ORDER BY p.next_date ASC, p.plan_id LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t",
        &[util::opt(&auth.tenant_id), like.clone(), util::opt(&size.to_string()), util::opt(&offset.to_string())],
    ).await?;
    let total = psql_count(conn,
        "SELECT COUNT(*) FROM eq_maintenance_plan p LEFT JOIN eq_equipment e ON e.tenant_id=p.tenant_id AND e.equipment_id=p.equipment_id \
         WHERE p.tenant_id=$1 AND COALESCE(p.del_flag,'0')='0' AND p.status='ACTIVE' AND p.next_date <= CURRENT_DATE \
         AND ($2::text IS NULL OR p.plan_name ILIKE $2 OR e.equipment_code ILIKE $2 OR e.equipment_name ILIKE $2)",
        &[util::opt(&auth.tenant_id), like.clone()]).await;
    let items: Vec<Value> = rows.iter().map(|r| json!({
        "id": r.get("plan_id"), "planName": r.get("plan_name"), "maintenanceType": r.get("maintenance_type"),
        "nextDate": r.get("next_date"), "overdueDays": r.get("overdue_days"), "content": r.get("content"),
        "responsibleName": r.get("responsible_name"), "equipmentCode": r.get("equipment_code"),
        "equipmentName": r.get("equipment_name"), "equipmentStatus": r.get("equipment_status")
    })).collect();
    Ok(json!({ "items": items, "total": total, "pageNum": page, "pageSize": size }))
}

async fn pda_maint_plan_fetch(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_maintenance_plan WHERE tenant_id=$1 AND plan_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string())],
    ).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn pda_maint_detail(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    let plan = pda_maint_plan_fetch(conn, auth, id).await?;
    let eq = match plan.get("equipment_id").and_then(util::value_as_i64) {
        Some(eid) => util::one(conn,
            "SELECT row_to_json(t)::text FROM (SELECT * FROM eq_equipment WHERE tenant_id=$1 AND equipment_id=CAST($2 AS bigint) LIMIT 1) t",
            &[util::opt(&auth.tenant_id), util::opt(&eid.to_string())]).await?,
        None => None,
    };
    let records = util::rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT execute_time, executor_name, result, content, duration_minutes, remark \
         FROM eq_maintenance_record WHERE tenant_id=$1 AND plan_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' \
         ORDER BY execute_time DESC NULLS LAST, record_id DESC LIMIT 5) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string())]).await?;
    let last_records: Vec<Value> = records.iter().map(|r| json!({
        "executeTime": r.get("execute_time"), "executorName": r.get("executor_name"), "result": r.get("result"),
        "content": r.get("content"), "durationMinutes": r.get("duration_minutes"), "remark": r.get("remark")
    })).collect();
    let eqv = eq.unwrap_or(Value::Null);
    Ok(json!({
        "planId": plan.get("plan_id"), "planName": plan.get("plan_name"), "maintenanceType": plan.get("maintenance_type"),
        "cycleDays": plan.get("cycle_days"), "nextDate": plan.get("next_date"), "content": plan.get("content"),
        "responsibleName": plan.get("responsible_name"), "equipmentId": plan.get("equipment_id"),
        "equipmentCode": eqv.get("equipment_code"), "equipmentName": eqv.get("equipment_name"),
        "equipmentStatus": eqv.get("status"), "workcenterCode": eqv.get("workcenter_code"),
        "lastRecords": last_records
    }))
}

async fn pda_maint_execute(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64, body: &Value) -> Result<Value, ApiError> {
    let plan = pda_maint_plan_fetch(conn, auth, id).await?;
    let status = plan.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "ACTIVE" {
        return Ok(json!({ "ok": false, "message": "保养计划已停用" }));
    }
    let result = obj_str(body, &["result"]).unwrap_or_else(|| "NORMAL".into());
    if result != "NORMAL" && result != "ABNORMAL" {
        return Ok(json!({ "ok": false, "message": "保养结果仅支持 NORMAL/ABNORMAL" }));
    }
    let dur = match body.get("durationMinutes").or_else(|| body.get("duration_minutes")) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    let valid_dur = match dur {
        Some(v) => v > 0.0 && v <= 99_999_999.99 && ((v * 100.0 - (v * 100.0).round()).abs() < 1e-6),
        None => false,
    };
    if !valid_dur {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "实际保养耗时须大于零且最多八位整数和两位小数"));
    }
    let content = obj_str(body, &["content"]).or_else(|| plan.get("content").and_then(Value::as_str).map(String::from)).unwrap_or_default();
    let remark = obj_str(body, &["remark"]).unwrap_or_default();
    let mcols = load_cols(conn, "eq_maintenance_record").await?;
    let rec = insert_row(conn, auth, "eq_maintenance_record", "record_id", &mcols, &json!({
        "planId": id, "equipmentId": plan.get("equipment_id"), "maintenanceType": plan.get("maintenance_type"),
        "executorId": auth.user_id, "executorName": auth.user_name, "executeTime": "__NOW__",
        "content": content, "result": result, "durationMinutes": dur, "remark": remark
    })).await?;
    // 到期执行推进下次保养日期（提前保养不推进）
    let next_date = plan.get("next_date").and_then(Value::as_str).and_then(|s| chrono::NaiveDate::parse_from_str(&s[..s.len().min(10)], "%Y-%m-%d").ok());
    let today = chrono::Local::now().date_naive();
    let mut advanced = Value::Null;
    if next_date.map(|d| d <= today).unwrap_or(true) {
        let cycle = plan.get("cycle_days").and_then(util::value_as_i64).unwrap_or(0);
        let nd = today + chrono::Duration::days(cycle);
        let nds = nd.format("%Y-%m-%d").to_string();
        let pcols = load_cols(conn, "eq_maintenance_plan").await?;
        let _ = update_row(conn, auth, "eq_maintenance_plan", "plan_id", &pcols, &id.to_string(), &json!({ "nextDate": nds })).await?;
        advanced = json!(nds);
    }
    let msg = if result == "ABNORMAL" { "保养已记录：存在异常，请及时报修处理" } else { "保养已记录" };
    Ok(json!({ "ok": true, "message": msg, "record": rec, "nextDate": advanced }))
}


// ===================== Day 162: PDA SN 绑定（/app/pda/mes/sn/*）与已发布排程（/app/pda/mes/schedule/tasks） =====================

async fn pda_sn_query(conn: &mut sqlx::PgConnection, auth: &AuthContext, sn_code: &str) -> Result<Value, ApiError> {
    let code = sn_code.trim();
    if code.is_empty() {
        return Ok(Value::Null);
    }
    let row = util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT b.binding_id, b.sn_code, b.lot_code, b.bound_time, \
         l.material_code, l.material_name FROM pro_sn s JOIN lt_sn_binding b \
         ON b.tenant_id=s.tenant_id AND b.sn_id=s.sn_id AND b.material_id=s.material_id \
         LEFT JOIN lt_lot l ON l.tenant_id=b.tenant_id AND l.lot_id=b.lot_id \
         WHERE s.tenant_id=$1 AND s.sn_code=$2 AND COALESCE(s.del_flag,'0')='0' AND COALESCE(b.del_flag,'0')='0' \
         ORDER BY b.bound_time DESC NULLS LAST, b.binding_id DESC LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(code)],
    ).await?;
    match row {
        None => Ok(Value::Null),
        Some(r) => Ok(json!({
            "bindingId": r.get("binding_id"), "snCode": r.get("sn_code"), "lotCode": r.get("lot_code"),
            "materialCode": r.get("material_code"), "materialName": r.get("material_name"),
            "boundTime": r.get("bound_time")
        })),
    }
}

async fn pda_sn_bind(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let sn_code = obj_str(body, &["snCode", "sn_code"]).map(|s| s.trim().to_string()).unwrap_or_default();
    let lot_code = obj_str(body, &["lotCode", "lot_code"]).map(|s| s.trim().to_string()).unwrap_or_default();
    if sn_code.is_empty() || sn_code.chars().count() > 64 {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "SN编码不能为空且长度不能超过64"));
    }
    if lot_code.is_empty() || lot_code.chars().count() > 64 {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "批次编码不能为空且长度不能超过64"));
    }
    let sn = util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_sn WHERE tenant_id=$1 AND sn_code=$2 AND COALESCE(del_flag,'0')='0' ORDER BY sn_id LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&sn_code)]).await?;
    let sn = match sn {
        Some(v) => v,
        None => return Ok(json!({ "ok": false, "message": format!("SN不存在: {}", sn_code) })),
    };
    let lot = util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_lot WHERE tenant_id=$1 AND lot_code=$2 AND COALESCE(del_flag,'0')='0' ORDER BY lot_id LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&lot_code)]).await?;
    let lot = match lot {
        Some(v) => v,
        None => return Ok(json!({ "ok": false, "message": format!("批次不存在: {}", lot_code) })),
    };
    let sn_id = sn.get("sn_id").and_then(util::value_as_i64).unwrap_or(0);
    let lot_id = lot.get("lot_id").and_then(util::value_as_i64).unwrap_or(0);
    let sn_mat = sn.get("material_id").and_then(util::value_as_i64);
    let lot_mat = lot.get("material_id").and_then(util::value_as_i64);
    if sn_mat.is_none() || sn_mat != lot_mat {
        return Ok(json!({ "ok": false, "message": "组件批次必须通过实际数量、工序和来源消耗账分配，不能作为成品批次绑定" }));
    }
    // 既有绑定：同批次幂等成功，其他批次拒绝
    let existing = util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM lt_sn_binding WHERE tenant_id=$1 AND sn_id=CAST($2 AS bigint) AND material_id=CAST($3 AS bigint) AND COALESCE(del_flag,'0')='0' ORDER BY bound_time DESC NULLS LAST, binding_id DESC LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&sn_id.to_string()), util::opt(&lot_mat.unwrap_or(0).to_string())]).await?;
    if let Some(b) = &existing {
        let bound_lot = b.get("lot_id").and_then(util::value_as_i64);
        if bound_lot != Some(lot_id) {
            return Ok(json!({ "ok": false, "message": "成品批次已确定，请走业务纠正保留原凭据" }));
        }
        // 幂等：确保 pro_sn.product_lot_id 已挂接
        if sn.get("product_lot_id").and_then(util::value_as_i64) != Some(lot_id) {
            if let Some(resp) = pda_sn_attach_lot(conn, auth, &sn, &lot).await? { return Ok(resp); }
        }
        return Ok(json!({ "ok": true, "message": "SN 已绑定该成品批次" }));
    }
    // 挂接成品批次（校验 identity、状态、交付冻结与批次数量）
    if let Some(resp) = pda_sn_attach_lot(conn, auth, &sn, &lot).await? {
        return Ok(resp);
    }
    let bcols = load_cols(conn, "lt_sn_binding").await?;
    let _ = insert_row(conn, auth, "lt_sn_binding", "binding_id", &bcols, &json!({
        "snId": sn_id, "snCode": sn.get("sn_code").and_then(Value::as_str).unwrap_or(&sn_code),
        "lotId": lot_id, "lotCode": lot.get("lot_code").and_then(Value::as_str).unwrap_or(&lot_code),
        "materialId": lot_mat, "boundTime": "__NOW__", "boundBy": auth.user_id
    })).await?;
    Ok(json!({ "ok": true, "message": "绑定成功" }))
}

/// 返回 Some(失败响应) 表示挂接失败；None 表示成功。
async fn pda_sn_attach_lot(conn: &mut sqlx::PgConnection, auth: &AuthContext, sn: &Value, lot: &Value) -> Result<Option<Value>, ApiError> {
    let sn_id = sn.get("sn_id").and_then(util::value_as_i64).unwrap_or(0);
    let lot_id = lot.get("lot_id").and_then(util::value_as_i64).unwrap_or(0);
    let identity_ok = sn.get("identity_id").and_then(util::value_as_i64).map(|v| v > 0).unwrap_or(false);
    if !identity_ok {
        return Ok(Some(json!({ "ok": false, "message": "成品批次与正式SN物料不匹配" })));
    }
    if sn.get("product_lot_id").and_then(util::value_as_i64) == Some(lot_id) {
        return Ok(None);
    }
    let free = sn.get("product_lot_id").map(|v| v.is_null()).unwrap_or(true);
    let status_ok = sn.get("sn_status").and_then(Value::as_str) == Some("IN_PRODUCTION");
    let handoff_ok = sn.get("handoff_status").and_then(Value::as_str) == Some("NONE");
    if !(free && status_ok && handoff_ok) {
        return Ok(Some(json!({ "ok": false, "message": "成品批次已确定或交付已冻结，须通过业务纠正保留原凭据" })));
    }
    let assigned = psql_count(conn,
        "SELECT COUNT(*) FROM pro_sn WHERE tenant_id=$1 AND product_lot_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0'",
        &[util::opt(&auth.tenant_id), util::opt(&lot_id.to_string())]).await;
    let qty = lot.get("quantity").and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))).unwrap_or(0.0);
    if (assigned + 1) as f64 > qty {
        return Ok(Some(json!({ "ok": false, "message": "成品批次SN分配超过实际批次数量" })));
    }
    let pcols = load_cols(conn, "pro_sn").await?;
    let _ = update_row(conn, auth, "pro_sn", "sn_id", &pcols, &sn_id.to_string(), &json!({ "productLotId": lot_id })).await?;
    Ok(None)
}

async fn pda_sn_unbind(conn: &mut sqlx::PgConnection, auth: &AuthContext, body: &Value) -> Result<Value, ApiError> {
    let sn_code = obj_str(body, &["snCode", "sn_code"]).map(|s| s.trim().to_string()).unwrap_or_default();
    if sn_code.is_empty() || sn_code.chars().count() > 64 {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "SN编码不能为空且长度不能超过64"));
    }
    let exists = psql_count(conn,
        "SELECT COUNT(*) FROM pro_sn s JOIN lt_sn_binding b ON b.tenant_id=s.tenant_id AND b.sn_id=s.sn_id AND b.material_id=s.material_id \
         WHERE s.tenant_id=$1 AND s.sn_code=$2 AND COALESCE(s.del_flag,'0')='0' AND COALESCE(b.del_flag,'0')='0'",
        &[util::opt(&auth.tenant_id), util::opt(&sn_code)]).await;
    if exists == 0 {
        return Ok(json!({ "ok": false, "message": format!("SN 未绑定: {}", sn_code) }));
    }
    Ok(json!({ "ok": false, "message": "批次绑定凭据不可删除；组件请引用原分录冲正，成品批次请走业务纠正" }))
}

fn pda_parse_minute(s: &str) -> Option<chrono::NaiveDateTime> {
    let t = s.trim();
    for fmt in ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(t, fmt) {
            if dt.second() == 0 && dt.nanosecond() == 0 {
                return Some(dt);
            }
        }
    }
    None
}

async fn pda_schedule_tasks(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let tz = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
    let now_local = chrono::Utc::now().with_timezone(&tz);
    let today_start = now_local.date_naive().and_hms_opt(0, 0, 0).unwrap();
    let s_raw = qp(query, "startAt");
    let e_raw = qp(query, "endAt");
    let w_raw = qp(query, "woId");
    let (from, to) = if s_raw.is_empty() && e_raw.is_empty() {
        (today_start, today_start + chrono::Duration::days(7))
    } else if s_raw.is_empty() {
        let to = pda_parse_minute(&e_raw).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "排程查询时间必须精确到分钟"))?;
        (to - chrono::Duration::days(7), to)
    } else if e_raw.is_empty() {
        let from = pda_parse_minute(&s_raw).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "排程查询时间必须精确到分钟"))?;
        (from, from + chrono::Duration::days(7))
    } else {
        let from = pda_parse_minute(&s_raw).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "排程查询时间必须精确到分钟"))?;
        let to = pda_parse_minute(&e_raw).ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "排程查询时间必须精确到分钟"))?;
        (from, to)
    };
    if from >= to || to - from > chrono::Duration::days(31) {
        return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "排程查询区间必须大于零且不能超过三十一天"));
    }
    let wo_id: Option<i64> = if w_raw.is_empty() { None } else {
        let v: i64 = w_raw.trim().parse().map_err(|_| util::bad_msg(Locale::Zh, "sys.bad_request", "工单标识无效"))?;
        if v <= 0 { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "工单标识无效")); }
        Some(v)
    };
    let from_s = format!("{}", from.format("%Y-%m-%dT%H:%M:%S+08:00"));
    let to_s = format!("{}", to.format("%Y-%m-%dT%H:%M:%S+08:00"));
    let rows = util::rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT t.plan_id, p.plan_version, t.task_json, t.status FROM prd_schedule_v2_task t \
         JOIN prd_schedule_v2_plan p ON p.tenant_id=t.tenant_id AND p.plan_id=t.plan_id \
         WHERE t.tenant_id=$1 AND p.tenant_id=$1 AND p.status='PUBLISHED' AND t.end_at > CAST($2 AS timestamptz) AND t.start_at < CAST($3 AS timestamptz) \
         AND ($4::text IS NULL OR t.wo_id=CAST($4 AS bigint)) ORDER BY t.start_at, t.plan_id, t.task_key) t",
        &[util::opt(&auth.tenant_id), util::opt(&from_s), util::opt(&to_s), wo_id.map(|v| v.to_string())],
    ).await?;
    let mut out = Vec::new();
    for r in rows {
        let mut v: Value = r.get("task_json").and_then(Value::as_str).and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or_else(|| json!({}));
        if let Value::Object(ref mut m) = v {
            m.insert("planVersion".into(), r.get("plan_version").cloned().unwrap_or(json!(0)));
            let fixed = m.get("fixed").and_then(Value::as_bool).unwrap_or(false);
            if !fixed {
                m.insert("status".into(), json!("PUBLISHED"));
            }
            if m.get("taskId").map(|x| x.is_null()).unwrap_or(true) {
                if let Some(id) = m.get("taskKey").cloned() { m.insert("taskId".into(), id); }
            }
        }
        out.push(v);
    }
    Ok(Value::Array(out))
}


// ===================== Day 163: PDA 生产报工（/api/v1/app/pda/mes/report/*） =====================

fn pda_dispatch_vo(d: &Value) -> Value {
    let n = |k: &str| d.get(k).map(|v| if v.is_null() { json!(0) } else { v.clone() }).unwrap_or(json!(0));
    json!({
        "dispatchId": d.get("dispatch_id"), "dispatchNo": d.get("dispatch_no"), "woNo": d.get("wo_no"),
        "processCode": d.get("process_code"), "processName": d.get("process_name"), "workcenterCode": d.get("workcenter_code"),
        "operatorName": d.get("operator_name"), "plannedQty": n("planned_qty"), "goodQty": n("good_qty"),
        "defectQty": n("defect_qty"), "scrapQty": n("scrap_qty"), "completedQty": n("completed_qty"),
        "dispatchStatus": d.get("dispatch_status"), "reportVersion": n("report_version"),
        "completionPending": d.get("completion_pending").and_then(|v| pda_bool(Some(v))).unwrap_or(false),
        "completionReason": d.get("completion_reason")
    })
}

async fn pda_dispatch_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND COALESCE(del_flag,'0')='0' LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string())],
    ).await?.ok_or_else(|| util::bad_msg(Locale::Zh, "sys.bad_request", "派工单不存在"))
}

async fn pda_report_todo(conn: &mut sqlx::PgConnection, auth: &AuthContext, query: &str) -> Result<Value, ApiError> {
    let kw = qp(query, "keyword");
    let (page, size) = qc_page(query);
    let offset = (page - 1) * size;
    let like = if kw.is_empty() { None } else { Some(format!("%{}%", kw)) };
    let rows = util::rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' \
         AND dispatch_status IN ('PENDING','IN_PROGRESS') AND ($2::text IS NULL OR wo_no ILIKE $2 OR dispatch_no ILIKE $2) \
         ORDER BY dispatch_status ASC, create_time DESC NULLS LAST, dispatch_id DESC LIMIT CAST($3 AS bigint) OFFSET CAST($4 AS bigint)) t",
        &[util::opt(&auth.tenant_id), like.clone(), util::opt(&size.to_string()), util::opt(&offset.to_string())],
    ).await?;
    let total = psql_count(conn,
        "SELECT COUNT(*) FROM pro_dispatch WHERE tenant_id=$1 AND COALESCE(del_flag,'0')='0' AND dispatch_status IN ('PENDING','IN_PROGRESS') AND ($2::text IS NULL OR wo_no ILIKE $2 OR dispatch_no ILIKE $2)",
        &[util::opt(&auth.tenant_id), like.clone()]).await;
    let items: Vec<Value> = rows.iter().map(pda_dispatch_vo).collect();
    Ok(json!({ "items": items, "total": total, "pageNum": page, "pageSize": size }))
}

async fn pda_report_detail(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    let d = pda_dispatch_row(conn, auth, id).await?;
    Ok(pda_dispatch_vo(&d))
}

async fn pda_report_tooling(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    let _ = pda_dispatch_row(conn, auth, id).await?;
    let rows = util::rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT b.binding_id, b.tooling_id, tl.tooling_code, tl.tooling_name, tl.tooling_type, \
         b.equipment_id, b.material_id, b.process_id, b.usage_id, b.mounted_at, b.ended_at, tl.status AS tooling_status \
         FROM tg_dispatch_tooling b LEFT JOIN tg_tooling tl ON tl.tooling_id=b.tooling_id AND tl.tenant_id=b.tenant_id \
         WHERE b.tenant_id=$1 AND b.dispatch_id=CAST($2 AS bigint) AND b.ended_at IS NULL ORDER BY b.binding_id DESC) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string())]).await?;
    let mut bindings = Vec::new();
    for r in &rows {
        let mut v = r.clone();
        if let Value::Object(ref mut m) = v {
            for (k, sk) in [("bindingId","binding_id"),("toolingId","tooling_id"),("toolingCode","tooling_code"),("toolingName","tooling_name"),("toolingType","tooling_type"),("equipmentId","equipment_id"),("materialId","material_id"),("processId","process_id"),("usageId","usage_id"),("mountedAt","mounted_at"),("endedAt","ended_at"),("toolingStatus","tooling_status")] {
                if let Some(val) = m.get(sk).cloned() { m.insert(k.into(), val); }
            }
        }
        bindings.push(v);
    }
    let required = !bindings.is_empty();
    Ok(json!({ "required": required, "bindings": bindings }))
}

async fn pda_report_preconditions(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64, query: &str) -> Result<Value, ApiError> {
    let d = pda_dispatch_row(conn, auth, id).await?;
    let Json(env) = pro_dispatch_handle(conn, auth, "GET", &[&id.to_string(), "preconditions"], query, &json!({})).await?;
    let pv = env.data.unwrap_or_else(|| json!({}));
    let passed = pv.get("canStart").and_then(Value::as_bool).unwrap_or(false);
    let failures: Vec<Value> = pv.get("checks").and_then(Value::as_array).map(|a| a.iter().filter(|c| c.get("passed").and_then(Value::as_bool) != Some(true)).map(|c| json!({
        "ruleCode": c.get("code"), "message": c.get("message")
    })).collect()).unwrap_or_default();
    Ok(json!({
        "stepRecordId": d.get("step_record_id"), "passed": passed, "failures": failures, "sopPushed": false,
        "dispatchId": id, "preconditions": pv
    }))
}

async fn pda_report_start(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64, body: &Value) -> Result<Value, ApiError> {
    let d = pda_dispatch_row(conn, auth, id).await?;
    let st = d.get("dispatch_status").and_then(Value::as_str).unwrap_or("");
    if st == "IN_PROGRESS" { return Ok(json!({ "ok": true, "message": "已在进行中" })); }
    if st != "PENDING" { return Ok(json!({ "ok": false, "message": format!("当前状态不允许开工: {}", st) })); }
    let cols = load_cols(conn, "pro_dispatch").await?;
    let mut patch = json!({ "dispatchStatus": "IN_PROGRESS", "actualStartTime": "__NOW__" });
    if let Some(op) = obj_i64(body, &["operatorId","operator_id"]) { patch["operatorId"] = json!(op); }
    if let Some(eq) = obj_i64(body, &["equipmentId","equipment_id"]) { patch["equipmentId"] = json!(eq); }
    if let Some(tt) = obj_i64(body, &["toolingId","tooling_id"]) { patch["toolingId"] = json!(tt); }
    if let Some(bc) = obj_str(body, &["batchCode","batch_code"]) { patch["batchCode"] = json!(bc); }
    let _ = update_row(conn, auth, "pro_dispatch", "dispatch_id", &cols, &id.to_string(), &patch).await?;
    Ok(json!({ "ok": true, "message": "已开工" }))
}

async fn pda_report_complete(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64, body: &Value) -> Result<Value, ApiError> {
    let d = pda_dispatch_row(conn, auth, id).await?;
    if d.get("report_version").and_then(util::value_as_i64).unwrap_or(0) > 0 {
        return Ok(json!({ "ok": false, "message": "该派工已有分次报工事件，请使用 reports 接口" }));
    }
    let st = d.get("dispatch_status").and_then(Value::as_str).unwrap_or("");
    if st == "COMPLETED" { return Ok(json!({ "ok": true, "message": "已完成" })); }
    if st != "IN_PROGRESS" { return Ok(json!({ "ok": false, "message": "请先开工后再报工" })); }
    let good = match body.get("goodQty").or_else(|| body.get("good_qty")) {
        Some(Value::Null) | None => return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "合格数量不能为空")),
        Some(v) => jf(Some(v)).unwrap_or(0.0),
    };
    let defect = jf(body.get("defectQty").or_else(|| body.get("defect_qty"))).unwrap_or(0.0);
    let scrap = jf(body.get("scrapQty").or_else(|| body.get("scrap_qty"))).unwrap_or(0.0);
    if good < 0.0 || defect < 0.0 || scrap < 0.0 {
        return Ok(json!({ "ok": false, "message": "报工数量不能为负数" }));
    }
    let total = good + defect + scrap;
    if total <= 0.0 { return Ok(json!({ "ok": false, "message": "报工数量合计必须大于0" })); }
    if let Some(planned) = jf(d.get("planned_qty")) {
        if planned > 0.0 && total > planned {
            return Ok(json!({ "ok": false, "message": format!("报工数量合计不能超过派工计划数量 {}(当前合计 {})", planned, total) }));
        }
    }
    let cols = load_cols(conn, "pro_dispatch").await?;
    let _ = update_row(conn, auth, "pro_dispatch", "dispatch_id", &cols, &id.to_string(), &json!({
        "dispatchStatus": "COMPLETED", "actualEndTime": "__NOW__", "goodQty": good, "defectQty": defect, "scrapQty": scrap,
        "completedQty": round4(good + defect), "completionPending": 0
    })).await?;
    Ok(json!({ "ok": true, "message": "报工完成" }))
}

fn pda_report_vo(r: &Value) -> Value {
    let s = |k: &str| match r.get(k) {
        Some(Value::Null) | None => Value::Null,
        Some(Value::String(x)) => json!(x),
        Some(v) => json!(v.to_string()),
    };
    let mut o = Map::new();
    for (k, sk) in [("reportId","report_id"),("dispatchId","dispatch_id"),("mesWoId","mes_wo_id"),("cardId","card_id"),("stepRecordId","step_record_id"),
        ("commandId","command_id"),("eventType","event_type"),("sourceReportId","source_report_id"),("reportVersion","report_version"),
        ("operatorId","operator_id"),("equipmentId","equipment_id"),("shiftId","shift_id"),("batchCode","batch_code"),("containerCode","container_code"),
        ("goodQty","good_qty"),("defectQty","defect_qty"),("scrapQty","scrap_qty"),("sourceEventId","source_event_id"),
        ("occurredAt","occurred_at"),("reportedAt","reported_at"),("remark","remark")] {
        o.insert(k.into(), s(sk));
    }
    o.insert("toolingCycles".into(), json!([]));
    Value::Object(o)
}

fn pda_report_result(report: &Value, dispatch: &Value) -> Value {
    let strv = |v: Option<&Value>| match v {
        Some(Value::Null) | None => Value::Null,
        Some(Value::String(s)) => json!(s),
        Some(x) => json!(x.to_string()),
    };
    let g = jf(report.get("good_qty")).unwrap_or(0.0);
    let dq = jf(report.get("defect_qty")).unwrap_or(0.0);
    let sq = jf(report.get("scrap_qty")).unwrap_or(0.0);
    let planned = jf(dispatch.get("planned_qty")).unwrap_or(0.0);
    let completed = jf(dispatch.get("completed_qty")).unwrap_or(0.0);
    let scrap = jf(dispatch.get("scrap_qty")).unwrap_or(0.0);
    let reported = round4(completed + scrap);
    json!({
        "reportId": strv(report.get("report_id")), "sourceReportId": strv(report.get("source_report_id")),
        "commandId": strv(report.get("command_id")), "eventType": strv(report.get("event_type")),
        "reportVersion": strv(report.get("report_version")), "goodQty": strv(report.get("good_qty")),
        "defectQty": strv(report.get("defect_qty")), "scrapQty": strv(report.get("scrap_qty")),
        "reportedQty": format!("{}", reported), "remainingQty": format!("{}", round4((planned - reported).max(0.0))),
        "dispatchStatus": dispatch.get("dispatch_status"), "completionPending": pda_bool(dispatch.get("completion_pending")).unwrap_or(false),
        "completionReason": dispatch.get("completion_reason"), "reportedAt": report.get("reported_at")
    })
}

async fn pda_report_submit(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64, query: &str, body: &Value) -> Result<Value, ApiError> {
    let _ = pda_dispatch_row(conn, auth, id).await?;
    let cmd = obj_str(body, &["commandId","command_id"]).unwrap_or_default();
    if cmd.trim().is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "commandId 不能为空")); }
    // 幂等：同 commandId 返回原报工结果
    if let Some(existing) = util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch_report WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND command_id=$3 ORDER BY report_id LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string()), util::opt(&cmd)]).await? {
        let d = pda_dispatch_row(conn, auth, id).await?;
        return Ok(pda_report_result(&existing, &d));
    }
    let Json(env) = pro_dispatch_handle(conn, auth, "POST", &[&id.to_string(), "reports"], query, body).await?;
    let data = env.data.unwrap_or_else(|| json!({}));
    let report = data.get("report").cloned().unwrap_or_else(|| json!({}));
    let dispatch = data.get("dispatch").cloned().unwrap_or_else(|| json!({}));
    Ok(pda_report_result(&report, &dispatch))
}

async fn pda_report_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64) -> Result<Value, ApiError> {
    let _ = pda_dispatch_row(conn, auth, id).await?;
    let rows = util::rows(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch_report WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) ORDER BY report_id ASC) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string())]).await?;
    Ok(Value::Array(rows.iter().map(pda_report_vo).collect()))
}

async fn pda_report_reverse(conn: &mut sqlx::PgConnection, auth: &AuthContext, id: i64, rid: i64, query: &str, body: &Value) -> Result<Value, ApiError> {
    let _ = pda_dispatch_row(conn, auth, id).await?;
    let cmd = obj_str(body, &["commandId","command_id"]).unwrap_or_default();
    if cmd.trim().is_empty() { return Err(util::bad_msg(Locale::Zh, "sys.bad_request", "commandId 不能为空")); }
    // 幂等重放：同一源事件已冲正时直接返回原冲正结果
    if let Some(rev) = util::one(conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM pro_dispatch_report WHERE tenant_id=$1 AND dispatch_id=CAST($2 AS bigint) AND source_report_id=CAST($3 AS bigint) AND event_type='REVERSE' ORDER BY report_id DESC LIMIT 1) t",
        &[util::opt(&auth.tenant_id), util::opt(&id.to_string()), util::opt(&rid.to_string())]).await? {
        let d = pda_dispatch_row(conn, auth, id).await?;
        return Ok(pda_report_result(&rev, &d));
    }
    let rid_s = rid.to_string();
    let Json(env) = pro_dispatch_handle(conn, auth, "POST", &[&id.to_string(), "reports", &rid_s, "reverse"], query, body).await?;
    let data = env.data.unwrap_or_else(|| json!({}));
    let report = data.get("report").cloned().unwrap_or_else(|| json!({}));
    let dispatch = data.get("dispatch").cloned().unwrap_or_else(|| json!({}));
    Ok(pda_report_result(&report, &dispatch))
}
