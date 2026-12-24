//! Day 112：报表拖拽布局（看板）后端 —— 基于 `rpt_dashboard` / `rpt_dashboard_version`
//! 提供草稿保存、网格布局校验、发布快照（版本号 + sha256 + 依赖）、已发布读取、版本列表、收藏、状态切换、
//! 以及按布局渲染（text/kpi/table/chart，绑定 `rpt_definition` SQL 数据集并复用字段级权限脱敏）。

use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::{ApiEnvelope, AppError};
use serde_json::{json, Map, Value};

use crate::error::{error_message, ApiError, ApiResult};
use crate::erp::report_extra::{apply_report_perms, load_report_dataset};
use crate::erp::util;
use crate::minio::{hex, sha256};
use crate::rbac::AuthContext;
use crate::routes::AppState;

const DEFAULT_COLS: i64 = 12;
const DEFAULT_ROW_HEIGHT: i64 = 80;
const DEFAULT_GAP: i64 = 12;
const WIDGET_TYPES: &[&str] = &["kpi", "chart", "table", "text", "markdown"];

fn bad(_locale: Locale, key: &str, detail: &str) -> ApiError {
    ApiError::from(AppError::BadRequest(format!("{key}: {detail}")))
}

fn opt_i64(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn str_field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = v.get(*key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}

fn query_i64(query: &str, key: &str, default: i64) -> i64 {
    query_param(query, key).and_then(|v| v.parse::<i64>().ok()).unwrap_or(default)
}

/// 解析并规范化拖拽布局定义（layout + widgets）。返回 (规范化 Value, JSON 字符串)。
fn normalize_definition(locale: Locale, body: &Value, cols_override: Option<i64>) -> Result<(Value, String), ApiError> {
    // 1) 取原始定义对象
    let mut def = if let Some(raw) = body.get("definition").or_else(|| body.get("definitionJson")).or_else(|| body.get("definition_json")) {
        match raw {
            Value::String(text) => serde_json::from_str::<Value>(text)
                .map_err(|_| bad(locale, "report.layout_invalid", "definition 不是合法 JSON"))?,
            Value::Object(_) => raw.clone(),
            Value::Null => json!({}),
            _ => return Err(bad(locale, "report.layout_invalid", "definition 必须为对象或 JSON 字符串")),
        }
    } else {
        let mut obj = Map::new();
        if let Some(layout) = body.get("layout") {
            obj.insert("layout".to_string(), layout.clone());
        }
        if let Some(widgets) = body.get("widgets") {
            obj.insert("widgets".to_string(), widgets.clone());
        }
        Value::Object(obj)
    };
    let obj = def.as_object_mut().ok_or_else(|| bad(locale, "report.layout_invalid", "definition 必须为 JSON 对象"))?;

    // 2) 归一化网格配置
    let mut cols = DEFAULT_COLS;
    let mut row_height = DEFAULT_ROW_HEIGHT;
    let mut gap = DEFAULT_GAP;
    let mut layout_type = "grid".to_string();
    if let Some(layout_val) = obj.get("layout") {
        match layout_val {
            Value::Object(layout) => {
                if let Some(v) = opt_i64(layout.get("cols")) {
                    cols = v;
                }
                if let Some(v) = opt_i64(layout.get("rowHeight").or_else(|| layout.get("row_height"))) {
                    row_height = v;
                }
                if let Some(v) = opt_i64(layout.get("gap")) {
                    gap = v;
                }
                if let Some(t) = layout.get("type").and_then(Value::as_str) {
                    if !t.trim().is_empty() {
                        layout_type = t.trim().to_string();
                    }
                }
            }
            Value::Null => {}
            _ => return Err(bad(locale, "report.layout_invalid", "layout 必须为对象")),
        }
    }
    if let Some(c) = cols_override {
        cols = c;
    }
    if !(1..=48).contains(&cols) {
        return Err(bad(locale, "report.layout_invalid", "layout.cols 必须在 1..48"));
    }
    if !(20..=1000).contains(&row_height) {
        return Err(bad(locale, "report.layout_invalid", "layout.rowHeight 必须在 20..1000"));
    }
    if !(0..=200).contains(&gap) {
        return Err(bad(locale, "report.layout_invalid", "layout.gap 必须在 0..200"));
    }
    let layout = json!({ "type": layout_type, "cols": cols, "rowHeight": row_height, "gap": gap });

    // 3) 归一化 widgets
    let widgets_val = obj.get("widgets").cloned().unwrap_or_else(|| json!([]));
    let widgets_arr = widgets_val
        .as_array()
        .ok_or_else(|| bad(locale, "report.layout_invalid", "widgets 必须为数组"))?
        .clone();
    if widgets_arr.len() > 200 {
        return Err(bad(locale, "report.layout_invalid", "widgets 数量不得超过 200"));
    }
    let mut out_widgets: Vec<Value> = Vec::with_capacity(widgets_arr.len());
    let mut seen_ids: Vec<String> = Vec::new();
    let mut boxes: Vec<(String, i64, i64, i64, i64)> = Vec::new();
    for (idx, raw) in widgets_arr.iter().enumerate() {
        let wobj = raw.as_object().ok_or_else(|| bad(locale, "report.layout_invalid", &format!("widgets[{idx}] 必须为对象")))?;
        let id = wobj
            .get("id")
            .and_then(|v| if v.is_string() { v.as_str().map(|s| s.to_string()) } else { Some(v.to_string()) })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("w{}", idx + 1));
        if seen_ids.iter().any(|s| s == &id) {
            return Err(bad(locale, "report.widget_duplicate_id", &format!("widget id 重复: {id}")));
        }
        seen_ids.push(id.clone());
        let raw_type = wobj.get("type").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
        let wtype = if raw_type.is_empty() { "table".to_string() } else { raw_type };
        if !WIDGET_TYPES.contains(&wtype.as_str()) {
            return Err(bad(locale, "report.widget_type_invalid", &format!("{id}: {wtype}")));
        }
        let x = opt_i64(wobj.get("x")).unwrap_or(0);
        let y = opt_i64(wobj.get("y")).unwrap_or(0);
        let w = opt_i64(wobj.get("w")).unwrap_or(6);
        let h = opt_i64(wobj.get("h")).unwrap_or(4);
        if x < 0 || y < 0 {
            return Err(bad(locale, "report.widget_out_of_grid", &format!("{id}: x/y 不能为负")));
        }
        if w < 1 || h < 1 {
            return Err(bad(locale, "report.widget_out_of_grid", &format!("{id}: w/h 必须 >= 1")));
        }
        if x + w > cols {
            return Err(bad(locale, "report.widget_out_of_grid", &format!("{id}: x({x})+w({w}) 超出 {cols} 列")));
        }
        // 重叠校验（半开区间）
        for (other_id, ox, oy, ow, oh) in &boxes {
            if x < *ox + *ow && *ox < x + w && y < *oy + *oh && *oy < y + h {
                return Err(bad(locale, "report.widget_overlap", &format!("{id} 与 {other_id} 重叠")));
            }
        }
        boxes.push((id.clone(), x, y, w, h));
        let title = wobj.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let report_id = opt_i64(wobj.get("reportId").or_else(|| wobj.get("report_id")));
        if let Some(rid) = report_id {
            if rid <= 0 {
                return Err(bad(locale, "report.layout_invalid", &format!("{id}: reportId 必须为正整数")));
            }
        }
        let config = match wobj.get("config") {
            None | Some(Value::Null) => json!({}),
            Some(Value::Object(_)) => wobj.get("config").cloned().unwrap_or_else(|| json!({})),
            _ => return Err(bad(locale, "report.layout_invalid", &format!("{id}: config 必须为对象"))),
        };
        // 保留额外扩展字段，覆盖规范化字段
        let mut out = wobj.clone();
        out.insert("id".to_string(), json!(id));
        out.insert("type".to_string(), json!(wtype));
        out.insert("title".to_string(), json!(title));
        out.insert("x".to_string(), json!(x));
        out.insert("y".to_string(), json!(y));
        out.insert("w".to_string(), json!(w));
        out.insert("h".to_string(), json!(h));
        if let Some(rid) = report_id {
            out.insert("reportId".to_string(), json!(rid));
        } else {
            out.insert("reportId".to_string(), Value::Null);
        }
        out.insert("config".to_string(), config);
        out_widgets.push(Value::Object(out));
    }

    let normalized = json!({ "layout": layout, "widgets": out_widgets, "widgetCount": out_widgets.len() });
    let text = serde_json::to_string(&normalized).unwrap_or_else(|_| "{}".to_string());
    Ok((normalized, text))
}

async fn ensure_reports_exist(
    conn: &mut sqlx::PgConnection,
    locale: Locale,
    tenant_id: &str,
    definition: &Value,
) -> Result<Vec<Value>, ApiError> {
    let mut refs = Vec::new();
    if let Some(widgets) = definition.get("widgets").and_then(Value::as_array) {
        let mut seen: Vec<i64> = Vec::new();
        for widget in widgets {
            let Some(rid) = opt_i64(widget.get("reportId")) else { continue };
            if seen.contains(&rid) {
                continue;
            }
            seen.push(rid);
            let Some(row) = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT report_id, code, name, kind FROM rpt_definition WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint)) t",
                &[util::opt(tenant_id), util::opt(rid)],
            )
            .await?
            else {
                return Err(bad(locale, "report.report_not_found", &format!("reportId={rid}")));
            };
            refs.push(json!({
                "widgetId": widget.get("id").cloned().unwrap_or(Value::Null),
                "reportId": rid,
                "code": row.get("code").cloned().unwrap_or(Value::Null),
                "name": row.get("name").cloned().unwrap_or(Value::Null),
                "kind": row.get("kind").cloned().unwrap_or(Value::Null),
            }));
        }
    }
    Ok(refs)
}

fn parse_definition(raw: &str) -> Value {
    serde_json::from_str::<Value>(raw).unwrap_or(Value::Null)
}

fn decorate_row(mut row: Value) -> Value {
    if let Some(obj) = row.as_object_mut() {
        let raw = obj.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
        let def = parse_definition(&raw);
        let count = def.get("widgets").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        obj.insert("definition".to_string(), def);
        obj.insert("widgetCount".to_string(), json!(count));
    }
    row
}

async fn load_dashboard(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    user_id: i64,
    dashboard_id: i64,
) -> Result<Option<Value>, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT d.dashboard_id, d.tenant_id, d.code, d.name, d.definition_json, d.revision, \
                   d.published_version_id, d.status, d.create_dept, d.create_by, d.update_time::text AS update_time, \
                   d.update_time::text AS updateTime, \
                   (SELECT COALESCE(MAX(v.version_no), 0) FROM rpt_dashboard_version v \
                     WHERE v.tenant_id = d.tenant_id AND v.dashboard_id = d.dashboard_id) AS latest_version_no, \
                   EXISTS(SELECT 1 FROM rpt_dashboard_favorite f WHERE f.tenant_id = d.tenant_id \
                     AND f.user_id = CAST($2 AS bigint) AND f.dashboard_id = d.dashboard_id) AS favorite \
            FROM rpt_dashboard d WHERE d.tenant_id = $1 AND d.dashboard_id = CAST($3 AS bigint)) t",
        &[util::opt(tenant_id), util::opt(user_id), util::opt(dashboard_id)],
    )
    .await?;
    Ok(row.map(decorate_row))
}

async fn create_dashboard(state: &AppState, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let name = str_field(body, &["name", "dashboardName", "dashboard_name"])
        .ok_or_else(|| util::bad(locale, "bill.required"))?
        .to_string();
    if name.chars().count() > 100 {
        return Err(bad(locale, "report.layout_invalid", "name 长度不得超过 100"));
    }
    let (definition, def_text) = normalize_definition(locale, body, None)?;
    let mut conn = state.pool.acquire().await?;
    let refs = ensure_reports_exist(&mut conn, locale, &auth.tenant_id, &definition).await?;
    let dashboard_id = util::next_id(&mut conn, "rpt_dashboard", "dashboard_id").await?;
    let code = match str_field(body, &["code", "dashboardCode", "dashboard_code"]) {
        Some(c) => {
            if c.chars().count() > 64 {
                return Err(bad(locale, "report.layout_invalid", "code 长度不得超过 64"));
            }
            let exists = util::scalar(
                &mut conn,
                "SELECT dashboard_id::text FROM rpt_dashboard WHERE tenant_id = $1 AND code = $2 LIMIT 1",
                &[util::opt(&auth.tenant_id), util::opt(c)],
            )
            .await?;
            if exists.is_some() {
                return Err(bad(locale, "report.dashboard_code_exists", c));
            }
            c.to_string()
        }
        None => format!("DASH{dashboard_id}"),
    };
    util::exec(
        &mut conn,
        "INSERT INTO rpt_dashboard (dashboard_id, tenant_id, code, name, definition_json, revision, published_version_id, status, create_dept, create_by, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, 1, NULL, 'DRAFT', CAST($6 AS bigint), CAST($6 AS bigint), now())",
        &[util::opt(dashboard_id), util::opt(&auth.tenant_id), util::opt(&code), util::opt(&name), util::opt(&def_text), util::opt(auth.user_id)],
    )
    .await?;
    let detail = load_dashboard(&mut conn, &auth.tenant_id, auth.user_id, dashboard_id)
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    Ok(Json(ApiEnvelope::ok(json!({ "dashboard": detail, "definition": definition, "dependencies": refs }))))
}

async fn update_dashboard(state: &AppState, auth: &AuthContext, body: &Value, dashboard_id: i64) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let mut conn = state.pool.acquire().await?;
    let Some(current) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT dashboard_id, code, name, definition_json, revision, status FROM rpt_dashboard \
         WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if current.get("status").and_then(Value::as_str) == Some("ARCHIVED") {
        return Err(bad(locale, "report.dashboard_archived", "已归档看板不可编辑"));
    }
    let has_def = body.get("definition").is_some() || body.get("definitionJson").is_some() || body.get("definition_json").is_some()
        || body.get("widgets").is_some() || body.get("layout").is_some();
    let (definition, def_text) = if has_def {
        let (d, t) = normalize_definition(locale, body, None)?;
        (Some(d), Some(t))
    } else {
        (None, None)
    };
    if let Some(def) = &definition {
        ensure_reports_exist(&mut conn, locale, &auth.tenant_id, def).await?;
    }
    let name = match str_field(body, &["name", "dashboardName", "dashboard_name"]) {
        Some(n) => n.to_string(),
        None => current.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
    };
    let code = match str_field(body, &["code", "dashboardCode", "dashboard_code"]) {
        Some(c) => {
            let exists = util::scalar(
                &mut conn,
                "SELECT dashboard_id::text FROM rpt_dashboard WHERE tenant_id = $1 AND code = $2 AND dashboard_id <> CAST($3 AS bigint) LIMIT 1",
                &[util::opt(&auth.tenant_id), util::opt(c), util::opt(dashboard_id)],
            )
            .await?;
            if exists.is_some() {
                return Err(bad(locale, "report.dashboard_code_exists", c));
            }
            c.to_string()
        }
        None => current.get("code").and_then(Value::as_str).unwrap_or("").to_string(),
    };
    let old_def = current.get("definition_json").and_then(Value::as_str).unwrap_or("").to_string();
    let new_def = def_text.unwrap_or(old_def);
    let revision = current.get("revision").and_then(Value::as_i64).unwrap_or(1) + 1;
    util::exec(
        &mut conn,
        "UPDATE rpt_dashboard SET code = $1, name = $2, definition_json = $3, revision = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $5 AND dashboard_id = CAST($6 AS bigint)",
        &[util::opt(&code), util::opt(&name), util::opt(&new_def), util::opt(revision), util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await?;
    let detail = load_dashboard(&mut conn, &auth.tenant_id, auth.user_id, dashboard_id)
        .await?
        .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
    Ok(Json(ApiEnvelope::ok(json!({ "dashboard": detail, "saved": true, "revision": revision, "definition": definition }))))
}

async fn publish_dashboard(state: &AppState, auth: &AuthContext, dashboard_id: i64) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let mut conn = state.pool.acquire().await?;
    let Some(row) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT dashboard_id, code, name, definition_json, revision, status, published_version_id \
         FROM rpt_dashboard WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) == Some("ARCHIVED") {
        return Err(bad(locale, "report.dashboard_archived", "已归档看板不可发布"));
    }
    let raw_def = row.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
    let def = parse_definition(&raw_def);
    let widget_count = def.get("widgets").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
    if widget_count == 0 {
        return Err(bad(locale, "report.layout_empty", "发布前至少需要 1 个组件"));
    }
    // 重新按当前规则校验并规范化，保证发布快照合法
    let body_for_norm = json!({ "definition": def });
    let (normalized, def_text) = normalize_definition(locale, &body_for_norm, None)?;
    let refs = ensure_reports_exist(&mut conn, locale, &auth.tenant_id, &normalized).await?;
    let version_no = util::scalar(
        &mut conn,
        "SELECT (COALESCE(MAX(version_no), 0) + 1)::text FROM rpt_dashboard_version WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(1);
    let version_id = util::next_id(&mut conn, "rpt_dashboard_version", "version_id").await?;
    let checksum = hex(&sha256(def_text.as_bytes()));
    let dependency = json!({
        "dashboardId": dashboard_id,
        "code": row.get("code").cloned().unwrap_or(Value::Null),
        "reports": refs,
        "widgetIds": normalized.get("widgets").and_then(Value::as_array).map(|a| a.iter().filter_map(|w| w.get("id").cloned()).collect::<Vec<_>>()).unwrap_or_default(),
    });
    let dep_text = serde_json::to_string(&dependency).unwrap_or_else(|_| "{}".to_string());
    util::exec(
        &mut conn,
        "INSERT INTO rpt_dashboard_version (version_id, dashboard_id, tenant_id, version_no, definition_json, dependency_json, checksum, create_by, create_time) \
         VALUES (CAST($1 AS bigint), CAST($2 AS bigint), $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS bigint), now())",
        &[util::opt(version_id), util::opt(dashboard_id), util::opt(&auth.tenant_id), util::opt(version_no), util::opt(&def_text), util::opt(&dep_text), util::opt(&checksum), util::opt(auth.user_id)],
    )
    .await?;
    // 同步保存规范化草稿并指向发布版本
    util::exec(
        &mut conn,
        "UPDATE rpt_dashboard SET definition_json = $1, published_version_id = CAST($2 AS bigint), status = 'PUBLISHED', update_time = now() \
         WHERE tenant_id = $3 AND dashboard_id = CAST($4 AS bigint)",
        &[util::opt(&def_text), util::opt(version_id), util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await?;
    let detail = load_dashboard(&mut conn, &auth.tenant_id, auth.user_id, dashboard_id).await?.unwrap_or(Value::Null);
    Ok(Json(ApiEnvelope::ok(json!({
        "dashboardId": dashboard_id,
        "code": row.get("code").cloned().unwrap_or(Value::Null),
        "name": row.get("name").cloned().unwrap_or(Value::Null),
        "publishedVersionId": version_id,
        "versionId": version_id,
        "versionNo": version_no,
        "checksum": checksum,
        "status": "PUBLISHED",
        "widgetCount": widget_count,
        "dependencies": dependency,
        "definition": normalized,
        "publishedAt": detail.get("update_time").cloned().unwrap_or(Value::Null),
        "dashboard": detail,
    }))))
}

async fn load_version(
    conn: &mut sqlx::PgConnection,
    tenant_id: &str,
    dashboard_id: Option<i64>,
    version_id: Option<i64>,
) -> Result<Option<Value>, ApiError> {
    let row = if let Some(vid) = version_id {
        util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT version_id, dashboard_id, tenant_id, version_no, definition_json, dependency_json, checksum, create_by, create_time::text AS create_time \
             FROM rpt_dashboard_version WHERE tenant_id = $1 AND version_id = CAST($2 AS bigint)) t",
            &[util::opt(tenant_id), util::opt(vid)],
        )
        .await?
    } else if let Some(did) = dashboard_id {
        util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT v.version_id, v.dashboard_id, v.tenant_id, v.version_no, v.definition_json, v.dependency_json, v.checksum, v.create_by, v.create_time::text AS create_time \
             FROM rpt_dashboard_version v JOIN rpt_dashboard d ON d.dashboard_id = v.dashboard_id AND d.tenant_id = v.tenant_id \
             WHERE v.tenant_id = $1 AND v.dashboard_id = CAST($2 AS bigint) AND v.version_id = d.published_version_id) t",
            &[util::opt(tenant_id), util::opt(did)],
        )
        .await?
    } else {
        None
    };
    Ok(row.map(|mut v| {
        if let Some(obj) = v.as_object_mut() {
            let def_raw = obj.get("definition_json").and_then(Value::as_str).unwrap_or("{}").to_string();
            let dep_raw = obj.get("dependency_json").and_then(Value::as_str).unwrap_or("{}").to_string();
            let def = parse_definition(&def_raw);
            obj.insert("definition".to_string(), def);
            obj.insert("dependency".to_string(), parse_definition(&dep_raw));
            obj.insert("versionId".to_string(), obj.get("version_id").cloned().unwrap_or(Value::Null));
            obj.insert("versionNo".to_string(), obj.get("version_no").cloned().unwrap_or(Value::Null));
            obj.insert("dashboardId".to_string(), obj.get("dashboard_id").cloned().unwrap_or(Value::Null));
            obj.insert("checksumSha256".to_string(), obj.get("checksum").cloned().unwrap_or(Value::Null));
        }
        v
    }))
}

fn chart_payload(rows: &[Value], columns: &[String], config: &Value) -> Value {
    let x_col = config.get("x").or_else(|| config.get("xAxis")).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        .or_else(|| columns.first().cloned())
        .unwrap_or_default();
    let numeric_columns: Vec<String> = columns.iter().filter(|c| rows.iter().any(|r| matches!(r.get(c.as_str()), Some(Value::Number(_))))).cloned().collect();
    let y_col = config.get("y").or_else(|| config.get("yAxis")).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        .or_else(|| numeric_columns.iter().find(|c| **c != x_col).cloned())
        .or_else(|| numeric_columns.first().cloned())
        .or_else(|| columns.iter().find(|c| **c != x_col).cloned())
        .unwrap_or_default();
    let chart_type = config.get("chartType").or_else(|| config.get("chart_type")).and_then(Value::as_str).map(|s| s.trim().to_lowercase())
        .filter(|s| matches!(s.as_str(), "bar" | "line" | "pie"))
        .unwrap_or_else(|| "bar".to_string());
    let mut labels = Vec::new();
    let mut values = Vec::new();
    for row in rows {
        labels.push(json!(value_text(row.get(x_col.as_str()))));
        let val = match row.get(y_col.as_str()) {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        };
        values.push(val);
    }
    json!({ "chartType": chart_type, "x": x_col, "y": y_col, "labels": labels, "values": values, "rowCount": rows.len() })
}

fn value_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn kpi_payload(rows: &[Value], columns: &[String], config: &Value) -> Value {
    let agg = config.get("agg").or_else(|| config.get("aggregate")).and_then(Value::as_str).map(|s| s.trim().to_lowercase()).unwrap_or_else(|| "sum".to_string());
    let numeric_columns: Vec<String> = columns.iter().filter(|c| rows.iter().any(|r| matches!(r.get(c.as_str()), Some(Value::Number(_))))).cloned().collect();
    let value_col = config.get("valueColumn").or_else(|| config.get("value_column")).or_else(|| config.get("field")).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        .or_else(|| numeric_columns.first().cloned())
        .or_else(|| columns.first().cloned())
        .unwrap_or_default();
    let count = rows.len();
    if agg == "count" {
        return json!({ "value": count as f64, "rawValue": count, "agg": agg, "column": value_col, "rowCount": count });
    }
    let nums: Vec<f64> = rows.iter().filter_map(|r| match r.get(value_col.as_str()) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    }).collect();
    let value = match agg.as_str() {
        "avg" | "mean" => if nums.is_empty() { 0.0 } else { nums.iter().sum::<f64>() / nums.len() as f64 },
        "min" => nums.iter().cloned().fold(f64::INFINITY, f64::min).min(f64::INFINITY).min(f64::MAX),
        "max" => nums.iter().cloned().fold(f64::NEG_INFINITY, f64::max).max(f64::NEG_INFINITY).max(f64::MIN),
        "last" => nums.last().cloned().unwrap_or(0.0),
        "first" => nums.first().cloned().unwrap_or(0.0),
        _ => nums.iter().sum::<f64>(),
    };
    let value = if value.is_finite() { value } else { 0.0 };
    let rounded = (value * 10000.0).round() / 10000.0;
    json!({ "value": rounded, "agg": agg, "column": value_col, "numericCount": nums.len(), "rowCount": count })
}

async fn render_dashboard(
    state: &AppState,
    auth: &AuthContext,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let segs: Vec<&str> = rel.split('/').collect();
    // rel = dashboards/{id}/render
    let dashboard_id = segs.get(1).and_then(|s| s.parse::<i64>().ok()).ok_or_else(|| util::bad(locale, "bill.required"))?;
    let mut conn = state.pool.acquire().await?;
    let Some(dash) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT dashboard_id, code, name, definition_json, status, published_version_id FROM rpt_dashboard \
         WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if dash.get("status").and_then(Value::as_str) == Some("ARCHIVED") {
        return Err(bad(locale, "report.dashboard_archived", "已归档看板不可渲染"));
    }
    let req_version = opt_i64(body.get("versionId").or_else(|| body.get("version_id")))
        .or_else(|| query_param(query, "versionId").and_then(|v| v.parse::<i64>().ok()));
    let source_hint = body.get("source").or_else(|| body.get("mode")).and_then(Value::as_str).map(|s| s.to_lowercase())
        .or_else(|| query_param(query, "source").map(|s| s.to_lowercase()));
    let preview = body.get("preview").and_then(Value::as_bool).unwrap_or(false)
        || matches!(source_hint.as_deref(), Some("draft") | Some("designer"))
        || query_param(query, "source") == Some("draft");
    let mut source = "draft".to_string();
    let mut version_id_out: Option<i64> = None;
    let mut version_no_out: Option<i64> = None;
    let mut def = parse_definition(dash.get("definition_json").and_then(Value::as_str).unwrap_or("{}"));
    if let Some(vid) = req_version {
        let Some(ver) = load_version(&mut conn, &auth.tenant_id, None, Some(vid)).await? else {
            return Err(util::not_found(locale, "bill.not_found"));
        };
        if ver.get("dashboard_id").and_then(Value::as_i64) != Some(dashboard_id) {
            return Err(util::not_found(locale, "bill.not_found"));
        }
        def = ver.get("definition").cloned().unwrap_or_else(|| json!({}));
        source = "version".to_string();
        version_id_out = ver.get("version_id").and_then(Value::as_i64);
        version_no_out = ver.get("version_no").and_then(Value::as_i64);
    } else if !preview {
        if let Some(pub_vid) = dash.get("published_version_id").and_then(Value::as_i64) {
            if let Some(ver) = load_version(&mut conn, &auth.tenant_id, None, Some(pub_vid)).await? {
                def = ver.get("definition").cloned().unwrap_or_else(|| json!({}));
                source = "published".to_string();
                version_id_out = ver.get("version_id").and_then(Value::as_i64);
                version_no_out = ver.get("version_no").and_then(Value::as_i64);
            }
        }
    }
    let widgets = def.get("widgets").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut rendered = Vec::with_capacity(widgets.len());
    for widget in &widgets {
        let wtype = widget.get("type").and_then(Value::as_str).unwrap_or("table").to_string();
        let mut out = Map::new();
        out.insert("id".to_string(), widget.get("id").cloned().unwrap_or(Value::Null));
        out.insert("type".to_string(), json!(wtype));
        out.insert("title".to_string(), widget.get("title").cloned().unwrap_or(Value::Null));
        for key in ["x", "y", "w", "h", "config", "reportId"] {
            out.insert(key.to_string(), widget.get(key).cloned().unwrap_or(Value::Null));
        }
        let config = widget.get("config").cloned().unwrap_or_else(|| json!({}));
        match wtype.as_str() {
            "text" | "markdown" => {
                let content = config.get("content").or_else(|| widget.get("content")).and_then(Value::as_str).unwrap_or("").to_string();
                out.insert("content".to_string(), json!(content));
                out.insert("data".to_string(), json!({ "text": content }));
            }
            "kpi" | "chart" | "table" => {
                let Some(rid) = opt_i64(widget.get("reportId")) else {
                    out.insert("data".to_string(), Value::Null);
                    out.insert("error".to_string(), json!("report.widget_report_missing: 未绑定报表"));
                    rendered.push(Value::Object(out));
                    continue;
                };
                match load_report_dataset(&mut conn, locale, rid).await {
                    Ok((code, mut columns, mut rows)) => {
                        apply_report_perms(state, auth, &mut columns, &mut rows).await;
                        match wtype.as_str() {
                            "table" => {
                                out.insert("reportCode".to_string(), json!(code));
                                out.insert("columns".to_string(), json!(columns));
                                out.insert("rows".to_string(), json!(rows));
                                out.insert("rowCount".to_string(), json!(rows.len()));
                                out.insert("data".to_string(), json!({ "columns": columns, "rows": rows, "rowCount": rows.len() }));
                            }
                            "chart" => {
                                let payload = chart_payload(&rows, &columns, &config);
                                out.insert("reportCode".to_string(), json!(code));
                                if let Some(pobj) = payload.as_object() {
                                    for (k, v) in pobj { out.insert(k.clone(), v.clone()); }
                                }
                                out.insert("data".to_string(), payload);
                            }
                            _ => {
                                let payload = kpi_payload(&rows, &columns, &config);
                                out.insert("reportCode".to_string(), json!(code));
                                if let Some(pobj) = payload.as_object() {
                                    for (k, v) in pobj { out.insert(k.clone(), v.clone()); }
                                }
                                out.insert("data".to_string(), payload);
                            }
                        }
                    }
                    Err(err) => {
                        out.insert("data".to_string(), Value::Null);
                        out.insert("error".to_string(), json!(error_message(&err.0)));
                    }
                }
            }
            _ => {
                out.insert("data".to_string(), Value::Null);
            }
        }
        rendered.push(Value::Object(out));
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "dashboardId": dashboard_id,
        "dashboard_id": dashboard_id,
        "code": dash.get("code").cloned().unwrap_or(Value::Null),
        "name": dash.get("name").cloned().unwrap_or(Value::Null),
        "source": source,
        "versionId": version_id_out,
        "versionNo": version_no_out,
        "layout": def.get("layout").cloned().unwrap_or(Value::Null),
        "widgets": rendered,
        "widgetCount": rendered.len(),
        "renderedAt": chrono::Utc::now().to_rfc3339(),
    }))))
}

async fn list_versions(state: &AppState, auth: &AuthContext, dashboard_id: i64) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let mut conn = state.pool.acquire().await?;
    let Some(pub_id_raw) = util::scalar(
        &mut conn,
        "SELECT COALESCE(published_version_id, 0)::text FROM rpt_dashboard WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let pub_id: Option<i64> = { let n: i64 = pub_id_raw.parse().unwrap_or(0); if n > 0 { Some(n) } else { None } };
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT version_id, version_no, checksum, dependency_json, definition_json, create_by, create_time::text AS create_time \
         FROM rpt_dashboard_version WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint) ORDER BY version_no DESC) t",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    )
    .await?;
    let items: Vec<Value> = rows.into_iter().map(|row| {
        let mut obj = row.as_object().cloned().unwrap_or_default();
        let def_raw = obj.remove("definition_json").and_then(|v| v.as_str().and_then(|s| serde_json::from_str::<Value>(s).ok())).unwrap_or(Value::Null);
        let dep_raw = obj.remove("dependency_json").and_then(|v| v.as_str().and_then(|s| serde_json::from_str::<Value>(s).ok())).unwrap_or(Value::Null);
        let widget_count = def_raw.get("widgets").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        obj.insert("widgetCount".to_string(), json!(widget_count));
        obj.insert("dependency".to_string(), dep_raw);
        Value::Object(obj)
    }).collect();
    Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": items.len(), "publishedVersionId": pub_id, "dashboardId": dashboard_id }))))
}

async fn sources_for_version(state: &AppState, auth: &AuthContext, version_id: i64) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let mut conn = state.pool.acquire().await?;
    let Some(ver) = load_version(&mut conn, &auth.tenant_id, None, Some(version_id)).await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let mut sources = Vec::new();
    let mut seen_reports: Vec<i64> = Vec::new();
    if let Some(widgets) = ver.get("definition").and_then(|d| d.get("widgets")).and_then(Value::as_array) {
        for w in widgets {
            if let Some(rid) = opt_i64(w.get("reportId")) {
                if seen_reports.contains(&rid) {
                    continue;
                }
                seen_reports.push(rid);
                let row = util::one(
                    &mut conn,
                    "SELECT row_to_json(t)::text FROM (SELECT report_id, code, name, kind, status, draft_revision FROM rpt_definition WHERE tenant_id = $1 AND report_id = CAST($2 AS bigint)) t",
                    &[util::opt(&auth.tenant_id), util::opt(rid)],
                ).await?;
                sources.push(json!({
                    "widgetId": w.get("id").cloned().unwrap_or(Value::Null),
                    "reportId": rid,
                    "exists": row.is_some(),
                    "report": row,
                }));
            }
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({ "versionId": version_id, "dashboardId": ver.get("dashboard_id").cloned().unwrap_or(Value::Null), "versionNo": ver.get("version_no").cloned().unwrap_or(Value::Null), "definition": ver.get("definition").cloned().unwrap_or(Value::Null), "sources": sources }))))
}

async fn change_state(state: &AppState, auth: &AuthContext, dashboard_id: i64, body: &Value) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let mut conn = state.pool.acquire().await?;
    let Some(row) = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT dashboard_id, status, published_version_id FROM rpt_dashboard WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    ).await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let action = body.get("action").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
    let raw_status = body.get("status").or_else(|| body.get("state")).and_then(Value::as_str).unwrap_or("").trim().to_uppercase();
    let target = match (action.as_str(), raw_status.as_str()) {
        ("archive", _) | (_, "ARCHIVED") => "ARCHIVED".to_string(),
        ("restore", _) | ("draft", _) | (_, "DRAFT") => "DRAFT".to_string(),
        ("publish", _) | (_, "PUBLISHED") => "PUBLISHED".to_string(),
        _ => return Err(bad(locale, "report.invalid_state", "status 仅支持 DRAFT/PUBLISHED/ARCHIVED")),
    };
    if target == "PUBLISHED" && row.get("published_version_id").and_then(Value::as_i64).is_none() {
        return Err(bad(locale, "report.not_published", "尚未发布，请先调用 publish"));
    }
    util::exec(
        &mut conn,
        "UPDATE rpt_dashboard SET status = $1, update_time = now() WHERE tenant_id = $2 AND dashboard_id = CAST($3 AS bigint)",
        &[util::opt(&target), util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    ).await?;
    let detail = load_dashboard(&mut conn, &auth.tenant_id, auth.user_id, dashboard_id).await?.unwrap_or(Value::Null);
    Ok(Json(ApiEnvelope::ok(json!({ "dashboardId": dashboard_id, "status": target, "dashboard": detail }))))
}

async fn toggle_favorite(state: &AppState, auth: &AuthContext, dashboard_id: i64, body: &Value) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let mut conn = state.pool.acquire().await?;
    let Some(_) = util::scalar(
        &mut conn,
        "SELECT dashboard_id::text FROM rpt_dashboard WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
    ).await? else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let existing = util::scalar(
        &mut conn,
        "SELECT dashboard_id::text FROM rpt_dashboard_favorite WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND dashboard_id = CAST($3 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(auth.user_id), util::opt(dashboard_id)],
    ).await?.is_some();
    let desired = body.get("favorite").and_then(Value::as_bool).unwrap_or(!existing);
    if desired {
        util::exec(
            &mut conn,
            "INSERT INTO rpt_dashboard_favorite (tenant_id, user_id, dashboard_id) VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint)) ON CONFLICT DO NOTHING",
            &[util::opt(&auth.tenant_id), util::opt(auth.user_id), util::opt(dashboard_id)],
        ).await?;
    } else {
        util::exec(
            &mut conn,
            "DELETE FROM rpt_dashboard_favorite WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND dashboard_id = CAST($3 AS bigint)",
            &[util::opt(&auth.tenant_id), util::opt(auth.user_id), util::opt(dashboard_id)],
        ).await?;
    }
    Ok(Json(ApiEnvelope::ok(json!({ "dashboardId": dashboard_id, "favorite": desired }))))
}

/// `rel` 为去掉 `/api/v1/report/` 前缀后的路径（如 `dashboards/3/publish`）。
pub async fn handle(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    query: &str,
    body: &Value,
) -> ApiResult<Value> {
    let locale = Locale::Zh;
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    // segs[0] == "dashboards"
    let second = segs.get(1).copied().unwrap_or("");
    let third = segs.get(2).copied().unwrap_or("");
    let fourth = segs.get(3).copied().unwrap_or("");

    // /dashboards
    if segs.len() == 1 {
        return match method {
            "GET" => {
                let mut conn = state.pool.acquire().await?;
                let page_num = query_i64(query, "pageNum", 1).max(1);
                let page_size = query_i64(query, "pageSize", 50).clamp(1, 200);
                let offset = (page_num - 1) * page_size;
                let search = query_param(query, "search").or_else(|| query_param(query, "keyword")).map(|s| s.to_string());
                let status = query_param(query, "status").map(|s| s.to_uppercase());
                let total = util::scalar(
                    &mut conn,
                    "SELECT COUNT(*)::text FROM rpt_dashboard d WHERE d.tenant_id = $1 \
                     AND ($2::text IS NULL OR d.code ILIKE '%' || $2 || '%' OR d.name ILIKE '%' || $2 || '%') \
                     AND ($3::text IS NULL OR d.status = $3)",
                    &[util::opt(&auth.tenant_id), search.clone(), status.clone()],
                ).await?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
                let rows = util::rows(
                    &mut conn,
                    "SELECT row_to_json(t)::text FROM ( \
                        SELECT d.dashboard_id, d.tenant_id, d.code, d.name, d.definition_json, d.revision, d.published_version_id, d.status, \
                               d.create_dept, d.create_by, d.update_time::text AS update_time, d.update_time::text AS updateTime, \
                               EXISTS(SELECT 1 FROM rpt_dashboard_favorite f WHERE f.tenant_id = d.tenant_id AND f.user_id = CAST($4 AS bigint) AND f.dashboard_id = d.dashboard_id) AS favorite \
                        FROM rpt_dashboard d WHERE d.tenant_id = $1 \
                          AND ($2::text IS NULL OR d.code ILIKE '%' || $2 || '%' OR d.name ILIKE '%' || $2 || '%') \
                          AND ($3::text IS NULL OR d.status = $3) \
                        ORDER BY d.update_time DESC, d.dashboard_id DESC LIMIT CAST($5 AS bigint) OFFSET CAST($6 AS bigint)) t",
                    &[util::opt(&auth.tenant_id), search, status, util::opt(auth.user_id), util::opt(page_size), util::opt(offset)],
                ).await?;
                let items: Vec<Value> = rows.into_iter().map(decorate_row).collect();
                Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": total, "pageNum": page_num, "pageSize": page_size, "resource": "dashboards" }))))
            }
            "POST" => create_dashboard(state, auth, body).await,
            _ => Err(util::bad(locale, "bill.invalid_operation")),
        };
    }

    // /dashboards/favorites
    if second == "favorites" && method == "GET" {
        let mut conn = state.pool.acquire().await?;
        let rows = util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM ( \
                SELECT d.dashboard_id, d.tenant_id, d.code, d.name, d.definition_json, d.revision, d.published_version_id, d.status, \
                       d.create_dept, d.create_by, d.update_time::text AS update_time, true AS favorite \
                FROM rpt_dashboard_favorite f JOIN rpt_dashboard d ON d.dashboard_id = f.dashboard_id AND d.tenant_id = f.tenant_id \
                WHERE f.tenant_id = $1 AND f.user_id = CAST($2 AS bigint) AND d.tenant_id = $1 ORDER BY d.update_time DESC) t",
            &[util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        ).await?;
        let items: Vec<Value> = rows.into_iter().map(decorate_row).collect();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": items.len() }))));
    }

    // /dashboards/sources/{versionId}
    if second == "sources" {
        let vid = third.parse::<i64>().map_err(|_| util::bad(locale, "bill.required"))?;
        return sources_for_version(state, auth, vid).await;
    }

    // /dashboards/{id}...
    let dashboard_id = second.parse::<i64>().map_err(|_| util::bad(locale, "bill.required"))?;

    if segs.len() == 2 {
        return match method {
            "GET" => {
                let mut conn = state.pool.acquire().await?;
                let detail = load_dashboard(&mut conn, &auth.tenant_id, auth.user_id, dashboard_id).await?
                    .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
                Ok(Json(ApiEnvelope::ok(detail)))
            }
            "PUT" | "PATCH" => update_dashboard(state, auth, body, dashboard_id).await,
            "DELETE" => {
                let mut conn = state.pool.acquire().await?;
                let affected = util::exec(
                    &mut conn,
                    "DELETE FROM rpt_dashboard WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)",
                    &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
                ).await?;
                if affected == 0 {
                    return Err(util::not_found(locale, "bill.not_found"));
                }
                util::exec(
                    &mut conn,
                    "DELETE FROM rpt_dashboard_favorite WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)",
                    &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
                ).await?;
                util::exec(
                    &mut conn,
                    "DELETE FROM rpt_dashboard_version WHERE tenant_id = $1 AND dashboard_id = CAST($2 AS bigint)",
                    &[util::opt(&auth.tenant_id), util::opt(dashboard_id)],
                ).await?;
                Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1, "dashboardId": dashboard_id }))))
            }
            _ => Err(util::bad(locale, "bill.invalid_operation")),
        };
    }

    match (third, method) {
        ("publish", "POST") => publish_dashboard(state, auth, dashboard_id).await,
        ("published", "GET") => {
            let mut conn = state.pool.acquire().await?;
            let detail = load_dashboard(&mut conn, &auth.tenant_id, auth.user_id, dashboard_id).await?
                .ok_or_else(|| util::not_found(locale, "bill.not_found"))?;
            let Some(pub_id) = detail.get("published_version_id").and_then(Value::as_i64) else {
                return Err(bad(locale, "report.not_published", "尚未发布"));
            };
            let Some(ver) = load_version(&mut conn, &auth.tenant_id, None, Some(pub_id)).await? else {
                return Err(util::not_found(locale, "bill.not_found"));
            };
            let mut out = ver;
            if let Some(obj) = out.as_object_mut() {
                obj.insert("code".to_string(), detail.get("code").cloned().unwrap_or(Value::Null));
                obj.insert("name".to_string(), detail.get("name").cloned().unwrap_or(Value::Null));
                obj.insert("publishedAt".to_string(), detail.get("update_time").cloned().unwrap_or(Value::Null));
            }
            Ok(Json(ApiEnvelope::ok(out)))
        }
        ("render", "POST") => render_dashboard(state, auth, rel, query, body).await,
        ("state", "POST" | "PUT") => change_state(state, auth, dashboard_id, body).await,
        ("favorite", "PUT" | "POST") => toggle_favorite(state, auth, dashboard_id, body).await,
        ("versions", "GET") => list_versions(state, auth, dashboard_id).await,
        ("versions", "POST") if !fourth.is_empty() => publish_dashboard(state, auth, dashboard_id).await,
        _ => Err(util::bad(locale, "bill.invalid_operation")),
    }
}
