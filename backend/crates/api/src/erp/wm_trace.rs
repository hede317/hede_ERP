//! Batch B-7：erp/wm 序列身份、序列选择冻结、追溯授权与收货金额更正（4 Controller / 10 接口）：
//! - SerialIdentityController 3：POST /sn/reserve（ERP_MANUAL 手工发号）、POST /sn/{id}/retire（未使用手工SN退休）、POST /sn/{id}/aliases（外部别名登记）
//! - WmSerialSelectionController 2：POST /serial-selections（STRICT 单件实际SN清单冻结到 wm_trace_posting_group + wm_document_sn）、
//!   GET /serial-selections/version（原单行内容摘要、追踪策略与可用修订）
//! - WmTraceAuthorizationController 3：POST/GET /trace-authorization/production-lot（工单成品批次授权，落 wm_batch + wm_trace_outbox）、
//!   POST /trace-authorization/backflush-reservation（倒冲工单 STRICT 物料实际库存预留，落 wm_trace_material_reservation[_line] + outbox）
//! - WmReceiptAmountCorrectionController 2：POST /receipt-amount-correction（原金额为零的 RECEIVE_IN 流水追加不可变纠正回执）、
//!   GET /receipt-amount-correction/{txId}（按原流水读取回执）
//! 哈希沿用原版长度前缀 SHA-256（TraceHashes.fingerprint 与服务 hash 帧），所有 SQL 参数绑定并按 AuthContext.tenant_id 隔离。

use std::collections::HashSet;

use axum::body::Bytes;
use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use chrono::{FixedOffset, NaiveDate, Utc};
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
use super::wm_master::{int_of, txt};
use super::wm_miscdocs::{micro_of, qty_text, warehouse_info};

// ---------------------------------------------------------------------------
// 查询参数与哈希/规则基础
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TraceQuery {
    pub lang: Option<String>,
    #[serde(alias = "source_doc_type")]
    pub source_doc_type: Option<String>,
    #[serde(alias = "source_doc_id")]
    pub source_doc_id: Option<i64>,
    #[serde(alias = "line_id")]
    pub line_id: Option<i64>,
    #[serde(alias = "erp_wo_id")]
    pub erp_wo_id: Option<i64>,
    #[serde(alias = "mes_wo_id")]
    pub mes_wo_id: Option<i64>,
    pub reason: Option<String>,
}

fn sha_hex(text: &str) -> String {
    crate::minio::sha256(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// TraceHashes.fingerprint：逐值 `length:value` 拼接（null 为 `-1:`）后 SHA-256。
fn fp(values: &[Option<String>]) -> String {
    let mut framed = String::new();
    for value in values {
        match value {
            None => framed.push_str("-1:"),
            Some(text) => framed.push_str(&format!("{}:{}", text.chars().count(), text)),
        }
    }
    sha_hex(&framed)
}

/// 服务 hash(prefix, values...)：`prefix\n` + 逐行 `length:value\n` 后 SHA-256。
fn hash_fields(prefix: &str, values: &[Option<String>]) -> String {
    let mut buffer = String::from(prefix);
    buffer.push('\n');
    for value in values {
        let text = match value {
            None => "<null>".to_string(),
            Some(text) => text.clone(),
        };
        buffer.push_str(&format!("{}:{}\n", text.chars().count(), text));
    }
    sha_hex(&buffer)
}

fn plain_decimal(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "0".to_string();
    }
    if trimmed.contains('.') {
        let mut s = trimmed.trim_end_matches('0').trim_end_matches('.').to_string();
        if s.is_empty() || s == "-" {
            s = "0".to_string();
        }
        s
    } else {
        trimmed.to_string()
    }
}

fn shanghai_date() -> NaiveDate {
    let tz = FixedOffset::east_opt(8 * 3600).unwrap();
    Utc::now().with_timezone(&tz).date_naive()
}

fn strip_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

fn outbox_payload(row: &Value) -> Option<(String, Value)> {
    let text = row.get("payload").and_then(Value::as_str)?.to_string();
    let value: Value = serde_json::from_str(&text).ok()?;
    Some((text, value))
}

fn payload_i64(value: &Value, key: &str) -> Option<i64> {
    match value.get(key) {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn payload_micro(value: &Value, key: &str) -> i128 {
    match value.get(key) {
        Some(Value::String(s)) => util::parse_scaled(s.trim(), 6).unwrap_or(0),
        Some(Value::Number(n)) => util::parse_scaled(&n.to_string(), 6).unwrap_or(0),
        _ => 0,
    }
}

#[derive(Clone)]
struct RuleDef {
    prefix: String,
    date_format: String,
    seq_length: i64,
    seq_cycle: String,
    check_digit: String,
    version: i64,
}

impl RuleDef {
    fn from_row(row: &Value, loc: Locale) -> Result<Self, ApiError> {
        let length = row.get("seq_length").and_then(Value::as_i64);
        let version = row.get("rule_version").and_then(Value::as_i64);
        let (Some(length), Some(version)) = (length, version) else {
            return Err(util::bad(loc, "wm.sn_rule_missing_size"));
        };
        Ok(Self {
            prefix: row.get("prefix").and_then(Value::as_str).unwrap_or("").to_string(),
            date_format: row.get("date_format").and_then(Value::as_str).unwrap_or("").to_string(),
            seq_length: length,
            seq_cycle: row.get("seq_cycle").and_then(Value::as_str).unwrap_or("NONE").to_string(),
            check_digit: row.get("check_digit_rule").and_then(Value::as_str).unwrap_or("NONE").to_string(),
            version,
        })
    }

    fn validate(&self, loc: Locale) -> Result<(), ApiError> {
        let prefix_ok = self.prefix.len() <= 32
            && self
                .prefix
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '-');
        if !prefix_ok || !(1..=18).contains(&self.seq_length) {
            return Err(util::bad(loc, "wm.sn_rule_prefix_invalid"));
        }
        if !matches!(self.seq_cycle.as_str(), "DAY" | "MONTH" | "YEAR" | "NONE")
            || !matches!(self.check_digit.as_str(), "NONE" | "MOD10" | "MOD11")
        {
            return Err(util::bad(loc, "wm.sn_rule_cycle_invalid"));
        }
        if self.seq_cycle != "NONE" {
            let ok = self.date_format.contains('y')
                && (self.seq_cycle == "YEAR" || self.date_format.contains('M'))
                && (self.seq_cycle != "DAY" || self.date_format.contains('d'));
            if !ok {
                return Err(util::bad(loc, "wm.sn_rule_cycle_date_required"));
            }
        }
        if !self.date_format.is_empty() {
            format_java_date(NaiveDate::from_ymd_opt(2026, 10, 18).unwrap(), &self.date_format)
                .map_err(|_| util::bad(loc, "wm.sn_rule_date_invalid"))?;
        }
        Ok(())
    }

    fn date_segment(&self, date: NaiveDate) -> String {
        if self.date_format.is_empty() {
            String::new()
        } else {
            format_java_date(date, &self.date_format).unwrap_or_default()
        }
    }

    fn stem(&self, date: NaiveDate) -> String {
        let segment = self.date_segment(date);
        if self.prefix.ends_with('-') && !segment.is_empty() {
            format!("{}{}-", self.prefix, segment)
        } else {
            format!("{}{segment}", self.prefix)
        }
    }

    fn cycle(&self, date: NaiveDate) -> String {
        match self.seq_cycle.as_str() {
            "DAY" => date.format("%Y-%m-%d").to_string(),
            "MONTH" => date.format("%Y%m").to_string(),
            "YEAR" => date.format("%Y").to_string(),
            _ => "NONE".to_string(),
        }
    }

    fn code(&self, date: NaiveDate, sequence: i64, loc: Locale) -> Result<String, ApiError> {
        if sequence <= 0 || sequence.to_string().len() as i64 > self.seq_length {
            return Err(util::bad(loc, "wm.sn_rule_exhausted"));
        }
        let base = format!(
            "{}{:0width$}",
            self.stem(date),
            sequence,
            width = self.seq_length as usize
        );
        if self.check_digit == "NONE" {
            if base.chars().count() > 64 {
                return Err(util::bad(loc, "wm.sn_code_too_long"));
            }
            return Ok(base);
        }
        let mut sum: i64 = 0;
        for (index, ch) in base.chars().enumerate() {
            if let Some(digit) = ch.to_digit(10) {
                sum += digit as i64 * if index % 2 == 0 { 3 } else { 1 };
            }
        }
        let check = if self.check_digit == "MOD10" {
            (10 - sum % 10) % 10
        } else {
            (11 - sum % 11) % 11
        };
        let code = format!("{base}{}", if check == 10 { "X".to_string() } else { check.to_string() });
        if code.chars().count() > 64 {
            return Err(util::bad(loc, "wm.sn_code_too_long"));
        }
        Ok(code)
    }

    fn snapshot_json(&self) -> String {
        json!({
            "prefix": self.prefix,
            "dateFormat": self.date_format,
            "length": self.seq_length,
            "resetCycle": self.seq_cycle,
            "check": self.check_digit,
            "version": self.version,
        })
        .to_string()
    }

    fn sequence_key(&self) -> String {
        fp(&[
            Some("SERIAL_OUTPUT_V1".to_string()),
            Some(self.prefix.clone()),
            Some(self.date_format.clone()),
            Some(self.seq_length.to_string()),
            Some(self.seq_cycle.clone()),
            Some(self.check_digit.clone()),
        ])
    }

    fn sequence_in(&self, code_text: &str, date: NaiveDate) -> i64 {
        let start = self.stem(date);
        let digits_end = start.chars().count() + self.seq_length as usize;
        let expected_len = digits_end + if self.check_digit == "NONE" { 0 } else { 1 };
        if code_text.chars().count() != expected_len || !code_text.starts_with(&start) {
            return 0;
        }
        let digits: String = code_text
            .chars()
            .skip(start.chars().count())
            .take(self.seq_length as usize)
            .collect();
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return 0;
        }
        let Ok(sequence) = digits.parse::<i64>() else {
            return 0;
        };
        if sequence <= 0 {
            return 0;
        }
        match self.code(date, sequence, Locale::Zh) {
            Ok(rendered) if rendered == code_text => sequence,
            _ => 0,
        }
    }
}

/// Java DateTimeFormatter 简化映射：支持 yyyy / yy / MM / dd 与字面分隔符。
fn format_java_date(date: NaiveDate, pattern: &str) -> Result<String, ()> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut index = 0usize;
    let mut out = String::new();
    while index < chars.len() {
        let rest: String = chars[index..].iter().collect();
        if rest.starts_with("yyyy") {
            out.push_str(&date.format("%Y").to_string());
            index += 4;
        } else if rest.starts_with("yy") {
            out.push_str(&date.format("%y").to_string());
            index += 2;
        } else if rest.starts_with("MM") {
            out.push_str(&date.format("%m").to_string());
            index += 2;
        } else if rest.starts_with("dd") {
            out.push_str(&date.format("%d").to_string());
            index += 2;
        } else {
            let ch = chars[index];
            if ch.is_ascii_alphabetic() {
                return Err(());
            }
            out.push(ch);
            index += 1;
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 追踪策略与来源解析
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Policy {
    batch: bool,
    serial: bool,
    mixed: bool,
    version: i64,
    stage: String,
}

fn parse_policy(row: &Value, loc: Locale) -> Result<Policy, ApiError> {
    let flag = |key: &str| -> Result<bool, ApiError> {
        match row.get(key).and_then(Value::as_i64) {
            None | Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(util::bad(loc, "wm.tracking_flag_invalid")),
        }
    };
    let version = row.get("tracking_version").and_then(Value::as_i64).unwrap_or(1);
    let stage = row
        .get("tracking_stage")
        .and_then(Value::as_str)
        .unwrap_or("AUDIT")
        .to_string();
    if version < 1 || stage.is_empty() {
        return Err(util::bad(loc, "wm.tracking_policy_invalid"));
    }
    Ok(Policy {
        batch: flag("is_batch_manage")?,
        serial: flag("is_serial_manage")?,
        mixed: row.get("allow_mixed_lot").and_then(Value::as_i64).unwrap_or(1) != 0,
        version,
        stage,
    })
}

async fn load_material_policy(
    conn: &mut PgConnection,
    tenant: &str,
    material_id: i64,
    loc: Locale,
) -> Result<(Policy, Value), ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, \
         m.status, m.is_batch_manage, m.is_serial_manage, m.allow_mixed_lot, \
         COALESCE(m.tracking_version, 1) AS tracking_version, COALESCE(m.tracking_stage, 'AUDIT') AS tracking_stage, \
         m.sn_rule_id, m.batch_rule_id, CAST(m.base_uom_id AS text) AS base_uom_id, u.uom_name AS base_uom_name \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.tenant_id = $1 AND m.material_id = CAST($2 AS bigint) AND m.del_flag = '0' FOR UPDATE OF m) t",
        &[util::opt(tenant), util::opt(material_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.material_not_found"))?;
    let policy = parse_policy(&row, loc)?;
    Ok((policy, row))
}

struct SourceSpec {
    line: &'static str,
    line_pk: &'static str,
    parent: &'static str,
    qty: &'static str,
    tx: &'static str,
    direction: i64,
    same_table: bool,
}

fn source_spec(source_type: &str) -> Option<SourceSpec> {
    let spec = match source_type {
        "WM_SALES_ISSUE" => SourceSpec { line: "wm_sales_issue_line", line_pk: "line_id", parent: "issue_id", qty: "quantity_issue", tx: "SALES_OUT", direction: -1, same_table: false },
        "WM_PRODUCTION_ISSUE" => SourceSpec { line: "wm_production_issue_line", line_pk: "line_id", parent: "issue_id", qty: "current_qty", tx: "PRODUCTION_OUT", direction: -1, same_table: false },
        "WM_MATERIAL_RECEIVE" => SourceSpec { line: "wm_material_receive_line", line_pk: "line_id", parent: "receive_id", qty: "quantity_received", tx: "RECEIVE_IN", direction: 1, same_table: false },
        "WM_MISC_ISSUE" => SourceSpec { line: "wm_misc_issue_line", line_pk: "line_id", parent: "issue_id", qty: "quantity", tx: "MISC_OUT", direction: -1, same_table: false },
        "WM_MISC_RECPT" => SourceSpec { line: "wm_misc_recpt_line", line_pk: "line_id", parent: "recpt_id", qty: "quantity", tx: "MISC_IN", direction: 1, same_table: false },
        "WM_TRANSFER" => SourceSpec { line: "wm_transfer_line", line_pk: "line_id", parent: "transfer_id", qty: "quantity", tx: "TRANSFER_OUT", direction: -1, same_table: false },
        "WM_MATERIAL_HANDOVER" => SourceSpec { line: "wm_material_handover_line", line_pk: "line_id", parent: "handover_id", qty: "actual_qty", tx: "HANDOVER_OUT", direction: -1, same_table: false },
        "WM_STOCK_TAKING" => SourceSpec { line: "wm_stock_taking_line", line_pk: "line_id", parent: "plan_id", qty: "difference_quantity", tx: "STOCK_TAKING", direction: 0, same_table: false },
        "WM_MATERIAL_RETURN" => SourceSpec { line: "wm_material_return_line", line_pk: "line_id", parent: "return_id", qty: "actual_qty", tx: "RETURN_OUT", direction: -1, same_table: false },
        "SO_RETURN" => SourceSpec { line: "so_return_line", line_pk: "line_id", parent: "return_id", qty: "return_quantity", tx: "SALES_RETURN_IN", direction: 1, same_table: false },
        "PU_PURCHASE_RETURN" => SourceSpec { line: "pu_purchase_return_line", line_pk: "line_id", parent: "return_id", qty: "return_quantity", tx: "PURCHASE_RETURN_OUT", direction: -1, same_table: false },
        "PRD_REWORK_ORDER" => SourceSpec { line: "prd_rework_order", line_pk: "rework_id", parent: "rework_id", qty: "rework_qty", tx: "REWORK_OUT", direction: 1, same_table: true },
        "PRD_REWORK_ORDER_RECEIVE" => SourceSpec { line: "prd_rework_order", line_pk: "rework_id", parent: "rework_id", qty: "actual_qty", tx: "PRODUCTION_IN", direction: 1, same_table: true },
        "WM_SUBCONTRACT_ISSUE" => SourceSpec { line: "wm_subcontract_issue_line", line_pk: "line_id", parent: "issue_id", qty: "issue_qty", tx: "SUBCONTRACT_OUT", direction: -1, same_table: false },
        "WM_SUBCONTRACT_RECEIVE" => SourceSpec { line: "wm_subcontract_receive", line_pk: "receive_id", parent: "receive_id", qty: "received_qty", tx: "SUBCONTRACT_IN", direction: 1, same_table: true },
        _ => return None,
    };
    Some(spec)
}

fn source_base_perm(source_type: &str) -> Option<&'static str> {
    Some(match source_type {
        "WM_SALES_ISSUE" => "wm:salesIssue",
        "WM_PRODUCTION_ISSUE" => "wm:productionissue",
        "WM_MATERIAL_RECEIVE" => "wm:receive",
        "WM_MISC_ISSUE" => "wm:miscissue",
        "WM_MISC_RECPT" => "wm:miscrecpt",
        "WM_TRANSFER" => "wm:transfer",
        "WM_STOCK_TAKING" => "wm:stocktaking",
        "WM_MATERIAL_RETURN" => "wm:materialReturn",
        "WM_MATERIAL_HANDOVER" => "wm:materialHandover",
        "SO_RETURN" => "so:return",
        "PU_PURCHASE_RETURN" => "pu:return",
        "PRD_REWORK_ORDER" | "PRD_REWORK_ORDER_RECEIVE" => "prd:rework",
        "WM_SUBCONTRACT_ISSUE" => "wm:subcontractIssue",
        "WM_SUBCONTRACT_RECEIVE" => "wm:subcontractReceive",
        _ => return None,
    })
}

struct SourceCtx {
    source_type: String,
    source_id: i64,
    line_id: i64,
    material_id: i64,
    qty_micro: i128,
    tx: &'static str,
    direction: i64,
    row: Value,
    source_hash: String,
    details_json: String,
}

async fn load_source_ctx(
    conn: &mut PgConnection,
    tenant: &str,
    source_type: &str,
    source_id: i64,
    line_id: i64,
    loc: Locale,
) -> Result<SourceCtx, ApiError> {
    let spec = source_spec(source_type).ok_or_else(|| util::bad(loc, "wm.serial_source_unauthorized"))?;
    let where_line = if spec.same_table {
        format!("{} = CAST($2 AS bigint)", spec.line_pk)
    } else {
        format!("{} = CAST($2 AS bigint) AND {} = CAST($3 AS bigint)", spec.line_pk, spec.parent)
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT * FROM {} WHERE tenant_id = $1 AND {} FOR UPDATE) t",
        spec.line, where_line
    );
    let bind_line = if spec.same_table { source_id } else { line_id };
    let row_text = util::one(
        conn,
        &sql,
        &[util::opt(tenant), util::opt(bind_line), util::opt(source_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.serial_source_not_found"))?;
    let row = row_text.clone();
    let material_id = row
        .get("material_id")
        .and_then(Value::as_i64)
        .filter(|v| *v > 0)
        .ok_or_else(|| util::bad(loc, "wm.serial_source_invalid"))?;
    let qty_signed = micro_of(row.get(spec.qty));
    let (qty_micro, direction) = if source_type == "WM_STOCK_TAKING" {
        let dir = if qty_signed < 0 { -1 } else if qty_signed > 0 { 1 } else { 0 };
        (qty_signed.abs(), dir)
    } else {
        (qty_signed, spec.direction)
    };
    let details_json = if source_type == "WM_MATERIAL_RECEIVE" {
        let details = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT detail_id, line_id, material_id, base_uom_id, quantity, \
             batch_id, warehouse_id, area_id, location_id, sn_id FROM wm_material_receive_detail \
             WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND line_id = CAST($3 AS bigint) \
               AND del_flag = '0' ORDER BY detail_id FOR UPDATE) t",
            &[util::opt(tenant), util::opt(source_id), util::opt(line_id)],
        )
        .await?;
        Value::Array(details).to_string()
    } else {
        String::new()
    };
    let mut hash_values = vec![
        Some(tenant.to_string()),
        Some(source_type.to_string()),
        Some(source_id.to_string()),
        Some(line_id.to_string()),
        Some(row_text.to_string()),
    ];
    if !details_json.is_empty() {
        hash_values.push(Some(details_json.clone()));
    }
    Ok(SourceCtx {
        source_type: source_type.to_string(),
        source_id,
        line_id,
        material_id,
        qty_micro,
        tx: spec.tx,
        direction,
        row,
        source_hash: fp(&hash_values),
        details_json,
    })
}

fn item_identity(item: &Value) -> Option<i64> {
    int_of(item, "identity_id").filter(|v| *v > 0)
}

fn normalize_items(raw: &[Value], loc: Locale) -> Result<Vec<Value>, ApiError> {
    let mut items = Vec::with_capacity(raw.len());
    for item in raw {
        let identity = int_of(item, "identity_id").ok_or_else(|| util::bad(loc, "wm.sn_item_identity_required"))?;
        if identity <= 0 {
            return Err(util::bad(loc, "wm.sn_item_identity_required"));
        }
        let source_stock = int_of(item, "source_stock_id");
        let target_location = int_of(item, "target_location_id");
        let original_tx = int_of(item, "original_tx_id");
        let batch = int_of(item, "batch_id");
        for value in [source_stock, target_location, original_tx, batch] {
            if let Some(v) = value {
                if v <= 0 {
                    return Err(util::bad(loc, "wm.sn_item_ref_invalid"));
                }
            }
        }
        items.push(json!({
            "identity_id": identity,
            "source_stock_id": source_stock,
            "target_location_id": target_location,
            "original_tx_id": original_tx,
            "batch_id": batch,
        }));
    }
    Ok(items)
}

fn item_canonical(item: &Value) -> String {
    let opt = |key: &str| match item.get(key).and_then(Value::as_i64) {
        Some(v) => v.to_string(),
        None => "-".to_string(),
    };
    format!(
        "{}|{}|{}|{}|{}",
        item.get("identity_id").and_then(Value::as_i64).unwrap_or(0),
        opt("source_stock_id"),
        opt("target_location_id"),
        opt("original_tx_id"),
        opt("batch_id")
    )
}

fn selection_hash(items: &[Value]) -> String {
    let mut sorted: Vec<&Value> = items.iter().collect();
    sorted.sort_by_key(|item| item.get("identity_id").and_then(Value::as_i64).unwrap_or(0));
    let values: Vec<Option<String>> = sorted.iter().map(|item| Some(item_canonical(item))).collect();
    fp(&values)
}

fn posting_fingerprint(policy_version: i64, ctx: &SourceCtx, content_hash: &str) -> String {
    fp(&[
        Some("2".to_string()),
        Some(policy_version.to_string()),
        Some(ctx.source_type.clone()),
        Some(ctx.source_id.to_string()),
        Some(ctx.line_id.to_string()),
        Some(ctx.tx.to_string()),
        Some(ctx.material_id.to_string()),
        Some(plain_decimal(&qty_text(ctx.qty_micro))),
        Some(ctx.direction.to_string()),
        Some(content_hash.to_string()),
    ])
}

async fn require_perm(auth: &AuthContext, perm: &str, loc: Locale) -> Result<(), ApiError> {
    if auth.has_perm(perm) {
        Ok(())
    } else {
        Err(util::forbidden(loc, "wm.no_permission"))
    }
}

// ---------------------------------------------------------------------------
// 一、序列身份 SerialIdentityController（3）
// ---------------------------------------------------------------------------

async fn existing_reservation(
    conn: &mut PgConnection,
    tenant: &str,
    command_id: &str,
    fingerprint: &str,
    loc: Locale,
) -> Result<Value, ApiError> {
    let row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT reservation_id, command_id, fingerprint, material_id, quantity, \
         source_type, status FROM wm_serial_reservation WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(tenant), util::opt(command_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.sn_sequence_conflict_reservation"))?;
    if row.get("fingerprint").and_then(Value::as_str) != Some(fingerprint) {
        return Err(util::bad(loc, "wm.sn_command_payload_changed"));
    }
    let status = row.get("status").and_then(Value::as_str).unwrap_or("");
    if status != "RESERVED" && status != "CONFIRMED" {
        return Err(util::bad(loc, "wm.sn_reservation_unavailable"));
    }
    let identities = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sn_id, sn_code, material_id, batch_id, batch_code FROM wm_sn \
         WHERE tenant_id = $1 AND registration_command = $2 AND del_flag = '0' ORDER BY sn_code, sn_id) t",
        &[util::opt(tenant), util::opt(command_id)],
    )
    .await?;
    let mapped: Vec<Value> = identities
        .iter()
        .map(|r| {
            json!({
                "identity_id": r.get("sn_id").and_then(Value::as_i64).map(|v| v.to_string()),
                "sn_code": r.get("sn_code"),
                "material_id": r.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
                "batch_id": r.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                "batch_code": r.get("batch_code"),
            })
        })
        .collect();
    Ok(json!({
        "reservation_id": row.get("reservation_id").and_then(Value::as_i64).map(|v| v.to_string()),
        "command_id": command_id,
        "fingerprint": fingerprint,
        "identities": mapped,
        "status": status,
    }))
}

async fn next_sequence_value(
    conn: &mut PgConnection,
    tenant: &str,
    rule: &RuleDef,
    date: NaiveDate,
    namespace: &str,
    cycle: &str,
    batch_mode: bool,
    loc: Locale,
) -> Result<String, ApiError> {
    let seq_key = rule.sequence_key();
    let mut sequence = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sequence_id, current_value FROM wm_serial_sequence \
         WHERE tenant_id = $1 AND namespace = $2 AND rule_key = $3 AND cycle_key = $4 FOR UPDATE) t",
        &[
            util::opt(tenant),
            util::opt(namespace),
            util::opt(&seq_key),
            util::opt(cycle),
        ],
    )
    .await?;
    if sequence.is_none() {
        let new_id = util::next_id(conn, "wm_serial_sequence", "sequence_id").await?;
        let _ = util::exec(
            conn,
            "INSERT INTO wm_serial_sequence (sequence_id, tenant_id, namespace, rule_key, cycle_key, current_value, version, created_at, updated_at) \
             VALUES (CAST($1 AS bigint), $2, $3, $4, $5, 0, 0, now(), now()) ON CONFLICT DO NOTHING",
            &[
                util::opt(new_id),
                util::opt(tenant),
                util::opt(namespace),
                util::opt(&seq_key),
                util::opt(cycle),
            ],
        )
        .await?;
        sequence = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sequence_id, current_value FROM wm_serial_sequence \
             WHERE tenant_id = $1 AND namespace = $2 AND rule_key = $3 AND cycle_key = $4 FOR UPDATE) t",
            &[
                util::opt(tenant),
                util::opt(namespace),
                util::opt(&seq_key),
                util::opt(cycle),
            ],
        )
        .await?;
    }
    let seq_row = sequence.ok_or_else(|| util::bad(loc, "wm.sn_sequence_missing"))?;
    let sequence_id = seq_row.get("sequence_id").and_then(Value::as_i64).unwrap_or(0);
    let mut current = seq_row.get("current_value").and_then(Value::as_i64).unwrap_or(0);
    for _ in 0..64 {
        let next = current + 1;
        let code = rule.code(date, next, loc)?;
        let taken = if batch_mode {
            util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM wm_batch WHERE tenant_id = $1 AND batch_code = $2",
                &[util::opt(tenant), util::opt(&code)],
            )
            .await?
        } else {
            util::scalar(
                conn,
                "SELECT COUNT(*)::text FROM wm_sn WHERE tenant_id = $1 AND sn_code = $2",
                &[util::opt(tenant), util::opt(&code)],
            )
            .await?
        };
        let updated = util::exec(
            conn,
            "UPDATE wm_serial_sequence SET current_value = CAST($2 AS bigint), version = version + 1, updated_at = now() \
             WHERE sequence_id = CAST($1 AS bigint) AND tenant_id = $3 AND current_value = CAST($4 AS bigint)",
            &[
                util::opt(sequence_id),
                util::opt(next),
                util::opt(tenant),
                util::opt(current),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.sn_sequence_concurrent"));
        }
        if taken.as_deref() == Some("0") {
            return Ok(code);
        }
        current = next;
    }
    Err(util::bad(loc, "wm.sn_sequence_exhausted"))
}

pub async fn sn_reserve(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:sn:add", loc).await?;
    let command_id = txt(&body, "command_id")
        .filter(|v| !v.trim().is_empty() && v.len() <= 128)
        .ok_or_else(|| util::bad(loc, "wm.sn_reservation_request_invalid"))?;
    let material_id = int_of(&body, "material_id").unwrap_or(0);
    let quantity = int_of(&body, "quantity").unwrap_or(0);
    let rule_id = int_of(&body, "rule_id").filter(|v| *v > 0);
    let source_type = txt(&body, "source_type").unwrap_or_default();
    let source_id = int_of(&body, "source_id");
    let batch_id = int_of(&body, "batch_id");
    let erp_wo_id = int_of(&body, "erp_work_order_id");
    if quantity > 10_000 {
        return Err(util::bad(loc, "wm.sn_quantity_limit"));
    }
    if material_id <= 0
        || quantity <= 0
        || source_type.is_empty()
        || source_type.len() > 32
        || source_id.is_some_and(|v| v <= 0)
        || rule_id.is_some_and(|v| v <= 0)
        || batch_id.is_some_and(|v| v <= 0)
        || erp_wo_id.is_some_and(|v| v <= 0 || rule_id.is_some())
    {
        return Err(util::bad(loc, "wm.sn_reservation_request_invalid"));
    }
    if source_type != "ERP_MANUAL" || source_id.is_some() || erp_wo_id.is_some() {
        return Err(util::bad(loc, "wm.sn_manual_only"));
    }
    let fingerprint = fp(&[
        Some(material_id.to_string()),
        Some(quantity.to_string()),
        rule_id.map(|v| v.to_string()),
        Some(source_type.clone()),
        None,
        batch_id.map(|v| v.to_string()),
    ]);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let result = reserve_identities(
        conn,
        &auth.tenant_id,
        auth.user_id,
        &command_id,
        material_id,
        quantity,
        rule_id,
        &source_type,
        source_id,
        batch_id,
        &fingerprint,
        loc,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

/// 在原业务事务内按规则窗口发放正式 SN（手工 ERP_MANUAL 与委外补货共用）。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn reserve_identities(
    conn: &mut PgConnection,
    tenant: &str,
    user_id: i64,
    command_id: &str,
    material_id: i64,
    quantity: i64,
    rule_id: Option<i64>,
    source_type: &str,
    source_id: Option<i64>,
    batch_id: Option<i64>,
    fingerprint: &str,
    loc: Locale,
) -> Result<Value, ApiError> {
    let prior = util::scalar(
        conn,
        "SELECT command_id FROM wm_serial_reservation WHERE tenant_id = $1 AND command_id = $2",
        &[util::opt(tenant), util::opt(command_id)],
    )
    .await?;
    if prior.is_some() {
        return existing_reservation(conn, tenant, command_id, fingerprint, loc).await;
    }
    let (policy, material) = load_material_policy(conn, tenant, material_id, loc).await?;
    if material.get("status").and_then(Value::as_i64) != Some(1) {
        return Err(util::bad(loc, "wm.material_disabled"));
    }
    if source_type == "ERP_MANUAL" && policy.batch && batch_id.is_none() {
        return Err(util::bad(loc, "wm.sn_batch_required"));
    }
    let batch = match batch_id {
        Some(bid) => {
            let row = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT batch_id, batch_code, material_id FROM wm_batch \
                 WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
                &[util::opt(tenant), util::opt(bid)],
            )
            .await?
            .ok_or_else(|| util::bad(loc, "wm.sn_batch_not_found"))?;
            if row.get("material_id").and_then(Value::as_i64) != Some(material_id) {
                return Err(util::bad(loc, "wm.sn_batch_material_mismatch"));
            }
            Some(row)
        }
        None => None,
    };
    let mut resolved_rule = rule_id.or_else(|| material.get("sn_rule_id").and_then(Value::as_i64));
    if resolved_rule.is_none() {
        resolved_rule = util::scalar(
            conn,
            "SELECT rule_id::text FROM bd_trace_number_default WHERE tenant_id = $1 AND rule_type = 'PRODUCT_SN'",
            &[util::opt(tenant)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok());
        if resolved_rule.is_none() {
            return Err(util::bad(loc, "wm.sn_default_rule_missing"));
        }
    }
    let rule_id = resolved_rule.unwrap_or(0);
    let rule_row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, prefix, date_format, seq_length, seq_cycle, \
         check_digit_rule, rule_version FROM bd_serial_number_rule \
         WHERE tenant_id = $1 AND rule_id = CAST($2 AS bigint) AND rule_type = 'PRODUCT_SN' \
           AND status = 'ACTIVE' AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(rule_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.sn_rule_not_active"))?;
    let rule = RuleDef::from_row(&rule_row, loc)?;
    rule.validate(loc)?;
    let date = shanghai_date();
    let cycle = rule.cycle(date);
    let date_text = date.format("%Y-%m-%d").to_string();
    let seq_key = rule.sequence_key();
    let seq_row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sequence_id, current_value FROM wm_serial_sequence \
         WHERE tenant_id = $1 AND namespace = 'SERIAL' AND rule_key = $2 AND cycle_key = $3 FOR UPDATE) t",
        &[util::opt(tenant), util::opt(&seq_key), util::opt(&cycle)],
    )
    .await?;
    let sequence_id;
    let mut current;
    if let Some(row) = seq_row {
        sequence_id = row.get("sequence_id").and_then(Value::as_i64).unwrap_or(0);
        current = row.get("current_value").and_then(Value::as_i64).unwrap_or(0);
    } else {
        // 历史最大流水：逻辑删除号码同样永久占用
        let stem = rule.stem(date);
        let existing_codes = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sn_code FROM wm_sn WHERE tenant_id = $1 AND sn_code LIKE $2 \
             ORDER BY sn_code) t",
            &[util::opt(tenant), util::opt(&format!("{stem}%"))],
        )
        .await?;
        current = existing_codes
            .iter()
            .filter_map(|r| r.get("sn_code").and_then(Value::as_str))
            .map(|code| rule.sequence_in(code, date))
            .max()
            .unwrap_or(0);
        let next_seq_id = util::next_id(conn, "wm_serial_sequence", "sequence_id").await?;
        let _ = util::exec(
            conn,
            "INSERT INTO wm_serial_sequence (sequence_id, tenant_id, namespace, rule_key, cycle_key, current_value, version, created_at, updated_at) \
             VALUES (CAST($1 AS bigint), $2, 'SERIAL', $3, $4, CAST($5 AS bigint), 0, now(), now()) ON CONFLICT DO NOTHING",
            &[
                util::opt(next_seq_id),
                util::opt(tenant),
                util::opt(&seq_key),
                util::opt(&cycle),
                util::opt(current),
            ],
        )
        .await?;
        let locked = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT sequence_id, current_value FROM wm_serial_sequence \
             WHERE tenant_id = $1 AND namespace = 'SERIAL' AND rule_key = $2 AND cycle_key = $3 FOR UPDATE) t",
            &[util::opt(tenant), util::opt(&seq_key), util::opt(&cycle)],
        )
        .await?
        .ok_or_else(|| util::bad(loc, "wm.sn_sequence_missing"))?;
        sequence_id = locked.get("sequence_id").and_then(Value::as_i64).unwrap_or(0);
        current = locked.get("current_value").and_then(Value::as_i64).unwrap_or(current);
    }
    let rule_snapshot = rule.snapshot_json();
    let reservation_id = util::next_id(conn, "wm_serial_reservation", "reservation_id").await?;
    let mut allocated: Vec<Value> = Vec::new();
    let mut window = 0;
    while window < 32 {
        window += 1;
        let end = current + quantity;
        let _ = rule.code(date, end, loc)?;
        let mut codes = Vec::with_capacity(quantity as usize);
        for offset in 1..=quantity {
            codes.push(rule.code(date, current + offset, loc)?);
        }
        let json_codes = Value::Array(codes.iter().map(|c| json!(c)).collect()).to_string();
        let collide = util::scalar(
            conn,
            "SELECT COUNT(*)::text FROM wm_sn WHERE tenant_id = $1 \
             AND sn_code IN (SELECT json_array_elements_text(CAST($2 AS json)))",
            &[util::opt(tenant), util::opt(&json_codes)],
        )
        .await?
        .unwrap_or_else(|| "0".to_string());
        let updated = util::exec(
            conn,
            "UPDATE wm_serial_sequence SET current_value = CAST($2 AS bigint), version = version + 1, updated_at = now() \
             WHERE sequence_id = CAST($1 AS bigint) AND tenant_id = $3 AND current_value = CAST($4 AS bigint)",
            &[
                util::opt(sequence_id),
                util::opt(end),
                util::opt(tenant),
                util::opt(current),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.sn_sequence_concurrent"));
        }
        if collide != "0" {
            current = end;
            continue;
        }
        if allocated.is_empty() {
            let inserted = util::exec(
                conn,
                "INSERT INTO wm_serial_reservation \
                 (reservation_id, tenant_id, command_id, fingerprint, material_id, quantity, rule_id, rule_version, \
                  rule_snapshot, source_type, source_id, cycle_key, biz_date, status, created_at, updated_at) \
                 VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), CAST($6 AS integer), CAST($7 AS bigint), \
                  CAST($8 AS bigint), $9, $10, CAST($11 AS bigint), $12, CAST($13 AS date), 'RESERVED', now(), now()) \
                 ON CONFLICT (tenant_id, command_id) DO NOTHING",
                &[
                    util::opt(reservation_id),
                    util::opt(tenant),
                    util::opt(command_id),
                    util::opt(fingerprint),
                    util::opt(material_id),
                    util::opt(quantity),
                    util::opt(rule_id),
                    util::opt(rule.version),
                    util::opt(&rule_snapshot),
                    util::opt(source_type),
                    source_id.map(|v| v.to_string()),
                    util::opt(&cycle),
                    util::opt(&date_text),
                ],
            )
            .await?;
            if inserted == 0 {
                return existing_reservation(conn, tenant, command_id, fingerprint, loc).await;
            }
        }
        for code in &codes {
            let sn_id = util::next_id(conn, "wm_sn", "sn_id").await?;
            util::exec(
                conn,
                "INSERT INTO wm_sn \
                 (sn_id, tenant_id, sn_code, material_id, material_code, material_name, material_spec, batch_id, batch_code, \
                  status, source_doc_type, source_doc_id, registration_command, identity_version, rule_id, del_flag, create_by, create_time) \
                 VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS bigint), $9, \
                  'REGISTERED', $10, CAST($11 AS bigint), $12, 1, CAST($13 AS bigint), '0', CAST($14 AS bigint), now())",
                &[
                    util::opt(sn_id),
                    util::opt(tenant),
                    util::opt(code),
                    util::opt(material_id),
                    material.get("material_code").and_then(Value::as_str).map(str::to_string),
                    material.get("material_name").and_then(Value::as_str).map(str::to_string),
                    material.get("material_spec").and_then(Value::as_str).map(str::to_string),
                    batch_id.map(|v| v.to_string()),
                    batch.as_ref().and_then(|b| b.get("batch_code").and_then(Value::as_str)).map(str::to_string),
                    util::opt(source_type),
                    source_id.map(|v| v.to_string()),
                    util::opt(command_id),
                    util::opt(rule_id),
                    util::opt(user_id),
                ],
            )
            .await?;
            allocated.push(json!({
                "identity_id": sn_id.to_string(),
                "sn_code": code,
                "material_id": material_id.to_string(),
                "batch_id": batch_id.map(|v| v.to_string()),
                "batch_code": batch.as_ref().and_then(|b| b.get("batch_code").and_then(Value::as_str)),
            }));
        }
        break;
    }
    if allocated.is_empty() {
        return Err(util::bad(loc, "wm.sn_sequence_exhausted"));
    }
    Ok(json!({
        "reservation_id": reservation_id.to_string(),
        "command_id": command_id,
        "fingerprint": fingerprint,
        "identities": allocated,
        "status": "RESERVED",
    }))
}

pub async fn sn_retire(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Path(identity_id): Path<i64>,
    raw: Bytes,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:sn:add", loc).await?;
    require_perm(&auth, "wm:sn:remove", loc).await?;
    let body: Value = if raw.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&raw).unwrap_or_else(|_| json!({}))
    };
    let actor = auth.user_id;
    if actor <= 0 {
        return Err(util::bad(loc, "wm.retire_actor_required"));
    }
    if identity_id <= 0
        || int_of(&body, "expected_version").is_none_or(|v| v <= 0 || v == i64::MAX)
    {
        return Err(util::bad(loc, "wm.retire_identity_invalid"));
    }
    let expected_version = int_of(&body, "expected_version").unwrap_or(0);
    let command_id = txt(&body, "command_id").unwrap_or_default();
    if command_id.trim().is_empty() || command_id.len() > 128 {
        return Err(util::bad(loc, "wm.retire_command_required"));
    }
    let reason = txt(&body, "reason").unwrap_or_default();
    if reason.trim().is_empty() || reason.chars().count() > 500 {
        return Err(util::bad(loc, "wm.retire_reason_invalid"));
    }
    let fingerprint = fp(&[
        Some("RETIRE_UNUSED_MANUAL_V1".to_string()),
        Some(auth.tenant_id.clone()),
        Some(identity_id.to_string()),
        Some(actor.to_string()),
        Some(expected_version.to_string()),
        Some(reason.clone()),
    ]);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let replay = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_serial_lifecycle_command \
         WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(&command_id)],
    )
    .await?;
    if let Some(prior) = replay {
        let same = prior.get("action").and_then(Value::as_str) == Some("RETIRE_UNUSED_MANUAL")
            && prior.get("fingerprint").and_then(Value::as_str) == Some(fingerprint.as_str())
            && prior.get("actor_id").and_then(Value::as_i64) == Some(actor)
            && prior.get("identity_id").and_then(Value::as_i64) == Some(identity_id);
        if !same {
            return Err(util::bad(loc, "wm.retire_command_conflict"));
        }
        let result_text = prior
            .get("result_json")
            .and_then(Value::as_str)
            .ok_or_else(|| util::bad(loc, "wm.retire_audit_incomplete"))?;
        let result: Value =
            serde_json::from_str(result_text).map_err(|_| util::bad(loc, "wm.retire_audit_incomplete"))?;
        if result.get("status").and_then(Value::as_str) != Some("RETIRED")
            || prior.get("after_status").and_then(Value::as_str) != Some("RETIRED")
            || result.get("operation_id").and_then(Value::as_i64) != prior.get("operation_id").and_then(Value::as_i64)
            || result.get("reservation_status").and_then(Value::as_str)
                != prior.get("reservation_status").and_then(Value::as_str)
            || result.get("version").and_then(Value::as_i64) != prior.get("after_version").and_then(Value::as_i64)
        {
            return Err(util::bad(loc, "wm.retire_audit_incomplete"));
        }
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(result)));
    }
    let hint = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sn_id, material_id, registration_command, status, identity_version, \
         stock_id, warehouse_id, location_id, source_doc_type, source_doc_id FROM wm_sn \
         WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(identity_id)],
    )
    .await?;
    let Some(hint) = hint else {
        return Err(util::bad(loc, "wm.retire_registration_missing"));
    };
    let registration = hint.get("registration_command").and_then(Value::as_str).map(str::to_string);
    let Some(registration) = registration else {
        return Err(util::bad(loc, "wm.retire_registration_missing"));
    };
    let material_id = hint.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let material_exists = util::scalar(
        conn,
        "SELECT material_id::text FROM bd_material WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    if material_exists.is_none() {
        return Err(util::bad(loc, "wm.retire_material_missing"));
    }
    let reservation = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT reservation_id, command_id, material_id, quantity, source_type, source_id, status \
         FROM wm_serial_reservation WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(&registration)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.retire_registration_missing"))?;
    if reservation.get("source_type").and_then(Value::as_str) != Some("ERP_MANUAL")
        || reservation.get("source_id").map(|v| !v.is_null()).unwrap_or(false)
    {
        return Err(util::bad(loc, "wm.retire_manual_only"));
    }
    let reservation_id = reservation.get("reservation_id").and_then(Value::as_i64).unwrap_or(0);
    let reservation_qty = reservation.get("quantity").and_then(Value::as_i64).unwrap_or(0);
    let reservation_material = reservation.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let units = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sn_id, material_id, status, del_flag, source_doc_type, source_doc_id \
         FROM wm_sn WHERE tenant_id = $1 AND registration_command = $2 ORDER BY sn_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(&registration)],
    )
    .await?;
    let units_ok = units.len() as i64 == reservation_qty
        && units.iter().all(|unit| {
            unit.get("del_flag").and_then(Value::as_str) == Some("0")
                && unit.get("material_id").and_then(Value::as_i64) == Some(reservation_material)
        });
    if !units_ok {
        return Err(util::bad(loc, "wm.retire_units_incomplete"));
    }
    let serial = units
        .iter()
        .find(|unit| unit.get("sn_id").and_then(Value::as_i64) == Some(identity_id))
        .ok_or_else(|| util::bad(loc, "wm.retire_identity_mismatch"))?;
    if serial.get("source_doc_type").and_then(Value::as_str) != Some("ERP_MANUAL")
        || serial.get("source_doc_id").map(|v| !v.is_null()).unwrap_or(false)
    {
        return Err(util::bad(loc, "wm.retire_identity_mismatch"));
    }
    let reservation_status_before = reservation.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    if reservation_status_before != "RESERVED" && reservation_status_before != "CONFIRMED" {
        return Err(util::bad(loc, "wm.retire_reservation_unavailable"));
    }
    if hint.get("status").and_then(Value::as_str) != Some("REGISTERED")
        || hint.get("identity_version").and_then(Value::as_i64) != Some(expected_version)
    {
        return Err(util::bad(loc, "wm.retire_identity_version_changed"));
    }
    if hint.get("stock_id").is_some_and(|v| !v.is_null())
        || hint.get("warehouse_id").is_some_and(|v| !v.is_null())
        || hint.get("location_id").is_some_and(|v| !v.is_null())
    {
        return Err(util::bad(loc, "wm.retire_stock_bound"));
    }
    for (sql, _col) in [
        ("SELECT sn_id::text FROM wm_material_stock WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) LIMIT 1 FOR UPDATE", "sn_id"),
        ("SELECT sn_id::text FROM wm_material_stock_tx WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) LIMIT 1 FOR UPDATE", "sn_id"),
        ("SELECT identity_id::text FROM wm_document_sn WHERE tenant_id = $1 AND identity_id = CAST($2 AS bigint) LIMIT 1 FOR UPDATE", "identity_id"),
        ("SELECT identity_id::text FROM wm_trace_material_reservation_line WHERE tenant_id = $1 AND identity_id = CAST($2 AS bigint) LIMIT 1 FOR UPDATE", "identity_id"),
        ("SELECT identity_id::text FROM wm_trace_material_consumption WHERE tenant_id = $1 AND identity_id = CAST($2 AS bigint) LIMIT 1 FOR UPDATE", "identity_id"),
    ] {
        let used = util::scalar(conn, sql, &[util::opt(&auth.tenant_id), util::opt(identity_id)]).await?;
        if used.is_some() {
            return Err(util::bad(loc, "wm.retire_usage_evidence"));
        }
    }
    let before = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_sn WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(identity_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    let version = expected_version + 1;
    let updated = util::exec(
        conn,
        "UPDATE wm_sn SET status = 'RETIRED', identity_version = CAST($3 AS bigint), update_by = CAST($4 AS bigint), update_time = now() \
         WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND status = 'REGISTERED' \
           AND identity_version = CAST($5 AS bigint) AND stock_id IS NULL AND del_flag = '0'",
        &[
            util::opt(&auth.tenant_id),
            util::opt(identity_id),
            util::opt(version),
            util::opt(actor),
            util::opt(expected_version),
        ],
    )
    .await?;
    if updated != 1 {
        return Err(util::bad(loc, "wm.retire_identity_version_changed"));
    }
    let mut reservation_status = reservation_status_before.clone();
    let all_retired = units.iter().all(|unit| {
        unit.get("sn_id").and_then(Value::as_i64) == Some(identity_id)
            || unit.get("status").and_then(Value::as_str) == Some("RETIRED")
    });
    if all_retired {
        let cancelled = util::exec(
            conn,
            "UPDATE wm_serial_reservation SET status = 'CANCELLED', updated_at = now() \
             WHERE tenant_id = $1 AND reservation_id = CAST($2 AS bigint) AND status = $3",
            &[
                util::opt(&auth.tenant_id),
                util::opt(reservation_id),
                util::opt(&reservation_status_before),
            ],
        )
        .await?;
        if cancelled != 1 {
            return Err(util::bad(loc, "wm.retire_reservation_changed"));
        }
        reservation_status = "CANCELLED".to_string();
    }
    let after = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_sn WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(identity_id)],
    )
    .await?
    .unwrap_or(Value::Null);
    let operation_id = util::next_id(conn, "wm_serial_lifecycle_command", "operation_id").await?;
    let result = json!({
        "command_id": command_id,
        "identity_id": identity_id,
        "reservation_id": reservation_id,
        "reservation_status": reservation_status,
        "status": "RETIRED",
        "version": version,
        "operation_id": operation_id,
    });
    util::exec(
        conn,
        "INSERT INTO wm_serial_lifecycle_command \
         (operation_id, tenant_id, command_id, fingerprint, action, identity_id, reservation_id, actor_id, reason, \
          before_version, after_version, before_status, after_status, reservation_status, source_type, source_id, \
          before_json, after_json, result_json, created_at) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, 'RETIRE_UNUSED_MANUAL', CAST($5 AS bigint), CAST($6 AS bigint), \
          CAST($7 AS bigint), $8, CAST($9 AS bigint), CAST($10 AS bigint), 'REGISTERED', 'RETIRED', $11, 'ERP_MANUAL', \
          NULL, $12, $13, $14, now())",
        &[
            util::opt(operation_id),
            util::opt(&auth.tenant_id),
            util::opt(&command_id),
            util::opt(&fingerprint),
            util::opt(identity_id),
            util::opt(reservation_id),
            util::opt(actor),
            util::opt(&reason),
            util::opt(expected_version),
            util::opt(version),
            util::opt(&reservation_status),
            util::opt(before.to_string()),
            util::opt(after.to_string()),
            util::opt(result.to_string()),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(result)))
}

pub async fn sn_alias(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Path(identity_id): Path<i64>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:sn:edit", loc).await?;
    let command_id = txt(&body, "command_id").unwrap_or_default();
    if command_id.trim().is_empty() || command_id.len() > 128 {
        return Err(util::bad(loc, "wm.alias_command_required"));
    }
    let source_type = txt(&body, "source_type").unwrap_or_default();
    let source_id = int_of(&body, "source_id");
    let code = txt(&body, "code").unwrap_or_default();
    if !matches!(source_type.as_str(), "SUPPLIER" | "CUSTOMER" | "LEGACY_ERP" | "LEGACY_MES") {
        return Err(util::bad(loc, "wm.alias_source_invalid"));
    }
    if code.trim().is_empty() || code.chars().count() > 128 {
        return Err(util::bad(loc, "wm.alias_code_invalid"));
    }
    if (source_type == "SUPPLIER" || source_type == "CUSTOMER") && source_id.is_none_or(|v| v <= 0) {
        return Err(util::bad(loc, "wm.alias_source_id_required"));
    }
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let sn = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT sn_id, material_id FROM wm_sn \
         WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(identity_id)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.sn_not_found"))?;
    let source_value = source_id.unwrap_or(0);
    let prior = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT identity_id, source_type, source_id, alias_code FROM wm_sn_alias \
         WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(&command_id)],
    )
    .await?;
    if let Some(prior) = prior {
        let same = prior.get("identity_id").and_then(Value::as_i64) == Some(identity_id)
            && prior.get("source_type").and_then(Value::as_str) == Some(source_type.as_str())
            && prior.get("source_id").and_then(Value::as_i64).unwrap_or(0) == source_value
            && prior.get("alias_code").and_then(Value::as_str) == Some(code.as_str());
        if !same {
            return Err(util::bad(loc, "wm.alias_command_conflict"));
        }
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(Value::Null)));
    }
    let alias_id = util::next_id(conn, "wm_sn_alias", "alias_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_sn_alias (alias_id, tenant_id, identity_id, source_type, source_id, material_id, alias_code, command_id, created_at) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), CAST($6 AS bigint), $7, $8, now())",
        &[
            util::opt(alias_id),
            util::opt(&auth.tenant_id),
            util::opt(identity_id),
            util::opt(&source_type),
            util::opt(source_value),
            sn.get("material_id").and_then(Value::as_i64).map(|v| v.to_string()),
            util::opt(&code),
            util::opt(&command_id),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(Value::Null)))
}

// ---------------------------------------------------------------------------
// 二、序列选择冻结 WmSerialSelectionController（2）
// ---------------------------------------------------------------------------

struct SelectionBo {
    source_type: String,
    source_id: i64,
    line_id: i64,
    command_id: String,
    detail_version: String,
    revision: i64,
    policy_version: i64,
    items: Vec<Value>,
}

fn parse_selection_bo(body: &Value, loc: Locale) -> Result<SelectionBo, ApiError> {
    let source_type = txt(body, "source_doc_type").unwrap_or_default();
    let source_id = int_of(body, "source_doc_id").unwrap_or(0);
    let line_id = int_of(body, "line_id").unwrap_or(-1);
    let command_id = txt(body, "command_id").unwrap_or_default();
    let detail_version = txt(body, "detail_version").unwrap_or_default();
    let revision = int_of(body, "revision").unwrap_or(1);
    let policy_version = int_of(body, "policy_version").unwrap_or(0);
    let raw_items = body.get("snItems").or_else(|| body.get("sn_items")).and_then(Value::as_array);
    let bad = |key: &str| util::bad(loc, key);
    if source_type.is_empty()
        || source_id <= 0
        || line_id < 0
        || command_id.trim().is_empty()
        || command_id.len() > 128
    {
        return Err(bad("wm.serial_freeze_request_invalid"));
    }
    if detail_version.trim().is_empty() || revision < 1 || policy_version < 1 {
        return Err(bad("wm.serial_freeze_request_invalid"));
    }
    let Some(raw_items) = raw_items else {
        return Err(bad("wm.sn_items_required"));
    };
    if raw_items.is_empty() {
        return Err(bad("wm.sn_items_required"));
    }
    let items = normalize_items(raw_items, loc)?;
    let unique: HashSet<i64> = items.iter().filter_map(item_identity).collect();
    if unique.len() != items.len() {
        return Err(bad("wm.sn_item_duplicate"));
    }
    Ok(SelectionBo {
        source_type,
        source_id,
        line_id,
        command_id,
        detail_version,
        revision,
        policy_version,
        items,
    })
}

async fn group_items(
    conn: &mut PgConnection,
    tenant: &str,
    group_id: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT identity_id, source_stock_id, target_location_id, original_tx_id, batch_id \
         FROM wm_document_sn WHERE tenant_id = $1 AND posting_group_id = CAST($2 AS bigint) ORDER BY line_no) t",
        &[util::opt(tenant), util::opt(group_id)],
    )
    .await
}

pub async fn serial_selection_freeze(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let bo = parse_selection_bo(&body, loc)?;
    let base_perm = source_base_perm(&bo.source_type).ok_or_else(|| util::bad(loc, "wm.serial_source_unauthorized"))?;
    require_perm(&auth, &format!("{base_perm}:edit"), loc).await?;
    if bo.source_type == "WM_SUBCONTRACT_RECEIVE" {
        return Err(util::bad(loc, "wm.serial_subcontract_manual"));
    }
    let hash = selection_hash(&bo.items);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let prior_command = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_trace_posting_group \
         WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(&bo.command_id)],
    )
    .await?;
    if let Some(group) = prior_command {
        let id = group.get("posting_group_id").and_then(Value::as_i64).unwrap_or(0);
        let tenant_ok = group.get("tenant_id").and_then(Value::as_str) == Some(auth.tenant_id.as_str());
        let source_ok = group.get("source_doc_type").and_then(Value::as_str) == Some(bo.source_type.as_str())
            && group.get("source_doc_id").and_then(Value::as_i64) == Some(bo.source_id)
            && group.get("source_doc_line_id").and_then(Value::as_i64) == Some(bo.line_id);
        if !(tenant_ok && source_ok) {
            return Err(util::bad(loc, "wm.serial_command_source_changed"));
        }
        let snapshot_ok = group.get("detail_version").and_then(Value::as_i64) == Some(bo.revision)
            && group.get("policy_version").and_then(Value::as_i64) == Some(bo.policy_version)
            && group.get("source_hash").and_then(Value::as_str).map(|v| v.trim_end()) == Some(bo.detail_version.as_str());
        if !snapshot_ok {
            return Err(util::bad(loc, "wm.serial_command_snapshot_changed"));
        }
        let frozen = group_items(conn, &auth.tenant_id, id).await?;
        let content_ok = group.get("content_hash").and_then(Value::as_str).map(|v| v.trim_end()) == Some(hash.as_str())
            && selection_hash(&frozen) == hash;
        if !content_ok {
            return Err(util::bad(loc, "wm.serial_command_content_changed"));
        }
        let qty = group.get("quantity").and_then(Value::as_f64).unwrap_or(0.0);
        let material_id = group.get("material_id").and_then(Value::as_i64).unwrap_or(0);
        let tx_type = group.get("tx_type").and_then(Value::as_str).unwrap_or("");
        let amount = group.get("amount").and_then(Value::as_f64).unwrap_or(-1.0);
        if id <= 0 || material_id <= 0 || qty != bo.items.len() as f64 || amount < 0.0 || tx_type.trim().is_empty() {
            return Err(util::bad(loc, "wm.serial_command_result_incomplete"));
        }
        let status = group.get("status").and_then(Value::as_str).unwrap_or("");
        if status != "PREPARED" && status != "POSTED" {
            return Err(util::bad(loc, "wm.serial_command_status_invalid"));
        }
        // 方向属于原请求指纹：穷举 -1/0/1 验证原请求指纹
        let mut matches = 0usize;
        for direction in [-1i64, 0, 1] {
            let candidate = fp(&[
                Some("2".to_string()),
                Some(bo.policy_version.to_string()),
                Some(bo.source_type.clone()),
                Some(bo.source_id.to_string()),
                Some(bo.line_id.to_string()),
                Some(tx_type.to_string()),
                Some(material_id.to_string()),
                Some(plain_decimal(&qty.to_string())),
                Some(direction.to_string()),
                Some(hash.clone()),
            ]);
            if group.get("fingerprint").and_then(Value::as_str).map(|v| v.trim_end()) == Some(candidate.as_str()) {
                matches += 1;
            }
        }
        if matches != 1 {
            return Err(util::bad(loc, "wm.serial_command_fingerprint_invalid"));
        }
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!(id))));
    }
    let ctx = load_source_ctx(
        conn,
        &auth.tenant_id,
        &bo.source_type,
        bo.source_id,
        bo.line_id,
        loc,
    )
    .await?;
    let (policy, _material) = load_material_policy(conn, &auth.tenant_id, ctx.material_id, loc).await?;
    if policy.stage != "STRICT" || !policy.serial {
        return Err(util::bad(loc, "wm.serial_policy_not_strict"));
    }
    if policy.version != bo.policy_version {
        return Err(util::bad(loc, "wm.serial_policy_changed"));
    }
    if bo.detail_version != ctx.source_hash {
        return Err(util::bad(loc, "wm.serial_detail_changed"));
    }
    if ctx.qty_micro <= 0
        || ctx.qty_micro % 1_000_000 != 0
        || bo.items.len() as i128 != ctx.qty_micro / 1_000_000
    {
        return Err(util::bad(loc, "wm.serial_quantity_mismatch"));
    }
    if policy.batch {
        for item in &bo.items {
            if item.get("batch_id").map(|v| v.is_null()).unwrap_or(true) {
                return Err(util::bad(loc, "wm.sn_batch_required"));
            }
        }
    }
    if bo.source_type == "WM_MATERIAL_RECEIVE" {
        let receipt_wh = ctx.row.get("warehouse_id").and_then(Value::as_i64);
        for item in &bo.items {
            let target = item.get("target_location_id").and_then(Value::as_i64);
            let Some(location_id) = target else {
                return Err(util::bad(loc, "wm.receipt_sn_location_invalid"));
            };
            let loc_row = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT location_id, warehouse_id FROM wm_storage_location \
                 WHERE tenant_id = $1 AND location_id = CAST($2 AS bigint) AND del_flag = '0') t",
                &[util::opt(&auth.tenant_id), util::opt(location_id)],
            )
            .await?;
            let ok = loc_row
                .and_then(|r| r.get("warehouse_id").and_then(Value::as_i64))
                .map(|wh| receipt_wh.is_none_or(|expected| wh == expected))
                .unwrap_or(false);
            if !ok {
                return Err(util::bad(loc, "wm.receipt_sn_location_invalid"));
            }
        }
    }
    let prior_line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT posting_group_id, command_id, detail_version, status \
         FROM wm_trace_posting_group WHERE tenant_id = $1 AND source_doc_type = $2 AND source_doc_id = CAST($3 AS bigint) \
           AND source_doc_line_id = CAST($4 AS bigint) ORDER BY detail_version DESC LIMIT 1 FOR UPDATE) t",
        &[
            util::opt(&auth.tenant_id),
            util::opt(&bo.source_type),
            util::opt(bo.source_id),
            util::opt(bo.line_id),
        ],
    )
    .await?;
    if let Some(prior) = prior_line {
        if prior.get("command_id").and_then(Value::as_str) != Some(bo.command_id.as_str()) {
            let prior_version = prior.get("detail_version").and_then(Value::as_i64).unwrap_or(0);
            let prior_status = prior.get("status").and_then(Value::as_str).unwrap_or("");
            let next_version_ok = bo.source_type == "WM_PRODUCTION_ISSUE"
                && prior_status == "POSTED"
                && bo.revision == prior_version + 1;
            if !next_version_ok {
                let key = if bo.source_type == "WM_PRODUCTION_ISSUE" {
                    "wm.serial_frozen_production"
                } else {
                    "wm.serial_frozen"
                };
                return Err(util::bad(loc, key));
            }
        } else {
            // 同命令但未命中全局命令表：视为异常来源冻结
            return Err(util::bad(loc, "wm.serial_frozen"));
        }
    }
    let fingerprint = posting_fingerprint(bo.policy_version, &ctx, &hash);
    let posting_group_id = util::next_id(conn, "wm_trace_posting_group", "posting_group_id").await?;
    let qty_plain = plain_decimal(&qty_text(ctx.qty_micro));
    util::exec(
        conn,
        "INSERT INTO wm_trace_posting_group \
         (posting_group_id, tenant_id, command_id, source_doc_type, source_doc_id, source_doc_line_id, detail_version, \
          tx_type, material_id, valuation_group_id, quantity, amount, fingerprint, content_hash, source_hash, \
          policy_version, original_posting_group_id, status, created_at, updated_at) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS bigint), \
          $8, CAST($9 AS bigint), NULL, CAST($10 AS numeric), 0, $11, $12, $13, \
          CAST($14 AS bigint), NULL, 'PREPARED', now(), now())",
        &[
            util::opt(posting_group_id),
            util::opt(&auth.tenant_id),
            util::opt(&bo.command_id),
            util::opt(&bo.source_type),
            util::opt(bo.source_id),
            util::opt(bo.line_id),
            util::opt(bo.revision),
            util::opt(ctx.tx),
            util::opt(ctx.material_id),
            util::opt(&qty_plain),
            util::opt(&fingerprint),
            util::opt(&hash),
            util::opt(&ctx.source_hash),
            util::opt(bo.policy_version),
        ],
    )
    .await?;
    let mut sorted: Vec<&Value> = bo.items.iter().collect();
    sorted.sort_by_key(|item| item.get("identity_id").and_then(Value::as_i64).unwrap_or(0));
    for (index, item) in sorted.iter().enumerate() {
        let document_sn_id = util::next_id(conn, "wm_document_sn", "document_sn_id").await?;
        util::exec(
            conn,
            "INSERT INTO wm_document_sn \
             (document_sn_id, tenant_id, command_id, line_no, source_doc_type, source_doc_id, source_doc_line_id, \
              detail_version, identity_id, material_id, batch_id, source_stock_id, target_location_id, original_tx_id, \
              posting_group_id, quantity, created_at) \
             VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, CAST($6 AS bigint), CAST($7 AS bigint), \
              CAST($8 AS bigint), CAST($9 AS bigint), CAST($10 AS bigint), CAST($11 AS bigint), CAST($12 AS bigint), \
              CAST($13 AS bigint), CAST($14 AS bigint), CAST($15 AS bigint), 1, now())",
            &[
                util::opt(document_sn_id),
                util::opt(&auth.tenant_id),
                util::opt(&bo.command_id),
                util::opt((index as i64) + 1),
                util::opt(&bo.source_type),
                util::opt(bo.source_id),
                util::opt(bo.line_id),
                util::opt(bo.revision),
                item.get("identity_id").and_then(Value::as_i64).map(|v| v.to_string()),
                util::opt(ctx.material_id),
                item.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                item.get("source_stock_id").and_then(Value::as_i64).map(|v| v.to_string()),
                item.get("target_location_id").and_then(Value::as_i64).map(|v| v.to_string()),
                item.get("original_tx_id").and_then(Value::as_i64).map(|v| v.to_string()),
                util::opt(posting_group_id),
            ],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!(posting_group_id))))
}

pub async fn serial_selection_version(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    let source_type = strip_opt(q.source_doc_type.as_deref()).ok_or_else(|| util::bad(loc, "wm.serial_freeze_request_invalid"))?;
    let base_perm = source_base_perm(&source_type).ok_or_else(|| util::bad(loc, "wm.serial_source_unauthorized"))?;
    require_perm(&auth, &format!("{base_perm}:query"), loc).await?;
    let source_id = q.source_doc_id.unwrap_or(0);
    let line_id = q.line_id.unwrap_or(-1);
    if source_id <= 0 || line_id < 0 {
        return Err(util::bad(loc, "wm.serial_freeze_request_invalid"));
    }
    let mut conn = state.pool.acquire().await?;
    let ctx = load_source_ctx(&mut conn, &auth.tenant_id, &source_type, source_id, line_id, loc).await?;
    let (policy, _material) = load_material_policy(&mut conn, &auth.tenant_id, ctx.material_id, loc).await?;
    let mut revision = 1i64;
    if policy.stage == "STRICT" && policy.serial {
        let latest = util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT detail_version, status FROM wm_trace_posting_group \
             WHERE tenant_id = $1 AND source_doc_type = $2 AND source_doc_id = CAST($3 AS bigint) \
               AND source_doc_line_id = CAST($4 AS bigint) ORDER BY detail_version DESC LIMIT 1 FOR UPDATE) t",
            &[
                util::opt(&auth.tenant_id),
                util::opt(&source_type),
                util::opt(source_id),
                util::opt(line_id),
            ],
        )
        .await?;
        if let Some(group) = latest {
            let detail_version = group.get("detail_version").and_then(Value::as_i64).unwrap_or(0);
            revision = detail_version + if group.get("status").and_then(Value::as_str) == Some("POSTED") { 1 } else { 0 };
        }
    }
    Ok(Json(ApiEnvelope::ok(json!({
        "detail_version": ctx.source_hash,
        "policy": {
            "batch_managed": policy.batch,
            "serial_managed": policy.serial,
            "allow_mixed_lot": policy.mixed,
            "version": policy.version,
            "stage": policy.stage,
        },
        "revision": revision,
    }))))
}

// ---------------------------------------------------------------------------
// 三、追溯授权 WmTraceAuthorizationController（3）
// ---------------------------------------------------------------------------

async fn verify_mes_work_order(
    conn: &mut PgConnection,
    tenant: &str,
    erp_wo_id: Option<i64>,
    mes_wo_id: Option<i64>,
    loc: Locale,
) -> Result<(i64, i64), ApiError> {
    let (Some(erp), Some(mes)) = (erp_wo_id, mes_wo_id) else {
        return Err(util::bad(loc, "wm.trace_mes_identity_invalid"));
    };
    if erp <= 0 || mes <= 0 {
        return Err(util::bad(loc, "wm.trace_mes_identity_invalid"));
    }
    let count = util::scalar(
        conn,
        "SELECT COUNT(*)::text FROM pro_work_order WHERE tenant_id = $1 AND mes_wo_id = CAST($2 AS bigint) \
         AND erp_wo_id = CAST($3 AS bigint) AND del_flag = '0' \
         AND wo_status IN ('RELEASED', 'IN_PROGRESS', 'PARTIAL_COMPLETED')",
        &[util::opt(tenant), util::opt(mes), util::opt(erp)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    if count != "1" {
        return Err(util::bad(loc, "wm.trace_mes_reference_invalid"));
    }
    Ok((erp, mes))
}

async fn resolve_batch_rule(
    conn: &mut PgConnection,
    tenant: &str,
    material: &Value,
    loc: Locale,
) -> Result<RuleDef, ApiError> {
    let mut rule_id = material.get("batch_rule_id").and_then(Value::as_i64);
    if rule_id.is_none() {
        rule_id = util::scalar(
            conn,
            "SELECT rule_id::text FROM bd_trace_number_default WHERE tenant_id = $1 AND rule_type = 'BATCH_NO'",
            &[util::opt(tenant)],
        )
        .await?
        .and_then(|v| v.parse::<i64>().ok());
        if rule_id.is_none() {
            return Err(util::bad(loc, "wm.batch_default_rule_missing"));
        }
    }
    let rule_row = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, prefix, date_format, seq_length, seq_cycle, \
         check_digit_rule, rule_version FROM bd_serial_number_rule \
         WHERE tenant_id = $1 AND rule_id = CAST($2 AS bigint) AND rule_type = 'BATCH_NO' \
           AND status = 'ACTIVE' AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(tenant), util::opt(rule_id.unwrap_or(0))],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.sn_rule_not_active"))?;
    let rule = RuleDef::from_row(&rule_row, loc)?;
    rule.validate(loc)?;
    Ok(rule)
}

pub async fn trace_production_lot_post(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:productionrecpt:add", loc).await?;
    let erp_wo_id = int_of(&body, "erp_wo_id");
    let mes_wo_id = int_of(&body, "mes_wo_id");
    let command_id = txt(&body, "command_id").unwrap_or_default();
    if command_id.trim().is_empty() || command_id.len() > 128 {
        return Err(util::bad(loc, "wm.trace_command_invalid"));
    }
    let lot_micro = body
        .get("lotQuantity")
        .or_else(|| body.get("lot_quantity"))
        .and_then(util::parse_qty);
    let lot_quantity_provided = body
        .get("lotQuantity")
        .or_else(|| body.get("lot_quantity"))
        .map(|v| !v.is_null())
        .unwrap_or(false);
    if lot_quantity_provided && lot_micro.unwrap_or(0) <= 0 {
        return Err(util::bad(loc, "wm.trace_lot_quantity_invalid"));
    }
    let warehouse_id = int_of(&body, "warehouse_id").unwrap_or(0);
    let location_id = int_of(&body, "location_id").filter(|v| *v > 0);
    let policy_version = int_of(&body, "policy_version").unwrap_or(0);
    if warehouse_id <= 0 || policy_version < 1 {
        return Err(util::bad(loc, "wm.trace_command_invalid"));
    }
    let mut pre = state.pool.acquire().await?;
    verify_mes_work_order(&mut pre, &auth.tenant_id, erp_wo_id, mes_wo_id, loc).await?;
    drop(pre);
    let (erp, mes) = (erp_wo_id.unwrap_or(0), mes_wo_id.unwrap_or(0));
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, plan_id, material_id, material_code, material_name, \
         material_spec, planned_qty::text AS planned_qty, wo_status, backflush_flag FROM prd_work_order \
         WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(erp)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.work_order_not_found"))?;
    let wo_id = wo.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    let material_id = wo.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let planned_micro = micro_of(wo.get("planned_qty"));
    let lot_qty = if lot_quantity_provided {
        lot_micro.unwrap_or(0)
    } else {
        planned_micro
    };
    if planned_micro <= 0 || lot_qty <= 0 || lot_qty > planned_micro {
        return Err(util::bad(loc, "wm.trace_lot_quantity_invalid"));
    }
    let lot_plain = plain_decimal(&qty_text(lot_qty));
    let base_fp = fp(&[
        Some(command_id.clone()),
        Some(wo_id.to_string()),
        Some(mes.to_string()),
        Some(warehouse_id.to_string()),
        location_id.map(|v| v.to_string()),
        Some(policy_version.to_string()),
    ]);
    let fingerprint = if lot_quantity_provided {
        fp(&[Some(base_fp.clone()), Some(lot_plain.clone())])
    } else {
        base_fp.clone()
    };
    let prior_events = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT event_id, tenant_id, source_module, aggregate_type, aggregate_id, \
         aggregate_version, event_type, payload, content_hash, status FROM wm_trace_outbox \
         WHERE tenant_id = $1 AND event_type = 'ERP_PRODUCTION_LOT_AUTHORIZED' AND aggregate_type = 'PRODUCTION_LOT' \
         ORDER BY aggregate_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    for old in &prior_events {
        let Some((text, payload)) = outbox_payload(old) else { continue };
        if payload.get("commandId").and_then(Value::as_str) != Some(command_id.as_str()) {
            continue;
        }
        let batch_id = payload_i64(&payload, "erpBatchId").unwrap_or(0);
        let hash_ok = old
            .get("content_hash")
            .and_then(Value::as_str)
            .map(|v| v.trim_end() == sha_hex(&text))
            .unwrap_or(false);
        let legacy_fp = fp(&[
            Some(command_id.clone()),
            Some(wo_id.to_string()),
            Some(mes.to_string()),
            Some(warehouse_id.to_string()),
            location_id.map(|v| v.to_string()),
            Some(policy_version.to_string()),
        ]);
        let fp_ok = payload
            .get("fingerprint")
            .and_then(Value::as_str)
            .map(|stored| {
                stored == fingerprint.as_str() || (!lot_quantity_provided && stored == legacy_fp.as_str())
            })
            .unwrap_or(false);
        let target_ok = batch_id > 0
            && hash_ok
            && payload.get("sourceType").and_then(Value::as_str) == Some("PRODUCTION_OUTPUT")
            && payload_i64(&payload, "sourceId") == Some(wo_id)
            && payload_i64(&payload, "erpWoId") == Some(wo_id)
            && payload_i64(&payload, "mesWoId") == Some(mes)
            && payload_i64(&payload, "materialId") == Some(material_id)
            && payload_i64(&payload, "warehouseId") == Some(warehouse_id)
            && payload_i64(&payload, "locationId") == location_id
            && payload_i64(&payload, "policyVersion") == Some(policy_version);
        if !(target_ok && fp_ok) || payload_micro(&payload, "quantity") != lot_qty {
            return Err(util::bad(loc, "wm.trace_original_lot_mismatch"));
        }
        let batch_code = util::scalar(
            conn,
            "SELECT batch_code FROM wm_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND del_flag = '0'",
            &[util::opt(&auth.tenant_id), util::opt(batch_id)],
        )
        .await?;
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(json!({
            "source_id": wo_id,
            "event_id": old.get("event_id").and_then(Value::as_str),
            "erp_batch_id": batch_id,
            "content_hash": old.get("content_hash").and_then(Value::as_str).map(|v| v.trim_end()),
            "batch_code": batch_code,
        }))));
    }
    let wo_status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
    if !matches!(wo_status, "RELEASED" | "IN_PROGRESS" | "PARTIAL_COMPLETED") {
        return Err(util::bad(loc, "wm.trace_wo_status_invalid"));
    }
    let (policy, material) = load_material_policy(conn, &auth.tenant_id, material_id, loc).await?;
    if !policy.batch || policy.version != policy_version {
        return Err(util::bad(loc, "wm.trace_policy_changed"));
    }
    let mut assigned: i128 = 0;
    for old in &prior_events {
        let Some((_text, payload)) = outbox_payload(old) else { continue };
        if payload_i64(&payload, "erpWoId") != Some(wo_id) {
            continue;
        }
        if !lot_quantity_provided && !policy.serial {
            let batch_id = payload_i64(&payload, "erpBatchId").unwrap_or(0);
            let batch_code = util::scalar(
                conn,
                "SELECT batch_code FROM wm_batch WHERE tenant_id = $1 AND batch_id = CAST($2 AS bigint) AND del_flag = '0'",
                &[util::opt(&auth.tenant_id), util::opt(batch_id)],
            )
            .await?;
            tx.commit().await?;
            return Ok(Json(ApiEnvelope::ok(json!({
                "source_id": wo_id,
                "event_id": old.get("event_id").and_then(Value::as_str),
                "erp_batch_id": batch_id,
                "content_hash": old.get("content_hash").and_then(Value::as_str).map(|v| v.trim_end()),
                "batch_code": batch_code,
            }))));
        }
        let same_target = payload_i64(&payload, "mesWoId") == Some(mes)
            && payload_i64(&payload, "warehouseId") == Some(warehouse_id)
            && payload_i64(&payload, "locationId") == location_id;
        if !same_target {
            return Err(util::bad(loc, "wm.trace_lot_target_frozen"));
        }
        let recorded = payload_micro(&payload, "quantity");
        if recorded <= 0 {
            return Err(util::bad(loc, "wm.trace_lot_quantity_missing"));
        }
        assigned += recorded;
    }
    if assigned + lot_qty > planned_micro {
        return Err(util::bad(loc, "wm.trace_lot_exceeds_planned"));
    }
    let warehouse = warehouse_info(conn, &auth.tenant_id, warehouse_id, loc).await?;
    if let Some(lid) = location_id {
        let loc_ok = util::scalar(
            conn,
            "SELECT location_id::text FROM wm_storage_location WHERE tenant_id = $1 AND warehouse_id = CAST($2 AS bigint) \
             AND location_id = CAST($3 AS bigint) AND del_flag = '0' AND enable_flag = 1",
            &[util::opt(&auth.tenant_id), util::opt(warehouse_id), util::opt(lid)],
        )
        .await?;
        if loc_ok.is_none() {
            return Err(util::bad(loc, "wm.trace_location_invalid"));
        }
    }
    let rule = resolve_batch_rule(conn, &auth.tenant_id, &material, loc).await?;
    let date = shanghai_date();
    let cycle = rule.cycle(date);
    let batch_code = next_sequence_value(conn, &auth.tenant_id, &rule, date, "BATCH", &cycle, true, loc).await?;
    let batch_id = util::next_id(conn, "wm_batch", "batch_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_batch \
         (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, warehouse_id, \
          warehouse_code, warehouse_name, production_date, quantity, received_qty, issued_qty, status, source_doc_type, \
          source_doc_id, source_doc_no, rule_id, rule_version, create_by, create_time, del_flag) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), $5, $6, $7, CAST($8 AS bigint), \
          $9, $10, CAST($11 AS date), CAST($12 AS numeric), 0, 0, 'ACTIVE', 'PRD_WORK_ORDER', \
          CAST($13 AS bigint), $14, CAST($15 AS bigint), CAST($16 AS bigint), CAST($17 AS bigint), now(), '0')",
        &[
            util::opt(batch_id),
            util::opt(&auth.tenant_id),
            util::opt(&batch_code),
            util::opt(material_id),
            material.get("material_code").and_then(Value::as_str).map(str::to_string),
            material.get("material_name").and_then(Value::as_str).map(str::to_string),
            material.get("material_spec").and_then(Value::as_str).map(str::to_string),
            util::opt(warehouse_id),
            warehouse.get("warehouse_code").and_then(Value::as_str).map(str::to_string),
            warehouse.get("warehouse_name").and_then(Value::as_str).map(str::to_string),
            util::opt(date.format("%Y-%m-%d").to_string()),
            util::opt(&lot_plain),
            util::opt(wo_id),
            util::opt(wo.get("wo_no").and_then(Value::as_str).unwrap_or("")),
            material.get("batch_rule_id").and_then(Value::as_i64).map(|v| v.to_string()),
            util::opt(rule.version),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let payload = json!({
        "sourceType": "PRODUCTION_OUTPUT",
        "sourceId": wo_id.to_string(),
        "sourceLineId": batch_id.to_string(),
        "erpWoId": wo_id.to_string(),
        "mesWoId": mes.to_string(),
        "erpBatchId": batch_id.to_string(),
        "materialId": material_id.to_string(),
        "quantity": lot_plain,
        "commandId": command_id,
        "fingerprint": fingerprint,
        "warehouseId": warehouse_id.to_string(),
        "locationId": location_id.map(|v| v.to_string()),
        "policyVersion": policy_version.to_string(),
    });
    let payload_text = payload.to_string();
    let content_hash = sha_hex(&payload_text);
    let event_id = format!("ERP-LOT-{batch_id}");
    util::exec(
        conn,
        "INSERT INTO wm_trace_outbox \
         (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, \
          payload, content_hash, status, attempts, created_at, updated_at) \
         VALUES ($1, $2, 'ERP', 'PRODUCTION_LOT', CAST($3 AS bigint), 1, 'ERP_PRODUCTION_LOT_AUTHORIZED', 1, \
          $4, $5, 'PENDING', 0, now(), now())",
        &[
            util::opt(&event_id),
            util::opt(&auth.tenant_id),
            util::opt(batch_id),
            util::opt(&payload_text),
            util::opt(&content_hash),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "source_id": wo_id,
        "event_id": event_id,
        "erp_batch_id": batch_id,
        "content_hash": content_hash,
        "batch_code": batch_code,
    }))))
}

pub async fn trace_production_lots_get(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:productionrecpt:add", loc).await?;
    let mut conn = state.pool.acquire().await?;
    let (erp_wo, mes_wo) = verify_mes_work_order(&mut conn, &auth.tenant_id, q.erp_wo_id, q.mes_wo_id, loc).await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT o.event_id, o.tenant_id, o.source_module, o.aggregate_type, o.aggregate_id, \
         o.event_type, o.payload, o.content_hash, b.batch_code FROM wm_batch b \
         JOIN wm_trace_outbox o ON o.tenant_id = b.tenant_id AND o.aggregate_id = b.batch_id \
           AND o.aggregate_type = 'PRODUCTION_LOT' AND o.event_type = 'ERP_PRODUCTION_LOT_AUTHORIZED' \
           AND o.source_module = 'ERP' \
         WHERE b.tenant_id = $1 AND b.source_doc_type = 'PRD_WORK_ORDER' AND b.source_doc_id = CAST($2 AS bigint) \
           AND b.del_flag = '0' ORDER BY b.batch_id) t",
        &[util::opt(&auth.tenant_id), util::opt(erp_wo)],
    )
    .await?;
    let mut lots = Vec::new();
    for row in &rows {
        let Some((text, payload)) = outbox_payload(row) else {
            return Err(util::bad(loc, "wm.trace_lot_source_invalid"));
        };
        let hash_ok = row
            .get("content_hash")
            .and_then(Value::as_str)
            .map(|v| v.trim_end() == sha_hex(&text))
            .unwrap_or(false);
        let batch_id = row.get("aggregate_id").and_then(Value::as_i64).unwrap_or(0);
        let qty_micro = payload
            .get("quantity")
            .map(|v| match v {
                Value::String(s) => util::parse_scaled(s.trim(), 6).unwrap_or(0),
                Value::Number(n) => util::parse_scaled(&n.to_string(), 6).unwrap_or(0),
                _ => 0,
            })
            .unwrap_or(0);
        let ok = hash_ok
            && payload.get("sourceType").and_then(Value::as_str) == Some("PRODUCTION_OUTPUT")
            && payload_i64(&payload, "erpWoId") == Some(erp_wo)
            && payload_i64(&payload, "mesWoId") == Some(mes_wo)
            && payload_i64(&payload, "erpBatchId") == Some(batch_id)
            && qty_micro > 0;
        if !ok {
            return Err(util::bad(loc, "wm.trace_lot_source_invalid"));
        }
        lots.push(json!({
            "event_id": row.get("event_id").and_then(Value::as_str),
            "erp_batch_id": batch_id.to_string(),
            "batch_code": row.get("batch_code").and_then(Value::as_str),
            "quantity": plain_decimal(&qty_text(qty_micro)),
        }));
    }
    Ok(Json(ApiEnvelope::ok(Value::Array(lots))))
}

pub async fn trace_backflush_reserve(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:productionissue:edit", loc).await?;
    let erp_wo_id = int_of(&body, "erp_wo_id");
    let mes_wo_id = int_of(&body, "mes_wo_id");
    let command_id = txt(&body, "command_id").unwrap_or_default();
    if command_id.trim().is_empty() || command_id.len() > 128 {
        return Err(util::bad(loc, "wm.trace_command_invalid"));
    }
    let warehouse_id = int_of(&body, "warehouse_id").unwrap_or(0);
    let location_id = int_of(&body, "location_id").filter(|v| *v > 0);
    let policy_version = int_of(&body, "policy_version").unwrap_or(0);
    let material_id = int_of(&body, "material_id").unwrap_or(0);
    let requirement_detail_id = int_of(&body, "requirement_detail_id").unwrap_or(0);
    let selections_raw = body
        .get("selections")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut pre = state.pool.acquire().await?;
    verify_mes_work_order(&mut pre, &auth.tenant_id, erp_wo_id, mes_wo_id, loc).await?;
    drop(pre);
    let (erp, mes) = (erp_wo_id.unwrap_or(0), mes_wo_id.unwrap_or(0));
    let mut picks: Vec<Value> = Vec::new();
    for selection in &selections_raw {
        let source_stock_id = int_of(selection, "source_stock_id").unwrap_or(0);
        let identity_id = int_of(selection, "identity_id").filter(|v| *v > 0);
        let erp_batch_id = int_of(selection, "erp_batch_id").filter(|v| *v > 0);
        let qty = selection.get("quantity").and_then(util::parse_qty).unwrap_or(0);
        if source_stock_id <= 0 || qty <= 0 || qty % 100 != 0 {
            return Err(util::bad(loc, "wm.backflush_selection_invalid"));
        }
        picks.push(json!({
            "source_stock_id": source_stock_id,
            "identity_id": identity_id,
            "erp_batch_id": erp_batch_id,
            "quantity": qty as i64,
        }));
    }
    if picks.is_empty() || material_id <= 0 || requirement_detail_id <= 0 {
        return Err(util::bad(loc, "wm.backflush_selection_required"));
    }
    picks.sort_by_key(|p| p.get("source_stock_id").and_then(Value::as_i64).unwrap_or(0));
    let picks_plain: Vec<Option<String>> = picks
        .iter()
        .map(|p| {
            Some(format!(
                "{}|{}|{}|{}",
                p.get("source_stock_id").and_then(Value::as_i64).unwrap_or(0),
                p.get("identity_id").and_then(Value::as_i64).map(|v| v.to_string()).unwrap_or_else(|| "-".to_string()),
                p.get("erp_batch_id").and_then(Value::as_i64).map(|v| v.to_string()).unwrap_or_else(|| "-".to_string()),
                plain_decimal(&qty_text(p.get("quantity").and_then(Value::as_i64).unwrap_or(0) as i128))
            ))
        })
        .collect();
    let content_hash = fp(&[
        Some(erp.to_string()),
        Some(mes.to_string()),
        Some(requirement_detail_id.to_string()),
        Some(material_id.to_string()),
        Some(policy_version.to_string()),
        Some(Value::Array(picks_plain.iter().map(|p| json!(p)).collect()).to_string()),
    ]);
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    let wo = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, plan_id, material_id, wo_status, backflush_flag, planned_qty::text AS planned_qty \
         FROM prd_work_order WHERE tenant_id = $1 AND wo_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(erp)],
    )
    .await?
    .ok_or_else(|| util::not_found(loc, "wm.work_order_not_found"))?;
    let wo_id = wo.get("wo_id").and_then(Value::as_i64).unwrap_or(0);
    let wo_status = wo.get("wo_status").and_then(Value::as_str).unwrap_or("");
    if wo_status != "RELEASED" && wo_status != "IN_PROGRESS" {
        return Err(util::bad(loc, "wm.backflush_wo_status_invalid"));
    }
    if wo.get("backflush_flag").and_then(Value::as_i64) != Some(1) {
        return Err(util::bad(loc, "wm.backflush_not_backflush_wo"));
    }
    let plan_id = wo.get("plan_id").and_then(Value::as_i64).unwrap_or(0);
    let requirement = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT d.detail_id, d.required_quantity::text AS required_quantity, \
         d.issued_quantity::text AS issued_quantity FROM prd_material_requirement_detail d \
         JOIN prd_material_requirement h ON h.tenant_id = d.tenant_id AND h.requirement_id = d.requirement_id \
         WHERE d.tenant_id = $1 AND d.detail_id = CAST($2 AS bigint) AND h.plan_id = CAST($3 AS bigint) \
           AND d.material_id = CAST($4 AS bigint) AND d.backflush_flag = 1 AND d.del_flag = '0' AND h.del_flag = '0' \
         FOR UPDATE OF d) t",
        &[
            util::opt(&auth.tenant_id),
            util::opt(requirement_detail_id),
            util::opt(plan_id),
            util::opt(material_id),
        ],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.backflush_requirement_missing"))?;
    let (policy, _material) = load_material_policy(conn, &auth.tenant_id, material_id, loc).await?;
    if policy.stage != "STRICT" || !(policy.batch || policy.serial) || policy.version != policy_version {
        return Err(util::bad(loc, "wm.backflush_policy_invalid"));
    }
    let prior = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT reservation_id, content_hash FROM wm_trace_material_reservation \
         WHERE tenant_id = $1 AND command_id = $2 FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(&command_id)],
    )
    .await?;
    if let Some(reservation) = prior {
        if reservation.get("content_hash").and_then(Value::as_str).map(|v| v.trim_end()) != Some(content_hash.as_str()) {
            return Err(util::bad(loc, "wm.backflush_command_changed"));
        }
        let reservation_id = reservation.get("reservation_id").and_then(Value::as_i64).unwrap_or(0);
        let lines = util::rows(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT reservation_line_id, erp_batch_id FROM wm_trace_material_reservation_line \
             WHERE tenant_id = $1 AND reservation_id = CAST($2 AS bigint) ORDER BY line_no) t",
            &[util::opt(&auth.tenant_id), util::opt(reservation_id)],
        )
        .await?;
        let result: Vec<Value> = lines
            .iter()
            .map(|line| {
                let line_id = line.get("reservation_line_id").and_then(Value::as_i64).unwrap_or(0);
                json!({
                    "source_id": reservation_id,
                    "event_id": format!("ERP-RESERVE-{line_id}"),
                    "erp_batch_id": line.get("erp_batch_id").and_then(Value::as_i64),
                    "content_hash": null,
                })
            })
            .collect();
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(Value::Array(result))));
    }
    let total: i128 = picks
        .iter()
        .map(|p| p.get("quantity").and_then(Value::as_i64).unwrap_or(0) as i128)
        .sum();
    if total <= 0 {
        return Err(util::bad(loc, "wm.backflush_total_invalid"));
    }
    let open = util::scalar(
        conn,
        "SELECT COALESCE(SUM(quantity), 0)::text FROM wm_trace_material_reservation \
         WHERE tenant_id = $1 AND requirement_detail_id = CAST($2 AS bigint) AND status = 'RESERVED'",
        &[util::opt(&auth.tenant_id), util::opt(requirement_detail_id)],
    )
    .await?
    .and_then(|v| util::parse_scaled(&v, 6))
    .unwrap_or(0);
    let required = util::parse_scaled(
        requirement.get("required_quantity").and_then(Value::as_str).unwrap_or("0"),
        6,
    )
    .unwrap_or(0);
    let issued = util::parse_scaled(
        requirement.get("issued_quantity").and_then(Value::as_str).unwrap_or("0"),
        6,
    )
    .unwrap_or(0);
    if total + open > required - issued {
        return Err(util::bad(loc, "wm.backflush_exceeds_requirement"));
    }
    let reservation_id = util::next_id(conn, "wm_trace_material_reservation", "reservation_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_trace_material_reservation \
         (reservation_id, tenant_id, command_id, erp_wo_id, mes_wo_id, requirement_detail_id, material_id, \
          policy_version, quantity, content_hash, status) \
         VALUES (CAST($1 AS bigint), $2, $3, CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS bigint), \
          CAST($8 AS bigint), CAST($9 AS numeric), $10, 'RESERVED')",
        &[
            util::opt(reservation_id),
            util::opt(&auth.tenant_id),
            util::opt(&command_id),
            util::opt(wo_id),
            util::opt(mes),
            util::opt(requirement_detail_id),
            util::opt(material_id),
            util::opt(policy_version),
            util::opt(qty_text(total)),
            util::opt(&content_hash),
        ],
    )
    .await?;
    let mut seen_stocks: HashSet<i64> = HashSet::new();
    let mut authorizations: Vec<Value> = Vec::new();
    for (index, pick) in picks.iter().enumerate() {
        let stock_id = pick.get("source_stock_id").and_then(Value::as_i64).unwrap_or(0);
        if !seen_stocks.insert(stock_id) {
            return Err(util::bad(loc, "wm.backflush_stock_duplicate"));
        }
        let qty = pick.get("quantity").and_then(Value::as_i64).unwrap_or(0) as i128;
        let identity_id = pick.get("identity_id").and_then(Value::as_i64);
        let erp_batch_id = pick.get("erp_batch_id").and_then(Value::as_i64);
        let stock = util::one(
            conn,
            "SELECT row_to_json(t)::text FROM (SELECT stock_id, material_id, batch_id, sn_id, warehouse_id, location_id, \
             COALESCE(stock_quantity, 0)::text AS stock_qty, COALESCE(reserved_quantity, 0)::text AS reserved_qty, \
             COALESCE(frozen_flag, 0) AS frozen_flag, COALESCE(del_flag, '0') AS del_flag, \
             COALESCE(tracking_version, 1) AS tracking_version, COALESCE(version, 0) AS version, \
             COALESCE(valuation_group_id, 0) AS valuation_group_id \
             FROM wm_material_stock WHERE tenant_id = $1 AND stock_id = CAST($2 AS bigint) FOR UPDATE) t",
            &[util::opt(&auth.tenant_id), util::opt(stock_id)],
        )
        .await?
        .ok_or_else(|| util::not_found(loc, "wm.backflush_stock_mismatch"))?;
        let stock_match = stock.get("del_flag").and_then(Value::as_str) == Some("0")
            && stock.get("material_id").and_then(Value::as_i64) == Some(material_id)
            && stock.get("batch_id").and_then(Value::as_i64) == erp_batch_id
            && stock.get("sn_id").and_then(Value::as_i64) == identity_id
            && stock.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0) == 0;
        if !stock_match {
            return Err(util::bad(loc, "wm.backflush_stock_mismatch"));
        }
        let in_range = stock.get("warehouse_id").and_then(Value::as_i64) == Some(warehouse_id)
            && stock.get("location_id").and_then(Value::as_i64) == location_id;
        if !in_range {
            return Err(util::bad(loc, "wm.backflush_stock_range"));
        }
        let stock_qty = micro_of(stock.get("stock_qty"));
        let reserved = micro_of(stock.get("reserved_qty"));
        if policy.serial {
            let identity = util::one(
                conn,
                "SELECT row_to_json(t)::text FROM (SELECT sn_id, material_id, status FROM wm_sn \
                 WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
                &[util::opt(&auth.tenant_id), identity_id.map(|v| v.to_string())],
            )
            .await?;
            let positive = match identity_id {
                Some(sn) => util::scalar(
                    conn,
                    "SELECT COUNT(*)::text FROM wm_material_stock WHERE tenant_id = $1 AND sn_id = CAST($2 AS bigint) \
                     AND del_flag = '0' AND COALESCE(stock_quantity, 0) > 0",
                    &[util::opt(&auth.tenant_id), util::opt(sn)],
                )
                .await?
                .unwrap_or_else(|| "0".to_string()),
                None => "0".to_string(),
            };
            let identity_ok = identity
                .as_ref()
                .map(|row| {
                    row.get("material_id").and_then(Value::as_i64) == Some(material_id)
                        && row.get("status").and_then(Value::as_str) == Some("IN_STOCK")
                })
                .unwrap_or(false)
                && positive == "1";
            if !identity_ok {
                return Err(util::bad(loc, "wm.backflush_serial_identity_invalid"));
            }
            if stock.get("tracking_version").and_then(Value::as_i64).unwrap_or(1) < 2
                || qty != 1_000_000
                || stock_qty != 1_000_000
                || reserved != 0
            {
                return Err(util::bad(loc, "wm.backflush_serial_stock_invalid"));
            }
        }
        if policy.batch && erp_batch_id.is_none() {
            return Err(util::bad(loc, "wm.backflush_batch_required"));
        }
        let version = stock.get("version").and_then(Value::as_i64).unwrap_or(0);
        let updated = util::exec(
            conn,
            "UPDATE wm_material_stock SET reserved_quantity = COALESCE(reserved_quantity, 0) + CAST($2 AS numeric), \
             version = COALESCE(version, 0) + 1, update_time = now() \
             WHERE tenant_id = $1 AND stock_id = CAST($3 AS bigint) AND COALESCE(version, 0) = CAST($4 AS integer) \
               AND COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0) >= CAST($2 AS numeric) \
               AND COALESCE(frozen_flag, 0) = 0 AND del_flag = '0'",
            &[
                util::opt(&auth.tenant_id),
                util::opt(qty_text(qty)),
                util::opt(stock_id),
                util::opt(version),
            ],
        )
        .await?;
        if updated != 1 {
            return Err(util::bad(loc, "wm.backflush_stock_conflict"));
        }
        let line_id = util::next_id(conn, "wm_trace_material_reservation_line", "reservation_line_id").await?;
        let valuation_group = stock.get("valuation_group_id").and_then(Value::as_i64).filter(|v| *v > 0);
        util::exec(
            conn,
            "INSERT INTO wm_trace_material_reservation_line \
             (reservation_line_id, tenant_id, reservation_id, line_no, source_stock_id, identity_id, erp_batch_id, \
              valuation_group_id, quantity, consumed_quantity, version) \
             VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), CAST($5 AS bigint), \
              CAST($6 AS bigint), CAST($7 AS bigint), CAST($8 AS bigint), CAST($9 AS numeric), 0, 1)",
            &[
                util::opt(line_id),
                util::opt(&auth.tenant_id),
                util::opt(reservation_id),
                util::opt((index as i64) + 1),
                util::opt(stock_id),
                stock.get("sn_id").and_then(Value::as_i64).map(|v| v.to_string()),
                stock.get("batch_id").and_then(Value::as_i64).map(|v| v.to_string()),
                valuation_group.map(|v| v.to_string()),
                util::opt(qty_text(qty)),
            ],
        )
        .await?;
        let source_payload = json!({
            "sourceType": "BACKFLUSH_RESERVATION",
            "sourceId": reservation_id.to_string(),
            "sourceLineId": line_id.to_string(),
            "erpWoId": wo_id.to_string(),
            "mesWoId": mes.to_string(),
            "materialId": material_id.to_string(),
            "erpBatchId": erp_batch_id.map(|v| v.to_string()),
            "quantity": plain_decimal(&qty_text(qty)),
            "reservationId": reservation_id.to_string(),
            "reservationLineId": line_id.to_string(),
            "sourceStockId": stock_id.to_string(),
            "identityId": identity_id.map(|v| v.to_string()),
            "backflushFlag": 1,
            "contentHash": content_hash,
        });
        let payload_text = source_payload.to_string();
        let event_hash = sha_hex(&payload_text);
        let event_id = format!("ERP-RESERVE-{line_id}");
        util::exec(
            conn,
            "INSERT INTO wm_trace_outbox \
             (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, \
              payload, content_hash, status, attempts, created_at, updated_at) \
             VALUES ($1, $2, 'ERP', 'MATERIAL_RESERVATION_LINE', CAST($3 AS bigint), 1, \
              'ERP_BACKFLUSH_ALLOCATION_AUTHORIZED', 1, $4, $5, 'PENDING', 0, now(), now())",
            &[
                util::opt(&event_id),
                util::opt(&auth.tenant_id),
                util::opt(line_id),
                util::opt(&payload_text),
                util::opt(&event_hash),
            ],
        )
        .await?;
        authorizations.push(json!({
            "source_id": reservation_id,
            "event_id": event_id,
            "erp_batch_id": stock.get("batch_id").and_then(Value::as_i64),
            "content_hash": null,
        }));
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(Value::Array(authorizations))))
}

// ---------------------------------------------------------------------------
// 四、收货金额更正 WmReceiptAmountCorrectionController（2）
// ---------------------------------------------------------------------------

const AMOUNT_CORRECTION_TYPE: &str = "RECEIPT_TX_AMOUNT_CORRECTION_V1";

fn format_scale4_from_micro(value: i128) -> String {
    let scaled = (value + 50) / 100; // 6 位微单位 → 4 位（四舍五入）
    let sign = if scaled < 0 { "-" } else { "" };
    let abs = scaled.abs();
    format!("{sign}{}.{:04}", abs / 10_000, abs % 10_000)
}

fn format_scale6_from_micro(value: i128) -> String {
    qty_text(value)
}

/// 将数量/成本 6 位微单位乘积四舍五入为 4 位金额微单位（×10^4）。
fn amount4_from_product(qty_micro: i128, unit_cost_micro: i128) -> i128 {
    let product = qty_micro * unit_cost_micro; // 10^12 单位
    (product + 50_000_000) / 100_000_000
}

fn format_amount4(amount4: i128) -> String {
    let sign = if amount4 < 0 { "-" } else { "" };
    let abs = amount4.abs();
    format!("{sign}{}.{:04}", abs / 10_000, abs % 10_000)
}

fn parse_amount4_micro(text: &str) -> i128 {
    util::parse_scaled(text.trim(), 6).unwrap_or(0)
}

fn dimension_json(row: &Value) -> [Option<i64>; 5] {
    let get = |key: &str| row.get(key).and_then(Value::as_i64);
    [get("warehouse_id"), get("area_id"), get("location_id"), get("batch_id"), get("sn_id")]
}

fn correction_view(row: &Value, loc: Locale) -> Result<Value, ApiError> {
    if row.get("tenant_id").and_then(Value::as_str).map(|v| v.is_empty()).unwrap_or(true)
        || row.get("related_tx_id").and_then(Value::as_i64).unwrap_or(0) <= 0
    {
        return Err(util::bad(loc, "wm.amount_correction_identity_invalid"));
    }
    Ok(row.clone())
}

async fn read_correction(
    conn: &mut PgConnection,
    tenant: &str,
    tx_id: i64,
) -> Result<Option<Value>, sqlx::Error> {
    util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_receipt_amount_correction \
         WHERE tenant_id = $1 AND related_tx_id = CAST($2 AS bigint)) t",
        &[util::opt(tenant), util::opt(tx_id)],
    )
    .await
}

pub async fn receipt_amount_correction_read(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Path(tx_id): Path<i64>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:receive:amountCorrection", loc).await?;
    if tx_id <= 0 {
        return Err(util::bad(loc, "wm.amount_correction_tx_invalid"));
    }
    let mut conn = state.pool.acquire().await?;
    let row = read_correction(&mut conn, &auth.tenant_id, tx_id)
        .await?
        .map(|r| correction_view(&r, loc))
        .transpose()?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn receipt_amount_correction_create(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    Query(q): Query<TraceQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let loc = locale::resolve(&headers, q.lang.as_deref());
    require_perm(&auth, "wm:receive:amountCorrection", loc).await?;
    if let Some(obj) = body.as_object() {
        for key in obj.keys() {
            if key != "txId" && key != "tx_id" && key != "reason" {
                return Err(util::bad(loc, "wm.amount_correction_only_fields"));
            }
        }
    }
    let tx_id = int_of(&body, "tx_id").unwrap_or(0);
    let reason_raw = txt(&body, "reason").unwrap_or_default();
    if tx_id <= 0 || reason_raw.trim().is_empty() {
        return Err(util::bad(loc, "wm.amount_correction_request_invalid"));
    }
    let reason = reason_raw.trim().to_string();
    if reason.chars().count() > 500 {
        return Err(util::bad(loc, "wm.amount_correction_reason_invalid"));
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await?;
    let conn = &mut *tx;
    let original = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_material_stock_tx \
         WHERE tenant_id = $1 AND tx_id = CAST($2 AS bigint) AND COALESCE(del_flag, '0') = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(tx_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.amount_correction_original_missing"))?;
    let material_id = original.get("material_id").and_then(Value::as_i64).unwrap_or(0);
    let stock_id = original.get("material_stock_id").and_then(Value::as_i64).unwrap_or(0);
    let receive_id = original.get("source_doc_id").and_then(Value::as_i64).unwrap_or(0);
    let receive_line_id = original.get("source_doc_line_id").and_then(Value::as_i64).unwrap_or(0);
    if material_id <= 0 || stock_id <= 0 || receive_id <= 0 || receive_line_id <= 0 {
        return Err(util::bad(loc, "wm.amount_correction_original_missing"));
    }
    let head = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_material_receive \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.amount_correction_receive_invalid"))?;
    let order_id = head.get("pur_id").and_then(Value::as_i64).unwrap_or(0);
    if order_id <= 0 || head.get("status").and_then(Value::as_str) != Some("FINISHED") {
        return Err(util::bad(loc, "wm.amount_correction_receive_invalid"));
    }
    let line = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_material_receive_line \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND line_id = CAST($3 AS bigint) \
           AND del_flag = '0' FOR UPDATE) t",
        &[
            util::opt(&auth.tenant_id),
            util::opt(receive_id),
            util::opt(receive_line_id),
        ],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.amount_correction_line_invalid"))?;
    let tx_ok = original.get("tx_type").and_then(Value::as_str) == Some("RECEIVE_IN")
        && original.get("tx_flag").and_then(Value::as_i64) == Some(1)
        && original.get("source_doc_type").and_then(Value::as_str) == Some("WM_MATERIAL_RECEIVE")
        && original.get("source_doc_code").and_then(Value::as_str)
            == head.get("receive_code").and_then(Value::as_str)
        && original.get("related_tx_id").map(|v| v.is_null()).unwrap_or(true)
        && original.get("tx_date").map(|v| !v.is_null()).unwrap_or(false);
    let line_ok = line.get("material_id").and_then(Value::as_i64) == Some(material_id)
        && line.get("base_uom_id").and_then(Value::as_str) == original.get("base_uom_id").and_then(Value::as_str);
    if !tx_ok || !line_ok {
        return Err(util::bad(loc, "wm.amount_correction_original_invalid"));
    }
    let qty_micro = micro_of(original.get("tx_quantity"));
    let unit_cost_micro = micro_of(original.get("unit_cost"));
    let tx_amount_micro = micro_of(original.get("tx_amount"));
    let before_micro = micro_of(original.get("before_quantity"));
    let after_micro = micro_of(original.get("after_quantity"));
    if qty_micro <= 0 || unit_cost_micro <= 0 || tx_amount_micro != 0 || before_micro != 0 || after_micro != qty_micro {
        return Err(util::bad(loc, "wm.amount_correction_zero_origin_required"));
    }
    if qty_micro % 100 != 0 {
        return Err(util::bad(loc, "wm.amount_correction_precision_invalid"));
    }
    let line_qty = micro_of(line.get("quantity_received"));
    if line_qty != qty_micro {
        return Err(util::bad(loc, "wm.amount_correction_line_invalid"));
    }
    let amount4 = amount4_from_product(qty_micro, unit_cost_micro);
    if amount4 <= 0 || amount4 / 10_000 >= 10_000_000_000_000 {
        return Err(util::bad(loc, "wm.amount_correction_amount_invalid"));
    }
    let amount_text = format_amount4(amount4);
    let source_hash = hash_fields(
        "receipt-amount-source-v1",
        &[
            Some(original.get("tenant_id").and_then(Value::as_str).unwrap_or("").to_string()),
            Some(tx_id.to_string()),
            Some(original.get("tx_type").and_then(Value::as_str).unwrap_or("").to_string()),
            Some(original.get("tx_flag").and_then(Value::as_i64).unwrap_or(0).to_string()),
            Some(material_id.to_string()),
            Some(stock_id.to_string()),
            Some(original.get("base_uom_id").and_then(Value::as_str).unwrap_or("").to_string()),
            Some(format!(
                "{:?}",
                dimension_json(&original)
            )),
            Some(original.get("source_doc_type").and_then(Value::as_str).unwrap_or("").to_string()),
            Some(receive_id.to_string()),
            Some(receive_line_id.to_string()),
            Some(original.get("source_doc_code").and_then(Value::as_str).unwrap_or("").to_string()),
            Some(plain_decimal(&qty_text(qty_micro))),
            Some(plain_decimal(&qty_text(unit_cost_micro))),
            Some(plain_decimal(&qty_text(tx_amount_micro))),
            Some(plain_decimal(&qty_text(before_micro))),
            Some(plain_decimal(&qty_text(after_micro))),
            Some(original.get("tx_date").and_then(Value::as_str).unwrap_or("").to_string()),
            Some(receive_id.to_string()),
            Some(order_id.to_string()),
            Some(head.get("receive_code").and_then(Value::as_str).unwrap_or("").to_string()),
            Some(receive_line_id.to_string()),
            Some(line.get("purchase_line_id").and_then(Value::as_i64).unwrap_or(0).to_string()),
            Some(plain_decimal(&qty_text(line_qty))),
        ],
    );
    let intent_hash = hash_fields(
        "receipt-amount-intent-v1",
        &[
            Some(auth.tenant_id.clone()),
            Some(tx_id.to_string()),
            Some(AMOUNT_CORRECTION_TYPE.to_string()),
            Some(reason.clone()),
        ],
    );
    let existing = read_correction(conn, &auth.tenant_id, tx_id).await?;
    if let Some(existing) = existing {
        let ok = existing.get("correction_type").and_then(Value::as_str) == Some(AMOUNT_CORRECTION_TYPE)
            && existing.get("tenant_id").and_then(Value::as_str) == Some(auth.tenant_id.as_str())
            && existing.get("related_tx_id").and_then(Value::as_i64) == Some(tx_id)
            && existing.get("receive_id").and_then(Value::as_i64) == Some(receive_id)
            && existing.get("receive_line_id").and_then(Value::as_i64) == Some(receive_line_id)
            && existing.get("order_id").and_then(Value::as_i64) == Some(order_id)
            && existing.get("stock_id").and_then(Value::as_i64) == Some(stock_id)
            && existing.get("material_id").and_then(Value::as_i64) == Some(material_id)
            && micro_of(existing.get("quantity_snapshot")) == qty_micro
            && micro_of(existing.get("unit_cost_snapshot")) == unit_cost_micro
            && micro_of(existing.get("recorded_tx_amount")) == 0
            && existing.get("reason").and_then(Value::as_str) == Some(reason.as_str())
            && existing.get("intent_hash").and_then(Value::as_str).map(|v| v.trim_end()) == Some(intent_hash.as_str())
            && existing.get("source_hash").and_then(Value::as_str).map(|v| v.trim_end()) == Some(source_hash.as_str())
            && existing.get("actor_id").and_then(Value::as_i64).unwrap_or(0) > 0;
        if !ok {
            return Err(util::bad(loc, "wm.amount_correction_existing_conflict"));
        }
        tx.commit().await?;
        return Ok(Json(ApiEnvelope::ok(existing)));
    }
    let details = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_material_receive_detail \
         WHERE tenant_id = $1 AND receive_id = CAST($2 AS bigint) AND del_flag = '0' ORDER BY detail_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    )
    .await?;
    let detail_ok = details.len() == 1
        && details[0].get("line_id").and_then(Value::as_i64) == Some(receive_line_id)
        && details[0].get("material_id").and_then(Value::as_i64) == Some(material_id)
        && details[0].get("base_uom_id").and_then(Value::as_str) == original.get("base_uom_id").and_then(Value::as_str)
        && micro_of(details[0].get("quantity")) == qty_micro
        && dimension_json(&details[0]) == dimension_json(&original);
    if !detail_ok {
        return Err(util::bad(loc, "wm.amount_correction_detail_invalid"));
    }
    let stock = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_material_stock \
         WHERE tenant_id = $1 AND stock_id = CAST($2 AS bigint) FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(stock_id)],
    )
    .await?
    .ok_or_else(|| util::bad(loc, "wm.amount_correction_stock_changed"))?;
    let stock_qty = micro_of(stock.get("stock_quantity"));
    let stock_reserved = micro_of(stock.get("reserved_quantity"));
    let stock_unit = micro_of(stock.get("unit_cost"));
    let stock_total = micro_of(stock.get("total_cost"));
    let expected_total_micro = amount4 * 100; // 4 位金额 → 6 位微单位
    let stock_ok = stock.get("del_flag").and_then(Value::as_str) == Some("0")
        && stock.get("frozen_flag").and_then(Value::as_i64).unwrap_or(0) == 0
        && stock.get("material_id").and_then(Value::as_i64) == Some(material_id)
        && stock.get("base_uom_id").and_then(Value::as_str) == original.get("base_uom_id").and_then(Value::as_str)
        && dimension_json(&stock) == dimension_json(&original)
        && stock_qty == qty_micro
        && stock_reserved == qty_micro
        && stock_unit == unit_cost_micro
        && stock_total == expected_total_micro;
    if !stock_ok {
        return Err(util::bad(loc, "wm.amount_correction_stock_changed"));
    }
    let document = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT tx_id FROM wm_material_stock_tx \
         WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' AND source_doc_type = 'WM_MATERIAL_RECEIVE' \
           AND source_doc_id = CAST($2 AS bigint) ORDER BY tx_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(receive_id)],
    )
    .await?;
    let document_ok = document.len() == 1
        && document[0].get("tx_id").and_then(Value::as_i64) == Some(tx_id);
    if !document_ok {
        return Err(util::bad(loc, "wm.amount_correction_extra_tx"));
    }
    let history = util::rows(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT * FROM wm_material_stock_tx \
         WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' AND material_stock_id = CAST($2 AS bigint) \
         ORDER BY tx_id FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(stock_id)],
    )
    .await?;
    if history.len() != 2 {
        return Err(util::bad(loc, "wm.amount_correction_reserve_missing"));
    }
    let reserved_tx = history
        .iter()
        .find(|row| row.get("tx_id").and_then(Value::as_i64) != Some(tx_id))
        .ok_or_else(|| util::bad(loc, "wm.amount_correction_reserve_missing"))?;
    let reserve_ok = reserved_tx.get("tx_type").and_then(Value::as_str) == Some("RESERVE")
        && reserved_tx.get("tx_flag").and_then(Value::as_i64) == Some(0)
        && reserved_tx.get("source_doc_type").and_then(Value::as_str) == Some("SALES_ORDER")
        && reserved_tx.get("source_doc_id").and_then(Value::as_i64).unwrap_or(0) > 0
        && reserved_tx.get("source_doc_line_id").and_then(Value::as_i64).unwrap_or(0) > 0
        && reserved_tx.get("related_tx_id").and_then(Value::as_i64) == Some(tx_id)
        && reserved_tx.get("material_id").and_then(Value::as_i64) == Some(material_id)
        && reserved_tx.get("base_uom_id").and_then(Value::as_str) == original.get("base_uom_id").and_then(Value::as_str)
        && dimension_json(reserved_tx) == dimension_json(&original)
        && micro_of(reserved_tx.get("tx_quantity")) == qty_micro
        && micro_of(reserved_tx.get("before_quantity")) == qty_micro
        && micro_of(reserved_tx.get("after_quantity")) == qty_micro;
    if !reserve_ok {
        return Err(util::bad(loc, "wm.amount_correction_reserve_proof_invalid"));
    }
    let history_ids: Vec<String> = history
        .iter()
        .filter_map(|row| row.get("tx_id").and_then(Value::as_i64).map(|v| v.to_string()))
        .collect();
    let evidence_hash = hash_fields(
        "receipt-amount-evidence-v1",
        &[
            Some(source_hash.clone()),
            Some(plain_decimal(&qty_text(stock_qty))),
            Some(plain_decimal(&qty_text(stock_reserved))),
            Some(plain_decimal(&qty_text(stock_unit))),
            Some(plain_decimal(&qty_text(stock_total))),
            Some(stock.get("version").and_then(Value::as_i64).unwrap_or(0).to_string()),
            Some(history_ids.join(",")),
        ],
    );
    let correction_id = util::next_id(conn, "wm_receipt_amount_correction", "correction_id").await?;
    util::exec(
        conn,
        "INSERT INTO wm_receipt_amount_correction \
         (correction_id, tenant_id, related_tx_id, correction_type, receive_id, receive_line_id, order_id, stock_id, \
          material_id, quantity_snapshot, unit_cost_snapshot, recorded_tx_amount, corrected_tx_amount, amount_difference, \
          original_tx_date, reason, intent_hash, source_hash, evidence_hash, actor_id, created_at) \
         VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), $4, CAST($5 AS bigint), CAST($6 AS bigint), CAST($7 AS bigint), \
          CAST($8 AS bigint), CAST($9 AS bigint), CAST($10 AS numeric), CAST($11 AS numeric), CAST($12 AS numeric), \
          CAST($13 AS numeric), CAST($14 AS numeric), CAST($15 AS timestamptz), $16, $17, $18, $19, CAST($20 AS bigint), now())",
        &[
            util::opt(correction_id),
            util::opt(&auth.tenant_id),
            util::opt(tx_id),
            util::opt(AMOUNT_CORRECTION_TYPE),
            util::opt(receive_id),
            util::opt(receive_line_id),
            util::opt(order_id),
            util::opt(stock_id),
            util::opt(material_id),
            util::opt(format_scale4_from_micro(qty_micro)),
            util::opt(format_scale6_from_micro(unit_cost_micro)),
            util::opt("0.0000"),
            util::opt(&amount_text),
            util::opt(&amount_text),
            original.get("tx_date").and_then(Value::as_str).map(str::to_string),
            util::opt(&reason),
            util::opt(&intent_hash),
            util::opt(&source_hash),
            util::opt(&evidence_hash),
            util::opt(auth.user_id),
        ],
    )
    .await?;
    let saved = read_correction(conn, &auth.tenant_id, tx_id)
        .await?
        .ok_or_else(|| util::bad(loc, "wm.amount_correction_write_incomplete"))?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(saved)))
}
