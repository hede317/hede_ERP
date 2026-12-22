//! Day 19 / Batch B-4：erp/wm 第四批——批次管理（原版 `WmBatchController` 12 接口）：
//! list/export/get/add/edit/remove/code/{batchCode}/createBatch/updateQuantity/changeStatus/checkExpiry/{id}/label。
//! 关键语义对齐原版 `WmBatchServiceImpl` + `WmBatchWriteGuard` + `TraceBatchNumbering`：
//! 批次号由 ERP 规则生成（`BATCH_NO`，支持工单冻结快照 / 物料绑定规则 / 默认规则），
//! `received_qty`/`issued_qty`/身份字段不可直接编辑，登记命令 `command_id` 幂等回放，删除与累计数量修改一律拒绝。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::i18n::Locale;
use hede_ERP_common::ApiEnvelope;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;
use super::wm_master::{int_of, page_json, parse_ids, raw_value, txt, xlsx_response};
use super::wm_ops::label_payload;

const BATCH_COLS: &str = "b.batch_id, b.batch_code, b.material_id, b.material_code, b.material_name, b.material_spec, \
    b.vendor_batch_code, b.vendor_id, b.vendor_code, b.vendor_name, b.warehouse_id, b.warehouse_code, b.warehouse_name, \
    b.production_date, b.expiry_date, b.quantity, b.received_qty, b.issued_qty, b.status, b.source_doc_type, b.source_doc_id, \
    b.source_doc_no, b.rule_id, b.rule_version, b.attr1, b.attr2, b.attr3, b.attr4, b.remark, b.create_time, b.update_time";

const VALID_STATUSES: [&str; 5] = ["ACTIVE", "EXPIRED", "LOCKED", "INACTIVE", "CLOSED"];

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatchQuery {
    pub lang: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageNum")]
    pub page_num: Option<i64>,
    pub page_size: Option<i64>,
    pub keyword: Option<String>,
    pub status: Option<String>,
    #[serde(alias = "batch_code")]
    pub batch_code: Option<String>,
    #[serde(alias = "material_id")]
    pub material_id: Option<i64>,
    #[serde(alias = "material_code")]
    pub material_code: Option<String>,
    #[serde(alias = "material_name")]
    pub material_name: Option<String>,
    #[serde(alias = "vendor_id")]
    pub vendor_id: Option<i64>,
    #[serde(alias = "vendor_name")]
    pub vendor_name: Option<String>,
    #[serde(alias = "warehouse_id")]
    pub warehouse_id: Option<i64>,
    #[serde(alias = "warehouse_name")]
    pub warehouse_name: Option<String>,
    #[serde(alias = "source_doc_type")]
    pub source_doc_type: Option<String>,
    #[serde(alias = "batch_id")]
    pub batch_id: Option<i64>,
    #[serde(alias = "delta_qty")]
    pub delta_qty: Option<String>,
    #[serde(alias = "is_receive")]
    pub is_receive: Option<String>,
    pub layout: Option<String>,
}

impl BatchQuery {
    fn paging(&self) -> (i64, i64) {
        let page = self.page.or(self.page_num).unwrap_or(1).max(1);
        let size = self.page_size.unwrap_or(10).clamp(1, 200);
        (page, size)
    }
}

fn clean(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn val_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn dec_micro(value: Option<&Value>) -> Option<i128> {
    val_text(value).and_then(|t| util::parse_scaled(&t, 6))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha_hex(text: &str) -> String {
    hex(&crate::minio::sha256(text.as_bytes()))
}

fn batch_filter(q: &BatchQuery, tenant: &str) -> (String, Vec<Option<String>>) {
    let tenant_bind = util::opt(tenant);
    let keyword = q.keyword.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let batch_code = q.batch_code.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let material_code = q.material_code.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let material_name = q.material_name.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let vendor_name = q.vendor_name.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let warehouse_name = q.warehouse_name.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let status = q.status.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let source_doc_type = q.source_doc_type.as_ref().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let material_id = q.material_id.map(|v| v.to_string());
    let vendor_id = q.vendor_id.map(|v| v.to_string());
    let warehouse_id = q.warehouse_id.map(|v| v.to_string());
    let sql = "b.del_flag = '0' AND b.tenant_id = $1 \
        AND (CAST($2 AS text) IS NULL OR b.batch_code ILIKE '%' || $2 || '%' OR b.material_code ILIKE '%' || $2 || '%' OR b.material_name ILIKE '%' || $2 || '%' OR COALESCE(b.vendor_name, '') ILIKE '%' || $2 || '%' OR COALESCE(b.vendor_batch_code, '') ILIKE '%' || $2 || '%' OR COALESCE(b.warehouse_name, '') ILIKE '%' || $2 || '%') \
        AND (CAST($3 AS text) IS NULL OR b.batch_code = $3) \
        AND (CAST($4 AS text) IS NULL OR b.material_code ILIKE '%' || $4 || '%') \
        AND (CAST($5 AS text) IS NULL OR b.material_name ILIKE '%' || $5 || '%') \
        AND (CAST($6 AS text) IS NULL OR COALESCE(b.vendor_name, '') ILIKE '%' || $6 || '%') \
        AND (CAST($7 AS text) IS NULL OR COALESCE(b.warehouse_name, '') ILIKE '%' || $7 || '%') \
        AND (CAST($8 AS text) IS NULL OR b.status = $8) \
        AND (CAST($9 AS text) IS NULL OR b.source_doc_type = $9) \
        AND (CAST($10 AS bigint) IS NULL OR b.material_id = CAST($10 AS bigint)) \
        AND (CAST($11 AS bigint) IS NULL OR b.vendor_id = CAST($11 AS bigint)) \
        AND (CAST($12 AS bigint) IS NULL OR b.warehouse_id = CAST($12 AS bigint))"
        .to_string();
    let binds = vec![
        tenant_bind,
        keyword,
        batch_code,
        material_code,
        material_name,
        vendor_name,
        warehouse_name,
        status,
        source_doc_type,
        material_id,
        vendor_id,
        warehouse_id,
    ];
    (sql, binds)
}

async fn batch_row(conn: &mut PgConnection, tenant: &str, batch_id: i64, locale: Locale) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {BATCH_COLS} FROM wm_batch b WHERE b.batch_id = CAST($1 AS bigint) AND b.tenant_id = $2 AND b.del_flag = '0') t"),
        &[util::opt(batch_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::not_found(locale, "bill.not_found"))
}

#[derive(Debug, Clone)]
pub(crate) struct Rule {
    id: Option<i64>,
    prefix: String,
    date_format: String,
    length: i64,
    reset: String,
    check: String,
    version: i64,
}

impl Rule {
    pub(crate) fn id(&self) -> Option<i64> {
        self.id
    }

    pub(crate) fn version(&self) -> i64 {
        self.version
    }

    fn validate(&self, locale: Locale) -> Result<(), ApiError> {
        let prefix_ok = self.prefix.len() <= 32
            && self.prefix.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '-');
        let check_ok = matches!(self.check.as_str(), "NONE" | "MOD10" | "MOD11");
        let reset_ok = matches!(self.reset.as_str(), "DAY" | "MONTH" | "YEAR" | "NONE");
        let format_chars_ok = self.date_format.chars().all(|c| matches!(c, 'y' | 'M' | 'd' | '-' | '_' | '/'));
        let cycle_ok = match self.reset.as_str() {
            "DAY" => self.date_format.contains('y') && self.date_format.contains('M') && self.date_format.contains('d'),
            "MONTH" => self.date_format.contains('y') && self.date_format.contains('M'),
            "YEAR" => self.date_format.contains('y'),
            "NONE" => true,
            _ => false,
        };
        if !prefix_ok || !check_ok || !reset_ok || !format_chars_ok || !cycle_ok || self.length < 1 || self.length > 18 {
            return Err(util::bad(locale, "wm.batch_rule_missing"));
        }
        Ok(())
    }

    fn date_part(&self, y: i64, m: i64, d: i64) -> String {
        let mut out = self.date_format.clone();
        out = out.replace("yyyy", &format!("{y:04}"));
        out = out.replace("MM", &format!("{m:02}"));
        out = out.replace("dd", &format!("{d:02}"));
        out
    }

    fn cycle_key(&self, y: i64, m: i64, d: i64) -> String {
        match self.reset.as_str() {
            "DAY" => format!("{y:04}-{m:02}-{d:02}"),
            "MONTH" => format!("{y:04}{m:02}"),
            "YEAR" => format!("{y:04}"),
            _ => "NONE".to_string(),
        }
    }

    fn stem(&self, y: i64, m: i64, d: i64) -> String {
        let seg = self.date_part(y, m, d);
        let extra = if self.prefix.ends_with('-') && !seg.is_empty() { "-" } else { "" };
        format!("{}{}{}", self.prefix, seg, extra)
    }

    fn code(&self, y: i64, m: i64, d: i64, sequence: i64) -> Option<String> {
        let digits = format!("{sequence:0width$}", width = self.length as usize);
        if sequence <= 0 || digits.len() > self.length as usize {
            return None;
        }
        let base = format!("{}{}", self.stem(y, m, d), digits);
        if self.check == "NONE" {
            return if base.len() <= 64 { Some(base) } else { None };
        }
        let mut sum = 0i64;
        for (i, ch) in base.chars().enumerate() {
            if let Some(digit) = ch.to_digit(10) {
                sum += digit as i64 * if i % 2 == 0 { 3 } else { 1 };
            }
        }
        let digit = if self.check == "MOD10" { (10 - sum % 10) % 10 } else { (11 - sum % 11) % 11 };
        let suffix = if digit == 10 { "X".to_string() } else { digit.to_string() };
        let full = format!("{base}{suffix}");
        if full.len() <= 64 { Some(full) } else { None }
    }

    fn sequence_in(&self, value: &str, y: i64, m: i64, d: i64) -> i64 {
        let start = self.stem(y, m, d);
        let digits_end = start.len() + self.length as usize;
        let expected_len = digits_end + if self.check == "NONE" { 0 } else { 1 };
        if value.len() != expected_len || !value.starts_with(&start) {
            return 0;
        }
        let digits = &value[start.len()..digits_end];
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return 0;
        }
        let seq = digits.parse::<i64>().unwrap_or(0);
        if seq > 0 && self.code(y, m, d, seq).as_deref() == Some(value) { seq } else { 0 }
    }
}

pub(crate) async fn today_parts(conn: &mut PgConnection, locale: Locale) -> Result<(String, i64, i64, i64), ApiError> {
    let text = util::scalar(conn, "SELECT CURRENT_DATE::text", &[])
        .await?
        .ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
    let mut parts = text.split('-');
    let y = parts.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let m = parts.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let d = parts.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    Ok((text, y, m, d))
}

pub(crate) async fn resolve_rule(
    conn: &mut PgConnection,
    tenant: &str,
    material: &Value,
    source_doc_type: Option<&str>,
    source_doc_id: Option<i64>,
    explicit_rule_id: Option<i64>,
    locale: Locale,
) -> Result<Rule, ApiError> {
    if source_doc_type == Some("PRD_WORK_ORDER") {
        if let Some(wo_id) = source_doc_id {
            let material_id = material.get("material_id").and_then(Value::as_i64).unwrap_or(0);
            let snap = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_version, prefix, date_format, seq_length, seq_cycle, check_digit_rule FROM prd_trace_number_snapshot WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND material_id = CAST($3 AS bigint) AND rule_type = 'BATCH_NO' LIMIT 1) t",
                &[util::opt(tenant), util::opt(wo_id), util::opt(material_id)],
            )
            .await?;
            if let Some(row) = snap {
                let rule = Rule {
                    id: row.get("rule_id").and_then(Value::as_i64),
                    prefix: row.get("prefix").and_then(Value::as_str).unwrap_or("").to_string(),
                    date_format: row.get("date_format").and_then(Value::as_str).unwrap_or("").to_string(),
                    length: row.get("seq_length").and_then(Value::as_i64).unwrap_or(0),
                    reset: row.get("seq_cycle").and_then(Value::as_str).unwrap_or("NONE").to_string(),
                    check: row.get("check_digit_rule").and_then(Value::as_str).unwrap_or("NONE").to_string(),
                    version: row.get("rule_version").and_then(Value::as_i64).unwrap_or(1),
                };
                rule.validate(locale)?;
                return Ok(rule);
            }
        }
    }
    let mut rule_id = explicit_rule_id.or_else(|| material.get("batch_rule_id").and_then(Value::as_i64));
    if rule_id.is_none() {
        let default_row = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT rule_id FROM bd_trace_number_default WHERE tenant_id = $1 AND rule_type = 'BATCH_NO' LIMIT 1) t",
            &[util::opt(tenant)],
        )
        .await?;
        rule_id = default_row.and_then(|r| r.get("rule_id").and_then(Value::as_i64));
    }
    let Some(rule_id) = rule_id else {
        return Err(util::bad(locale, "wm.batch_rule_missing"));
    };
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_version, prefix, date_format, seq_length, seq_cycle, check_digit_rule FROM bd_serial_number_rule WHERE rule_id = CAST($1 AS bigint) AND tenant_id = $2 AND rule_type = 'BATCH_NO' AND status = 'ACTIVE' AND del_flag = '0' LIMIT 1) t",
        &[util::opt(rule_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.batch_rule_missing"))?;
    let rule = Rule {
        id: row.get("rule_id").and_then(Value::as_i64),
        prefix: row.get("prefix").and_then(Value::as_str).unwrap_or("").to_string(),
        date_format: row.get("date_format").and_then(Value::as_str).unwrap_or("").to_string(),
        length: row.get("seq_length").and_then(Value::as_i64).unwrap_or(0),
        reset: row.get("seq_cycle").and_then(Value::as_str).unwrap_or("NONE").to_string(),
        check: row.get("check_digit_rule").and_then(Value::as_str).unwrap_or("NONE").to_string(),
        version: row.get("rule_version").and_then(Value::as_i64).unwrap_or(1),
    };
    rule.validate(locale)?;
    Ok(rule)
}

pub(crate) async fn allocate_code(
    conn: &mut PgConnection,
    tenant: &str,
    rule: &Rule,
    y: i64,
    m: i64,
    d: i64,
    locale: Locale,
) -> Result<String, ApiError> {
    rule.validate(locale)?;
    let rule_key = sha_hex(&format!(
        "BATCH_OUTPUT_V1|{}|{}|{}|{}|{}",
        rule.prefix, rule.date_format, rule.length, rule.reset, rule.check
    ));
    let cycle = rule.cycle_key(y, m, d);
    let seq_row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sequence_id, current_value FROM wm_serial_sequence WHERE tenant_id = $1 AND namespace = 'BATCH' AND rule_key = $2 AND cycle_key = $3 LIMIT 1 FOR UPDATE) t",
        &[util::opt(tenant), Some(rule_key.clone()), Some(cycle.clone())],
    )
    .await?;
    let mut current = if let Some(row) = seq_row {
        row.get("current_value").and_then(Value::as_i64).unwrap_or(0)
    } else {
        let seq_id = util::next_id(conn, "wm_serial_sequence", "sequence_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_serial_sequence (sequence_id, tenant_id, namespace, rule_key, cycle_key, current_value, version, created_at, updated_at) VALUES (CAST($1 AS bigint), $2, 'BATCH', $3, $4, 0, 0, now(), now())",
            &[util::opt(seq_id), util::opt(tenant), Some(rule_key.clone()), Some(cycle.clone())],
        )
        .await?;
        0
    };
    if current == 0 {
        let stem = rule.stem(y, m, d);
        let escaped = stem.replace('!', "!!").replace('%', "!%").replace('_', "!_");
        let like = format!("{escaped}%");
        let existing = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT batch_code FROM wm_batch WHERE tenant_id = $1 AND batch_code LIKE $2 ESCAPE '!' LIMIT 5000) t",
            &[util::opt(tenant), Some(like)],
        )
        .await?;
        for row in existing {
            let code = row.get("batch_code").and_then(Value::as_str).unwrap_or("");
            current = current.max(rule.sequence_in(code, y, m, d));
        }
    }
    for _ in 0..32 {
        current += 1;
        let Some(candidate) = rule.code(y, m, d, current) else {
            return Err(util::bad(locale, "wm.batch_rule_missing"));
        };
        let exists = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_batch WHERE tenant_id = $1 AND batch_code = $2",
            &[util::opt(tenant), Some(candidate.clone())],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        if exists != "0" {
            continue;
        }
        let updated = util::exec(
            conn,
            "UPDATE wm_serial_sequence SET current_value = CAST($1 AS bigint), version = COALESCE(version, 0) + 1, updated_at = now() WHERE tenant_id = $2 AND namespace = 'BATCH' AND rule_key = $3 AND cycle_key = $4",
            &[util::opt(current), util::opt(tenant), Some(rule_key.clone()), Some(cycle.clone())],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(locale, "wm.batch_number_conflict"));
        }
        return Ok(candidate);
    }
    Err(util::bad(locale, "wm.batch_number_conflict"))
}

/// 批次登记（`POST /batch` 与 `POST /batch/createBatch` 共用）。返回 (批次行, 是否命令回放)。
pub(crate) async fn register_batch(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    body: &Value,
    locale: Locale,
) -> Result<(Value, bool), ApiError> {
    if int_of(body, "batch_id").is_some() {
        return Err(util::bad(locale, "wm.batch_invalid"));
    }
    if txt(body, "batch_code").is_some() {
        return Err(util::bad(locale, "wm.batch_invalid"));
    }
    if int_of(body, "rule_version").is_some() {
        return Err(util::bad(locale, "wm.batch_invalid"));
    }
    if let Some(del_flag) = txt(body, "del_flag") {
        if del_flag != "0" {
            return Err(util::bad(locale, "wm.batch_invalid"));
        }
    }
    let command_id = txt(body, "command_id").ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
    if command_id.len() > 128 {
        return Err(util::bad(locale, "wm.batch_invalid"));
    }
    let material_id = int_of(body, "material_id").ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
    let material = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, is_batch_manage, batch_rule_id FROM bd_material WHERE material_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' AND status = 1 LIMIT 1) t",
        &[util::opt(material_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
    for (key, label) in [("received_qty", "received"), ("issued_qty", "issued")] {
        if let Some(v) = dec_micro(raw_value(body, key)) {
            if v != 0 {
                return Err(util::bad(locale, "wm.batch_invalid"));
            }
        } else if val_text(raw_value(body, key)).is_some() {
            return Err(util::bad_msg(locale, "wm.batch_invalid", label));
        }
    }
    let quantity = match dec_micro(raw_value(body, "quantity")) {
        Some(v) if v >= 0 => util::format_scaled(v, 6),
        Some(_) => return Err(util::bad(locale, "wm.batch_invalid")),
        None => "0".to_string(),
    };
    let status = txt(body, "status").unwrap_or_else(|| "ACTIVE".to_string());
    if !VALID_STATUSES.contains(&status.as_str()) {
        return Err(util::bad(locale, "wm.batch_status_invalid"));
    }

    // 供应商主档绑定（原版 bindRegistrationVendor）
    let vendor_id_in = int_of(body, "vendor_id");
    let vendor_code_in = txt(body, "vendor_code");
    let vendor_name_in = txt(body, "vendor_name");
    let mut vendor_id: Option<i64> = None;
    let mut vendor_code: Option<String> = None;
    let mut vendor_name: Option<String> = None;
    if vendor_id_in.is_some() || vendor_code_in.is_some() {
        let rows = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name FROM bd_vendor WHERE tenant_id = $1 AND del_flag = '0' AND ((CAST($2 AS bigint) IS NOT NULL AND vendor_id = CAST($2 AS bigint)) OR (CAST($3 AS text) IS NOT NULL AND vendor_code = $3))) t",
            &[util::opt(tenant), vendor_id_in.map(|v| v.to_string()), vendor_code_in.clone()],
        )
        .await?;
        if rows.len() != 1 {
            return Err(util::bad(locale, "wm.batch_invalid"));
        }
        let v = &rows[0];
        let vid = v.get("vendor_id").and_then(Value::as_i64);
        let vcode = v.get("vendor_code").and_then(Value::as_str).map(str::to_string);
        if let (Some(want_id), Some(found_id)) = (vendor_id_in, vid) {
            if want_id != found_id {
                return Err(util::bad(locale, "wm.batch_invalid"));
            }
        }
        if let (Some(want_code), Some(found_code)) = (vendor_code_in.as_deref(), vcode.as_deref()) {
            if !want_code.eq_ignore_ascii_case(found_code) {
                return Err(util::bad(locale, "wm.batch_invalid"));
            }
        }
        vendor_id = vid;
        vendor_code = vcode;
        vendor_name = v.get("vendor_name").and_then(Value::as_str).map(str::to_string);
    } else if vendor_name_in.is_some() {
        return Err(util::bad(locale, "wm.batch_invalid"));
    }

    let warehouse_id = int_of(body, "warehouse_id");
    let mut warehouse_code = txt(body, "warehouse_code");
    let mut warehouse_name = txt(body, "warehouse_name");
    if let Some(wid) = warehouse_id {
        let w = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT warehouse_code, warehouse_name FROM wm_warehouse WHERE warehouse_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0' LIMIT 1) t",
            &[util::opt(wid), util::opt(tenant)],
        )
        .await?
        .ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
        warehouse_code = w.get("warehouse_code").and_then(Value::as_str).map(str::to_string);
        warehouse_name = w.get("warehouse_name").and_then(Value::as_str).map(str::to_string);
    }
    let production_date = util::optional_date(locale, txt(body, "production_date").as_deref())?;
    let expiry_date = util::optional_date(locale, txt(body, "expiry_date").as_deref())?;
    let source_doc_type = txt(body, "source_doc_type");
    let source_doc_id = int_of(body, "source_doc_id");
    let source_doc_no = txt(body, "source_doc_no");
    let remark = txt(body, "remark");
    let attrs: Vec<Option<String>> = ["attr1", "attr2", "attr3", "attr4"].iter().map(|k| txt(body, k)).collect();
    let material_code = material.get("material_code").and_then(Value::as_str).map(str::to_string);
    let material_name = material.get("material_name").and_then(Value::as_str).map(str::to_string);
    let material_spec = material.get("material_spec").and_then(Value::as_str).map(str::to_string);
    let vendor_batch_code = txt(body, "vendor_batch_code");
    let rule_id_in = int_of(body, "rule_id");

    let fp_source = json!([
        "BATCH_REGISTRATION_V2",
        material_id.to_string(),
        vendor_id.map(|v| v.to_string()),
        vendor_batch_code.clone(),
        warehouse_id.map(|v| v.to_string()),
        source_doc_type.clone(),
        source_doc_id.map(|v| v.to_string()),
        source_doc_no.clone(),
        production_date.clone(),
        expiry_date.clone(),
        quantity.clone(),
        rule_id_in.map(|v| v.to_string()),
        material_code.clone(),
        material_name.clone(),
        material_spec.clone(),
        vendor_code.clone(),
        vendor_name.clone(),
        warehouse_code.clone(),
        warehouse_name.clone(),
        status.clone(),
        remark.clone(),
        attrs.clone(),
    ]);
    let fingerprint = sha_hex(&fp_source.to_string());

    // 幂等回执：先查后插（同租户 command_id 唯一）
    let mut receipt = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT fingerprint, batch_id FROM wm_batch_number_receipt WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(tenant), Some(command_id.clone())],
    )
    .await?;
    if receipt.is_none() {
        util::exec(
            conn,
            "INSERT INTO wm_batch_number_receipt (tenant_id, command_id, fingerprint) VALUES ($1, $2, $3)",
            &[util::opt(tenant), Some(command_id.clone()), Some(fingerprint.clone())],
        )
        .await?;
        receipt = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT fingerprint, batch_id FROM wm_batch_number_receipt WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
            &[util::opt(tenant), Some(command_id.clone())],
        )
        .await?;
    }
    let receipt = receipt.ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
    let stored_fp = receipt.get("fingerprint").and_then(Value::as_str).unwrap_or("").trim_end().to_string();
    if stored_fp != fingerprint {
        return Err(util::bad(locale, "wm.batch_command_conflict"));
    }
    if let Some(prev_id) = receipt.get("batch_id").and_then(Value::as_i64) {
        let row = batch_row(conn, tenant, prev_id, locale).await?;
        return Ok((row, true));
    }

    let (_today, y, m, d) = today_parts(conn, locale).await?;
    let rule = resolve_rule(conn, tenant, &material, source_doc_type.as_deref(), source_doc_id, rule_id_in, locale).await?;
    let batch_code = allocate_code(conn, tenant, &rule, y, m, d, locale).await?;
    let batch_id = util::next_id(conn, "wm_batch", "batch_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_batch (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, vendor_id, vendor_code, vendor_name, vendor_batch_code, warehouse_id, warehouse_code, warehouse_name, production_date, expiry_date, quantity, received_qty, issued_qty, status, source_doc_type, source_doc_id, source_doc_no, rule_id, rule_version, attr1, attr2, attr3, attr4, remark, del_flag, create_by, create_time) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS bigint), $9, $10, $11, CAST($12 AS bigint), $13, $14, CAST($15 AS date), CAST($16 AS date), CAST($17 AS numeric), 0, 0, $18, $19, CAST($20 AS bigint), $21, CAST($22 AS bigint), CAST($23 AS bigint), $24, $25, CAST($26 AS bigint), CAST($27 AS bigint), $28, '0', CAST($29 AS bigint), now())",
        &[
            util::opt(batch_id),
            util::opt(tenant),
            Some(batch_code),
            util::opt(material_id),
            material_code,
            material_name,
            material_spec,
            vendor_id.map(|v| v.to_string()),
            vendor_code,
            vendor_name,
            vendor_batch_code,
            warehouse_id.map(|v| v.to_string()),
            warehouse_code,
            warehouse_name,
            production_date,
            expiry_date,
            Some(quantity),
            Some(status),
            source_doc_type,
            source_doc_id.map(|v| v.to_string()),
            source_doc_no,
            rule.id.map(|v| v.to_string()),
            Some(rule.version.to_string()),
            attrs[0].clone(),
            attrs[1].clone(),
            attrs[2].clone(),
            attrs[3].clone(),
            remark,
            util::opt(user_id),
        ],
    )
    .await?;
    let completed = util::exec(
        conn,
        "UPDATE wm_batch_number_receipt SET batch_id = CAST($1 AS bigint) WHERE tenant_id = $2 AND command_id = $3 AND batch_id IS NULL",
        &[util::opt(batch_id), util::opt(tenant), Some(command_id)],
    )
    .await?;
    if completed != 1 {
        return Err(util::bad(locale, "wm.batch_invalid"));
    }
    let row = batch_row(conn, tenant, batch_id, locale).await?;
    Ok((row, false))
}

fn same_identity(body: &Value, key: &str, current: &Value) -> bool {
    let Some(provided) = raw_value(body, key) else { return true };
    if provided.is_null() {
        return true;
    }
    let db_val = current.get(key);
    let numeric_keys = ["material_id", "vendor_id", "warehouse_id", "source_doc_id", "rule_id", "rule_version", "quantity", "received_qty", "issued_qty", "attr3", "attr4"];
    if numeric_keys.contains(&key) {
        let a = dec_micro(Some(provided));
        let b = dec_micro(db_val);
        match (a, b) {
            (Some(x), Some(y)) => x == y,
            (None, None) => true,
            _ => false,
        }
    } else if key == "production_date" {
        let a = val_text(Some(provided)).map(|v| v.chars().take(10).collect::<String>());
        let b = val_text(db_val).map(|v| v.chars().take(10).collect::<String>());
        a == b
    } else if key == "del_flag" {
        txt(body, "del_flag").unwrap_or_else(|| "0".to_string()) == val_text(db_val).unwrap_or_else(|| "0".to_string())
    } else {
        let a = val_text(Some(provided));
        let b = val_text(db_val);
        match (a, b) {
            (None, None) => true,
            (Some(x), Some(y)) => x == y,
            (Some(x), None) => x.is_empty(),
            (None, Some(y)) => y.is_empty(),
        }
    }
}

async fn update_metadata(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    body: &Value,
    locale: Locale,
) -> Result<Value, ApiError> {
    let batch_id = int_of(body, "batch_id").ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
    let current = util::one(
        conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {BATCH_COLS} FROM wm_batch b WHERE b.batch_id = CAST($1 AS bigint) AND b.tenant_id = $2 AND b.del_flag = '0' FOR UPDATE) t"),
        &[util::opt(batch_id), util::opt(tenant)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.batch_invalid"))?;
    let identity_keys = [
        "batchCode", "materialId", "materialCode", "materialName", "materialSpec", "vendorBatchCode", "vendorId", "vendorCode",
        "vendorName", "warehouseId", "warehouseCode", "warehouseName", "productionDate", "sourceDocType", "sourceDocId",
        "sourceDocNo", "ruleId", "ruleVersion", "quantity", "receivedQty", "issuedQty", "attr1", "attr2", "attr3", "attr4", "delFlag",
    ];
    for key in identity_keys {
        let snake: String = key
            .chars()
            .map(|c| if c.is_ascii_uppercase() { format!("_{}", c.to_ascii_lowercase()) } else { c.to_string() })
            .collect();
        if !same_identity(body, &snake, &current) {
            return Err(util::bad(locale, "wm.batch_locked"));
        }
    }
    let status = match txt(body, "status") {
        Some(s) => {
            if !VALID_STATUSES.contains(&s.as_str()) {
                return Err(util::bad(locale, "wm.batch_status_invalid"));
            }
            Some(s)
        }
        None => None,
    };
    let expiry = match raw_value(body, "expiry_date") {
        Some(v) if !v.is_null() && val_text(Some(v)).is_some() => util::optional_date(locale, val_text(Some(v)).as_deref())?,
        _ => None,
    };
    let remark_provided = raw_value(body, "remark").map(|v| !v.is_null()).unwrap_or(false);
    let remark = txt(body, "remark");
    util::exec(
        conn,
        "UPDATE wm_batch SET expiry_date = COALESCE(CAST($3 AS date), expiry_date), status = COALESCE($4, status), remark = CASE WHEN CAST($5 AS boolean) THEN $6 ELSE remark END, update_time = now(), update_by = CAST($7 AS bigint) WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[
            util::opt(tenant),
            util::opt(batch_id),
            expiry,
            status,
            Some(if remark_provided { "true" } else { "false" }.to_string()),
            remark.or(Some(String::new())),
            util::opt(user_id),
        ],
    )
    .await?;
    batch_row(conn, tenant, batch_id, locale).await
}

// ==================== 接口实现 ====================

pub async fn batch_list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<BatchQuery>,
) -> ApiResult<Value> {
    let (page, size) = q.paging();
    let (filter, mut binds) = batch_filter(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let total = util::scalar(
        &mut conn,
        &format!("SELECT COUNT(*)::text FROM wm_batch b WHERE {filter}"),
        &binds,
    )
    .await?
    .unwrap_or_else(|| "0".to_string())
    .parse::<i64>()
    .unwrap_or(0);
    binds.push(util::opt(size));
    binds.push(util::opt((page - 1) * size));
    let items = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {BATCH_COLS} FROM wm_batch b WHERE {filter} ORDER BY b.create_time DESC, b.batch_id DESC LIMIT CAST($13 AS bigint) OFFSET CAST($14 AS bigint)) t"),
        &binds,
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(page_json(items, total, page, size))))
}

pub async fn batch_export(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(q): Query<BatchQuery>,
) -> Result<Response, ApiError> {
    let (filter, binds) = batch_filter(&q, &auth.tenant_id);
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {BATCH_COLS} FROM wm_batch b WHERE {filter} ORDER BY b.create_time DESC, b.batch_id DESC LIMIT 5000) t"),
        &binds,
    )
    .await?;
    let cols = [
        ("batch_code", "batch_code"),
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("vendor_batch_code", "vendor_batch_code"),
        ("vendor_name", "vendor_name"),
        ("warehouse_name", "warehouse_name"),
        ("production_date", "production_date"),
        ("expiry_date", "expiry_date"),
        ("quantity", "quantity"),
        ("received_qty", "received_qty"),
        ("issued_qty", "issued_qty"),
        ("status", "status"),
        ("source_doc_no", "source_doc_no"),
        ("remark", "remark"),
    ];
    xlsx_response(&rows, &cols, "batches", "batches.xlsx").await
}

pub async fn batch_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    Ok(Json(ApiEnvelope::ok(batch_row(&mut conn, &auth.tenant_id, id, loc).await?)))
}

pub async fn batch_by_code(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
    Path(batch_code): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        &format!("SELECT row_to_json(t)::text FROM (SELECT {BATCH_COLS} FROM wm_batch b WHERE b.batch_code = $1 AND b.tenant_id = $2 AND b.del_flag = '0' LIMIT 1) t"),
        &[Some(batch_code), util::opt(&auth.tenant_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "bill.not_found"))?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn batch_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let (mut row, replayed) = register_batch(&mut tx, &auth.tenant_id, auth.user_id, &body, loc).await?;
    if let Some(obj) = row.as_object_mut() {
        obj.insert("replayed".to_string(), json!(replayed));
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn batch_create_registered(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    batch_create(State(state), Extension(auth), headers, Query(q), Json(body)).await
}

pub async fn batch_update(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let row = update_metadata(&mut tx, &auth.tenant_id, auth.user_id, &body, loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn batch_remove(
    State(_state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
    Path(ids): Path<String>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let _ = parse_ids(&ids, loc)?;
    let _ = auth;
    Err(util::bad(loc, "wm.batch_locked"))
}

pub async fn batch_update_quantity(
    State(_state): State<AppState>,
    Extension(_auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let _ = (q.batch_id, q.delta_qty.clone(), q.is_receive.clone());
    Err(util::bad(loc, "wm.batch_locked"))
}

pub async fn batch_change_status(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let batch_id = q.batch_id.ok_or_else(|| util::bad(loc, "wm.batch_invalid"))?;
    let status = clean(q.status.as_deref()).ok_or_else(|| util::bad(loc, "wm.batch_status_invalid"))?;
    if !VALID_STATUSES.contains(&status.as_str()) {
        return Err(util::bad(loc, "wm.batch_status_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    let row = update_metadata(&mut tx, &auth.tenant_id, auth.user_id, &json!({"batchId": batch_id, "status": status}), loc).await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(row)))
}

pub async fn batch_check_expiry(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let updated = util::exec(
        &mut tx,
        "UPDATE wm_batch SET status = 'EXPIRED', update_time = now() WHERE tenant_id = $1 AND del_flag = '0' AND status = 'ACTIVE' AND expiry_date IS NOT NULL AND expiry_date < CURRENT_DATE",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    tx.commit().await?;
    if updated == 0 {
        let _ = loc;
    }
    Ok(Json(ApiEnvelope::ok(json!({"expired": updated}))))
}

pub async fn batch_label(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<BatchQuery>,
    Path(id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let mut conn = state.pool.acquire().await?;
    let row = batch_row(&mut conn, &auth.tenant_id, id, loc).await?;
    let code = row.get("batch_code").and_then(Value::as_str).unwrap_or("");
    let layout = q.layout.clone().unwrap_or_else(|| "QR".to_string());
    let payload = label_payload(
        code,
        row.get("material_code").and_then(Value::as_str),
        row.get("material_name").and_then(Value::as_str),
        &layout,
    );
    Ok(Json(ApiEnvelope::ok(payload)))
}
