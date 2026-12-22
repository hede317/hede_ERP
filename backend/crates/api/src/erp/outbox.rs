//! 业务发件箱（wm_trace_outbox）消费核心逻辑。
//! 目前消费 `ERP_SUBCONTRACT_SN_GENERATE`：为逐件管理的委外订单按物料 SN 规则正式发号，
//! 回写 `prd_subcontract.sn_generated_qty`，并将事件置为 `APPLIED`（带结果载荷）。
//! 其他授权证据类事件由追溯只读接口直接读取，不在此处改动。

use hede_ERP_common::i18n::Locale;
use serde_json::{json, Value};
use sqlx::PgPool;

use super::util;
use super::wm_trace::reserve_identities;

const OWNER: &str = "hede_ERP-outbox-worker";
const MAX_ATTEMPTS: i64 = 5;

pub async fn process_outbox_once(pool: &PgPool, limit: i64) -> Result<usize, String> {
    let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
    let candidates = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT event_id FROM wm_trace_outbox \
         WHERE status IN ('NEW','PENDING') AND event_type = 'ERP_SUBCONTRACT_SN_GENERATE' \
           AND (next_attempt_at IS NULL OR next_attempt_at <= now()) \
           AND (lease_until IS NULL OR lease_until < now()) \
         ORDER BY created_at NULLS FIRST, event_id LIMIT CAST($1 AS bigint)) t",
        &[Some(limit.to_string())],
    )
    .await
    .map_err(|e| e.to_string())?;
    let mut processed = 0usize;
    for candidate in candidates {
        let Some(event_id) = candidate.get("event_id").and_then(Value::as_str).map(str::to_string) else {
            continue;
        };
        let claimed = util::exec(
            &mut conn,
            "UPDATE wm_trace_outbox SET status = 'PROCESSING', lease_owner = $2, \
                lease_until = now() + interval '60 seconds', attempts = attempts + 1, updated_at = now() \
             WHERE event_id = $1 AND status IN ('NEW','PENDING') \
               AND (next_attempt_at IS NULL OR next_attempt_at <= now()) \
               AND (lease_until IS NULL OR lease_until < now())",
            &[Some(event_id.clone()), Some(OWNER.to_string())],
        )
        .await
        .map_err(|e| e.to_string())?;
        if claimed != 1 {
            continue;
        }
        processed += 1;
        let row = util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT event_id, tenant_id, aggregate_id, aggregate_version, \
                payload, content_hash, attempts FROM wm_trace_outbox WHERE event_id = $1) t",
            &[Some(event_id.clone())],
        )
        .await
        .map_err(|e| e.to_string())?;
        let Some(row) = row else { continue };
        match apply_event(pool, &row).await {
            Ok(result) => {
                let _ = util::exec(
                    &mut conn,
                    "UPDATE wm_trace_outbox SET status = 'APPLIED', applied_at = now(), result_payload = $2, \
                        lease_owner = NULL, lease_until = NULL, last_error = NULL, updated_at = now() \
                     WHERE event_id = $1 AND status = 'PROCESSING'",
                    &[Some(event_id.clone()), Some(result.to_string())],
                )
                .await;
                tracing::info!(event_id = %event_id, "outbox event applied");
            }
            Err(error) => {
                let attempts = row.get("attempts").and_then(Value::as_i64).unwrap_or(1);
                let status = if attempts >= MAX_ATTEMPTS { "DEAD" } else { "PENDING" };
                let _ = util::exec(
                    &mut conn,
                    "UPDATE wm_trace_outbox SET status = $3, last_error = $4, lease_owner = NULL, lease_until = NULL, \
                        next_attempt_at = CASE WHEN $3 = 'DEAD' THEN NULL ELSE now() + interval '15 seconds' END, \
                        updated_at = now() WHERE event_id = $1 AND status = 'PROCESSING'",
                    &[
                        Some(event_id.clone()),
                        Some(error.clone()),
                        Some(status.to_string()),
                        Some(error.chars().take(500).collect::<String>()),
                    ],
                )
                .await;
                tracing::warn!(event_id = %event_id, error = %error, "outbox event failed");
            }
        }
    }
    Ok(processed)
}

async fn apply_event(pool: &PgPool, row: &Value) -> Result<Value, String> {
    let tenant = row.get("tenant_id").and_then(Value::as_str).ok_or_else(|| "missing tenant_id".to_string())?;
    let event_id = row.get("event_id").and_then(Value::as_str).unwrap_or("");
    let payload: Value = row
        .get("payload")
        .and_then(Value::as_str)
        .and_then(|raw| serde_json::from_str(raw).ok())
        .ok_or_else(|| "invalid event payload".to_string())?;
    let subcontract_id = payload
        .get("subcontract_id")
        .and_then(Value::as_i64)
        .or_else(|| row.get("aggregate_id").and_then(Value::as_i64))
        .ok_or_else(|| "missing subcontract_id".to_string())?;
    let aggregate_version = row.get("aggregate_version").and_then(Value::as_i64).unwrap_or(1);

    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let order = util::one(
        &mut tx,
        "SELECT row_to_json(t)::text FROM (SELECT subcontract_id, subcontract_no, material_id, planned_qty::text AS planned_qty, \
            COALESCE(sn_generated_qty, 0) AS sn_generated_qty, status FROM prd_subcontract \
         WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(subcontract_id)],
    )
    .await
    .map_err(|e| e.to_string())?
    .ok_or_else(|| "subcontract order missing".to_string())?;
    let status = order.get("status").and_then(Value::as_str).unwrap_or("");
    if matches!(status, "CANCELLED" | "CANCELED" | "CLOSED") {
        tx.commit().await.map_err(|e| e.to_string())?;
        return Ok(json!({"skipped": true, "reason": format!("order status {status}")}));
    }
    let material_id = payload
        .get("material_id")
        .and_then(Value::as_i64)
        .or_else(|| order.get("material_id").and_then(Value::as_i64))
        .ok_or_else(|| "missing material_id".to_string())?;
    let planned = order
        .get("planned_qty")
        .and_then(Value::as_str)
        .and_then(|v| util::parse_scaled(v, 6))
        .unwrap_or(0);
    let already = order.get("sn_generated_qty").and_then(Value::as_i64).unwrap_or(0) as i128;
    let remaining = ((planned / 1_000_000) - already).max(0) as i64;
    let payload_qty = payload.get("quantity").and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    });
    let quantity = payload_qty.unwrap_or(remaining).min(remaining);
    if quantity <= 0 {
        tx.commit().await.map_err(|e| e.to_string())?;
        return Ok(json!({"skipped": true, "generated": 0, "reason": "no remaining quantity"}));
    }
    let user_id = payload.get("user_id").and_then(Value::as_i64).unwrap_or(0);
    let command_id = format!("SC-SN-GEN-{subcontract_id}-v{aggregate_version}");
    let fingerprint = crate::minio::hex(&crate::minio::sha256(
        format!("{tenant}|{subcontract_id}|{material_id}|{quantity}|{event_id}").as_bytes(),
    ));
    let result = reserve_identities(
        &mut tx,
        tenant,
        user_id,
        &command_id,
        material_id,
        quantity,
        None,
        "SUBCONTRACT",
        Some(subcontract_id),
        None,
        &fingerprint,
        Locale::Zh,
    )
    .await
    .map_err(|e| format!("reserve identities failed: {}", e.0))?;
    util::exec(
        &mut tx,
        "UPDATE prd_subcontract SET sn_generated_qty = LEAST(CAST(planned_qty AS bigint), COALESCE(sn_generated_qty, 0) + CAST($3 AS integer)), \
            update_time = now() WHERE tenant_id = $1 AND subcontract_id = CAST($2 AS bigint)",
        &[util::opt(tenant), util::opt(subcontract_id), Some(quantity.to_string())],
    )
    .await
    .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    let codes: Vec<String> = result
        .get("identities")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.get("sn_code").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "event_id": event_id,
        "subcontract_id": subcontract_id,
        "generated": quantity,
        "sn_codes": codes,
    }))
}
