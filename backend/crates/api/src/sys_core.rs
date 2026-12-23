//! Day 43：系统自动编码、缓存监控、日志清理/解锁、App 协议同意。
//! 自动编码按原版 `AutoCodeUtil` 的规则/片段策略（NOWDATE/INPUTCHAR/FIXCHAR/SERIALNO）真实计算并落库流水，
//! 预览不落库；其余接口读写真实缓存/日志/协议表。

use std::collections::HashMap;

use chrono::{Datelike, Timelike};
use serde_json::{json, Value};

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::cache::LOGIN_GUARD_PREFIX;
use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn okv(value: Value) -> ApiResult<Value> {
    Ok(axum::Json(ApiEnvelope::ok(value)))
}

fn bad(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::BadRequest(msg.into())))
}

fn not_found(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::NotFound(msg.into())))
}

fn url_decode(s: &str) -> String {
    let replaced = s.replace('+', " ");
    let bytes = replaced.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(url_decode(k), url_decode(v));
    }
    map
}

fn format_pattern(fmt: &str, now: &chrono::NaiveDateTime) -> String {
    let mut out = fmt.to_string();
    let reps = [
        ("yyyy", format!("{:04}", now.year())),
        ("MM", format!("{:02}", now.month())),
        ("dd", format!("{:02}", now.day())),
        ("HH", format!("{:02}", now.hour())),
        ("mm", format!("{:02}", now.minute())),
        ("ss", format!("{:02}", now.second())),
    ];
    for (k, v) in reps {
        out = out.replace(k, &v);
    }
    out
}

fn snap_now() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

struct Part {
    part_index: i32,
    part_type: String,
    part_length: i32,
    date_format: Option<String>,
    input_character: Option<String>,
    fix_character: Option<String>,
    seria_start_no: Option<i32>,
    seria_step: Option<i32>,
    cycle_flag: Option<String>,
    cycle_method: Option<String>,
    rule_id: i64,
}

struct ResultRow {
    code_id: i64,
    gen_index: i32,
    last_serial_no: i32,
}

fn tx_err(e: sqlx::Error) -> ApiError {
    ApiError::from(e)
}

fn get_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string())
}

fn get_i64(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(|x| x.as_i64())
}

async fn compute_and_maybe_save(
    state: &AppState,
    auth: &AuthContext,
    rule_code: &str,
    input_char: &str,
    save: bool,
) -> ApiResult<Value> {
    let mut tx = state.pool.begin().await.map_err(tx_err)?;
    let rule = util::one(
        &mut *tx,
        "SELECT row_to_json(x)::text FROM (SELECT rule_id, rule_code, max_length, is_padded, padded_char, \
         padded_method, enable_flag, del_flag FROM sys_auto_code_rule WHERE rule_code = $1 AND tenant_id = $2 \
         LIMIT 1 FOR UPDATE) x",
        &[Some(rule_code.to_string()), Some(auth.tenant_id.clone())],
    )
    .await
    .map_err(tx_err)?;
    let rule = match rule {
        Some(r) => r,
        None => return bad(format!("未获取到指定类型:[{rule_code}]的业务编码生成规则")),
    };
    if get_str(&rule, "enable_flag").as_deref() != Some("Y") {
        return bad(format!("编码规则：[{rule_code}]未启用，请核对规则状态"));
    }
    if get_str(&rule, "del_flag").as_deref().unwrap_or("0") != "0" {
        return bad(format!("编码规则：[{rule_code}]已删除或缺少有效删除状态"));
    }
    let rule_id = get_i64(&rule, "rule_id").unwrap_or(0);
    let parts_rows = util::rows(
        &mut *tx,
        "SELECT row_to_json(x)::text FROM (SELECT part_index, part_type, part_length, date_format, \
         input_character, fix_character, seria_start_no, seria_step, cycle_flag, cycle_method \
         FROM sys_auto_code_part WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 \
         AND COALESCE(del_flag,'0') = '0' ORDER BY part_index, part_id) x",
        &[Some(rule_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await
    .map_err(tx_err)?;
    let parts: Vec<Part> = parts_rows
        .iter()
        .map(|r| Part {
            part_index: get_i64(r, "part_index").unwrap_or(0) as i32,
            part_type: get_str(r, "part_type").unwrap_or_default(),
            part_length: get_i64(r, "part_length").unwrap_or(0) as i32,
            date_format: get_str(r, "date_format"),
            input_character: get_str(r, "input_character"),
            fix_character: get_str(r, "fix_character"),
            seria_start_no: get_i64(r, "seria_start_no").map(|v| v as i32),
            seria_step: get_i64(r, "seria_step").map(|v| v as i32),
            cycle_flag: get_str(r, "cycle_flag"),
            cycle_method: get_str(r, "cycle_method"),
            rule_id,
        })
        .collect();
    let serial_count = parts.iter().filter(|p| p.part_type == "SERIALNO").count();
    if serial_count > 1 {
        return bad(format!("编码规则[{rule_code}]流水号方式的组成只能存在一个"));
    }
    let now = snap_now();
    let mut out = String::new();
    let mut serial_value: i32 = 0;
    let mut existing_result: Option<ResultRow> = None;
    for part in &parts {
        let piece = match part.part_type.as_str() {
            "NOWDATE" => format_pattern(part.date_format.as_deref().unwrap_or("yyyyMMdd"), &now),
            "INPUTCHAR" => input_char.to_string(),
            "FIXCHAR" => part.fix_character.clone().unwrap_or_default(),
            "SERIALNO" => {
                let cycle = part.cycle_flag.as_deref().unwrap_or("N") == "Y";
                let method = part.cycle_method.clone().unwrap_or_else(|| "OTHER".into());
                let param = if cycle {
                    match method.as_str() {
                        "YEAR" => format_pattern("yyyy", &now),
                        "MONTH" => format_pattern("yyyyMM", &now),
                        "DAY" => format_pattern("yyyyMMdd", &now),
                        "HOUR" => format_pattern("yyyyMMddHH", &now),
                        "MINUTE" => format_pattern("yyyyMMddHHmm", &now),
                        _ => input_char.to_string(),
                    }
                } else {
                    input_char.to_string()
                };
                let order = "ORDER BY gen_date DESC NULLS LAST, code_id DESC LIMIT 1";
                let row_sql = if cycle && method != "OTHER" {
                    format!(
                        "SELECT row_to_json(x)::text FROM (SELECT code_id, gen_index, last_serial_no \
                         FROM sys_auto_code_result WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 \
                         AND gen_date LIKE $3 || '%' AND COALESCE(del_flag,'0') = '0' {order}) x"
                    )
                } else if param.is_empty() {
                    format!(
                        "SELECT row_to_json(x)::text FROM (SELECT code_id, gen_index, last_serial_no \
                         FROM sys_auto_code_result WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 \
                         AND COALESCE(del_flag,'0') = '0' {order}) x"
                    )
                } else {
                    format!(
                        "SELECT row_to_json(x)::text FROM (SELECT code_id, gen_index, last_serial_no \
                         FROM sys_auto_code_result WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 \
                         AND last_input_char = $3 AND COALESCE(del_flag,'0') = '0' {order}) x"
                    )
                };
                let binds = if cycle && method == "OTHER" || (!cycle && !param.is_empty()) {
                    vec![
                        Some(rule_id.to_string()),
                        Some(auth.tenant_id.clone()),
                        Some(param.clone()),
                    ]
                } else if cycle && method != "OTHER" {
                    vec![
                        Some(rule_id.to_string()),
                        Some(auth.tenant_id.clone()),
                        Some(param.clone()),
                    ]
                } else {
                    vec![
                        Some(rule_id.to_string()),
                        Some(auth.tenant_id.clone()),
                    ]
                };
                let prev = util::one(&mut *tx, &row_sql, &binds).await.map_err(tx_err)?;
                let n = if let Some(prev) = prev {
                    let step = part.seria_step.unwrap_or(1);
                    let last = get_i64(&prev, "last_serial_no").unwrap_or(0) as i32;
                    existing_result = Some(ResultRow {
                        code_id: get_i64(&prev, "code_id").unwrap_or(0),
                        gen_index: get_i64(&prev, "gen_index").unwrap_or(0) as i32,
                        last_serial_no: last,
                    });
                    last.saturating_add(step)
                } else {
                    part.seria_start_no.unwrap_or(1)
                };
                serial_value = n;
                if part.part_length > 0 {
                    format!("{:0width$}", n, width = part.part_length as usize)
                } else {
                    n.to_string()
                }
            }
            other => {
                return bad(format!("不支持的编码片段类型: {other}"));
            }
        };
        out.push_str(&piece);
    }
    if out.trim().is_empty() {
        return bad(format!("规则：[{rule_code}]生成的编码为空！"));
    }
    if let Some(max_len) = get_i64(&rule, "max_length") {
        if max_len > 0 && out.chars().count() as i64 > max_len {
            return bad(format!(
                "生成的编码[{out}]已经超出规则中配置的最大长度：[{max_len}]"
            ));
        }
        if get_str(&rule, "is_padded").as_deref() == Some("Y") {
            let pad_char = get_str(&rule, "padded_char")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "0".to_string());
            let pad_len = (max_len as usize).saturating_sub(out.chars().count());
            let padding = pad_char.chars().next().unwrap_or('0').to_string().repeat(pad_len);
            if get_str(&rule, "padded_method").as_deref() == Some("L") {
                out = format!("{padding}{out}");
            } else {
                out = format!("{out}{padding}");
            }
        }
    }
    if save {
        let gen_date = format_pattern("yyyyMMddHHmmss", &now);
        let input_opt = if input_char.is_empty() {
            None
        } else {
            Some(input_char.to_string())
        };
        if let Some(prev) = existing_result {
            util::exec(
                &mut *tx,
                "UPDATE sys_auto_code_result SET gen_date = $1, gen_index = CAST($2 AS integer), \
                 last_result = $3, last_serial_no = CAST($4 AS integer), last_input_char = $5, update_time = NOW() \
                 WHERE code_id = CAST($6 AS bigint)",
                &[
                    Some(gen_date),
                    Some((prev.gen_index + 1).to_string()),
                    Some(out.clone()),
                    Some(serial_value.to_string()),
                    input_opt.clone(),
                    Some(prev.code_id.to_string()),
                ],
            )
            .await
            .map_err(tx_err)?;
        } else {
            let code_id = util::next_id(&mut *tx, "sys_auto_code_result", "code_id")
                .await
                .map_err(tx_err)?;
            util::exec(
                &mut *tx,
                "INSERT INTO sys_auto_code_result (code_id, tenant_id, rule_id, gen_date, gen_index, \
                 last_result, last_serial_no, last_input_char, create_time, update_time) \
                 VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, 1, $5, CAST($6 AS integer), $7, NOW(), NOW())",
                &[
                    Some(code_id.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(rule_id.to_string()),
                    Some(gen_date),
                    Some(out.clone()),
                    Some(serial_value.to_string()),
                    input_opt,
                ],
            )
            .await
            .map_err(tx_err)?;
        }
    }
    tx.commit().await.map_err(tx_err)?;
    let _ = part_index_unused();
    okv(json!(out))
}

fn part_index_unused() {}

async fn agreement_agree(
    state: &AppState,
    auth: &AuthContext,
    body: &Value,
) -> ApiResult<Value> {
    let agreement_key = body
        .get("agreementKey")
        .or_else(|| body.get("agreement_key"))
        .or_else(|| body.get("key"))
        .and_then(|v| v.as_str())
        .unwrap_or("default")
        .to_string();
    let agreement_version = body
        .get("agreementVersion")
        .or_else(|| body.get("agreement_version"))
        .or_else(|| body.get("version"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let existing = util::scalar(
        &mut conn,
        "SELECT id::text FROM app_user_agreement WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) \
         AND agreement_key = $3 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(agreement_key.clone()),
        ],
    )
    .await?;
    if let Some(id) = existing {
        util::exec(
            &mut conn,
            "UPDATE app_user_agreement SET agreement_version = COALESCE($1, agreement_version), \
             agree_time = NOW(), update_time = NOW() WHERE id = CAST($2 AS bigint)",
            &[agreement_version, Some(id)],
        )
        .await?;
    } else {
        let id = util::next_id(&mut conn, "app_user_agreement", "id").await?;
        util::exec(
            &mut conn,
            "INSERT INTO app_user_agreement (id, tenant_id, user_id, agreement_key, agreement_version, \
             agree_time, create_time, update_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, NOW(), NOW(), NOW())",
            &[
                Some(id.to_string()),
                Some(auth.tenant_id.clone()),
                Some(auth.user_id.to_string()),
                Some(agreement_key),
                agreement_version,
            ],
        )
        .await?;
    }
    okv(Value::Null)
}

async fn delete_logs(
    state: &AppState,
    auth: &AuthContext,
    table: &str,
    pk: &str,
    ids: Option<&str>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let affected = if let Some(ids) = ids {
        let mut returned = 0u64;
        for id in ids.split(',').filter_map(|s| s.trim().parse::<i64>().ok()) {
            let sql = format!(
                "DELETE FROM {table} WHERE {pk} = CAST($1 AS bigint) AND tenant_id = $2"
            );
            returned += util::exec(
                &mut conn,
                &sql,
                &[Some(id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
        }
        returned
    } else {
        let sql = format!("DELETE FROM {table} WHERE tenant_id = $1");
        util::exec(&mut conn, &sql, &[Some(auth.tenant_id.clone())]).await?
    };
    okv(json!({ "deleted": affected }))
}

/// 仅处理 system/autocode、monitor/cache 与日志清理、app/agreement/agree。
pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let q = parse_query(query);
    if let Some(rest) = path.strip_prefix("/api/v1/system/autocode/") {
        let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        if method == "GET" {
            let (is_get, rule_idx) = match segs.first().copied() {
                Some("get") => (Some(true), 1usize),
                Some("preview") => (Some(false), 1usize),
                _ => (None, 0usize),
            };
            if let Some(save) = is_get {
                let rule_code = segs.get(rule_idx).map(|s| url_decode(s)).unwrap_or_default();
                let input_char = segs.get(rule_idx + 1).map(|s| url_decode(s)).unwrap_or_default();
                if rule_code.is_empty() {
                    return Some(bad("编码规则编码不能为空"));
                }
                return Some(compute_and_maybe_save(state, auth, &rule_code, &input_char, save).await);
            }
        }
    }
    if method == "GET" && path == "/api/v1/monitor/cache" {
        let keys = state.cache.keys("");
        let sessions = state.cache.list_sessions();
        let backend = state.cache.backend_name();
        return Some(okv(json!({
            "info": {
                "backend": backend,
                "keys": keys.len().to_string(),
                "sessions": sessions.len().to_string()
            },
            "dbSize": keys.len(),
            "commandStats": []
        })));
    }
    if path.starts_with("/api/v1/monitor/logininfor/") {
        if method == "DELETE" {
            let rest = path.trim_start_matches("/api/v1/monitor/logininfor/");
            if rest == "clean" {
                return Some(delete_logs(state, auth, "sys_logininfor", "info_id", None).await);
            }
            return Some(delete_logs(state, auth, "sys_logininfor", "info_id", Some(rest)).await);
        }
        if method == "GET" {
            if let Some(user) = path.strip_prefix("/api/v1/monitor/logininfor/unlock/") {
                let user = url_decode(user);
                let key = format!("{LOGIN_GUARD_PREFIX}{}:{user}", auth.tenant_id);
                let removed = state.cache.del(&key);
                let _ = removed;
                let _ = &q;
                return Some(okv(Value::Null));
            }
        }
    }
    if path.starts_with("/api/v1/monitor/operlog/") && method == "DELETE" {
        let rest = path.trim_start_matches("/api/v1/monitor/operlog/");
        if rest == "clean" {
            return Some(delete_logs(state, auth, "sys_oper_log", "oper_id", None).await);
        }
        return Some(delete_logs(state, auth, "sys_oper_log", "oper_id", Some(rest)).await);
    }
    if method == "POST" && path == "/api/v1/app/agreement/agree" {
        return Some(agreement_agree(state, auth, body).await);
    }
    None
}