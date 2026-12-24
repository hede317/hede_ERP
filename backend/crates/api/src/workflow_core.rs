//! Day 38 / Batch WF-2 + Day 132：workflow 核心控制器真实数据库 CRUD（category/task/process/model/instance/flowConfig 等）。
//! 由 cover::dispatch 在 `/workflow/...` 前缀下优先调用；未覆盖的扩展端点继续走统一兜底。

use axum::Json;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use hede_ERP_common::i18n::Locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

fn table_of(first: &str) -> Option<(&'static str, &'static str)> {
    match first {
        "category" => Some(("wf_category", "category_id")),
        "process" | "model" | "deploy" => Some(("wf_bpmn_definition", "def_id")),
        "task" => Some(("wf_bpmn_task", "task_id")),
        "instance" => Some(("wf_bpmn_instance", "instance_id")),
        "flowConfig" => Some(("wf_flow_config", "id")),
        "form" => Some(("wf_form", "form_id")),
        "customForm" => Some(("wf_custom_form", "id")),
        "customRule" => Some(("wf_custom_rule", "id")),
        "ddFlow" => Some(("wf_dd_flow", "id")),
        "defaultOperate" => Some(("wf_default_operate", "id")),
        "demo" => Some(("wf_demo", "demo_id")),
        "myBusiness" => Some(("wf_my_business", "id")),
        "nform" => Some(("wf_nform", "form_id")),
        "operateRule" => Some(("wf_operate_rule", "id")),
        _ => None,
    }
}

fn normalize_key(s: &str) -> String { s.chars().filter(|c| *c != '_' && *c != '-').flat_map(|c| c.to_lowercase()).collect() }

fn snake_case(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 { out.push('_'); }
            out.push(ch.to_ascii_lowercase());
        } else { out.push(ch); }
    }
    out
}

fn body_id(body: &Value, pk: &str) -> Option<i64> {
    let obj = body.as_object()?;
    if pk == "id" {
        if let Some(v) = body.get("id").and_then(util::value_as_i64) { return Some(v); }
    }
    for (k, v) in obj {
        if normalize_key(k) == normalize_key(pk) {
            if let Some(id) = util::value_as_i64(v) { return Some(id); }
        }
    }
    None
}

async fn load_columns(conn: &mut sqlx::PgConnection, table: &str) -> Result<Vec<(String, String)>, ApiError> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT column_name, data_type FROM information_schema.columns WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position")
        .bind(table).fetch_all(&mut *conn).await?;
    Ok(rows)
}

fn has_col(cols: &[(String, String)], name: &str) -> bool { cols.iter().any(|(c, _)| c == name) }
fn col_type<'a>(cols: &'a [(String, String)], name: &str) -> &'a str {
    cols.iter().find(|(c, _)| c == name).map(|(_, t)| t.as_str()).unwrap_or("text")
}

fn bind_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        other => Some(other.to_string()),
    }
}

async fn fetch_by_pk(conn: &mut sqlx::PgConnection, table: &str, pk: &str, id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, &format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE {} = CAST($1 AS bigint)) t", table, pk), &[util::opt(id)]).await.map_err(ApiError::from)
}

async fn fetch_scoped(conn: &mut sqlx::PgConnection, table: &str, pk: &str, id: i64, tenant: &str) -> Result<Option<Value>, ApiError> {
    let row = fetch_by_pk(conn, table, pk, id).await?;
    Ok(match row {
        Some(r) => {
            if let Some(t) = r.get("tenant_id").and_then(Value::as_str) { if !t.is_empty() && t != tenant { None } else { Some(r) } } else { Some(r) }
        }
        None => None,
    })
}

async fn next_id(conn: &mut sqlx::PgConnection, table: &str, pk: &str) -> Result<i64, ApiError> {
    let sql = format!("SELECT COALESCE(MAX({}), 0) + 1 FROM {}", pk, table);
    let id: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.clone())).fetch_one(&mut *conn).await?;
    Ok(id)
}

async fn list_rows(conn: &mut sqlx::PgConnection, tenant: &str, table: &str, cols: &[(String, String)], query: &str) -> Result<Value, ApiError> {
    let has_tenant = has_col(cols, "tenant_id");
    let has_del = has_col(cols, "del_flag");
    let mut wh = vec!["1=1".to_string()];
    if has_tenant { wh.push("tenant_id = $1".to_string()); }
    if has_del { wh.push("COALESCE(del_flag, '0') = '0'".to_string()); }
    let mut params: Vec<Option<String>> = Vec::new();
    if has_tenant { params.push(util::opt(tenant)); }
    let kw = query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == "keyword").map(|(_, v)| v.to_string()).unwrap_or_default();
    if !kw.is_empty() && (has_col(cols, "name") || has_col(cols, "task_name") || has_col(cols, "category_name")) {
        let col = if has_col(cols, "category_name") { "category_name" } else if has_col(cols, "task_name") { "task_name" } else { "name" };
        params.push(util::opt(&kw));
        wh.push(format!("{} ILIKE '%' || ${} || '%'", col, params.len()));
    }
    let sql = format!("SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE {} LIMIT 500) t", table, wh.join(" AND "));
    let rows = util::rows(conn, &sql, &params).await?;
    Ok(json!({ "items": rows, "total": rows.len() }))
}

async fn insert_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, table: &str, pk: &str, cols: &[(String, String)], body: &Value) -> Result<Value, ApiError> {
    let mut id = body_id(body, pk).filter(|v| *v > 0).unwrap_or(0);
    if id == 0 { id = next_id(conn, table, pk).await?; }
    let mut names: Vec<String> = vec![pk.to_string()];
    let mut types: Vec<String> = vec![col_type(cols, pk).to_string()];
    let mut vals: Vec<Option<String>> = vec![Some(id.to_string())];
    let obj = body.as_object();
    for (c, t) in cols {
        if c == pk { continue; }
        if c.starts_with("create_") || c == "update_by" || c == "update_time" { continue; }
        if c == "tenant_id" { continue; }
        if c == "del_flag" && !obj.map(|o| o.keys().any(|k| snake_case(k) == "del_flag" || k == "delFlag")).unwrap_or(false) {
            names.push("del_flag".into()); types.push(t.clone()); vals.push(Some("0".into())); continue;
        }
        if let Some(v) = obj.and_then(|o| o.iter().find(|(k, _)| snake_case(k) == *c).map(|(_, v)| v)) {
            if c == "bpmn_json" || c == "content" || c == "form_content" || c == "flow_data" || c == "variables" {
                let s = if v.is_string() { v.as_str().unwrap().to_string() } else { v.to_string() };
                if (*c == "bpmn_json" || *c == "variables") && serde_json::from_str::<Value>(&s).is_err() { return Err(util::bad(Locale::Zh, "workflow.invalid_json")); }
                names.push(c.clone()); types.push(t.clone()); vals.push(Some(s));
            } else if let Some(s) = bind_text(v) {
                names.push(c.clone()); types.push(t.clone()); vals.push(Some(s));
            }
        }
    }
    if has_col(cols, "tenant_id") {
        names.push("tenant_id".into()); types.push(col_type(cols, "tenant_id").into()); vals.push(Some(auth.tenant_id.clone()));
    }
    if has_col(cols, "create_by") { names.push("create_by".into()); types.push(col_type(cols, "create_by").into()); vals.push(Some(auth.user_id.to_string())); }
    if has_col(cols, "create_dept") { names.push("create_dept".into()); types.push(col_type(cols, "create_dept").into()); vals.push(Some(auth.user_id.to_string())); }
    if has_col(cols, "create_time") { names.push("create_time".into()); types.push(col_type(cols, "create_time").into()); vals.push(Some("now()".into())); }
    if has_col(cols, "update_by") { names.push("update_by".into()); types.push(col_type(cols, "update_by").into()); vals.push(Some(auth.user_id.to_string())); }
    if has_col(cols, "update_time") { names.push("update_time".into()); types.push(col_type(cols, "update_time").into()); vals.push(Some("now()".into())); }
    let mut placeholders = Vec::new();
    let mut binds: Vec<Option<String>> = Vec::new();
    for (i, v) in vals.iter().enumerate() {
        let n = i + 1;
        if let Some(s) = v {
            if s == "now()" { placeholders.push("now()".to_string()); } else {
                placeholders.push(format!("CAST(${} AS {})", n, types[i]));
                binds.push(Some(s.clone()));
            }
        } else { placeholders.push("NULL".to_string()); }
    }
    // 重新计算占位编号（跳过 now()/NULL 时参数序号连续）
    let mut final_ph = Vec::new(); let mut idx = 1;
    for (i, v) in vals.iter().enumerate() {
        match v {
            Some(s) if s == "now()" => final_ph.push("now()".to_string()),
            Some(_) => { final_ph.push(format!("CAST(${} AS {})", idx, types[i])); idx += 1; }
            None => final_ph.push("NULL".to_string()),
        }
    }
    let sql = format!("INSERT INTO {} ({}) VALUES ({})", table, names.join(", "), final_ph.join(", "));
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.clone()));
    for b in &binds { q = q.bind(b.clone()); }
    q.execute(&mut *conn).await?;
    fetch_by_pk(conn, table, pk, id).await?.ok_or_else(|| ApiError::from(sqlx::Error::RowNotFound))
}

async fn update_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, table: &str, pk: &str, id: i64, cols: &[(String, String)], body: &Value) -> Result<Value, ApiError> {
    let existing = fetch_scoped(conn, table, pk, id, &auth.tenant_id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let obj = body.as_object();
    let mut sets = Vec::new(); let mut types = Vec::new(); let mut binds: Vec<Option<String>> = Vec::new(); let mut idx = 1;
    for (c, t) in cols {
        if c == pk || c == "tenant_id" || c.starts_with("create_") || c == "update_by" || c == "update_time" { continue; }
        if let Some(v) = obj.and_then(|o| o.iter().find(|(k, _)| snake_case(k) == *c).map(|(_, v)| v)) {
            if v.is_null() { sets.push(format!("{} = NULL", c)); continue; }
            let s = if (*c == "bpmn_json" || *c == "variables") && !v.is_string() { v.to_string() } else if let Some(s) = bind_text(v) { s } else { continue; };
            sets.push(format!("{} = CAST(${} AS {})", c, idx, t));
            types.push(t.clone()); binds.push(Some(s)); idx += 1;
        }
    }
    if sets.is_empty() { return Ok(existing); }
    if has_col(cols, "update_by") { sets.push(format!("update_by = CAST(${} AS {})", idx, col_type(cols, "update_by"))); binds.push(Some(auth.user_id.to_string())); idx += 1; }
    if has_col(cols, "update_time") { sets.push("update_time = now()".to_string()); }
    binds.push(Some(id.to_string()));
    let tenant_clause = if has_col(cols, "tenant_id") { let n = idx + 1; binds.push(Some(auth.tenant_id.clone())); format!(" AND tenant_id = CAST(${} AS varchar)", n) } else { String::new() };
    let sql = format!("UPDATE {} SET {} WHERE {} = CAST(${} AS {}){}", table, sets.join(", "), pk, idx, col_type(cols, pk), tenant_clause);
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.clone()));
    for b in &binds { q = q.bind(b.clone()); }
    q.execute(&mut *conn).await?;
    fetch_by_pk(conn, table, pk, id).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn delete_row(conn: &mut sqlx::PgConnection, table: &str, pk: &str, id: i64, cols: &[(String, String)], tenant: &str) -> Result<Value, ApiError> {
    let _ = fetch_scoped(conn, table, pk, id, tenant).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))?;
    let has_tenant = has_col(cols, "tenant_id");
    if has_col(cols, "del_flag") {
        let sets = if has_col(cols, "update_time") { "del_flag = '1', update_time = now()" } else { "del_flag = '1'" };
        let sql = if has_tenant { format!("UPDATE {} SET {} WHERE {} = CAST($1 AS bigint) AND tenant_id = $2", table, sets, pk) } else { format!("UPDATE {} SET {} WHERE {} = CAST($1 AS bigint)", table, sets, pk) };
        let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.clone())).bind(id);
        if has_tenant { q = q.bind(tenant.to_string()); }
        q.execute(&mut *conn).await?;
    } else {
        let sql = if has_tenant { format!("DELETE FROM {} WHERE {} = CAST($1 AS bigint) AND tenant_id = $2", table, pk) } else { format!("DELETE FROM {} WHERE {} = CAST($1 AS bigint)", table, pk) };
        let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.clone())).bind(id);
        if has_tenant { q = q.bind(tenant.to_string()); }
        q.execute(&mut *conn).await?;
    }
    Ok(json!({ "deleted": 1, "id": id }))
}

pub async fn handle(state: &AppState, auth: &AuthContext, method: &str, path: &str, body: &Value) -> Option<ApiResult<Value>> {
    let query_str = path.split_once('?').map(|(_, q)| q).unwrap_or("");
    let path_only = path.split_once('?').map(|(p, _)| p).unwrap_or(path);
    let rel = path_only.trim_start_matches("/api/v1").trim_start_matches("/workflow/");
    let first = rel.split('/').next().unwrap_or("");
    if first == "identity" {
        return Some(identity(state, auth, rel).await);
    }
    let Some((table, pk)) = table_of(first) else { return None; };
    let mut conn = state.pool.acquire().await.ok()?;
    let segments: Vec<&str> = rel.split('/').collect();
    let last = *segments.last().unwrap_or(&"");
    let cols = load_columns(&mut conn, table).await.ok()?;
    if method == "GET" && first == "process" {
        let action = segments.get(1).copied().unwrap_or("");
        if action == "bpmnXml" {
            let id: i64 = last.parse().unwrap_or(0);
            let row = match fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten() { Some(r) => r, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            let xml = row.get("bpmn_json").and_then(Value::as_str).unwrap_or("").to_string();
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "definitionId": id, "defKey": row.get("def_key"), "name": row.get("name"), "version": row.get("version"), "status": row.get("status"), "bpmnXml": xml, "bpmnJson": xml })))));
        }
        if ["list", "ownList", "getProcesss", "todoList", "claimList", "finishedList", "copyList", "myCopyList"].contains(&action) {
            let items = process_query_list(&mut conn, &auth, action, query_str).await;
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "items": items, "total": items.len() })))));
        }
        if action == "detail" || action == "detailbydataid" {
            let iid: i64 = qp(query_str, "instanceId").parse().ok().or_else(|| qp(query_str, "instance_id").parse().ok()).or_else(|| qp(query_str, "processInstanceId").parse().ok()).unwrap_or(0);
            let id = if iid > 0 { Some(iid) } else {
                let bk = qp(query_str, "businessKey"); let bk = if bk.is_empty() { qp(query_str, "dataId") } else { bk };
                if bk.is_empty() { None } else {
                    let r = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_instance WHERE tenant_id = $1 AND business_key = $2 ORDER BY instance_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&bk)]).await.ok().flatten();
                    r.and_then(|v| v.get("instance_id").and_then(util::value_as_i64))
                }
            };
            return Some(match id {
                Some(i) => match instance_detail_json(&mut conn, &auth.tenant_id, i).await {
                    Some(v) => Ok(Json(ApiEnvelope::ok(v))),
                    None => Err(util::not_found(Locale::Zh, "bill.not_found")),
                },
                None => Err(util::not_found(Locale::Zh, "bill.not_found")),
            });
        }
        if action == "iscompleted" {
            let iid: i64 = qp(query_str, "instanceId").parse().ok().or_else(|| qp(query_str, "instance_id").parse().ok()).unwrap_or(0);
            let inst = match fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten() { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            let st = inst.get("status").and_then(Value::as_str).unwrap_or("").to_string();
            let completed = ["COMPLETED", "STOPPED", "TERMINATED", "CANCELLED", "FAILED"].contains(&st.as_str());
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "instanceId": iid, "completed": completed, "status": st })))));
        }
    }
    if method == "GET" && first == "instance" && segments.get(1).copied() == Some("detail") {
        let iid: i64 = qp(query_str, "instanceId").parse().ok().or_else(|| qp(query_str, "instance_id").parse().ok()).unwrap_or(0);
        if iid <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
        return Some(match instance_detail_json(&mut conn, &auth.tenant_id, iid).await {
            Some(v) => Ok(Json(ApiEnvelope::ok(v))),
            None => Err(util::not_found(Locale::Zh, "bill.not_found")),
        });
    }
    if method == "GET" && first == "task" {
        if segments.get(1).copied() == Some("processVariables") {
            let tid: i64 = last.parse().unwrap_or(0);
            let task = match fetch_scoped(&mut conn, table, pk, tid, &auth.tenant_id).await.ok().flatten() { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            let iid = task.get("instance_id").and_then(util::value_as_i64).unwrap_or(0);
            let inst = fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten();
            if inst.is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
            let variables = inst.unwrap().get("variables").cloned().unwrap_or_else(|| json!({}));
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "taskId": tid, "instanceId": iid, "variables": variables })))));
        }
        if segments.get(2).is_some_and(|x| *x == "action-history") {
            let tid: i64 = segments.get(1).and_then(|x| x.parse().ok()).unwrap_or(0);
            let task = match fetch_scoped(&mut conn, table, pk, tid, &auth.tenant_id).await.ok().flatten() { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            let items = vec![json!({
                "taskId": tid,
                "taskName": task.get("task_name"),
                "nodeId": task.get("node_id"),
                "assigneeId": task.get("assignee_id"),
                "assigneeName": task.get("assignee_name"),
                "status": task.get("status"),
                "decision": task.get("decision"),
                "comment": task.get("comment"),
                "createTime": task.get("create_time"),
                "completeTime": task.get("complete_time"),
                "completeBy": task.get("complete_by")
            })];
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "taskId": tid, "instanceId": task.get("instance_id"), "items": items, "total": items.len() })))));
        }
        if segments.get(1).copied() == Some("diagram") {
            let pid: i64 = last.parse().unwrap_or(0);
            let rows: Vec<Value> = if pid > 0 {
                util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT task_id, instance_id, node_id, task_name, assignee_id, assignee_name, status FROM wf_bpmn_task WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint) ORDER BY task_id) t", &[util::opt(&auth.tenant_id), util::opt(pid)]).await.unwrap_or_default()
            } else { Vec::new() };
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "processId": pid, "nodes": rows, "edges": [] })))));
        }
    }
    if method == "GET" && first == "flowConfig" {
        let action = segments.get(1).copied().unwrap_or("");
        if action == "list" {
            let model_id = qp(query_str, "modelId");
            let node_key = qp(query_str, "nodeKey");
            let app_type = qp(query_str, "appType");
            let rows: Vec<Value> = if !model_id.is_empty() {
                util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_flow_config WHERE model_id = $1 ORDER BY id DESC LIMIT 500) t", &[util::opt(&model_id)]).await.unwrap_or_default()
            } else if !node_key.is_empty() {
                util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_flow_config WHERE node_key = $1 ORDER BY id DESC LIMIT 500) t", &[util::opt(&node_key)]).await.unwrap_or_default()
            } else if !app_type.is_empty() {
                util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_flow_config WHERE app_type = $1 ORDER BY id DESC LIMIT 500) t", &[util::opt(&app_type)]).await.unwrap_or_default()
            } else {
                util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_flow_config ORDER BY id DESC LIMIT 500) t", &[]).await.unwrap_or_default()
            };
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": rows.len() })))));
        }
        if action == "getConfigRule" {
            let cid: i64 = qp(query_str, "configId").parse().ok().or_else(|| qp(query_str, "id").parse().ok()).unwrap_or(0);
            if cid <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
            if fetch_scoped(&mut conn, "wf_flow_config", "id", cid, &auth.tenant_id).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
            return Some(Ok(Json(ApiEnvelope::ok(flow_config_rules_json(&mut conn, cid).await))));
        }
    }
    if method == "GET" && first == "deploy" && segments.get(1).copied() == Some("form") {
        let did = pct_decode(last);
        let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_deploy_form WHERE deploy_id = $1 ORDER BY form_key, node_key) t", &[util::opt(&did)]).await.unwrap_or_default();
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "deployId": did, "items": rows, "total": rows.len() })))));
    }
    if method == "GET" && first == "process" && segments.get(1).copied() == Some("getProcessForm") {
        let mut did = qp(query_str, "deployId");
        if did.is_empty() { did = qp(query_str, "definitionId"); }
        if did.is_empty() { did = qp(query_str, "processDefId"); }
        if did.is_empty() {
            let iid: i64 = qp(query_str, "instanceId").parse().unwrap_or(0);
            if let Some(inst) = fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten() { did = inst.get("def_id").and_then(util::value_as_i64).map(|v| v.to_string()).unwrap_or_default(); }
        }
        let node = qp(query_str, "nodeKey");
        let rows: Vec<Value> = if !node.is_empty() {
            util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_deploy_form WHERE deploy_id = $1 AND node_key = $2 ORDER BY form_key) t", &[util::opt(&did), util::opt(&node)]).await.unwrap_or_default()
        } else {
            util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_deploy_form WHERE deploy_id = $1 ORDER BY node_key, form_key) t", &[util::opt(&did)]).await.unwrap_or_default()
        };
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "deployId": did, "nodeKey": node, "items": rows, "total": rows.len() })))));
    }
    if method == "GET" && (first == "model" || first == "deploy") {
        if (first == "model" && segments.get(1).copied() == Some("bpmnXml")) || (first == "deploy" && segments.get(1).copied() == Some("bpmnXml")) {
            let id: i64 = last.parse().unwrap_or(0);
            let row = match fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten() { Some(r) => r, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            let xml = row.get("bpmn_json").and_then(Value::as_str).unwrap_or("").to_string();
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "definitionId": id, "defId": id, "defKey": row.get("def_key"), "name": row.get("name"), "version": row.get("version"), "status": row.get("status"), "bpmnXml": xml, "bpmnJson": xml })))));
        }
        if first == "model" && segments.get(1).copied() == Some("historyList") {
            let key = query_str.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == "defKey" || *k == "def_key").map(|(_, v)| v.replace("%20", " ")).unwrap_or_default();
            let rows: Vec<Value> = if key.is_empty() {
                util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY def_key, version DESC LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default()
            } else {
                util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' AND def_key = $2 ORDER BY version DESC LIMIT 500) t", &[util::opt(&auth.tenant_id), util::opt(&key)]).await.unwrap_or_default()
            };
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": rows.len() })))));
        }
        if first == "deploy" && (last == "list" || last == "publishList") {
            let sql = if last == "publishList" {
                "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' AND status = 'ACTIVE' ORDER BY def_id DESC LIMIT 500) t"
            } else {
                "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY def_id DESC LIMIT 500) t"
            };
            let rows = util::rows(&mut conn, sql, &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": rows.len() })))));
        }
    }
    if method == "POST" && first == "model" {
        let action = segments.get(1).copied().unwrap_or("");
        if action == "save" || action == "deploy" || action == "latest" || action == "export" {
            if action == "save" {
                let id = body_id(body, "def_id").unwrap_or(0);
                if let Some(v) = body.get("bpmnJson").or_else(|| body.get("bpmn_json")) {
                    let s = if v.is_string() { v.as_str().unwrap().to_string() } else { v.to_string() };
                    if serde_json::from_str::<Value>(&s).is_err() { return Some(Err(util::bad(Locale::Zh, "workflow.invalid_json"))); }
                }
                if id > 0 {
                    if fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
                    return Some(update_row(&mut conn, auth, table, pk, id, &cols, body).await.map(|v| Json(ApiEnvelope::ok(v))));
                }
                if body.get("defKey").or_else(|| body.get("def_key")).and_then(Value::as_str).unwrap_or("").is_empty() || body.get("name").and_then(Value::as_str).unwrap_or("").is_empty() {
                    return Some(Err(util::bad(Locale::Zh, "workflow.required_missing")));
                }
                let mut b2 = body.clone();
                if let Some(o) = b2.as_object_mut() {
                    if !o.contains_key("status") { o.insert("status".into(), json!("DRAFT")); }
                    if !o.contains_key("bpmnJson") && !o.contains_key("bpmn_json") { o.insert("bpmnJson".into(), json!("{\"nodes\":[],\"edges\":[]}")); }
                }
                return Some(insert_row(&mut conn, auth, table, pk, &cols, &b2).await.map(|v| Json(ApiEnvelope::ok(v))));
            }
            if action == "deploy" {
                let id = body_id(body, "model_id").or_else(|| body_id(body, "def_id")).unwrap_or(0);
                let mut row = match fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten() { Some(r) => r, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
                if row.get("del_flag").and_then(Value::as_str) == Some("1") { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
                let xml = row.get("bpmn_json").and_then(Value::as_str).unwrap_or("");
                if serde_json::from_str::<Value>(xml).is_err() { return Some(Err(util::bad(Locale::Zh, "workflow.invalid_json"))); }
                let key = row.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_definition SET status = 'SUSPENDED', update_time = now() WHERE tenant_id = $1 AND def_key = $2 AND def_id <> CAST($3 AS bigint) AND status = 'ACTIVE' AND COALESCE(del_flag,'0') = '0'", &[util::opt(&auth.tenant_id), util::opt(&key), util::opt(id)]).await;
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_definition SET status = 'ACTIVE', update_time = now() WHERE tenant_id = $1 AND def_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await;
                row = fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten().unwrap_or(Value::Null);
                if let Some(o) = row.as_object_mut() { o.insert("deployed".into(), json!(true)); }
                return Some(Ok(Json(ApiEnvelope::ok(row))));
            }
            if action == "latest" {
                let id = body_id(body, "model_id").or_else(|| body_id(body, "def_id")).unwrap_or(0);
                let key = body.get("defKey").or_else(|| body.get("def_key")).and_then(Value::as_str).unwrap_or("").to_string();
                let row = if id > 0 {
                    let first = fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten();
                    if let Some(r) = first {
                        if key.is_empty() {
                            let k = r.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
                            util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND def_key = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY version DESC, def_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&k)]).await.ok().flatten()
                        } else { Some(r) }
                    } else { None }
                } else if !key.is_empty() {
                    util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND def_key = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY version DESC, def_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&key)]).await.ok().flatten()
                } else { None };
                return Some(match row { Some(r) => Ok(Json(ApiEnvelope::ok(r))), None => Err(util::not_found(Locale::Zh, "bill.not_found")) });
            }
            // export
            let id = body_id(body, "model_id").or_else(|| body_id(body, "def_id")).unwrap_or(0);
            let row = match fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten() { Some(r) => r, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "fileName": format!("{}-v{}.bpmn.json", row.get("def_key").and_then(Value::as_str).unwrap_or("process"), row.get("version").and_then(util::value_as_i64).unwrap_or(1)), "definition": row })))));
        }
    }
    if method == "PUT" && first == "deploy" && segments.get(1).copied() == Some("changeState") {
        let id = body_id(body, "definition_id").or_else(|| body_id(body, "def_id")).unwrap_or(0);
        let status = body.get("status").or_else(|| body.get("state")).and_then(Value::as_str).unwrap_or("").to_uppercase();
        if !["ACTIVE", "SUSPENDED", "DRAFT", "INACTIVE"].contains(&status.as_str()) { return Some(Err(util::bad(Locale::Zh, "workflow.invalid_status"))); }
        let row = match fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten() { Some(r) => r, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
        if row.get("del_flag").and_then(Value::as_str) == Some("1") { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
        if status == "ACTIVE" {
            let key = row.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
            let _ = util::exec(&mut conn, "UPDATE wf_bpmn_definition SET status = 'SUSPENDED', update_time = now() WHERE tenant_id = $1 AND def_key = $2 AND def_id <> CAST($3 AS bigint) AND status = 'ACTIVE'", &[util::opt(&auth.tenant_id), util::opt(&key), util::opt(id)]).await;
        }
        let _ = util::exec(&mut conn, "UPDATE wf_bpmn_definition SET status = $2, update_time = now() WHERE tenant_id = $1 AND def_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(id)]).await;
        let out = fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten().unwrap_or(Value::Null);
        return Some(Ok(Json(ApiEnvelope::ok(out))));
    }
    if method == "GET" {
        if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() {
            let id: i64 = last.parse().unwrap_or(0);
            let row = fetch_scoped(&mut conn, table, pk, id, &auth.tenant_id).await.ok().flatten().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"));
            return Some(row.map(|r| Json(ApiEnvelope::ok(r))));
        }
        if first == "task" && rel == "task/diagram" {
            let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT task_id, instance_id, node_id, task_name, status FROM wf_bpmn_task WHERE tenant_id = $1 ORDER BY task_id DESC LIMIT 200) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "nodes": rows, "edges": [] })))));
        }
        return Some(list_rows(&mut conn, &auth.tenant_id, table, &cols, query_str).await.map(|v| Json(ApiEnvelope::ok(v))));
    }
    if method == "DELETE" {
        if first == "flowConfig" {
            let id: i64 = if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() { last.parse().unwrap_or(0) } else { body_id(body, "id").unwrap_or(0) };
            if id <= 0 || fetch_scoped(&mut conn, "wf_flow_config", "id", id, &auth.tenant_id).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
            let _ = util::exec(&mut conn, "DELETE FROM wf_operate_rule WHERE config_id = CAST($1 AS bigint)", &[util::opt(id)]).await;
            let _ = util::exec(&mut conn, "DELETE FROM wf_custom_rule WHERE config_id = CAST($1 AS bigint)", &[util::opt(id)]).await;
            let _ = util::exec(&mut conn, "DELETE FROM wf_flow_config WHERE id = CAST($1 AS bigint)", &[util::opt(id)]).await;
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "deleted": 1, "id": id, "rulesDeleted": true })))));
        }
        if first == "task" && last == "delete" {
            let ids: Vec<i64> = body.get("taskIds").or_else(|| body.get("task_ids")).and_then(Value::as_array).map(|a| a.iter().filter_map(util::value_as_i64).collect()).unwrap_or_else(|| body_id(body, "task_id").into_iter().collect());
            let mut deleted = 0usize;
            for id in &ids {
                if fetch_scoped(&mut conn, "wf_bpmn_task", "task_id", *id, &auth.tenant_id).await.ok().flatten().is_some() {
                    let _ = util::exec(&mut conn, "DELETE FROM wf_bpmn_task WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await;
                    deleted += 1;
                }
            }
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted, "taskIds": ids })))));
        }
        if first == "instance" && (last == "delete" || segments.get(1) == Some(&"delete")) {
            let ids: Vec<i64> = body.get("instanceIds").or_else(|| body.get("instance_ids")).and_then(Value::as_array).map(|a| a.iter().filter_map(util::value_as_i64).collect()).unwrap_or_else(|| body_id(body, "instance_id").into_iter().collect());
            if ids.is_empty() { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
            for id in &ids {
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_instance SET status = 'CANCELLED', end_time = now() WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await;
            }
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "deleted": ids.len(), "status": "CANCELLED" })))));
        }
        if first == "process" && segments.get(1).copied() == Some("instance") {
            let ids: Vec<i64> = last.split(',').filter_map(|x| x.parse::<i64>().ok()).collect();
            if ids.is_empty() { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
            for id in &ids {
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_instance SET status = 'CANCELLED', end_time = now() WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(id)]).await;
            }
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "deleted": ids.len(), "instanceIds": ids })))));
        }
        let id = if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() { last.parse::<i64>().unwrap_or(0) } else if last.contains(',') && last.split(',').all(|x| x.chars().all(|c| c.is_ascii_digit()) && !x.is_empty()) {
            let mut n = 0; for x in last.split(',') { if let Ok(v) = x.parse::<i64>() { let _ = delete_row(&mut conn, table, pk, v, &cols, &auth.tenant_id).await; n += 1; } }
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "deleted": n })))));
        } else { body_id(body, pk).unwrap_or(0) };
        if id <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
        return Some(delete_row(&mut conn, table, pk, id, &cols, &auth.tenant_id).await.map(|v| Json(ApiEnvelope::ok(v))));
    }
    if method == "POST" && first == "flowConfig" {
        let action = segments.get(1).copied().unwrap_or("");
        if action == "editConfigRule" {
            let cid = body_id(body, "config_id").unwrap_or(0);
            if cid <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
            if fetch_scoped(&mut conn, "wf_flow_config", "id", cid, &auth.tenant_id).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
            let operate = body.get("operateRules").or_else(|| body.get("operate_rules")).and_then(Value::as_array).cloned().unwrap_or_default();
            let custom = body.get("customRules").or_else(|| body.get("custom_rules")).and_then(Value::as_array).cloned().unwrap_or_default();
            for (i, r) in operate.iter().enumerate() {
                if r.get("opeType").or_else(|| r.get("ope_type")).and_then(Value::as_str).unwrap_or("").is_empty() {
                    return Some(Err(util::bad(Locale::Zh, "workflow.required_missing")));
                }
                let _ = i;
            }
            for r in custom.iter() {
                if r.get("colCode").or_else(|| r.get("col_code")).and_then(Value::as_str).unwrap_or("").is_empty() {
                    return Some(Err(util::bad(Locale::Zh, "workflow.required_missing")));
                }
            }
            let _ = util::exec(&mut conn, "DELETE FROM wf_operate_rule WHERE config_id = CAST($1 AS bigint)", &[util::opt(cid)]).await;
            let _ = util::exec(&mut conn, "DELETE FROM wf_custom_rule WHERE config_id = CAST($1 AS bigint)", &[util::opt(cid)]).await;
            for (i, r) in operate.iter().enumerate() {
                let ope_type = r.get("opeType").or_else(|| r.get("ope_type")).and_then(Value::as_str).unwrap_or("").to_string();
                let ope_name = r.get("opeName").or_else(|| r.get("ope_name")).and_then(Value::as_str).unwrap_or("").to_string();
                let enable = r.get("isEnable").or_else(|| r.get("is_enable")).map(|v| if v.is_string() { v.as_str().unwrap().to_string() } else { v.to_string() }).unwrap_or_else(|| "0".to_string());
                let sort = r.get("sort").and_then(util::value_as_i64).unwrap_or((i + 1) as i64);
                let _ = util::exec(&mut conn, "INSERT INTO wf_operate_rule (config_id, ope_type, ope_name, is_enable, sort, create_by, create_time) VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS integer), $6, now())", &[util::opt(cid), util::opt(&ope_type), util::opt(&ope_name), util::opt(&enable), util::opt(sort), util::opt(auth.user_id.to_string())]).await;
            }
            for (i, r) in custom.iter().enumerate() {
                let col_code = r.get("colCode").or_else(|| r.get("col_code")).and_then(Value::as_str).unwrap_or("").to_string();
                let col_name = r.get("colName").or_else(|| r.get("col_name")).and_then(Value::as_str).unwrap_or("").to_string();
                let java_type = r.get("javaType").or_else(|| r.get("java_type")).and_then(Value::as_str).unwrap_or("String").to_string();
                let java_field = r.get("javaField").or_else(|| r.get("java_field")).and_then(Value::as_str).unwrap_or("").to_string();
                let attr = r.get("attribute").map(|v| if v.is_string() { v.as_str().unwrap().to_string() } else { v.to_string() }).unwrap_or_else(|| "1".to_string());
                let sort = r.get("sort").and_then(util::value_as_i64).unwrap_or((i + 1) as i64);
                let _ = util::exec(&mut conn, "INSERT INTO wf_custom_rule (config_id, col_code, col_name, java_type, java_field, attribute, sort, create_by, create_time) VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, CAST($7 AS integer), $8, now())", &[util::opt(cid), util::opt(&col_code), util::opt(&col_name), util::opt(&java_type), util::opt(&java_field), util::opt(&attr), util::opt(sort), util::opt(auth.user_id.to_string())]).await;
            }
            return Some(Ok(Json(ApiEnvelope::ok(flow_config_rules_json(&mut conn, cid).await))));
        }
        if action.is_empty() {
            let model_id = body.get("modelId").or_else(|| body.get("model_id")).and_then(Value::as_str).unwrap_or("").to_string();
            let node_key = body.get("nodeKey").or_else(|| body.get("node_key")).and_then(Value::as_str).unwrap_or("").to_string();
            if model_id.is_empty() || node_key.is_empty() { return Some(Err(util::bad(Locale::Zh, "workflow.required_missing"))); }
            let mut b2 = body.clone();
            if let Some(o) = b2.as_object_mut() { o.insert("modelId".into(), json!(model_id)); o.insert("nodeKey".into(), json!(node_key)); }
            return Some(insert_row(&mut conn, auth, "wf_flow_config", "id", &cols, &b2).await.map(|v| Json(ApiEnvelope::ok(v))));
        }
    }
    if method == "POST" && first == "form" && segments.get(1).copied() == Some("addDeployForm") {
        let did = body.get("deployId").or_else(|| body.get("deploy_id")).and_then(Value::as_str).map(str::to_string).filter(|x| !x.is_empty()).or_else(|| body_id(body, "deploy_id").map(|v| v.to_string())).unwrap_or_default();
        let fkey = body.get("formKey").or_else(|| body.get("form_key")).and_then(Value::as_str).unwrap_or("").to_string();
        if did.is_empty() || fkey.is_empty() { return Some(Err(util::bad(Locale::Zh, "workflow.required_missing"))); }
        let nkey = body.get("nodeKey").or_else(|| body.get("node_key")).and_then(Value::as_str).unwrap_or("start").to_string();
        let fname = body.get("formName").or_else(|| body.get("form_name")).and_then(Value::as_str).unwrap_or("").to_string();
        let nname = body.get("nodeName").or_else(|| body.get("node_name")).and_then(Value::as_str).unwrap_or("").to_string();
        let content = body.get("content").map(|v| if v.is_string() { v.as_str().unwrap().to_string() } else { v.to_string() }).unwrap_or_default();
        let tname = body.get("tableName").or_else(|| body.get("table_name")).and_then(Value::as_str).map(str::to_string);
        let _ = util::exec(&mut conn, "INSERT INTO wf_deploy_form (deploy_id, form_key, node_key, form_name, node_name, content, table_name) VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (deploy_id, form_key, node_key) DO UPDATE SET form_name = EXCLUDED.form_name, node_name = EXCLUDED.node_name, content = EXCLUDED.content, table_name = EXCLUDED.table_name", &[util::opt(&did), util::opt(&fkey), util::opt(&nkey), util::opt(&fname), util::opt(&nname), util::opt(&content), util::opt(tname.unwrap_or_default())]).await;
        let row = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_deploy_form WHERE deploy_id = $1 AND form_key = $2 AND node_key = $3) t", &[util::opt(&did), util::opt(&fkey), util::opt(&nkey)]).await.ok().flatten().unwrap_or(Value::Null);
        return Some(Ok(Json(ApiEnvelope::ok(row))));
    }
    if method == "POST" && first == "process" && segments.get(1).copied() == Some("startByDataId") {
        let data_id = segments.get(2).copied().unwrap_or("").to_string();
        let flow_ref = segments.get(3).copied().unwrap_or("").to_string();
        let service_name = segments.get(4).copied().unwrap_or("").to_string();
        let def = if let Ok(did) = flow_ref.parse::<i64>() {
            util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND def_id = CAST($2 AS bigint) AND COALESCE(del_flag,'0') = '0') t", &[util::opt(&auth.tenant_id), util::opt(did)]).await.ok().flatten()
        } else {
            util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_definition WHERE tenant_id = $1 AND def_key = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY (status = 'ACTIVE') DESC, version DESC, def_id DESC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&flow_ref)]).await.ok().flatten()
        };
        let def = match def { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
        let def_id = def.get("def_id").and_then(util::value_as_i64).unwrap_or(0);
        let def_key = def.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
        let inst_id = match next_id(&mut conn, "wf_bpmn_instance", "instance_id").await { Ok(v) => v, Err(e) => return Some(Err(ApiError::from(e))) };
        let vars = body.get("variables").cloned().unwrap_or_else(|| json!({}));
        let vars_str = if vars.is_string() { vars.as_str().unwrap().to_string() } else { vars.to_string() };
        let bkey = if data_id.is_empty() { format!("biz-{}", inst_id) } else { data_id.clone() };
        let _ = util::exec(&mut conn, "INSERT INTO wf_bpmn_instance (instance_id, tenant_id, def_id, def_key, business_key, current_node_id, status, variables, starter_id, starter_name, create_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, 'start', 'RUNNING', CAST($6 AS jsonb), CAST($7 AS bigint), $8, now())", &[util::opt(inst_id), util::opt(&auth.tenant_id), util::opt(def_id), util::opt(&def_key), util::opt(&bkey), util::opt(vars_str), util::opt(auth.user_id), util::opt(&auth.user_name)]).await;
        let mut row = fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().unwrap_or(Value::Null);
        if let Some(o) = row.as_object_mut() { o.insert("serviceName".into(), json!(service_name)); o.insert("dataId".into(), json!(data_id)); }
        return Some(Ok(Json(ApiEnvelope::ok(row))));
    }
    if method == "POST" && first == "process" && segments.get(1).copied() == Some("ddtobpmn") {
        let v = body.get("bpmnJson").or_else(|| body.get("bpmn_json")).or_else(|| body.get("flowData")).cloned().unwrap_or(Value::Null);
        let s = if v.is_string() { v.as_str().unwrap().to_string() } else if v.is_null() { String::new() } else { v.to_string() };
        if s.is_empty() { return Some(Err(util::bad(Locale::Zh, "workflow.invalid_json"))); }
        let parsed: Value = match serde_json::from_str(&s) { Ok(x) => x, Err(_) => return Some(Err(util::bad(Locale::Zh, "workflow.invalid_json"))) };
        let nodes = parsed.get("nodes").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        let edges = parsed.get("edges").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
        return Some(Ok(Json(ApiEnvelope::ok(json!({ "converted": true, "nodeCount": nodes, "edgeCount": edges, "bpmnJson": s })))));
    }
    if method == "POST" && first == "task" {
        let action = segments.get(1).copied().unwrap_or("");
        if action == "addSign" || action == "multiInstanceAddSign" || action == "jump" || action == "userTask" || action == "returnList" || action == "isFirstInitiator" || action == "deleteActivityAndJoin" {
            if action == "addSign" || action == "multiInstanceAddSign" {
                let tid = body_id(body, "task_id").unwrap_or(0);
                let task = match fetch_scoped(&mut conn, table, pk, tid, &auth.tenant_id).await.ok().flatten() { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
                let iid = task.get("instance_id").and_then(util::value_as_i64).unwrap_or(0);
                let node = body.get("nodeId").or_else(|| body.get("node_id")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("{}_add", task.get("node_id").and_then(Value::as_str).unwrap_or("task")));
                let tname = format!("{}-加签", task.get("task_name").and_then(Value::as_str).unwrap_or("任务"));
                let mut assignees: Vec<i64> = Vec::new();
                if action == "multiInstanceAddSign" {
                    if let Some(arr) = body.get("assigneeIds").or_else(|| body.get("assignee_ids")).or_else(|| body.get("userIds")).and_then(Value::as_array) { assignees = arr.iter().filter_map(util::value_as_i64).filter(|x| *x > 0).collect(); }
                }
                if assignees.is_empty() { let a = body_id(body, "assignee_id").unwrap_or(0); if a > 0 { assignees.push(a); } }
                if assignees.is_empty() { return Some(Err(util::bad(Locale::Zh, "workflow.assignee_required"))); }
                let mut created = Vec::new();
                for a in assignees {
                    let row = match create_task_row(&mut conn, &auth, iid, &node, &tname, a).await { Ok(v) => v, Err(e) => return Some(Err(e)) };
                    created.push(row);
                }
                if action == "addSign" { return Some(Ok(Json(ApiEnvelope::ok(created.into_iter().next().unwrap_or(Value::Null))))); }
                let n = created.len();
                return Some(Ok(Json(ApiEnvelope::ok(json!({ "created": n, "items": created })))));
            }
            if action == "jump" {
                let tid = body_id(body, "task_id").unwrap_or(0);
                let _task = match fetch_scoped(&mut conn, table, pk, tid, &auth.tenant_id).await.ok().flatten() { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
                let target = body.get("targetNodeId").or_else(|| body.get("target_node_id")).or_else(|| body.get("nodeId")).or_else(|| body.get("node_id")).and_then(Value::as_str).unwrap_or("").to_string();
                if target.is_empty() { return Some(Err(util::bad(Locale::Zh, "workflow.required_missing"))); }
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET node_id = $2, status = 'PENDING', decision = NULL, comment = NULL, complete_time = NULL, complete_by = NULL WHERE tenant_id = $1 AND task_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(&target), util::opt(tid)]).await;
                let row = fetch_scoped(&mut conn, table, pk, tid, &auth.tenant_id).await.ok().flatten().unwrap_or(Value::Null);
                return Some(Ok(Json(ApiEnvelope::ok(row))));
            }
            if action == "userTask" {
                let iid = body_id(body, "instance_id").unwrap_or(0);
                if iid <= 0 || fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
                let assignee = body_id(body, "assignee_id").unwrap_or(0);
                if assignee <= 0 { return Some(Err(util::bad(Locale::Zh, "workflow.assignee_required"))); }
                let node = body.get("nodeId").or_else(|| body.get("node_id")).and_then(Value::as_str).unwrap_or("userTask").to_string();
                let name = body.get("taskName").or_else(|| body.get("task_name")).and_then(Value::as_str).unwrap_or("人工任务").to_string();
                let row = match create_task_row(&mut conn, &auth, iid, &node, &name, assignee).await { Ok(v) => v, Err(e) => return Some(Err(e)) };
                return Some(Ok(Json(ApiEnvelope::ok(row))));
            }
            if action == "returnList" {
                let tid = body_id(body, "task_id").unwrap_or(0);
                let iid = if tid > 0 {
                    let task = match fetch_scoped(&mut conn, table, pk, tid, &auth.tenant_id).await.ok().flatten() { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
                    task.get("instance_id").and_then(util::value_as_i64).unwrap_or(0)
                } else { body_id(body, "instance_id").unwrap_or(0) };
                if iid <= 0 || fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
                let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT task_id, instance_id, node_id, task_name, assignee_id, assignee_name, status, decision, complete_time FROM wf_bpmn_task WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint) ORDER BY task_id) t", &[util::opt(&auth.tenant_id), util::opt(iid)]).await.unwrap_or_default();
                return Some(Ok(Json(ApiEnvelope::ok(json!({ "instanceId": iid, "items": rows, "total": rows.len() })))));
            }
            if action == "isFirstInitiator" {
                let data_id = pct_decode(last);
                let inst = util::one(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_instance WHERE tenant_id = $1 AND business_key = $2 ORDER BY instance_id ASC LIMIT 1) t", &[util::opt(&auth.tenant_id), util::opt(&data_id)]).await.ok().flatten();
                let inst = match inst { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
                let sid = inst.get("starter_id").and_then(util::value_as_i64).unwrap_or(0);
                return Some(Ok(Json(ApiEnvelope::ok(json!({ "dataId": data_id, "instanceId": inst.get("instance_id"), "starterId": sid, "firstInitiator": sid == auth.user_id })))));
            }
            // deleteActivityAndJoin
            let iid: i64 = last.parse().unwrap_or(0);
            let inst = match fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten() { Some(v) => v, None => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            let cancelled: i64 = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT task_id FROM wf_bpmn_task WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint) AND status IN ('PENDING','CLAIMED')) t", &[util::opt(&auth.tenant_id), util::opt(iid)]).await.unwrap_or_default().len() as i64;
            let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET status = 'CANCELLED' WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint) AND status IN ('PENDING','CLAIMED')", &[util::opt(&auth.tenant_id), util::opt(iid)]).await;
            let _ = util::exec(&mut conn, "UPDATE wf_bpmn_instance SET status = 'STOPPED', end_time = now() WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(iid)]).await;
            let row = fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten().unwrap_or(Value::Null);
            return Some(Ok(Json(ApiEnvelope::ok(json!({ "instanceId": iid, "cancelledTasks": cancelled, "instance": inst, "status": row.get("status"), "endTime": row.get("end_time") })))));
        }
        let task_id = body_id(body, "task_id").or_else(|| {
            if segments.len() >= 3 && segments[2].chars().all(|c| c.is_ascii_digit()) { segments[2].parse::<i64>().ok() } else { last.parse::<i64>().ok() }
        }).unwrap_or(0);
        if ["complete", "claim", "reject", "refuse", "return", "resubmit", "unClaim", "transfer", "delegate"].contains(&action) {
            if task_id <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
            let task = match fetch_scoped(&mut conn, table, pk, task_id, &auth.tenant_id).await { Ok(Some(r)) => r, _ => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
            let comment = body.get("comment").and_then(Value::as_str).unwrap_or("").to_string();
            let decision = body.get("decision").and_then(Value::as_str).unwrap_or("").to_string();
            match action {
                "complete" => { let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET status = 'COMPLETED', decision = $2, comment = $3, complete_time = now(), complete_by = CAST($4 AS bigint) WHERE tenant_id = $1 AND task_id = CAST($5 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(&decision), util::opt(&comment), util::opt(auth.user_id), util::opt(task_id)]).await; }
                "claim" => { let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET assignee_id = CAST($2 AS bigint), assignee_name = $3, status = 'CLAIMED' WHERE tenant_id = $1 AND task_id = CAST($4 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(auth.user_id), util::opt(&auth.user_name), util::opt(task_id)]).await; }
                "reject" | "refuse" | "return" => {
                    let st = if action == "return" { "RETURNED" } else { "REJECTED" };
                    let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET status = $2, decision = $3, comment = $4, complete_time = now(), complete_by = CAST($5 AS bigint) WHERE tenant_id = $1 AND task_id = CAST($6 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(st), util::opt(&decision), util::opt(&comment), util::opt(auth.user_id), util::opt(task_id)]).await;
                }
                "resubmit" => { let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET status = 'PENDING', decision = NULL, comment = NULL, complete_time = NULL, complete_by = NULL WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(task_id)]).await; }
                "unClaim" => { let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET assignee_id = NULL, assignee_name = NULL, status = 'PENDING' WHERE tenant_id = $1 AND task_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(task_id)]).await; }
                "transfer" | "delegate" => {
                    let assignee = body_id(body, "assignee_id").unwrap_or(0);
                    if assignee <= 0 { return Some(Err(util::bad(Locale::Zh, "workflow.assignee_required"))); }
                    let aname = body.get("assigneeName").or_else(|| body.get("assignee_name")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("user-{}", assignee));
                    let st = if action == "delegate" { "DELEGATED" } else { "CLAIMED" };
                    let _ = util::exec(&mut conn, "UPDATE wf_bpmn_task SET assignee_id = CAST($2 AS bigint), assignee_name = $3, status = $4, comment = $5 WHERE tenant_id = $1 AND task_id = CAST($6 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(assignee), util::opt(aname), util::opt(st), util::opt(&comment), util::opt(task_id)]).await;
                }
                _ => {}
            }
            let row = fetch_scoped(&mut conn, table, pk, task_id, &auth.tenant_id).await.ok().flatten().unwrap_or(Value::Null);
            return Some(Ok(Json(ApiEnvelope::ok(row))));
        }
        if ["stopProcess", "recallProcess", "revokeProcess"].contains(&action) {
            let inst_id = body_id(body, "instance_id").or_else(|| task_id_opt(&task_id)).unwrap_or(0);
            let inst_id = if inst_id > 0 { inst_id } else {
                let tid = body_id(body, "task_id").unwrap_or(0);
                if tid > 0 { fetch_scoped(&mut conn, table, pk, tid, &auth.tenant_id).await.ok().flatten().and_then(|r| r.get("instance_id").and_then(util::value_as_i64)).unwrap_or(0) } else { 0 }
            };
            if inst_id <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
            let _ = fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"));
            if fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
            let _ = util::exec(&mut conn, "UPDATE wf_bpmn_instance SET status = 'STOPPED', end_time = now() WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(inst_id)]).await;
            let row = fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().unwrap_or(Value::Null);
            return Some(Ok(Json(ApiEnvelope::ok(row))));
        }
        return Some(Err(util::bad(Locale::Zh, "bill.not_found")));
    }
    if method == "POST" && first == "process" && segments.get(1).copied() == Some("start") {
        let def_id = segments.get(2).and_then(|s| s.parse::<i64>().ok()).or_else(|| body_id(body, "def_id")).unwrap_or(0);
        let def = match fetch_scoped(&mut conn, "wf_bpmn_definition", "def_id", def_id, &auth.tenant_id).await { Ok(Some(r)) => r, _ => return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))) };
        if def.get("del_flag").and_then(Value::as_str) == Some("1") { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
        let def_key = def.get("def_key").and_then(Value::as_str).unwrap_or("").to_string();
        let inst_id = next_id(&mut conn, "wf_bpmn_instance", "instance_id").await.ok()?;
        let bkey = body.get("businessKey").or_else(|| body.get("business_key")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("biz-{}", inst_id));
        let vars = body.get("variables").cloned().unwrap_or_else(|| json!({}));
        let vars_str = if vars.is_string() { vars.as_str().unwrap().to_string() } else { vars.to_string() };
        let _ = util::exec(&mut conn, "INSERT INTO wf_bpmn_instance (instance_id, tenant_id, def_id, def_key, business_key, current_node_id, status, variables, starter_id, starter_name, create_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, 'start', 'RUNNING', CAST($6 AS jsonb), CAST($7 AS bigint), $8, now())", &[util::opt(inst_id), util::opt(&auth.tenant_id), util::opt(def_id), util::opt(def_key), util::opt(bkey), util::opt(vars_str), util::opt(auth.user_id), util::opt(&auth.user_name)]).await;
        let row = fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().unwrap_or(Value::Null);
        return Some(Ok(Json(ApiEnvelope::ok(row))));
    }
    if method == "POST" && first == "instance" {
        let action = segments.get(1).copied().unwrap_or("");
        let inst_id = body_id(body, "instance_id").unwrap_or(0);
        if action == "updateState" {
            if inst_id <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
            let _ = fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"));
            if fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
            let status = body.get("status").and_then(Value::as_str).unwrap_or("").to_uppercase();
            if !["RUNNING", "COMPLETED", "STOPPED", "TERMINATED", "CANCELLED", "FAILED", "SUSPENDED"].contains(&status.as_str()) { return Some(Err(util::bad(Locale::Zh, "workflow.invalid_status"))); }
            let terminal = ["COMPLETED", "STOPPED", "TERMINATED", "CANCELLED", "FAILED"].contains(&status.as_str());
            if terminal {
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_instance SET status = $2, end_time = now() WHERE tenant_id = $1 AND instance_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(inst_id)]).await;
            } else {
                let _ = util::exec(&mut conn, "UPDATE wf_bpmn_instance SET status = $2, end_time = NULL WHERE tenant_id = $1 AND instance_id = CAST($3 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(inst_id)]).await;
            }
            let row = fetch_instance(&mut conn, &auth.tenant_id, inst_id).await.ok().flatten().unwrap_or(Value::Null);
            return Some(Ok(Json(ApiEnvelope::ok(row))));
        }
        if action == "stopProcessInstance" {
            let mut iid = inst_id;
            if iid <= 0 {
                let tid = body_id(body, "task_id").unwrap_or(0);
                if tid > 0 { iid = fetch_scoped(&mut conn, "wf_bpmn_task", "task_id", tid, &auth.tenant_id).await.ok().flatten().and_then(|r| r.get("instance_id").and_then(util::value_as_i64)).unwrap_or(0); }
            }
            if iid <= 0 || fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten().is_none() { return Some(Err(util::not_found(Locale::Zh, "bill.not_found"))); }
            let _ = util::exec(&mut conn, "UPDATE wf_bpmn_instance SET status = 'STOPPED', end_time = now() WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint)", &[util::opt(&auth.tenant_id), util::opt(iid)]).await;
            let row = fetch_instance(&mut conn, &auth.tenant_id, iid).await.ok().flatten().unwrap_or(Value::Null);
            return Some(Ok(Json(ApiEnvelope::ok(row))));
        }
        return Some(Err(util::bad(Locale::Zh, "bill.not_found")));
    }
    if method == "PUT" {
        let id = if last.chars().all(|c| c.is_ascii_digit()) && !last.is_empty() { last.parse::<i64>().unwrap_or(0) } else { body_id(body, pk).unwrap_or(0) };
        if id <= 0 { return Some(Err(util::bad(Locale::Zh, "bill.not_found"))); }
        return Some(update_row(&mut conn, auth, table, pk, id, &cols, body).await.map(|v| Json(ApiEnvelope::ok(v))));
    }
    if method == "POST" {
        if first == "process" && segments.len() >= 2 && segments[1].len() > 0 && !["list", "ownList", "todoList", "claimList", "finishedList", "copyList", "myCopyList", "startExport", "ownExport", "todoExport", "claimExport", "finishedExport", "copyExport"].contains(&segments[1]) {
            // 未识别的 process 动作不落库
            return Some(Err(util::bad(Locale::Zh, "workflow.action_not_supported")));
        }
        if first == "task" { return Some(Err(util::bad(Locale::Zh, "workflow.action_not_supported"))); }
        return Some(insert_row(&mut conn, auth, table, pk, &cols, body).await.map(|v| Json(ApiEnvelope::ok(v))));
    }
    None
}

fn task_id_opt(_v: &i64) -> Option<i64> { None }

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut out: Vec<u8> = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hi = (b[i+1] as char).to_digit(16); let lo = (b[i+2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) { out.push((h * 16 + l) as u8); i += 3; continue; }
        }
        if b[i] == b'+' { out.push(b' '); } else { out.push(b[i]); }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn qp(q: &str, key: &str) -> String {
    q.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| pct_decode(v)).unwrap_or_default()
}

async fn process_query_list(conn: &mut sqlx::PgConnection, auth: &AuthContext, action: &str, query: &str) -> Vec<Value> {
    if action == "todoList" || action == "claimList" || action == "finishedList" {
        let mut wh = vec!["t.tenant_id = $1".to_string()];
        let mut params: Vec<Option<String>> = vec![util::opt(&auth.tenant_id), util::opt(auth.user_id)];
        match action {
            "todoList" => wh.push("t.status IN ('PENDING','CLAIMED') AND (t.assignee_id = CAST($2 AS bigint) OR t.assignee_id IS NULL)".to_string()),
            "claimList" => wh.push("t.status = 'PENDING' AND t.assignee_id IS NULL".to_string()),
            _ => wh.push("t.status IN ('COMPLETED','REJECTED','RETURNED','DELEGATED') AND t.complete_by = CAST($2 AS bigint)".to_string()),
        }
        let kw = qp(query, "keyword");
        if !kw.is_empty() {
            params.push(util::opt(&format!("%{}%", kw)));
            wh.push(format!("(t.task_name ILIKE $3 OR i.business_key ILIKE $3 OR d.name ILIKE $3)"));
        }
        let sql = format!("SELECT row_to_json(x)::text FROM (SELECT t.*, COALESCE(d.name, i.def_key) AS process_name, i.business_key, i.def_key, i.starter_name FROM wf_bpmn_task t JOIN wf_bpmn_instance i ON i.instance_id = t.instance_id LEFT JOIN wf_bpmn_definition d ON d.def_id = i.def_id WHERE {} ORDER BY t.task_id DESC LIMIT 500) x", wh.join(" AND "));
        return util::rows(conn, &sql, &params).await.unwrap_or_default();
    }
    if action == "copyList" || action == "myCopyList" {
        let col = if action == "myCopyList" { "user_id" } else { "originator_id" };
        let sql = format!("SELECT row_to_json(t)::text FROM (SELECT * FROM wf_copy WHERE {} = CAST($1 AS bigint) ORDER BY copy_id DESC LIMIT 500) t", col);
        return util::rows(conn, &sql, &[util::opt(auth.user_id)]).await.unwrap_or_default();
    }
    let mut wh = vec!["i.tenant_id = $1".to_string()];
    let mut params: Vec<Option<String>> = vec![util::opt(&auth.tenant_id)];
    if action == "ownList" {
        params.push(util::opt(auth.user_id));
        wh.push("i.starter_id = CAST($2 AS bigint)".to_string());
    }
    let status = qp(query, "status");
    if !status.is_empty() { params.push(util::opt(&status)); wh.push(format!("i.status = ${}", params.len())); }
    let bk = qp(query, "businessKey");
    if !bk.is_empty() { params.push(util::opt(&bk)); wh.push(format!("i.business_key = ${}", params.len())); }
    let kw = qp(query, "keyword");
    if !kw.is_empty() { params.push(util::opt(&format!("%{}%", kw))); let n = params.len(); wh.push(format!("(i.business_key ILIKE ${0} OR i.def_key ILIKE ${0} OR d.name ILIKE ${0} OR i.starter_name ILIKE ${0})", n)); }
    let sql = format!("SELECT row_to_json(x)::text FROM (SELECT i.*, COALESCE(d.name, i.def_key) AS process_name FROM wf_bpmn_instance i LEFT JOIN wf_bpmn_definition d ON d.def_id = i.def_id WHERE {} ORDER BY i.instance_id DESC LIMIT 500) x", wh.join(" AND "));
    util::rows(conn, &sql, &params).await.unwrap_or_default()
}

async fn instance_detail_json(conn: &mut sqlx::PgConnection, tenant: &str, instance_id: i64) -> Option<Value> {
    let inst = fetch_instance(conn, tenant, instance_id).await.ok().flatten()?;
    let tasks = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_task WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint) ORDER BY task_id) t", &[util::opt(tenant), util::opt(instance_id)]).await.unwrap_or_default();
    let def_id = inst.get("def_id").and_then(util::value_as_i64).unwrap_or(0);
    let definition = fetch_by_pk(conn, "wf_bpmn_definition", "def_id", def_id).await.ok().flatten();
    let copies = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_copy WHERE instance_id = $1 ORDER BY copy_id DESC LIMIT 100) t", &[util::opt(&instance_id.to_string())]).await.unwrap_or_default();
    Some(json!({ "instance": inst, "tasks": tasks, "definition": definition, "copies": copies }))
}

async fn flow_config_rules_json(conn: &mut sqlx::PgConnection, id: i64) -> Value {
    let config = fetch_by_pk(conn, "wf_flow_config", "id", id).await.ok().flatten().unwrap_or(Value::Null);
    let operate = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_operate_rule WHERE config_id = CAST($1 AS bigint) ORDER BY sort NULLS LAST, id) t", &[util::opt(id)]).await.unwrap_or_default();
    let custom = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_custom_rule WHERE config_id = CAST($1 AS bigint) ORDER BY sort NULLS LAST, id) t", &[util::opt(id)]).await.unwrap_or_default();
    let defaults = util::rows(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_default_operate ORDER BY sort NULLS LAST, id) t", &[]).await.unwrap_or_default();
    json!({ "config": config, "operateRules": operate, "customRules": custom, "defaultOperates": defaults })
}

async fn create_task_row(conn: &mut sqlx::PgConnection, auth: &AuthContext, instance_id: i64, node_id: &str, task_name: &str, assignee_id: i64) -> Result<Value, ApiError> {
    let tid = next_id(conn, "wf_bpmn_task", "task_id").await?;
    let aname = format!("user-{}", assignee_id);
    let _ = util::exec(conn, "INSERT INTO wf_bpmn_task (task_id, tenant_id, instance_id, node_id, task_name, assignee_id, assignee_name, status, create_time) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), $7, 'PENDING', now())", &[util::opt(tid), util::opt(&auth.tenant_id), util::opt(instance_id), util::opt(node_id), util::opt(task_name), util::opt(assignee_id), util::opt(&aname)]).await;
    fetch_by_pk(conn, "wf_bpmn_task", "task_id", tid).await?.ok_or_else(|| util::not_found(Locale::Zh, "bill.not_found"))
}

async fn fetch_instance(conn: &mut sqlx::PgConnection, tenant: &str, instance_id: i64) -> Result<Option<Value>, ApiError> {
    util::one(conn, "SELECT row_to_json(t)::text FROM (SELECT * FROM wf_bpmn_instance WHERE tenant_id = $1 AND instance_id = CAST($2 AS bigint)) t", &[util::opt(tenant), util::opt(instance_id)]).await.map_err(ApiError::from)
}

async fn identity(state: &AppState, auth: &AuthContext, rel: &str) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    if rel.ends_with("deptTree") {
        let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT dept_id, parent_id, dept_name FROM sys_dept WHERE tenant_id = $1 AND del_flag = '0' ORDER BY dept_id) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
        return Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))));
    }
    let rows = util::rows(&mut conn, "SELECT row_to_json(t)::text FROM (SELECT user_id, user_name, nick_name, dept_id FROM sys_user WHERE tenant_id = $1 AND del_flag = '0' ORDER BY user_id LIMIT 500) t", &[util::opt(&auth.tenant_id)]).await.unwrap_or_default();
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows }))))
}
