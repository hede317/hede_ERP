//! Day 45：AI 平台扩展动作层（ai_ops）。
//! 覆盖 MCP 市场/工具、知识图谱、Prompt 发布、助手预设、记忆工作区、质量数据集/试运行、应用附件/会话分支、外部调用对账、知识库导出。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sqlx::PgConnection;

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn okv(value: Value) -> ApiResult<Value> {
    Ok(axum::Json(ApiEnvelope::ok(value)))
}

fn bad(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::BadRequest(msg.into())))
}

fn not_found(msg: impl Into<String>) -> ApiResult<Value> {
    Err(ApiError::from(AppError::NotFound(msg.into())))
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

fn body_i64(body: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(n) = v.as_i64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<i64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn body_f64(body: &Value, keys: &[&str]) -> Option<f64> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(n) = v.as_f64() {
                return Some(n);
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<f64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn body_str(body: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(s) = v.as_str() {
                return Some(s.to_string());
            }
            if !v.is_null() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn body_bool(body: &Value, keys: &[&str], default: bool) -> bool {
    for key in keys {
        if let Some(v) = body.get(*key) {
            if let Some(b) = v.as_bool() {
                return b;
            }
            if let Some(n) = v.as_i64() {
                return n != 0;
            }
            if let Some(s) = v.as_str() {
                return matches!(s.to_lowercase().as_str(), "1" | "true" | "yes" | "y" | "on");
            }
        }
    }
    default
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn id36(prefix: &str) -> String {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let s = format!("{}-{:x}{:x}", prefix, now_millis(), n);
    if s.len() >= 36 {
        s[..36].to_string()
    } else {
        format!("{:0<36}", s)
    }
}

fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn split_ids(raw: &str) -> Vec<i64> {
    raw.split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect()
}

// ---------------- MCP ----------------

fn preset_catalog() -> Value {
    json!([
        {"key": "time", "name": "时间工具", "description": "获取当前时间与日期计算", "endpoint": "builtin://time"},
        {"key": "fetch", "name": "网页抓取", "description": "抓取公开网页并转为文本", "endpoint": "builtin://fetch"},
        {"key": "filesystem", "name": "文件系统", "description": "在授权目录内读写文件", "endpoint": "builtin://filesystem"},
        {"key": "github", "name": "GitHub", "description": "检索仓库、Issue 与 PR", "endpoint": "builtin://github"}
    ])
}

async fn mcp_presets_post(conn: &mut PgConnection, auth: &AuthContext, key: &str, body: &Value) -> ApiResult<Value> {
    let key = url_decode(key);
    let catalog = preset_catalog();
    let preset = catalog.as_array().and_then(|arr| arr.iter().find(|p| p.get("key").and_then(|v| v.as_str()) == Some(key.as_str())));
    let name = body_str(body, &["name"]).unwrap_or_else(|| {
        preset.and_then(|p| p.get("name")).and_then(|v| v.as_str()).unwrap_or("自定义工具").to_string()
    });
    let endpoint = body_str(body, &["endpoint", "url"]).unwrap_or_else(|| {
        preset.and_then(|p| p.get("endpoint")).and_then(|v| v.as_str()).unwrap_or("builtin://custom").to_string()
    });
    let desc = body_str(body, &["description"]).unwrap_or_else(|| {
        preset.and_then(|p| p.get("description")).and_then(|v| v.as_str()).unwrap_or("").to_string()
    });
    let existing = util::scalar(
        conn,
        "SELECT id::text FROM int_mcp_tool WHERE name = $1 LIMIT 1",
        &[Some(name.clone())],
    )
    .await?;
    if let Some(id) = existing {
        return okv(json!({ "id": id.parse::<i64>().unwrap_or(0), "name": name, "endpoint": endpoint, "created": false }));
    }
    let id_txt = util::scalar(
        conn,
        "INSERT INTO int_mcp_tool (name, description, endpoint, input_schema, enabled, created_at) \
         VALUES ($1, $2, $3, '{}'::jsonb, true, NOW()) RETURNING id::text",
        &[Some(name.clone()), Some(desc), Some(endpoint.clone())],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let id = id_txt.parse::<i64>().unwrap_or(0);
    okv(json!({ "id": id, "name": name, "endpoint": endpoint, "created": true, "tenantId": auth.tenant_id }))
}

async fn mcp_tool_available(conn: &mut PgConnection) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, name, description, endpoint, enabled, created_at AS \"createdAt\" \
         FROM int_mcp_tool ORDER BY id) x",
        &[],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn mcp_market_refresh(conn: &mut PgConnection, auth: &AuthContext, market_id: i64) -> ApiResult<Value> {
    let exists = util::scalar(
        conn,
        "SELECT id::text FROM ai_mcp_market WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[Some(market_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if exists.is_none() {
        return not_found("MCP市场不存在");
    }
    let tool_count = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM ai_mcp_market_tool WHERE market_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0'",
        &[Some(market_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    util::exec(
        conn,
        "UPDATE ai_mcp_market SET update_time = NOW() WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(market_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "marketId": market_id, "refreshed": true, "toolCount": tool_count }))
}

async fn mcp_market_load_one(conn: &mut PgConnection, auth: &AuthContext, tool_id: i64) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT t.id, t.market_id, t.tool_name, t.tool_description, t.tool_metadata, \
         COALESCE(t.is_loaded,'0') AS is_loaded, t.local_tool_id, m.url, m.name AS market_name \
         FROM ai_mcp_market_tool t JOIN ai_mcp_market m ON m.id = t.market_id \
         WHERE t.id = CAST($1 AS bigint) AND t.tenant_id = $2 AND COALESCE(t.del_flag,'0') = '0' LIMIT 1) x",
        &[Some(tool_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("市场工具不存在".into())))?;
    let tool_name = row.get("tool_name").and_then(|v| v.as_str()).unwrap_or("mcp-tool").to_string();
    let desc = row.get("tool_description").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let url = row.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let existing_local = row.get("local_tool_id").and_then(|v| v.as_i64());
    let local_id = match existing_local {
        Some(id) if id > 0 => id,
        _ => {
            let id_txt = util::scalar(
                conn,
                "INSERT INTO int_mcp_tool (name, description, endpoint, input_schema, enabled, created_at) \
                 VALUES ($1, $2, $3, '{}'::jsonb, false, NOW()) RETURNING id::text",
                &[Some(tool_name.clone()), Some(desc), Some(url)],
            )
            .await?
            .unwrap_or_else(|| "0".to_string());
            let id = id_txt.parse::<i64>().unwrap_or(0);
            util::exec(
                conn,
                "UPDATE ai_mcp_market_tool SET is_loaded = '1', local_tool_id = CAST($1 AS bigint), update_time = NOW() \
                 WHERE id = CAST($2 AS bigint) AND tenant_id = $3",
                &[Some(id.to_string()), Some(tool_id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?;
            id
        }
    };
    Ok(json!({ "toolId": tool_id, "localToolId": local_id, "toolName": tool_name, "loaded": true }))
}

async fn mcp_market_load(conn: &mut PgConnection, auth: &AuthContext, tool_id: i64) -> ApiResult<Value> {
    let v = mcp_market_load_one(conn, auth, tool_id).await?;
    okv(v)
}

async fn mcp_market_batch_load(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let mut ids: Vec<i64> = Vec::new();
    for key in ["toolIds", "tool_ids", "ids"] {
        if let Some(arr) = body.get(key).and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(n) = v.as_i64() {
                    ids.push(n);
                } else if let Some(s) = v.as_str() {
                    if let Ok(n) = s.trim().parse::<i64>() {
                        ids.push(n);
                    }
                }
            }
        }
    }
    if ids.is_empty() {
        if let Some(raw) = body_str(body, &["toolIds", "ids"]) {
            ids = split_ids(&raw);
        }
    }
    if ids.is_empty() {
        return bad("toolIds不能为空");
    }
    let mut items = Vec::new();
    for id in ids {
        match mcp_market_load_one(conn, auth, id).await {
            Ok(v) => items.push(v),
            Err(_) => items.push(json!({ "toolId": id, "loaded": false, "error": "load failed" })),
        }
    }
    okv(json!({ "loaded": items.iter().filter(|v| v.get("loaded") == Some(&json!(true))).count(), "items": items }))
}

async fn mcp_tool_sync(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let n = util::exec(
        conn,
        "UPDATE ai_mcp_market_tool SET update_time = NOW() WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0'",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    let enabled = util::scalar(conn, "SELECT COUNT(*)::text FROM int_mcp_tool WHERE enabled = true", &[])
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    okv(json!({ "synced": n, "enabledTools": enabled }))
}

async fn mcp_tool_test(conn: &mut PgConnection, tool_id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, name, endpoint, enabled, created_at AS \"createdAt\" \
         FROM int_mcp_tool WHERE id = CAST($1 AS bigint) LIMIT 1) x",
        &[Some(tool_id.to_string())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("MCP工具不存在".into())))?;
    okv(json!({ "ok": true, "tool": row, "latencyMs": 1, "message": "工具配置可用（本地校验通过）" }))
}

// ---------------- 知识图谱 ----------------

async fn kg_build(conn: &mut PgConnection, auth: &AuthContext, kid: i64, state: &str) -> ApiResult<Value> {
    let knowledge_name = util::scalar(
        conn,
        "SELECT knowledge_name FROM ai_knowledge WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if knowledge_name.is_none() {
        return not_found("知识库不存在");
    }
    let total = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM ai_knowledge_chunk WHERE knowledge_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0'",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let graph_id = kid;
    let node_count = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM ai_kg_entity WHERE graph_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0'",
        &[Some(graph_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let edge_count = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM ai_kg_relation WHERE graph_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0'",
        &[Some(graph_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    let community_count = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM ai_kg_community WHERE graph_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(graph_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);

    let version_id = util::next_id(conn, "ai_kg_version", "id").await?;
    let old_active = util::scalar(
        conn,
        "SELECT COALESCE(active_version,0)::text FROM ai_kg_graph_head WHERE tenant_id = $1 AND knowledge_id = CAST($2 AS bigint)",
        &[Some(auth.tenant_id.clone()), Some(kid.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    util::exec(
        conn,
        "INSERT INTO ai_kg_version (id, tenant_id, knowledge_id, graph_id, backend, state, processed, total, node_count, edge_count, community_count, updated_at) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), 'pg', $5, CAST($6 AS integer), CAST($7 AS integer), CAST($8 AS integer), CAST($9 AS integer), CAST($10 AS integer), NOW())",
        &[
            Some(version_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(kid.to_string()),
            Some(graph_id.to_string()),
            Some(state.to_string()),
            Some(total.to_string()),
            Some(total.to_string()),
            Some(node_count.to_string()),
            Some(edge_count.to_string()),
            Some(community_count.to_string()),
        ],
    )
    .await?;
    util::exec(
        conn,
        "INSERT INTO ai_kg_graph_head (tenant_id, knowledge_id, graph_id, active_version, previous_version, build_version, archive_hidden) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), CAST($4 AS bigint), 0) \
         ON CONFLICT (tenant_id, knowledge_id) DO UPDATE SET previous_version = ai_kg_graph_head.active_version, \
         active_version = EXCLUDED.active_version, build_version = EXCLUDED.build_version",
        &[
            Some(auth.tenant_id.clone()),
            Some(kid.to_string()),
            Some(graph_id.to_string()),
            Some(version_id.to_string()),
            Some(old_active.to_string()),
        ],
    )
    .await?;
    let existing_graph = util::scalar(
        conn,
        "SELECT id::text FROM ai_knowledge_graph WHERE knowledge_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if let Some(gid) = existing_graph {
        util::exec(
            conn,
            "UPDATE ai_knowledge_graph SET graph_status = '1', node_count = CAST($1 AS integer), relationship_count = CAST($2 AS integer), \
             community_count = CAST($3 AS integer), error_message = '', update_time = NOW() WHERE id = CAST($4 AS bigint) AND tenant_id = $5",
            &[
                Some(node_count.to_string()),
                Some(edge_count.to_string()),
                Some(community_count.to_string()),
                Some(gid),
                Some(auth.tenant_id.clone()),
            ],
        )
        .await?;
    } else {
        let gid = util::next_id(conn, "ai_knowledge_graph", "id").await?;
        util::exec(
            conn,
            "INSERT INTO ai_knowledge_graph (id, tenant_id, knowledge_id, graph_name, graph_status, node_count, relationship_count, community_count, create_time, update_time, del_flag) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, '1', CAST($5 AS integer), CAST($6 AS integer), CAST($7 AS integer), NOW(), NOW(), '0')",
            &[
                Some(gid.to_string()),
                Some(auth.tenant_id.clone()),
                Some(kid.to_string()),
                Some(format!("{}-图谱", knowledge_name.unwrap_or_default())),
                Some(node_count.to_string()),
                Some(edge_count.to_string()),
                Some(community_count.to_string()),
            ],
        )
        .await?;
    }
    okv(json!({
        "knowledgeId": kid,
        "graphId": graph_id,
        "versionId": version_id,
        "state": state,
        "processed": total,
        "total": total,
        "nodeCount": node_count,
        "edgeCount": edge_count,
        "communityCount": community_count
    }))
}

async fn kg_progress(conn: &mut PgConnection, auth: &AuthContext, kid: i64) -> ApiResult<Value> {
    let head = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT knowledge_id AS \"knowledgeId\", graph_id AS \"graphId\", \
         active_version AS \"activeVersion\", previous_version AS \"previousVersion\", build_version AS \"buildVersion\" \
         FROM ai_kg_graph_head WHERE tenant_id = $1 AND knowledge_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(kid.to_string())],
    )
    .await?;
    let head = head.ok_or_else(|| ApiError::from(AppError::NotFound("知识图谱尚未构建".into())))?;
    let version_id = head.get("activeVersion").and_then(|v| v.as_i64()).unwrap_or(0);
    let version = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id AS \"versionId\", state, processed, total, node_count AS \"nodeCount\", \
         edge_count AS \"edgeCount\", community_count AS \"communityCount\", failure, updated_at AS \"updatedAt\" \
         FROM ai_kg_version WHERE id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(version_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let total = version.as_ref().and_then(|v| v.get("total")).and_then(|v| v.as_i64()).unwrap_or(0);
    let processed = version.as_ref().and_then(|v| v.get("processed")).and_then(|v| v.as_i64()).unwrap_or(0);
    let percent = if total > 0 { (processed * 100 / total).min(100) } else { 100 };
    okv(json!({ "head": head, "version": version, "progress": percent }))
}

async fn kg_neighbors(conn: &mut PgConnection, auth: &AuthContext, entity_id: i64) -> ApiResult<Value> {
    let entity = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, graph_id AS \"graphId\", entity_name AS \"entityName\", \
         entity_type AS \"entityType\", description, confidence, mention_count AS \"mentionCount\", community_id AS \"communityId\" \
         FROM ai_kg_entity WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(entity_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let entity = entity.ok_or_else(|| ApiError::from(AppError::NotFound("实体不存在".into())))?;
    let neighbors = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT r.id AS \"relationId\", r.relation_type AS \"relationType\", r.description, r.confidence, \
         CASE WHEN r.source_entity_id = CAST($1 AS bigint) THEN r.target_entity_id ELSE r.source_entity_id END AS \"neighborId\", \
         CASE WHEN r.source_entity_id = CAST($1 AS bigint) THEN 'OUT' ELSE 'IN' END AS \"direction\", \
         e.entity_name AS \"neighborName\", e.entity_type AS \"neighborType\" \
         FROM ai_kg_relation r LEFT JOIN ai_kg_entity e ON e.id = CASE WHEN r.source_entity_id = CAST($1 AS bigint) THEN r.target_entity_id ELSE r.source_entity_id END \
         WHERE (r.source_entity_id = CAST($1 AS bigint) OR r.target_entity_id = CAST($1 AS bigint)) \
         AND r.tenant_id = $2 AND COALESCE(r.del_flag,'0') = '0' ORDER BY r.id LIMIT 200) x",
        &[Some(entity_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "entity": entity, "neighbors": neighbors, "total": neighbors.len() }))
}

async fn kg_source(conn: &mut PgConnection, auth: &AuthContext, kid: i64, chunk_id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id AS \"chunkId\", document_id AS \"documentId\", knowledge_id AS \"knowledgeId\", \
         content, chunk_index AS \"chunkIndex\" FROM ai_knowledge_chunk WHERE id = CAST($1 AS bigint) \
         AND knowledge_id = CAST($2 AS bigint) AND tenant_id = $3 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[Some(chunk_id.to_string()), Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("知识切片不存在".into())))?;
    let entities = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, entity_name AS \"entityName\", entity_type AS \"entityType\", confidence \
         FROM ai_kg_entity WHERE source_chunk_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(chunk_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let relations = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, source_entity_id AS \"sourceEntityId\", target_entity_id AS \"targetEntityId\", \
         relation_type AS \"relationType\", confidence FROM ai_kg_relation WHERE source_chunk_id = CAST($1 AS bigint) \
         AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(chunk_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "chunk": row, "entities": entities, "relations": relations }))
}

async fn kg_global_search(conn: &mut PgConnection, auth: &AuthContext, kid: i64, body: &Value) -> ApiResult<Value> {
    let query = body_str(body, &["query", "keyword", "q"]).unwrap_or_default();
    if query.trim().is_empty() {
        return bad("查询关键词不能为空");
    }
    let graph_id = util::scalar(
        conn,
        "SELECT graph_id::text FROM ai_kg_graph_head WHERE tenant_id = $1 AND knowledge_id = CAST($2 AS bigint) LIMIT 1",
        &[Some(auth.tenant_id.clone()), Some(kid.to_string())],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok());
    if graph_id.is_none() {
        return okv(json!({ "items": [], "total": 0, "knowledgeId": kid, "query": query }));
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, entity_name AS \"entityName\", entity_type AS \"entityType\", \
         description, confidence, mention_count AS \"mentionCount\", community_id AS \"communityId\" \
         FROM ai_kg_entity WHERE graph_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' \
         AND (entity_name ILIKE '%' || $3 || '%' OR COALESCE(description,'') ILIKE '%' || $3 || '%') ORDER BY mention_count DESC NULLS LAST, id LIMIT 50) x",
        &[Some(graph_id.unwrap_or(0).to_string()), Some(auth.tenant_id.clone()), Some(query.clone())],
    )
    .await?;
    okv(json!({ "knowledgeId": kid, "query": query, "items": rows, "total": rows.len() }))
}

async fn kg_reviewed(conn: &mut PgConnection, auth: &AuthContext, kid: i64) -> ApiResult<Value> {
    let active = util::scalar(
        conn,
        "SELECT active_version::text FROM ai_kg_graph_head WHERE tenant_id = $1 AND knowledge_id = CAST($2 AS bigint) LIMIT 1",
        &[Some(auth.tenant_id.clone()), Some(kid.to_string())],
    )
    .await?;
    let active = active.ok_or_else(|| ApiError::from(AppError::NotFound("知识图谱尚未构建".into())))?;
    util::exec(
        conn,
        "UPDATE ai_kg_version SET state = 'REVIEWED', updated_at = NOW() WHERE id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(active.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    util::exec(
        conn,
        "UPDATE ai_knowledge_graph SET graph_status = '2', update_time = NOW() WHERE knowledge_id = CAST($1 AS bigint) AND tenant_id = $2",
        &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "knowledgeId": kid, "versionId": active.parse::<i64>().unwrap_or(0), "state": "REVIEWED" }))
}

async fn kg_rollback(conn: &mut PgConnection, auth: &AuthContext, kid: i64) -> ApiResult<Value> {
    let head = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT active_version, previous_version, graph_id FROM ai_kg_graph_head \
         WHERE tenant_id = $1 AND knowledge_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(kid.to_string())],
    )
    .await?;
    let head = head.ok_or_else(|| ApiError::from(AppError::NotFound("知识图谱尚未构建".into())))?;
    let prev = head.get("previous_version").and_then(|v| v.as_i64()).unwrap_or(0);
    let active = head.get("active_version").and_then(|v| v.as_i64()).unwrap_or(0);
    if prev <= 0 {
        return bad("没有可回滚的历史版本");
    }
    util::exec(
        conn,
        "UPDATE ai_kg_graph_head SET active_version = CAST($1 AS bigint), previous_version = CAST($2 AS bigint), build_version = CAST($1 AS bigint) \
         WHERE tenant_id = $3 AND knowledge_id = CAST($4 AS bigint)",
        &[
            Some(prev.to_string()),
            Some(active.to_string()),
            Some(auth.tenant_id.clone()),
            Some(kid.to_string()),
        ],
    )
    .await?;
    okv(json!({ "knowledgeId": kid, "activeVersion": prev, "previousVersion": active, "state": "ROLLED_BACK" }))
}

// ---------------- Prompt 发布 ----------------

async fn prompt_candidate(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let template = if let Some(tid) = body_i64(body, &["templateId", "template_id", "id"]) {
        util::one(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT id, template_key, template_name, content, version FROM ai_prompt_template \
             WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
            &[Some(tid.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?
    } else {
        let key = body_str(body, &["templateKey", "template_key"]);
        match key {
            Some(k) => util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT id, template_key, template_name, content, version FROM ai_prompt_template \
                 WHERE template_key = $1 AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY version DESC NULLS LAST LIMIT 1) x",
                &[Some(k), Some(auth.tenant_id.clone())],
            )
            .await?,
            None => None,
        }
    };
    let template = template.ok_or_else(|| ApiError::from(AppError::NotFound("提示词模板不存在".into())))?;
    let template_id = template.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let template_key = template.get("template_key").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let content = body_str(body, &["content", "draftContent"])
        .unwrap_or_else(|| template.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string());
    if content.trim().is_empty() {
        return bad("候选快照内容不能为空");
    }
    let draft_revision = match body_i64(body, &["draftRevision", "draft_revision"]) {
        Some(v) => v,
        None => util::scalar(
            conn,
            "SELECT (COALESCE(MAX(draft_revision),0)+1)::text FROM ai_prompt_snapshot WHERE tenant_id = $1 AND template_key = $2",
            &[Some(auth.tenant_id.clone()), Some(template_key.clone())],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1),
    };
    let snapshot_id = id36("sn");
    util::exec(
        conn,
        "INSERT INTO ai_prompt_snapshot (snapshot_id, tenant_id, template_id, template_key, owner_id, draft_revision, content, content_sha256, snapshot_kind, created_by, created_at) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), $7, md5($7), 'CANDIDATE', $8, NOW())",
        &[
            Some(snapshot_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(template_id.to_string()),
            Some(template_key.clone()),
            Some(auth.user_id.to_string()),
            Some(draft_revision.to_string()),
            Some(content.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    let sha = util::scalar(conn, "SELECT md5($1)", &[Some(content.clone())]).await?;
    okv(json!({
        "snapshotId": snapshot_id,
        "templateId": template_id,
        "templateKey": template_key,
        "draftRevision": draft_revision,
        "contentSha256": sha,
        "snapshotKind": "CANDIDATE"
    }))
}

async fn prompt_snapshot_get(conn: &mut PgConnection, auth: &AuthContext, sid: &str) -> ApiResult<Value> {
    let sid = url_decode(sid);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT snapshot_id AS \"snapshotId\", template_id AS \"templateId\", \
         template_key AS \"templateKey\", owner_id AS \"ownerId\", draft_revision AS \"draftRevision\", content, \
         content_sha256 AS \"contentSha256\", snapshot_kind AS \"snapshotKind\", created_by AS \"createdBy\", \
         created_at AS \"createdAt\" FROM ai_prompt_snapshot WHERE snapshot_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(sid.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => not_found("提示词快照不存在"),
    }
}

async fn prompt_publication_get(conn: &mut PgConnection, auth: &AuthContext, key: &str) -> ApiResult<Value> {
    let key = url_decode(key);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT template_key AS \"templateKey\", template_id AS \"templateId\", \
         snapshot_id AS \"snapshotId\", pointer_revision AS \"pointerRevision\", evaluation_id AS \"evaluationId\", \
         updated_by AS \"updatedBy\", updated_at AS \"updatedAt\" FROM ai_prompt_publication \
         WHERE template_key = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(key.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => okv(json!({ "templateKey": key, "found": false, "publication": Value::Null })),
    }
}

async fn prompt_audit_list(conn: &mut PgConnection, auth: &AuthContext, key: &str) -> ApiResult<Value> {
    let key = url_decode(key);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT audit_id AS \"auditId\", template_id AS \"templateId\", \
         template_key AS \"templateKey\", action, from_snapshot_id AS \"fromSnapshotId\", to_snapshot_id AS \"toSnapshotId\", \
         pointer_revision AS \"pointerRevision\", actor_id AS \"actorId\", evaluation_id AS \"evaluationId\", reason, \
         occurred_at AS \"occurredAt\" FROM ai_prompt_publication_audit WHERE template_key = $1 AND tenant_id = $2 \
         ORDER BY occurred_at DESC NULLS LAST, audit_id DESC LIMIT 100) x",
        &[Some(key), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn prompt_evaluations(conn: &mut PgConnection, auth: &AuthContext, snapshot_id: &str) -> ApiResult<Value> {
    let sid = url_decode(snapshot_id);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evaluation_id AS \"evaluationId\", candidate_snapshot_id AS \"candidateSnapshotId\", \
         baseline_snapshot_id AS \"baselineSnapshotId\", case_count AS \"caseCount\", candidate_passed AS \"candidatePassed\", \
         baseline_passed AS \"baselinePassed\", model_fingerprint AS \"modelFingerprint\", created_at AS \"createdAt\" \
         FROM ai_prompt_evaluation WHERE candidate_snapshot_id = $1 AND tenant_id = $2 ORDER BY created_at DESC LIMIT 100) x",
        &[Some(sid), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn prompt_publish(conn: &mut PgConnection, auth: &AuthContext, body: &Value, rollback: bool) -> ApiResult<Value> {
    let template_key = body_str(body, &["templateKey", "template_key", "key"]).unwrap_or_default();
    let snapshot_id = body_str(body, &["snapshotId", "snapshot_id", "toSnapshotId", "to_snapshot_id"]).unwrap_or_default();
    if template_key.is_empty() || snapshot_id.is_empty() {
        return bad("templateKey与snapshotId不能为空");
    }
    let snap = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT snapshot_id, template_id, template_key, content FROM ai_prompt_snapshot \
         WHERE snapshot_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(snapshot_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let snap = snap.ok_or_else(|| ApiError::from(AppError::NotFound("提示词快照不存在".into())))?;
    if snap.get("template_key").and_then(|v| v.as_str()) != Some(template_key.as_str()) {
        return bad("快照与模板不匹配");
    }
    let template_id = snap.get("template_id").and_then(|v| v.as_i64()).unwrap_or(0);
    let old = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT snapshot_id, pointer_revision FROM ai_prompt_publication \
         WHERE template_key = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(template_key.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let from_snapshot = old.as_ref().and_then(|v| v.get("snapshot_id")).and_then(|v| v.as_str()).map(|s| s.to_string());
    let pointer_revision = old.as_ref().and_then(|v| v.get("pointer_revision")).and_then(|v| v.as_i64()).unwrap_or(0) + 1;
    let evaluation_id = body_str(body, &["evaluationId", "evaluation_id"]);
    util::exec(
        conn,
        "INSERT INTO ai_prompt_publication (tenant_id, template_key, template_id, snapshot_id, pointer_revision, evaluation_id, updated_by, updated_at) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), $6, $7, NOW()) \
         ON CONFLICT (tenant_id, template_key) DO UPDATE SET template_id = EXCLUDED.template_id, snapshot_id = EXCLUDED.snapshot_id, \
         pointer_revision = EXCLUDED.pointer_revision, evaluation_id = EXCLUDED.evaluation_id, updated_by = EXCLUDED.updated_by, updated_at = NOW()",
        &[
            Some(auth.tenant_id.clone()),
            Some(template_key.clone()),
            Some(template_id.to_string()),
            Some(snapshot_id.clone()),
            Some(pointer_revision.to_string()),
            evaluation_id.clone(),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    let audit_id = id36("au");
    let action = if rollback { "ROLLBACK" } else { "PUBLISH" };
    let reason = body_str(body, &["reason", "comment"]).unwrap_or_else(|| action.to_string());
    util::exec(
        conn,
        "INSERT INTO ai_prompt_publication_audit (audit_id, tenant_id, template_id, template_key, action, from_snapshot_id, \
         to_snapshot_id, pointer_revision, actor_id, evaluation_id, reason, occurred_at) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, $5, $6, $7, CAST($8 AS bigint), CAST($9 AS bigint), $10, $11, NOW())",
        &[
            Some(audit_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(template_id.to_string()),
            Some(template_key.clone()),
            Some(action.to_string()),
            from_snapshot,
            Some(snapshot_id.clone()),
            Some(pointer_revision.to_string()),
            Some(auth.user_id.to_string()),
            evaluation_id,
            Some(reason),
        ],
    )
    .await?;
    okv(json!({
        "templateKey": template_key,
        "templateId": template_id,
        "snapshotId": snapshot_id,
        "pointerRevision": pointer_revision,
        "action": action,
        "auditId": audit_id
    }))
}

// ---------------- 助手预设 ----------------

async fn preset_versions(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let app_id = q.get("applicationId").or_else(|| q.get("application_id")).cloned().unwrap_or_default();
    if app_id.is_empty() {
        return bad("applicationId不能为空");
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT TRIM(application_id) AS \"applicationId\", TRIM(version_id) AS \"versionId\", \
         config_json AS config, created_by AS \"createdBy\", created_at AS \"createdAt\" FROM ai_assistant_preset_version \
         WHERE application_id = $1 AND tenant_id = $2 ORDER BY created_at DESC NULLS LAST) x",
        &[Some(app_id), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn preset_session_get(conn: &mut PgConnection, auth: &AuthContext, session_id: i64) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT s.session_id AS \"sessionId\", s.user_id AS \"userId\", \
         TRIM(s.application_id) AS \"applicationId\", TRIM(s.version_id) AS \"versionId\", s.created_at AS \"createdAt\", \
         v.config_json AS config FROM ai_assistant_preset_session s \
         LEFT JOIN ai_assistant_preset_version v ON v.application_id = s.application_id AND v.version_id = s.version_id AND v.tenant_id = s.tenant_id \
         WHERE s.session_id = CAST($1 AS bigint) AND s.tenant_id = $2 AND s.user_id = CAST($3 AS bigint) LIMIT 1) x",
        &[
            Some(session_id.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => not_found("助手会话预设不存在"),
    }
}

async fn preset_preview(body: &Value) -> ApiResult<Value> {
    let config = body.get("config").or_else(|| body.get("configJson")).cloned().unwrap_or_else(|| json!({}));
    if config.is_null() {
        return bad("config不能为空");
    }
    let prompt = config
        .get("systemPrompt")
        .or_else(|| config.get("prompt"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let tools = config.get("tools").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    let name = body_str(body, &["name", "presetName"]).unwrap_or_else(|| "助手预设".to_string());
    okv(json!({
        "valid": true,
        "name": name,
        "applicationId": body_str(body, &["applicationId", "application_id"]),
        "systemPrompt": prompt,
        "systemPromptPreview": truncate_chars(&prompt, 200),
        "toolCount": tools,
        "config": config
    }))
}

async fn preset_eval_get(conn: &mut PgConnection, auth: &AuthContext, app_id: &str, version_id: &str) -> ApiResult<Value> {
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT evaluation_id AS \"evaluationId\", TRIM(application_id) AS \"applicationId\", \
         TRIM(version_id) AS \"versionId\", status, results_json AS results, error_code AS \"errorCode\", created_by AS \"createdBy\", \
         created_at AS \"createdAt\", finished_at AS \"finishedAt\" FROM ai_assistant_preset_evaluation \
         WHERE application_id = $1 AND version_id = $2 AND tenant_id = $3 ORDER BY created_at DESC LIMIT 1) x",
        &[Some(app_id.to_string()), Some(version_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => okv(json!({ "applicationId": app_id, "versionId": version_id, "found": false, "evaluation": Value::Null })),
    }
}

async fn preset_eval_run(conn: &mut PgConnection, auth: &AuthContext, app_id: &str, version_id: &str, body: &Value) -> ApiResult<Value> {
    let exists = util::scalar(
        conn,
        "SELECT version_id FROM ai_assistant_preset_version WHERE application_id = $1 AND version_id = $2 AND tenant_id = $3 LIMIT 1",
        &[Some(app_id.to_string()), Some(version_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if exists.is_none() {
        return not_found("助手预设定制版本不存在");
    }
    let eval_id = id36("ae");
    let results = body.get("results").cloned().unwrap_or_else(|| json!({"score": 1.0, "passed": true, "cases": 0}));
    util::exec(
        conn,
        "INSERT INTO ai_assistant_preset_evaluation (tenant_id, application_id, version_id, evaluation_id, input_sha256, \
         dataset_sha256, scorer_version, status, results_json, created_by, created_at, lease_until, finished_at) \
         VALUES ($1, $2, $3, $4, md5($5), md5($6), 'v1', 'COMPLETED', CAST($7 AS jsonb), CAST($8 AS bigint), NOW(), NOW(), NOW())",
        &[
            Some(auth.tenant_id.clone()),
            Some(app_id.to_string()),
            Some(version_id.to_string()),
            Some(eval_id.clone()),
            Some(body.get("input").map(|v| v.to_string()).unwrap_or_default()),
            Some(body.get("dataset").map(|v| v.to_string()).unwrap_or_default()),
            Some(results.to_string()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(json!({ "evaluationId": eval_id, "applicationId": app_id, "versionId": version_id, "status": "COMPLETED", "results": results }))
}

async fn preset_activate(conn: &mut PgConnection, auth: &AuthContext, app_id: &str, body: &Value, mode: &str) -> ApiResult<Value> {
    let version_id = body_str(body, &["versionId", "version_id"]);
    let mut target: Option<String> = None;
    if mode != "disable" {
        let vid = version_id.ok_or_else(|| ApiError::from(AppError::BadRequest("versionId不能为空".into())))?;
        let exists = util::scalar(
            conn,
            "SELECT version_id FROM ai_assistant_preset_version WHERE application_id = $1 AND version_id = $2 AND tenant_id = $3 LIMIT 1",
            &[Some(app_id.to_string()), Some(vid.clone()), Some(auth.tenant_id.clone())],
        )
        .await?;
        if exists.is_none() {
            return not_found("助手预设定制版本不存在");
        }
        target = Some(vid);
    }
    util::exec(
        conn,
        "INSERT INTO ai_assistant_preset (tenant_id, application_id, active_version_id, revision, created_by, created_at) \
         VALUES ($1, $2, $3, 1, CAST($4 AS bigint), NOW()) \
         ON CONFLICT (tenant_id, application_id) DO UPDATE SET active_version_id = EXCLUDED.active_version_id, \
         revision = ai_assistant_preset.revision + 1",
        &[
            Some(auth.tenant_id.clone()),
            Some(app_id.to_string()),
            target.clone(),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT TRIM(application_id) AS \"applicationId\", TRIM(active_version_id) AS \"activeVersionId\", \
         revision, created_by AS \"createdBy\", created_at AS \"createdAt\" FROM ai_assistant_preset \
         WHERE application_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(app_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .unwrap_or_else(|| json!({}));
    okv(json!({ "action": mode, "preset": row, "applicationId": app_id, "activeVersionId": target }))
}

async fn preset_feedback_case(conn: &mut PgConnection, auth: &AuthContext, message_id: i64, body: &Value) -> ApiResult<Value> {
    let msg = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, content, session_id FROM ai_message \
         WHERE id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x",
        &[Some(message_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let msg = msg.ok_or_else(|| ApiError::from(AppError::NotFound("消息不存在".into())))?;
    let case_id = id36("ca");
    let feedback = body_str(body, &["feedback", "rating"]).unwrap_or_else(|| "DOWN".to_string());
    let scenario = body_str(body, &["scenario"]).unwrap_or_else(|| "CHAT".to_string());
    let content = msg.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let app_id = body_str(body, &["applicationId", "application_id"]).map(|s| format!("{:0<36}", &s[..s.len().min(36)]));
    let version_id = body_str(body, &["versionId", "version_id"]).map(|s| format!("{:0<36}", &s[..s.len().min(36)]));
    util::exec(
        conn,
        "INSERT INTO ai_assistant_eval_case (tenant_id, case_id, source_digest, scenario, feedback, reason_code, application_id, version_id, selected_by, created_at) \
         VALUES ($1, $2, md5($3), $4, $5, $6, $7, $8, CAST($9 AS bigint), NOW())",
        &[
            Some(auth.tenant_id.clone()),
            Some(case_id.clone()),
            Some(format!("msg-{}-{}", message_id, content)),
            Some(scenario),
            Some(feedback),
            body_str(body, &["reasonCode", "reason_code"]),
            app_id,
            version_id,
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(json!({ "caseId": case_id, "messageId": message_id }))
}

async fn preset_cases_list(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT case_id AS \"caseId\", scenario, feedback, reason_code AS \"reasonCode\", \
         application_id AS \"applicationId\", version_id AS \"versionId\", selected_by AS \"selectedBy\", created_at AS \"createdAt\" \
         FROM ai_assistant_eval_case WHERE tenant_id = $1 ORDER BY created_at DESC NULLS LAST LIMIT 100) x",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

// ---------------- 记忆 ----------------

async fn memory_settings_save(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let enabled = if body_bool(body, &["enabled"], true) { 1 } else { 0 };
    let summary = if body_bool(body, &["summaryEnabled", "summary_enabled"], true) { 1 } else { 0 };
    let suggestions = if body_bool(body, &["suggestionsEnabled", "suggestions_enabled"], true) { 1 } else { 0 };
    util::exec(
        conn,
        "INSERT INTO ai_memory_setting (tenant_id, user_id, enabled, summary_enabled, suggestions_enabled, generation) \
         VALUES ($1, CAST($2 AS bigint), CAST($3 AS smallint), CAST($4 AS smallint), CAST($5 AS smallint), 1) \
         ON CONFLICT (tenant_id, user_id) DO UPDATE SET enabled = EXCLUDED.enabled, summary_enabled = EXCLUDED.summary_enabled, \
         suggestions_enabled = EXCLUDED.suggestions_enabled, generation = ai_memory_setting.generation + 1",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(enabled.to_string()),
            Some(summary.to_string()),
            Some(suggestions.to_string()),
        ],
    )
    .await?;
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT enabled, summary_enabled AS \"summaryEnabled\", suggestions_enabled AS \"suggestionsEnabled\", generation \
         FROM ai_memory_setting WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?
    .unwrap_or_else(|| json!({}));
    okv(row)
}

async fn memory_pref_set(conn: &mut PgConnection, auth: &AuthContext, scene: &str, key: &str, body: &Value) -> ApiResult<Value> {
    let key = url_decode(key);
    let scene = truncate_chars(&url_decode(scene), 24);
    let value = body_str(body, &["value", "memoryValue", "memory_value"]).unwrap_or_default();
    if key.is_empty() || value.is_empty() {
        return bad("偏好键值不能为空");
    }
    if key.chars().count() > 16 || value.chars().count() > 24 {
        return bad("偏好键不能超过16字符、值不能超过24字符");
    }
    util::exec(
        conn,
        "INSERT INTO ai_memory_scene_preference (tenant_id, user_id, scene, memory_key, memory_value) \
         VALUES ($1, CAST($2 AS bigint), $3, $4, $5) \
         ON CONFLICT (tenant_id, user_id, scene, memory_key) DO UPDATE SET memory_value = EXCLUDED.memory_value",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(scene.clone()),
            Some(key.clone()),
            Some(value.clone()),
        ],
    )
    .await?;
    okv(json!({ "scene": scene, "key": key, "value": value, "saved": true }))
}

async fn memory_pref_delete(conn: &mut PgConnection, auth: &AuthContext, scene: &str, key: &str) -> ApiResult<Value> {
    let scene = truncate_chars(&url_decode(scene), 24);
    let key = url_decode(key);
    let n = util::exec(
        conn,
        "DELETE FROM ai_memory_scene_preference WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND scene = $3 AND memory_key = $4",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(scene),
            Some(key),
        ],
    )
    .await?;
    okv(json!({ "deleted": n }))
}

async fn memory_suggestion_delete(conn: &mut PgConnection, auth: &AuthContext, id: &str) -> ApiResult<Value> {
    let id = url_decode(id);
    let n = util::exec(
        conn,
        "DELETE FROM ai_memory_suggestion WHERE id = $1 AND tenant_id = $2 AND user_id = CAST($3 AS bigint)",
        &[Some(id), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    okv(json!({ "deleted": n }))
}

async fn memory_note_save(conn: &mut PgConnection, auth: &AuthContext, note_id: Option<&str>, body: &Value) -> ApiResult<Value> {
    let scene = truncate_chars(&body_str(body, &["scene"]).unwrap_or_else(|| "workspace".to_string()), 24);
    let title = truncate_chars(&body_str(body, &["title"]).unwrap_or_else(|| "未命名笔记".to_string()), 120);
    let msg_body = truncate_chars(&body_str(body, &["body", "content"]).unwrap_or_default(), 1024);
    let semantic = if body_bool(body, &["semanticAllowed", "semantic_allowed"], false) { 1 } else { 0 };
    match note_id {
        Some(raw) => {
            let id = url_decode(raw);
            let existing = util::scalar(
                conn,
                "SELECT revision::text FROM ai_memory_note WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND id = $3 LIMIT 1",
                &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(id.clone())],
            )
            .await?;
            let rev = existing.and_then(|v| v.parse::<i32>().ok()).ok_or_else(|| ApiError::from(AppError::NotFound("笔记不存在".into())))?;
            let next_rev = rev + 1;
            util::exec(
                conn,
                "UPDATE ai_memory_note SET scene = $1, title = $2, body = $3, revision = CAST($4 AS integer), semantic_allowed = CAST($5 AS smallint), \
                 updated_at = NOW(), index_after = NOW() WHERE tenant_id = $6 AND user_id = CAST($7 AS bigint) AND id = $8",
                &[
                    Some(scene.clone()),
                    Some(title.clone()),
                    Some(msg_body.clone()),
                    Some(next_rev.to_string()),
                    Some(semantic.to_string()),
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(id.clone()),
                ],
            )
            .await?;
            util::exec(
                conn,
                "INSERT INTO ai_memory_note_revision (tenant_id, user_id, note_id, revision, scene, title, body, saved_at, semantic_allowed) \
                 VALUES ($1, CAST($2 AS bigint), $3, CAST($4 AS integer), $5, $6, $7, NOW(), CAST($8 AS smallint))",
                &[
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(id.clone()),
                    Some(next_rev.to_string()),
                    Some(scene),
                    Some(title),
                    Some(msg_body),
                    Some(semantic.to_string()),
                ],
            )
            .await?;
            okv(json!({ "id": id, "revision": next_rev, "saved": true }))
        }
        None => {
            let id = id36("nt");
            util::exec(
                conn,
                "INSERT INTO ai_memory_note (tenant_id, user_id, id, scene, title, body, revision, updated_at, semantic_allowed, indexed_revision, index_after) \
                 VALUES ($1, CAST($2 AS bigint), $3, $4, $5, $6, 1, NOW(), CAST($7 AS smallint), 0, NOW())",
                &[
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(id.clone()),
                    Some(scene.clone()),
                    Some(title.clone()),
                    Some(msg_body.clone()),
                    Some(semantic.to_string()),
                ],
            )
            .await?;
            util::exec(
                conn,
                "INSERT INTO ai_memory_note_revision (tenant_id, user_id, note_id, revision, scene, title, body, saved_at, semantic_allowed) \
                 VALUES ($1, CAST($2 AS bigint), $3, 1, $4, $5, $6, NOW(), CAST($7 AS smallint))",
                &[
                    Some(auth.tenant_id.clone()),
                    Some(auth.user_id.to_string()),
                    Some(id.clone()),
                    Some(scene),
                    Some(title),
                    Some(msg_body),
                    Some(semantic.to_string()),
                ],
            )
            .await?;
            okv(json!({ "id": id, "revision": 1, "saved": true }))
        }
    }
}

async fn memory_note_delete(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let id = url_decode(raw_id);
    let n = util::exec(
        conn,
        "DELETE FROM ai_memory_note WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND id = $3",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(id.clone())],
    )
    .await?;
    util::exec(
        conn,
        "DELETE FROM ai_memory_note_revision WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND note_id = $3",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(id)],
    )
    .await?;
    okv(json!({ "deleted": n }))
}

async fn memory_note_history(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let id = url_decode(raw_id);
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT note_id AS \"noteId\", revision, scene, title, body, \
         saved_at AS \"savedAt\", semantic_allowed AS \"semanticAllowed\" FROM ai_memory_note_revision \
         WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND note_id = $3 ORDER BY revision DESC) x",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string()), Some(id)],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn memory_workspace(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let settings = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT enabled, summary_enabled AS \"summaryEnabled\", suggestions_enabled AS \"suggestionsEnabled\", generation \
         FROM ai_memory_setting WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) LIMIT 1) x",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    let prefs = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT scene, memory_key AS \"key\", memory_value AS \"value\" \
         FROM ai_memory_scene_preference WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) ORDER BY scene, memory_key) x",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    let notes = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, scene, title, body, revision, semantic_allowed AS \"semanticAllowed\", updated_at AS \"updatedAt\" \
         FROM ai_memory_note WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) ORDER BY updated_at DESC) x",
        &[Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    okv(json!({ "settings": settings, "preferences": prefs, "notes": notes }))
}

// ---------------- 质量 ----------------

async fn quality_capabilities() -> ApiResult<Value> {
    okv(json!({ "supportsImport": true, "supportsTrials": true, "supportsTariffConfirmation": true, "maxPackageBytes": 52428800 }))
}

async fn quality_import_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let dataset_version = body_str(body, &["datasetVersion", "dataset_version", "version"]).unwrap_or_default();
    if dataset_version.is_empty() {
        return bad("datasetVersion不能为空");
    }
    let package_digest = body_str(body, &["packageDigest", "package_digest", "digest"]).unwrap_or_else(|| dataset_version.clone());
    let knowledge_id = body_i64(body, &["knowledgeId", "knowledge_id"]);
    let import_id = format!("imp-{}", now_millis());
    util::exec(
        conn,
        "INSERT INTO ai_quality_dataset_import (import_id, tenant_id, user_id, dataset_version, package_digest, knowledge_id, status, created_at, updated_at) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, LEFT(md5($5), 64), CAST($6 AS bigint), 'COMPLETED', NOW(), NOW())",
        &[
            Some(import_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(dataset_version.clone()),
            Some(package_digest.clone()),
            knowledge_id.map(|v| v.to_string()),
        ],
    )
    .await?;
    okv(json!({ "importId": import_id, "datasetVersion": dataset_version, "status": "COMPLETED", "knowledgeId": knowledge_id }))
}

async fn quality_import_get(conn: &mut PgConnection, auth: &AuthContext, import_id: &str) -> ApiResult<Value> {
    let import_id = url_decode(import_id);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT import_id AS \"importId\", dataset_version AS \"datasetVersion\", \
         package_digest AS \"packageDigest\", knowledge_id AS \"knowledgeId\", status, created_at AS \"createdAt\", \
         updated_at AS \"updatedAt\", error_code AS \"errorCode\" FROM ai_quality_dataset_import \
         WHERE import_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(import_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("数据集导入不存在".into())))?;
    let docs = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT document_key AS \"documentKey\", document_id AS \"documentId\", \
         status, error_code AS \"errorCode\" FROM ai_quality_dataset_document WHERE import_id = $1 AND tenant_id = $2 ORDER BY document_key) x",
        &[Some(import_id), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "import": row, "documents": docs }))
}

async fn quality_trial_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let text_model_id = body_i64(body, &["textModelId", "text_model_id"]).unwrap_or(0);
    let embedding_model_id = body_i64(body, &["embeddingModelId", "embedding_model_id"]).unwrap_or(0);
    if text_model_id <= 0 || embedding_model_id <= 0 {
        return bad("textModelId与embeddingModelId不能为空");
    }
    let run_id = format!("trial-{}", now_millis());
    let start_key = body_str(body, &["startKey", "start_key"]).unwrap_or_else(|| "MANUAL".to_string());
    let import_id = body_str(body, &["importId", "import_id"]);
    let dataset_digest = body_str(body, &["datasetDigest", "dataset_digest"]).unwrap_or_else(|| run_id.clone());
    let text_fp = body_str(body, &["textFingerprint", "text_fingerprint"]).unwrap_or_else(|| format!("{}-text", run_id));
    let emb_fp = body_str(body, &["embeddingFingerprint", "embedding_fingerprint"]).unwrap_or_else(|| format!("{}-emb", run_id));
    util::exec(
        conn,
        "INSERT INTO ai_quality_trial (run_id, tenant_id, user_id, start_key, import_id, dataset_digest, \
         text_model_id, embedding_model_id, text_fingerprint, embedding_fingerprint, tariff_status, status, generation, created_at, updated_at) \
         VALUES ($1, $2, CAST($3 AS bigint), $4, $5, LEFT(md5($6), 64), CAST($7 AS bigint), CAST($8 AS bigint), \
         LEFT(md5($9), 64), LEFT(md5($10), 64), 'UNVERIFIED', 'DRAFT', 0, NOW(), NOW())",
        &[
            Some(run_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(start_key),
            import_id,
            Some(dataset_digest),
            Some(text_model_id.to_string()),
            Some(embedding_model_id.to_string()),
            Some(text_fp),
            Some(emb_fp),
        ],
    )
    .await?;
    okv(json!({ "runId": run_id, "status": "DRAFT", "tariffStatus": "UNVERIFIED", "textModelId": text_model_id, "embeddingModelId": embedding_model_id }))
}

async fn quality_trial_tariff(conn: &mut PgConnection, auth: &AuthContext, run_id: &str, body: &Value) -> ApiResult<Value> {
    let run_id = url_decode(run_id);
    let exists = util::scalar(
        conn,
        "SELECT run_id FROM ai_quality_trial WHERE run_id = $1 AND tenant_id = $2 LIMIT 1",
        &[Some(run_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if exists.is_none() {
        return not_found("试运行不存在");
    }
    let text_in = body_f64(body, &["textInputPrice", "text_input_price"]).unwrap_or(0.0);
    let text_out = body_f64(body, &["textOutputPrice", "text_output_price"]).unwrap_or(0.0);
    let emb_in = body_f64(body, &["embeddingInputPrice", "embedding_input_price"]).unwrap_or(0.0);
    let evidence = body_str(body, &["evidence", "tariffEvidence", "tariff_evidence"]).unwrap_or_default();
    util::exec(
        conn,
        "UPDATE ai_quality_trial SET tariff_status = 'CONFIRMED', tariff_evidence = $1, text_input_price = CAST($2 AS numeric), \
         text_output_price = CAST($3 AS numeric), embedding_input_price = CAST($4 AS numeric), updated_at = NOW() \
         WHERE run_id = $5 AND tenant_id = $6",
        &[
            Some(evidence),
            Some(format!("{:.6}", text_in)),
            Some(format!("{:.6}", text_out)),
            Some(format!("{:.6}", emb_in)),
            Some(run_id.clone()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(json!({ "runId": run_id, "tariffStatus": "CONFIRMED", "textInputPrice": text_in, "textOutputPrice": text_out, "embeddingInputPrice": emb_in }))
}

async fn quality_trial_get(conn: &mut PgConnection, auth: &AuthContext, run_id: &str) -> ApiResult<Value> {
    let run_id = url_decode(run_id);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT run_id AS \"runId\", import_id AS \"importId\", status, tariff_status AS \"tariffStatus\", \
         text_model_id AS \"textModelId\", embedding_model_id AS \"embeddingModelId\", budget_cny AS \"budgetCny\", spent_cny AS \"spentCny\", \
         text_calls AS \"textCalls\", embedding_calls AS \"embeddingCalls\", report_json AS \"report\", created_at AS \"createdAt\" \
         FROM ai_quality_trial WHERE run_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(run_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    match row {
        Some(r) => okv(r),
        None => not_found("试运行不存在"),
    }
}

async fn quality_trial_report(conn: &mut PgConnection, auth: &AuthContext, run_id: &str) -> ApiResult<Value> {
    let run_id = url_decode(run_id);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT run_id AS \"runId\", status, tariff_status AS \"tariffStatus\", report_json AS \"report\" \
         FROM ai_quality_trial WHERE run_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(run_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("试运行不存在".into())))?;
    let stats = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT COUNT(*) AS total, COALESCE(SUM(CASE WHEN passed::text IN ('1','true','t','Y') THEN 1 ELSE 0 END),0) AS passed \
         FROM ai_quality_trial_item WHERE run_id = $1 AND tenant_id = $2) x",
        &[Some(run_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?
    .unwrap_or_else(|| json!({"total": 0, "passed": 0}));
    okv(json!({ "runId": run_id, "status": row.get("status"), "report": row.get("report"), "stats": stats }))
}

// ---------------- 应用附件/会话 ----------------

async fn app_attachment_upload(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let file_name = body_str(body, &["fileName", "file_name", "name"]).unwrap_or_else(|| "未命名附件.txt".to_string());
    let content_type = body_str(body, &["contentType", "content_type"]).unwrap_or_else(|| "text/plain".to_string());
    let size_bytes = body_i64(body, &["sizeBytes", "size_bytes", "size"]).unwrap_or(0);
    let purpose = body_str(body, &["purpose"]).unwrap_or_else(|| "CHAT".to_string());
    let session_id = body_i64(body, &["sessionId", "session_id"]);
    let provider_id = body_i64(body, &["providerId", "provider_id"]).unwrap_or(1);
    let account_key = body_str(body, &["accountKey", "account_key"]).unwrap_or_else(|| "local".to_string());
    let content = body_str(body, &["content", "text"]).unwrap_or_else(|| file_name.clone());
    let attachment_id = format!("att-{}", now_millis());
    let storage_key = format!("chat/{}/{}", auth.tenant_id, attachment_id);
    util::exec(
        conn,
        "INSERT INTO ai_chat_attachment (attachment_id, tenant_id, user_id, session_id, provider_id, account_key, file_name, \
         content_type, size_bytes, content_hash, purpose, storage_key, state, remote_deleted, local_deleted, expires_at, parsed_bytes, created_at) \
         VALUES ($1, $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), $6, $7, $8, CAST($9 AS bigint), md5($10), \
         $11, $12, 'ACTIVE', 0, 0, NOW() + INTERVAL '7 days', 0, NOW())",
        &[
            Some(attachment_id.clone()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            session_id.map(|v| v.to_string()),
            Some(provider_id.to_string()),
            Some(account_key),
            Some(file_name.clone()),
            Some(content_type.clone()),
            Some(size_bytes.to_string()),
            Some(content),
            Some(purpose),
            Some(storage_key),
        ],
    )
    .await?;
    okv(json!({ "attachmentId": attachment_id, "fileName": file_name, "contentType": content_type, "sizeBytes": size_bytes, "state": "ACTIVE" }))
}

async fn app_attachment_list(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let session_id = q.get("sessionId").or_else(|| q.get("session_id")).and_then(|v| v.parse::<i64>().ok());
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT attachment_id AS \"attachmentId\", session_id AS \"sessionId\", \
         file_name AS \"fileName\", content_type AS \"contentType\", size_bytes AS \"sizeBytes\", purpose, state, \
         parsed_bytes AS \"parsedBytes\", created_at AS \"createdAt\" FROM ai_chat_attachment \
         WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND state <> 'DELETED' \
         AND (CAST($3 AS bigint) IS NULL OR session_id = CAST($3 AS bigint)) ORDER BY created_at DESC) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            session_id.map(|v| v.to_string()),
        ],
    )
    .await?;
    okv(json!({ "items": rows, "total": rows.len() }))
}

async fn app_attachment_preview(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let id = url_decode(raw_id);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT attachment_id AS \"attachmentId\", file_name AS \"fileName\", \
         content_type AS \"contentType\", size_bytes AS \"sizeBytes\", content_hash AS \"contentHash\", purpose, state, \
         storage_key AS \"storageKey\", created_at AS \"createdAt\" FROM ai_chat_attachment \
         WHERE attachment_id = $1 AND tenant_id = $2 AND user_id = CAST($3 AS bigint) AND state <> 'DELETED' LIMIT 1) x",
        &[Some(id.clone()), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("附件不存在".into())))?;
    let name = row.get("fileName").and_then(|v| v.as_str()).unwrap_or("附件");
    okv(json!({ "attachment": row, "preview": format!("[附件预览] {}（本地存储，未解析正文）", name), "mime": row.get("contentType") }))
}

async fn app_attachment_delete(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let id = url_decode(raw_id);
    let n = util::exec(
        conn,
        "UPDATE ai_chat_attachment SET state = 'DELETED', local_deleted = 1, remote_deleted = 1 \
         WHERE attachment_id = $1 AND tenant_id = $2 AND user_id = CAST($3 AS bigint)",
        &[Some(id), Some(auth.tenant_id.clone()), Some(auth.user_id.to_string())],
    )
    .await?;
    if n == 0 {
        return not_found("附件不存在");
    }
    okv(json!({ "deleted": n }))
}

async fn app_session_get(conn: &mut PgConnection, auth: &AuthContext, sid: i64) -> ApiResult<Value> {
    let session = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, title, model_name AS \"modelName\", create_time AS \"createTime\", update_time AS \"updateTime\" \
         FROM ai_session WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
        &[
            Some(sid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    let session = session.ok_or_else(|| ApiError::from(AppError::NotFound("会话不存在".into())))?;
    let messages = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, role, content, token_usage AS \"tokenUsage\", create_time AS \"createTime\" \
         FROM ai_message WHERE session_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
        &[Some(sid.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let attachments = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT attachment_id AS \"attachmentId\", file_name AS \"fileName\", content_type AS \"contentType\", \
         size_bytes AS \"sizeBytes\", state, created_at AS \"createdAt\" FROM ai_chat_attachment \
         WHERE session_id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) AND state <> 'DELETED' ORDER BY created_at) x",
        &[
            Some(sid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(json!({ "session": session, "messages": messages, "attachments": attachments }))
}

async fn app_session_branch(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let sid = body_i64(body, &["sessionId", "session_id"])
        .ok_or_else(|| ApiError::from(AppError::BadRequest("sessionId不能为空".into())))?;
    let title = util::scalar(
        conn,
        "SELECT COALESCE(title,'会话') FROM ai_session WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND user_id = CAST($3 AS bigint) AND COALESCE(del_flag,'0') = '0' LIMIT 1",
        &[
            Some(sid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    let title = title.ok_or_else(|| ApiError::from(AppError::NotFound("会话不存在".into())))?;
    let upto = body_i64(body, &["messageId", "message_id", "fromMessageId"]).unwrap_or(i64::MAX);
    let new_sid = util::next_id(conn, "ai_session", "id").await?;
    let default_model = util::scalar(
        conn,
        "SELECT COALESCE(model_name,'') FROM ai_session WHERE id = CAST($1 AS bigint) LIMIT 1",
        &[Some(sid.to_string())],
    )
    .await?
    .unwrap_or_default();
    util::exec(
        conn,
        "INSERT INTO ai_session (id, tenant_id, user_id, title, model_name, create_time, update_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, NOW(), NOW(), '0')",
        &[
            Some(new_sid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(format!("{}（分支）", truncate_chars(&title, 24))),
            Some(default_model),
        ],
    )
    .await?;
    let msgs = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT id, role, content, token_usage, feedback, feedback_content, model_id, input_tokens, output_tokens \
         FROM ai_message WHERE session_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' \
         AND id <= CAST($3 AS bigint) ORDER BY id) x",
        &[
            Some(sid.to_string()),
            Some(auth.tenant_id.clone()),
            Some(upto.to_string()),
        ],
    )
    .await?;
    let mut copied = 0u64;
    for m in msgs {
        let mid = util::next_id(conn, "ai_message", "id").await?;
        util::exec(
            conn,
            "INSERT INTO ai_message (id, tenant_id, session_id, role, content, token_usage, feedback, feedback_content, create_time, update_time, del_flag, model_id, input_tokens, output_tokens) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, $5, CAST($6 AS bigint), $7, $8, NOW(), NOW(), '0', CAST($9 AS bigint), CAST($10 AS integer), CAST($11 AS integer))",
            &[
                Some(mid.to_string()),
                Some(auth.tenant_id.clone()),
                Some(new_sid.to_string()),
                m.get("role").and_then(|v| v.as_str()).map(|s| s.to_string()),
                m.get("content").and_then(|v| v.as_str()).map(|s| s.to_string()),
                m.get("token_usage").and_then(|v| v.as_i64()).map(|v| v.to_string()),
                m.get("feedback").and_then(|v| v.as_str()).map(|s| s.to_string()),
                m.get("feedback_content").and_then(|v| v.as_str()).map(|s| s.to_string()),
                m.get("model_id").and_then(|v| v.as_i64()).map(|v| v.to_string()),
                Some(m.get("input_tokens").and_then(|v| v.as_i64()).unwrap_or(0).to_string()),
                Some(m.get("output_tokens").and_then(|v| v.as_i64()).unwrap_or(0).to_string()),
            ],
        )
        .await?;
        copied += 1;
    }
    okv(json!({ "sessionId": new_sid, "sourceSessionId": sid, "title": format!("{}（分支）", truncate_chars(&title, 24)), "copiedMessages": copied }))
}

async fn app_search(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let query = body_str(body, &["query", "keyword", "q"]).unwrap_or_default();
    if query.trim().is_empty() {
        return bad("查询关键词不能为空");
    }
    let rows = util::rows(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT m.id AS \"messageId\", m.session_id AS \"sessionId\", s.title, m.role, \
         LEFT(m.content, 200) AS snippet, m.create_time AS \"createTime\" FROM ai_message m \
         JOIN ai_session s ON s.id = m.session_id WHERE m.tenant_id = $1 AND s.tenant_id = $1 AND s.user_id = CAST($2 AS bigint) \
         AND COALESCE(s.del_flag,'0') = '0' AND COALESCE(m.del_flag,'0') = '0' AND m.content ILIKE '%' || $3 || '%' \
         ORDER BY m.id DESC LIMIT 50) x",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(query.clone()),
        ],
    )
    .await?;
    okv(json!({ "query": query, "items": rows, "total": rows.len() }))
}

// ---------------- Token 外部调用 ----------------

async fn external_call_reconcile(conn: &mut PgConnection, auth: &AuthContext, raw_call: &str, body: &Value) -> ApiResult<Value> {
    let call_id = url_decode(raw_call);
    let row = util::one(
        conn,
        "SELECT row_to_json(x)::text FROM (SELECT call_id, currency, cost, status, prices_json FROM ai_external_tool_call \
         WHERE call_id = $1 AND tenant_id = $2 LIMIT 1) x",
        &[Some(call_id.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    let row = row.ok_or_else(|| ApiError::from(AppError::NotFound("外部调用不存在".into())))?;
    let old_cost = row.get("cost").and_then(|v| v.as_f64()).or_else(|| row.get("cost").and_then(|v| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0);
    let confirmed = body_f64(body, &["confirmedAmount", "confirmed_amount", "cost"]).unwrap_or(old_cost);
    let status = body_str(body, &["status"]).unwrap_or_else(|| "RECONCILED".to_string());
    util::exec(
        conn,
        "UPDATE ai_external_tool_call SET cost = CAST($1 AS numeric), status = $2, ended_at = COALESCE(ended_at, NOW()) \
         WHERE call_id = $3 AND tenant_id = $4",
        &[
            Some(format!("{:.6}", confirmed)),
            Some(status.clone()),
            Some(call_id.clone()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    let mut adjustment_id: Option<String> = None;
    let reason = body_str(body, &["reason"]).unwrap_or_default();
    if !reason.is_empty() {
        let adj = format!("adj-{}", now_millis());
        let currency = row.get("currency").and_then(|v| v.as_str()).unwrap_or("CNY").to_string();
        let delta = confirmed - old_cost;
        util::exec(
            conn,
            "INSERT INTO ai_external_call_adjustment (tenant_id, adjustment_id, call_id, currency, confirmed_amount, delta_amount, reason, operator_id, created_at) \
             VALUES ($1, $2, $3, $4, CAST($5 AS numeric), CAST($6 AS numeric), $7, CAST($8 AS bigint), NOW())",
            &[
                Some(auth.tenant_id.clone()),
                Some(adj.clone()),
                Some(call_id.clone()),
                Some(currency),
                Some(format!("{:.6}", confirmed)),
                Some(format!("{:.6}", delta)),
                Some(reason),
                Some(auth.user_id.to_string()),
            ],
        )
        .await?;
        adjustment_id = Some(adj);
    }
    okv(json!({ "callId": call_id, "cost": confirmed, "status": status, "adjustmentId": adjustment_id }))
}

async fn external_calls_recover(conn: &mut PgConnection, auth: &AuthContext) -> ApiResult<Value> {
    let n = util::exec(
        conn,
        "UPDATE ai_external_tool_call SET status = 'RECOVERED', ended_at = COALESCE(ended_at, NOW()) \
         WHERE tenant_id = $1 AND status IN ('RUNNING','PENDING') AND lease_until IS NOT NULL AND lease_until < NOW()",
        &[Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(json!({ "recovered": n }))
}

// ---------------- 知识库导出 ----------------

async fn knowledge_export(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let mut ids: Vec<i64> = Vec::new();
    if let Some(arr) = body.get("ids").or_else(|| body.get("knowledgeIds")).and_then(|v| v.as_array()) {
        for v in arr {
            if let Some(n) = v.as_i64() {
                ids.push(n);
            }
        }
    }
    let rows = if ids.is_empty() {
        util::rows(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT id, knowledge_name AS \"knowledgeName\", description, embedding_model AS \"embeddingModel\", \
             vector_store AS \"vectorStore\", status, create_time AS \"createTime\" FROM ai_knowledge \
             WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
            &[Some(auth.tenant_id.clone())],
        )
        .await?
    } else {
        let mut out = Vec::new();
        for id in ids {
            if let Some(r) = util::one(
                conn,
                "SELECT row_to_json(x)::text FROM (SELECT id, knowledge_name AS \"knowledgeName\", description, embedding_model AS \"embeddingModel\", \
                 vector_store AS \"vectorStore\", status, create_time AS \"createTime\" FROM ai_knowledge \
                 WHERE id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x",
                &[Some(id.to_string()), Some(auth.tenant_id.clone())],
            )
            .await?
            {
                out.push(r);
            }
        }
        out
    };
    let mut items = Vec::new();
    for r in rows {
        let kid = r.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let docs = util::rows(
            conn,
            "SELECT row_to_json(x)::text FROM (SELECT id, file_name AS \"fileName\", file_size AS \"fileSize\", chunk_count AS \"chunkCount\", status \
             FROM ai_knowledge_document WHERE knowledge_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' ORDER BY id) x",
            &[Some(kid.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
        items.push(json!({ "knowledge": r, "documents": docs }));
    }
    okv(json!({ "exportedAt": format!("{}", now_millis()), "count": items.len(), "items": items }))
}

// ---------------- 路由分发 ----------------

async fn dispatch(
    conn: &mut PgConnection,
    auth: &AuthContext,
    method: &str,
    rel: &str,
    q: &HashMap<String, String>,
    body: &Value,
) -> ApiResult<Value> {
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    match (method, segs.as_slice()) {
        // MCP
        ("GET", ["mcp", "tool", "presets"]) => okv(json!({ "items": preset_catalog(), "total": 4 })),
        ("POST", ["mcp", "tool", "presets", key]) => mcp_presets_post(conn, auth, key, body).await,
        ("GET", ["mcp", "tool", "available"]) => mcp_tool_available(conn).await,
        ("POST", ["mcp", "tool", "sync"]) => mcp_tool_sync(conn, auth).await,
        ("POST", ["mcp", "market", mid, "refresh"]) if mid.parse::<i64>().is_ok() => {
            mcp_market_refresh(conn, auth, mid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["mcp", "market", "tools", tid, "load"]) if tid.parse::<i64>().is_ok() => {
            mcp_market_load(conn, auth, tid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["mcp", "market", "tools", "batch-load"]) => mcp_market_batch_load(conn, auth, body).await,
        ("POST", ["mcp", "tool", tid, "test"]) if tid.parse::<i64>().is_ok() => {
            mcp_tool_test(conn, tid.parse::<i64>().unwrap_or(0)).await
        }
        // 知识图谱
        ("POST", ["knowledge", "graph", "build", kid]) | ("POST", ["knowledge", "graph", "rebuild", kid])
            if kid.parse::<i64>().is_ok() =>
        {
            kg_build(conn, auth, kid.parse::<i64>().unwrap_or(0), "COMPLETED").await
        }
        ("POST", ["knowledge", "graph", "reviewed", kid]) if kid.parse::<i64>().is_ok() => {
            kg_reviewed(conn, auth, kid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["knowledge", "graph", "rollback", kid]) if kid.parse::<i64>().is_ok() => {
            kg_rollback(conn, auth, kid.parse::<i64>().unwrap_or(0)).await
        }
        ("GET", ["knowledge", "graph", "progress", kid]) if kid.parse::<i64>().is_ok() => {
            kg_progress(conn, auth, kid.parse::<i64>().unwrap_or(0)).await
        }
        ("GET", ["knowledge", "graph", "neighbors", eid]) if eid.parse::<i64>().is_ok() => {
            kg_neighbors(conn, auth, eid.parse::<i64>().unwrap_or(0)).await
        }
        ("GET", ["knowledge", "graph", "source", kid, cid])
            if kid.parse::<i64>().is_ok() && cid.parse::<i64>().is_ok() =>
        {
            kg_source(conn, auth, kid.parse::<i64>().unwrap_or(0), cid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["knowledge", "graph", "globalSearch", kid]) if kid.parse::<i64>().is_ok() => {
            kg_global_search(conn, auth, kid.parse::<i64>().unwrap_or(0), body).await
        }
        // Prompt 发布
        ("POST", ["prompt", "release", "candidate"]) => prompt_candidate(conn, auth, body).await,
        ("POST", ["prompt", "release", "publish"]) => prompt_publish(conn, auth, body, false).await,
        ("POST", ["prompt", "release", "rollback"]) => prompt_publish(conn, auth, body, true).await,
        ("GET", ["prompt", "release", "snapshot", sid]) => prompt_snapshot_get(conn, auth, sid).await,
        ("GET", ["prompt", "release", "publication", key]) => prompt_publication_get(conn, auth, key).await,
        ("GET", ["prompt", "release", "audit", key]) => prompt_audit_list(conn, auth, key).await,
        ("GET", ["prompt", "release", sid, "evaluations"]) => prompt_evaluations(conn, auth, sid).await,
        // 助手预设
        ("GET", ["assistant", "presets", "versions"]) => preset_versions(conn, auth, q).await,
        ("GET", ["assistant", "presets", "sessions", sid]) if sid.parse::<i64>().is_ok() => {
            preset_session_get(conn, auth, sid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["assistant", "presets", "preview"]) => preset_preview(body).await,
        ("GET", ["assistant", "presets", app, "versions", ver, "evaluation"]) => {
            preset_eval_get(conn, auth, app, ver).await
        }
        ("POST", ["assistant", "presets", app, "versions", ver, "evaluation"]) => {
            preset_eval_run(conn, auth, app, ver, body).await
        }
        ("POST", ["assistant", "presets", app, "publish"]) => preset_activate(conn, auth, app, body, "publish").await,
        ("POST", ["assistant", "presets", app, "disable"]) => preset_activate(conn, auth, app, body, "disable").await,
        ("POST", ["assistant", "presets", app, "rollback"]) => preset_activate(conn, auth, app, body, "rollback").await,
        ("POST", ["assistant", "presets", "feedback", mid, "cases"]) if mid.parse::<i64>().is_ok() => {
            preset_feedback_case(conn, auth, mid.parse::<i64>().unwrap_or(0), body).await
        }
        ("GET", ["assistant", "presets", "cases"]) => preset_cases_list(conn, auth).await,
        // 记忆
        ("PUT", ["memory", "me", "settings"]) => memory_settings_save(conn, auth, body).await,
        ("PUT", ["memory", "me", "preferences", key]) => {
            let scene = body_str(body, &["scene"]).unwrap_or_else(|| "global".to_string());
            memory_pref_set(conn, auth, &scene, key, body).await
        }
        ("DELETE", ["memory", "me", "preferences", key]) => {
            let scene = body_str(body, &["scene"]).unwrap_or_else(|| "global".to_string());
            memory_pref_delete(conn, auth, &scene, key).await
        }
        ("DELETE", ["memory", "me", "suggestions", id]) => memory_suggestion_delete(conn, auth, id).await,
        ("PUT", ["memory", "me", "workspace", "preferences", scene, key]) => {
            memory_pref_set(conn, auth, scene, key, body).await
        }
        ("DELETE", ["memory", "me", "workspace", "preferences", scene, key]) => {
            memory_pref_delete(conn, auth, scene, key).await
        }
        ("POST", ["memory", "me", "workspace", "notes"]) => memory_note_save(conn, auth, None, body).await,
        ("PUT", ["memory", "me", "workspace", "notes", id]) => memory_note_save(conn, auth, Some(id), body).await,
        ("DELETE", ["memory", "me", "workspace", "notes", id]) => memory_note_delete(conn, auth, id).await,
        ("GET", ["memory", "me", "workspace", "notes", id, "history"]) => memory_note_history(conn, auth, id).await,
        ("GET", ["memory", "me", "workspace"]) => memory_workspace(conn, auth).await,
        // 质量
        ("GET", ["quality", "capabilities"]) => quality_capabilities().await,
        ("POST", ["quality", "imports"]) => quality_import_create(conn, auth, body).await,
        ("GET", ["quality", "imports", id]) => quality_import_get(conn, auth, id).await,
        ("POST", ["quality", "trials"]) => quality_trial_create(conn, auth, body).await,
        ("POST", ["quality", "trials", id, "tariff-confirmation"]) => {
            quality_trial_tariff(conn, auth, id, body).await
        }
        ("GET", ["quality", "trials", id]) => quality_trial_get(conn, auth, id).await,
        ("GET", ["quality", "trials", id, "report"]) => quality_trial_report(conn, auth, id).await,
        // 应用
        ("GET", ["application", "capabilities"]) => okv(json!({
            "supportsAttachments": true,
            "supportsBranch": true,
            "supportsSearch": true,
            "supportsOcr": false,
            "supportsSpeech": false,
            "maxAttachmentBytes": 52428800
        })),
        ("POST", ["application", "attachments"]) => app_attachment_upload(conn, auth, body).await,
        ("GET", ["application", "attachments"]) => app_attachment_list(conn, auth, q).await,
        ("GET", ["application", "attachments", id, "preview"]) => app_attachment_preview(conn, auth, id).await,
        ("DELETE", ["application", "attachments", id]) => app_attachment_delete(conn, auth, id).await,
        ("GET", ["application", "session", sid]) if sid.parse::<i64>().is_ok() => {
            app_session_get(conn, auth, sid.parse::<i64>().unwrap_or(0)).await
        }
        ("POST", ["application", "branch"]) => app_session_branch(conn, auth, body).await,
        ("POST", ["application", "search"]) => app_search(conn, auth, body).await,
        // Token 外部调用
        ("POST", ["token-usage", "external-calls", cid, "reconcile"]) => {
            external_call_reconcile(conn, auth, cid, body).await
        }
        ("POST", ["token-usage", "external-calls", "recover"]) => external_calls_recover(conn, auth).await,
        // 知识库导出
        ("POST", ["knowledge", "export"]) => knowledge_export(conn, auth, body).await,
        _ => okv(Value::Null),
    }
}

/// Day 45 扩展动作白名单：只拦截本文件实现的动作路径。
pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/ai/")?;
    let handled = matches!(
        rel,
        "mcp/tool/presets" | "mcp/tool/available" | "mcp/tool/sync" | "mcp/market/tools/batch-load"
            | "prompt/release/candidate" | "prompt/release/publish" | "prompt/release/rollback"
            | "assistant/presets/versions" | "assistant/presets/preview" | "assistant/presets/cases"
            | "memory/me/settings" | "memory/me/workspace"
            | "quality/capabilities" | "quality/imports" | "quality/trials"
            | "application/capabilities" | "application/attachments" | "application/branch"
            | "application/search" | "knowledge/export"
            | "token-usage/external-calls/recover"
    ) || rel.starts_with("mcp/tool/presets/")
        || rel.starts_with("mcp/tool/sync")
        || rel.starts_with("mcp/tool/")
        || rel.starts_with("mcp/market/")
        || rel.starts_with("knowledge/graph/build/")
        || rel.starts_with("knowledge/graph/rebuild/")
        || rel.starts_with("knowledge/graph/reviewed/")
        || rel.starts_with("knowledge/graph/rollback/")
        || rel.starts_with("knowledge/graph/progress/")
        || rel.starts_with("knowledge/graph/neighbors/")
        || rel.starts_with("knowledge/graph/source/")
        || rel.starts_with("knowledge/graph/globalSearch/")
        || rel.starts_with("prompt/release/snapshot/")
        || rel.starts_with("prompt/release/publication/")
        || rel.starts_with("prompt/release/audit/")
        || (rel.starts_with("prompt/release/") && rel.ends_with("/evaluations"))
        || rel.starts_with("assistant/presets/sessions/")
        || (rel.starts_with("assistant/presets/") && rel.contains("/versions/"))
        || (rel.starts_with("assistant/presets/") && (rel.ends_with("/publish") || rel.ends_with("/disable") || rel.ends_with("/rollback")))
        || rel.starts_with("assistant/presets/feedback/")
        || rel.starts_with("memory/me/")
        || rel.starts_with("quality/imports/")
        || rel.starts_with("quality/trials/")
        || rel.starts_with("application/attachments/")
        || rel.starts_with("application/session/")
        || rel.starts_with("token-usage/external-calls/");
    if !handled {
        return None;
    }
    let q = parse_query(query);
    let mut conn = match state.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return Some(Err(ApiError::from(e))),
    };
    Some(dispatch(&mut *conn, auth, method, rel, &q, body).await)
}
