//! Day 48：支付模块动作层（pay_core）。
//! 覆盖支付链接、支付/退款回调、查询、退款，以及支付订单与发票的 CRUD/导出。

use std::collections::HashMap;

use base64::Engine as _;

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;

use ring::aead;
use ring::signature::RsaKeyPair;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;

use hede_ERP_common::{ApiEnvelope, AppError};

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

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for pair in q.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        m.insert(url_decode(k), url_decode(v));
    }
    m
}

fn url_decode(s: &str) -> String {
    let b = s.replace('+', " ");
    let bytes = b.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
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

fn body_str(body: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = body.get(*k) {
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

fn body_i64(body: &Value, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(v) = body.get(*k) {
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

fn body_money(body: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(v) = body.get(*k) {
            if let Some(n) = v.as_f64() {
                return Some(format!("{:.2}", n));
            }
            if let Some(s) = v.as_str() {
                if s.trim().parse::<f64>().is_ok() {
                    return Some(s.trim().to_string());
                }
            }
        }
    }
    None
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

const ORDER_COLS: &str = "order_id AS \"orderId\", order_number AS \"orderNumber\", third_number AS \"thirdNumber\", \
    order_status AS \"orderStatus\", biz_type AS \"bizType\", biz_id AS \"bizId\", client_id AS \"clientId\", \
    total_amount AS \"totalAmount\", actual_amount AS \"actualAmount\", order_content AS \"orderContent\", \
    order_message AS \"orderMessage\", pay_type AS \"payType\", pay_time AS \"payTime\", pay_by AS \"payBy\", \
    create_time AS \"createTime\", update_time AS \"updateTime\", remark";

const INVOICE_COLS: &str = "invoice_id AS \"invoiceId\", order_number AS \"orderNumber\", invoice_type AS \"invoiceType\", \
    invoice_header AS \"invoiceHeader\", invoice_number AS \"invoiceNumber\", invoice_phone AS \"invoicePhone\", \
    invoice_email AS \"invoiceEmail\", invoice_remark AS \"invoiceRemark\", create_time AS \"createTime\", \
    update_time AS \"updateTime\", remark";

async fn get_order(conn: &mut PgConnection, auth: &AuthContext, order_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {ORDER_COLS} FROM pay_order \
             WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x"
        ),
        &[Some(order_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("支付订单不存在".into())))
}

async fn get_order_by_number(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {ORDER_COLS} FROM pay_order \
             WHERE order_number = $1 AND tenant_id = $2 AND COALESCE(del_flag,'0') = '0' LIMIT 1) x"
        ),
        &[Some(order_number.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("支付订单不存在".into())))
}

async fn get_invoice(conn: &mut PgConnection, auth: &AuthContext, invoice_id: i64) -> Result<Value, ApiError> {
    util::one(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {INVOICE_COLS} FROM pay_invoice \
             WHERE invoice_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1) x"
        ),
        &[Some(invoice_id.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?
    .ok_or_else(|| ApiError::from(AppError::NotFound("发票不存在".into())))
}

fn hmac_sha256_hex(secret: &str, message: &str) -> String {
    let mut key = [0u8; 64];
    let raw = secret.as_bytes();
    if raw.len() > 64 {
        let digest = Sha256::digest(raw);
        key[..32].copy_from_slice(&digest);
    } else {
        key[..raw.len()].copy_from_slice(raw);
    }
    let mut inner = Sha256::new();
    let mut outer = Sha256::new();
    let mut ipad = [0u8; 64];
    let mut opad = [0u8; 64];
    for i in 0..64 {
        ipad[i] = key[i] ^ 0x36;
        opad[i] = key[i] ^ 0x5c;
    }
    inner.update(ipad);
    inner.update(message.as_bytes());
    let inner_digest = inner.finalize();
    outer.update(opad);
    outer.update(inner_digest);
    outer.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn rsa_public_key_pkcs1_der() -> Option<Vec<u8>> {
    let raw = std::env::var("HEDE_ERP_PAY_RSA_PUBLIC_KEY").ok().filter(|v| !v.trim().is_empty())
        .or_else(|| std::env::var("HEDE_ERP_PAY_RSA_PUBLIC_KEY_FILE").ok().and_then(|path| std::fs::read_to_string(path.trim()).ok()))
        .or_else(|| std::env::var("HEDE_ERP_PAY_RSA_PUBLIC_KEY_FILE").ok().and_then(|path| std::fs::read(path.trim()).ok()).and_then(|bytes| String::from_utf8(bytes).ok()))?;
    parse_rsa_public_key_pkcs1_der(&raw)
}

fn parse_rsa_public_key_pkcs1_der(raw: &str) -> Option<Vec<u8>> {
    let normalized = raw.replace("\\n", "\n");
    let trimmed = normalized.trim();
    let (der, is_spki) = if trimmed.contains("-----BEGIN") {
        let is_rsa_pkcs1 = trimmed.contains("BEGIN RSA PUBLIC KEY");
        let start = trimmed.find("-----BEGIN")?;
        let body_start = trimmed[start..].find("-----").map(|i| start + i + 5)?;
        let body_start = trimmed[body_start..].find('\n').map(|i| body_start + i + 1).unwrap_or(body_start);
        let end = trimmed.find("-----END").unwrap_or(trimmed.len());
        let b64: String = trimmed[body_start..end].chars().filter(|c| !c.is_whitespace()).collect();
        let der = base64::engine::general_purpose::STANDARD.decode(&b64).ok()
            .or_else(|| base64::engine::general_purpose::STANDARD_NO_PAD.decode(b64).ok())?;
        (der, !is_rsa_pkcs1)
    } else {
        let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        let der = base64::engine::general_purpose::STANDARD.decode(&compact).ok()
            .or_else(|| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&compact).ok())
            .unwrap_or_else(|| normalized.as_bytes().to_vec());
        (der, true)
    };
    if !is_spki {
        return Some(der);
    }
    spki_to_pkcs1(&der).or(Some(der))
}

fn der_read_tlv(data: &[u8]) -> Option<(u8, &[u8], usize)> {
    if data.len() < 2 {
        return None;
    }
    let tag = data[0];
    let first = data[1];
    let (len, header) = if first & 0x80 == 0 {
        (first as usize, 2usize)
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 || data.len() < 2 + n {
            return None;
        }
        let mut len = 0usize;
        for b in &data[2..2 + n] {
            len = (len << 8) | (*b as usize);
        }
        (len, 2 + n)
    };
    if data.len() < header + len {
        return None;
    }
    Some((tag, &data[header..header + len], header + len))
}

/// 把 SPKI（BEGIN PUBLIC KEY）DER 解包为 PKCS#1 RSAPublicKey DER；已是 PKCS#1 时返回 None。
fn spki_to_pkcs1(der: &[u8]) -> Option<Vec<u8>> {
    let (tag, content, _) = der_read_tlv(der)?;
    if tag != 0x30 {
        return None;
    }
    let (alg_tag, _, alg_used) = der_read_tlv(content)?;
    if alg_tag != 0x30 {
        return None;
    }
    let (bit_tag, bit_content, _) = der_read_tlv(&content[alg_used..])?;
    if bit_tag != 0x03 || bit_content.len() < 2 {
        return None;
    }
    let inner = &bit_content[1..];
    let (inner_tag, _, _) = der_read_tlv(inner)?;
    if inner_tag == 0x30 {
        Some(inner.to_vec())
    } else {
        None
    }
}

fn decode_rsa_signature(provided: &str) -> Option<Vec<u8>> {
    let cleaned: String = provided.trim().replace(' ', "+").chars().map(|c| match c {
        '-' => '+',
        '_' => '/',
        other => other,
    }).filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(&cleaned).ok()
        .or_else(|| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&cleaned).ok())
}

/// RSA2（RSA PKCS#1 v1.5 + SHA-256）校验回调签名，签名消息与 HMAC 模式一致。
fn rsa_callback_signature_valid(public_key: &[u8], channel: &str, order_number: &str, kind: &str, provided: &str) -> bool {
    let Some(sig) = decode_rsa_signature(provided) else { return false };
    let message = format!("notify|{}|{}|{}", channel.to_lowercase(), order_number, kind);
    ring::signature::UnparsedPublicKey::new(&ring::signature::RSA_PKCS1_2048_8192_SHA256, public_key).verify(message.as_bytes(), &sig).is_ok()
}

/// 回调验签：配置了 RSA 公钥则支持 RSA2；配置了共享密钥则支持 HMAC-SHA256，任一通过即可。
fn callback_signature_valid(channel: &str, order_number: &str, kind: &str, provided: &str) -> bool {
    if provided.is_empty() {
        return false;
    }
    let secret = std::env::var("HEDE_ERP_PAY_GATEWAY_SECRET").unwrap_or_default();
    let rsa_key = rsa_public_key_pkcs1_der();
    if secret.trim().is_empty() && rsa_key.is_none() {
        return true;
    }
    if !secret.trim().is_empty() {
        let expected = callback_signature(secret.trim(), channel, order_number, kind);
        if constant_time_eq(provided, &expected) {
            return true;
        }
    }
    if let Some(key) = rsa_key.as_deref() {
        if rsa_callback_signature_valid(key, channel, order_number, kind, provided) {
            return true;
        }
    }
    false
}

fn callback_signature(secret: &str, channel: &str, order_number: &str, kind: &str) -> String {
    hmac_sha256_hex(secret, &format!("notify|{}|{}|{}", channel.to_lowercase(), order_number, kind))
}

fn gateway_signature(secret: &str, channel: &str, order_number: &str, amount: &str) -> String {
    hmac_sha256_hex(secret, &format!("payurl|{}|{}|{}", channel.to_lowercase(), order_number, amount))
}

fn url_encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn channel_url(channel: &str, order_number: &str, amount: &str) -> String {
    let ch = channel.to_lowercase();
    let secret = std::env::var("HEDE_ERP_PAY_GATEWAY_SECRET").unwrap_or_default();
    let gateway = std::env::var("HEDE_ERP_PAY_GATEWAY_URL").unwrap_or_default();
    if !gateway.trim().is_empty() {
        let base = gateway.trim();
        let sign = gateway_signature(secret.trim(), &ch, order_number, amount);
        let sep = if base.contains('?') { '&' } else { '?' };
        return format!(
            "{}{sep}channel={}&orderNumber={}&amount={}&sign={}",
            base,
            url_encode_component(&ch),
            url_encode_component(order_number),
            url_encode_component(amount),
            sign
        );
    }
    match ch.as_str() {
        "alipay" | "ali" => format!(
            "https://openapi.alipay.com/gateway.do?out_trade_no={}&method=alipay.trade.page.pay&charset=utf-8",
            order_number
        ),
        "wechat" | "wx" | "wxpay" => format!(
            "weixin://wxpay/bizpayurl?pr={}",
            order_number
        ),
        _ => format!(
            "https://pay.example.com/{}/pay?out_trade_no={}",
            ch, order_number
        ),
    }
}

// ---------------- Day 188：真实支付宝 / 微信支付渠道适配 ----------------

fn read_key_env(var: &str, file_var: &str) -> Option<String> {
    std::env::var(var).ok().filter(|v| !v.trim().is_empty())
        .or_else(|| std::env::var(file_var).ok().filter(|v| !v.trim().is_empty()).and_then(|path| {
            std::fs::read_to_string(path.trim()).ok().or_else(|| std::fs::read(path.trim()).ok().and_then(|b| String::from_utf8(b).ok()))
        }))
}

fn pem_decode(raw: &str) -> Option<(Vec<u8>, String)> {
    let normalized = raw.replace("\\n", "\n");
    let trimmed = normalized.trim();
    if let Some(start) = trimmed.find("-----BEGIN") {
        let label_end = trimmed[start + 5..].find("-----").map(|i| start + 5 + i)?;
        let label = trimmed[start + 11..label_end].trim().to_string();
        let header_end = label_end + 5;
        let body_start = trimmed[header_end..].find('\n').map(|i| header_end + i + 1).unwrap_or(header_end);
        let end = trimmed.find("-----END").unwrap_or(trimmed.len());
        let b64: String = trimmed[body_start..end].chars().filter(|c| !c.is_whitespace()).collect();
        let der = base64::engine::general_purpose::STANDARD.decode(&b64).ok()
            .or_else(|| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&b64).ok())?;
        Some((der, label))
    } else {
        let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        let der = base64::engine::general_purpose::STANDARD.decode(&compact).ok()
            .or_else(|| base64::engine::general_purpose::STANDARD_NO_PAD.decode(&compact).ok())?;
        Some((der, "DER".to_string()))
    }
}

fn rsa_private_key_from_raw(raw: &str) -> Option<RsaKeyPair> {
    let (der, label) = pem_decode(raw)?;
    if label.contains("RSA PRIVATE KEY") {
        RsaKeyPair::from_der(&der).ok()
    } else {
        RsaKeyPair::from_pkcs8(&der).ok().or_else(|| RsaKeyPair::from_der(&der).ok())
    }
}

fn der_wrap(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = content.len();
    if len < 128 {
        out.push(len as u8);
    } else if len < 256 {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xff) as u8);
    }
    out.extend_from_slice(content);
    out
}

/// 从 X.509 证书 DER 中提取 SubjectPublicKeyInfo（RSA），便于直接配置支付平台证书。
fn x509_cert_to_spki(der: &[u8]) -> Option<Vec<u8>> {
    const RSA_ALG: [u8; 15] = [0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00];
    let pos = der.windows(RSA_ALG.len()).position(|w| w == RSA_ALG)?;
    let bit_pos = pos + RSA_ALG.len();
    if der.get(bit_pos) != Some(&0x03) { return None; }
    let (bit_len, bit_hdr) = if der[bit_pos + 1] & 0x80 == 0 {
        (der[bit_pos + 1] as usize, 2usize)
    } else {
        let n = (der[bit_pos + 1] & 0x7f) as usize;
        if n == 0 || n > 2 || der.len() < bit_pos + 2 + n { return None; }
        let mut len = 0usize;
        for b in &der[bit_pos + 2..bit_pos + 2 + n] { len = (len << 8) | (*b as usize); }
        (len, 2 + n)
    };
    let total = bit_hdr + bit_len;
    if der.len() < bit_pos + total { return None; }
    let content_len = RSA_ALG.len() + total;
    let mut spki = Vec::new();
    spki.push(0x30);
    let l = content_len;
    if l < 128 { spki.push(l as u8); } else if l < 256 { spki.push(0x81); spki.push(l as u8); } else { spki.push(0x82); spki.push((l >> 8) as u8); spki.push((l & 0xff) as u8); }
    spki.extend_from_slice(&RSA_ALG);
    spki.extend_from_slice(&der[bit_pos..bit_pos + total]);
    Some(spki)
}

fn payment_platform_public_key_from_raw(raw: &str) -> Option<Vec<u8>> {
    let normalized = raw.replace("\\n", "\n");
    if normalized.contains("BEGIN CERTIFICATE") {
        let (der, _) = pem_decode(&normalized)?;
        let spki = x509_cert_to_spki(&der)?;
        return spki_to_pkcs1(&spki).or(Some(spki));
    }
    parse_rsa_public_key_pkcs1_der(&normalized)
}

fn rsa_sign_sha256_b64(key: &RsaKeyPair, message: &[u8]) -> Option<String> {
    let mut sig = vec![0u8; key.public().modulus_len()];
    key.sign(&ring::signature::RSA_PKCS1_SHA256, &ring::rand::SystemRandom::new(), message, &mut sig).ok()?;
    Some(base64::engine::general_purpose::STANDARD.encode(sig))
}

fn rsa_verify_sha256_b64(public_key: &[u8], message: &[u8], signature_b64: &str) -> bool {
    let Some(sig) = decode_rsa_signature(signature_b64) else { return false };
    ring::signature::UnparsedPublicKey::new(&ring::signature::RSA_PKCS1_2048_8192_SHA256, public_key).verify(message, &sig).is_ok()
}

fn alipay_private_key() -> Option<RsaKeyPair> {
    read_key_env("HEDE_ERP_ALIPAY_PRIVATE_KEY", "HEDE_ERP_ALIPAY_PRIVATE_KEY_FILE").and_then(|raw| rsa_private_key_from_raw(&raw))
}

fn alipay_platform_public_key() -> Option<Vec<u8>> {
    read_key_env("HEDE_ERP_ALIPAY_PUBLIC_KEY", "HEDE_ERP_ALIPAY_PUBLIC_KEY_FILE")
        .and_then(|raw| payment_platform_public_key_from_raw(&raw))
        .or_else(rsa_public_key_pkcs1_der)
}

/// 支付宝电脑网站支付（alipay.trade.page.pay）：RSA2 签名并返回可跳转的网关 URL。
fn alipay_page_pay_url(order_number: &str, amount: &str) -> Option<String> {
    let app_id = std::env::var("HEDE_ERP_ALIPAY_APP_ID").ok().filter(|v| !v.trim().is_empty())?;
    let key = alipay_private_key()?;
    let mut params = std::collections::BTreeMap::<String, String>::new();
    params.insert("app_id".into(), app_id.trim().to_string());
    params.insert("method".into(), "alipay.trade.page.pay".into());
    params.insert("format".into(), "JSON".into());
    params.insert("charset".into(), "utf-8".into());
    params.insert("sign_type".into(), "RSA2".into());
    params.insert("timestamp".into(), chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
    params.insert("version".into(), "1.0".into());
    if let Ok(v) = std::env::var("HEDE_ERP_ALIPAY_NOTIFY_URL") { if !v.trim().is_empty() { params.insert("notify_url".into(), v.trim().to_string()); } }
    if let Ok(v) = std::env::var("HEDE_ERP_ALIPAY_RETURN_URL") { if !v.trim().is_empty() { params.insert("return_url".into(), v.trim().to_string()); } }
    let biz = json!({
        "out_trade_no": order_number,
        "total_amount": amount,
        "subject": format!("hede_ERP 订单 {order_number}"),
        "product_code": "FAST_INSTANT_TRADE_PAY",
    });
    params.insert("biz_content".into(), biz.to_string());
    let sign_content = params.iter().filter(|(k, v)| !v.is_empty() && k.as_str() != "sign" && k.as_str() != "sign_type")
        .map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    let sign = rsa_sign_sha256_b64(&key, sign_content.as_bytes())?;
    let gateway = std::env::var("HEDE_ERP_ALIPAY_GATEWAY_URL").ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| "https://openapi.alipay.com/gateway.do".to_string());
    let query = params.iter().map(|(k, v)| format!("{}={}", url_encode_component(k), url_encode_component(v))).collect::<Vec<_>>().join("&");
    Some(format!("{}?{}&sign={}", gateway.trim(), query, url_encode_component(&sign)))
}

/// 支付宝异步通知验签：除 sign/sign_type 外所有非空参数按 ASCII 升序拼接后做 RSA2 验签。
fn alipay_notify_valid(q: &HashMap<String, String>) -> bool {
    let Some(sign) = q.get("sign").or_else(|| q.get("signature")) else { return false };
    let Some(public_key) = alipay_platform_public_key() else { return false };
    let mut params: Vec<(&String, &String)> = q.iter().filter(|(k, v)| !v.is_empty() && k.as_str() != "sign" && k.as_str() != "sign_type" && k.as_str() != "signature").collect();
    params.sort_by(|a, b| a.0.cmp(b.0));
    let content = params.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    rsa_verify_sha256_b64(&public_key, content.as_bytes(), sign)
}

fn amount_to_cents(amount: &str) -> i64 {
    let cleaned = amount.trim().trim_start_matches('¥').trim_start_matches('￥').replace(',', "");
    let v = cleaned.parse::<f64>().unwrap_or(0.0);
    (v * 100.0).round().max(0.0) as i64
}

fn hex_random(bytes: usize) -> String {
    use ring::rand::SecureRandom;
    let mut buf = vec![0u8; bytes];
    let rng = ring::rand::SystemRandom::new();
    let _ = rng.fill(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn wechat_private_key() -> Option<RsaKeyPair> {
    read_key_env("HEDE_ERP_WECHAT_PRIVATE_KEY", "HEDE_ERP_WECHAT_PRIVATE_KEY_FILE").and_then(|raw| rsa_private_key_from_raw(&raw))
}

fn wechat_platform_public_key() -> Option<Vec<u8>> {
    read_key_env("HEDE_ERP_WECHAT_PLATFORM_PUBLIC_KEY", "HEDE_ERP_WECHAT_PLATFORM_PUBLIC_KEY_FILE")
        .and_then(|raw| payment_platform_public_key_from_raw(&raw))
        .or_else(rsa_public_key_pkcs1_der)
}

fn wechat_configured() -> bool {
    ["HEDE_ERP_WECHAT_APP_ID", "HEDE_ERP_WECHAT_MCH_ID", "HEDE_ERP_WECHAT_SERIAL_NO"].iter().all(|k| std::env::var(k).map(|v| !v.trim().is_empty()).unwrap_or(false))
        && wechat_private_key().is_some()
}

/// 微信支付 APIv3 Native 下单：请求签名 + 调用 `/v3/pay/transactions/native`，返回 code_url。
async fn wechat_native_pay_url(order_number: &str, amount: &str) -> Result<Option<String>, String> {
    if !wechat_configured() {
        return Ok(None);
    }
    let app_id = std::env::var("HEDE_ERP_WECHAT_APP_ID").unwrap_or_default();
    let mch_id = std::env::var("HEDE_ERP_WECHAT_MCH_ID").unwrap_or_default();
    let serial_no = std::env::var("HEDE_ERP_WECHAT_SERIAL_NO").unwrap_or_default();
    let notify_url = std::env::var("HEDE_ERP_WECHAT_NOTIFY_URL").unwrap_or_else(|_| "http://127.0.0.1:8082/api/v1/pay/wechat/notify".to_string());
    let api_base = std::env::var("HEDE_ERP_WECHAT_API_BASE").unwrap_or_else(|_| "https://api.mch.weixin.qq.com".to_string());
    let key = wechat_private_key().ok_or_else(|| "微信支付商户私钥无效".to_string())?;
    let body = json!({
        "appid": app_id.trim(),
        "mchid": mch_id.trim(),
        "description": format!("hede_ERP 订单 {order_number}"),
        "out_trade_no": order_number,
        "notify_url": notify_url,
        "amount": { "total": amount_to_cents(amount), "currency": "CNY" },
    }).to_string();
    let path = "/v3/pay/transactions/native";
    let timestamp = chrono::Utc::now().timestamp().to_string();
    let nonce = hex_random(16);
    let message = format!("POST\n{path}\n{timestamp}\n{nonce}\n{body}\n");
    let signature = rsa_sign_sha256_b64(&key, message.as_bytes()).ok_or_else(|| "微信支付请求签名失败".to_string())?;
    let authorization = format!(
        "WECHATPAY2-SHA256-RSA2048 mchid=\"{}\",nonce_str=\"{}\",signature=\"{}\",timestamp=\"{}\",serial_no=\"{}\"",
        mch_id.trim(), nonce, signature, timestamp, serial_no.trim()
    );
    let url = format!("{}{}", api_base.trim_end_matches('/'), path);
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let resp = client.post(&url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("User-Agent", "hede_ERP/1.0")
        .header("Authorization", authorization)
        .body(body)
        .send()
        .await
        .map_err(|e| format!("微信支付下单请求失败: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("微信支付下单失败 HTTP {status}: {text}"));
    }
    let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("微信支付响应解析失败: {e}"))?;
    if let Some(code_url) = parsed.get("code_url").and_then(Value::as_str).filter(|v| !v.is_empty()) {
        return Ok(Some(code_url.to_string()));
    }
    Err(format!("微信支付响应缺少 code_url: {text}"))
}

async fn resolve_channel_url(channel: &str, order_number: &str, amount: &str) -> Result<String, String> {
    let ch = channel.to_lowercase();
    // 显式配置模拟网关时优先走网关（测试/本地联调用）。
    let gateway = std::env::var("HEDE_ERP_PAY_GATEWAY_URL").unwrap_or_default();
    if gateway.trim().is_empty() {
        match ch.as_str() {
            "alipay" | "ali" => {
                if std::env::var("HEDE_ERP_ALIPAY_APP_ID").ok().map(|v| !v.trim().is_empty()).unwrap_or(false) {
                    if let Some(url) = alipay_page_pay_url(order_number, amount) {
                        return Ok(url);
                    }
                    return Err("支付宝 APP_ID 或应用私钥配置无效，无法生成 RSA2 支付链接".to_string());
                }
            }
            "wechat" | "wx" | "wxpay" => {
                if wechat_configured() {
                    if let Some(url) = wechat_native_pay_url(order_number, amount).await? {
                        return Ok(url);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(channel_url(channel, order_number, amount))
}

/// 微信支付 APIv3 回调验签 + AES-256-GCM 解密 resource，返回 (out_trade_no, kind)。
fn verify_wechat_v3_notify(headers: &HeaderMap, body: &str) -> Option<(String, String)> {
    let timestamp = headers.get("wechatpay-timestamp")?.to_str().ok()?;
    let nonce = headers.get("wechatpay-nonce")?.to_str().ok()?;
    let signature = headers.get("wechatpay-signature")?.to_str().ok()?;
    let public_key = wechat_platform_public_key()?;
    let message = format!("{timestamp}\n{nonce}\n{body}\n");
    if !rsa_verify_sha256_b64(&public_key, message.as_bytes(), signature) {
        return None;
    }
    let api_v3_key = std::env::var("HEDE_ERP_WECHAT_API_V3_KEY").ok().filter(|v| v.len() == 32)?;
    let json: Value = serde_json::from_str(body).ok()?;
    let resource = json.get("resource")?;
    let ciphertext_b64 = resource.get("ciphertext")?.as_str()?;
    let nonce_str = resource.get("nonce")?.as_str()?;
    let aad = resource.get("associated_data").and_then(Value::as_str).unwrap_or("");
    let nonce_bytes: [u8; 12] = nonce_str.as_bytes().try_into().ok()?;
    let mut data = base64::engine::general_purpose::STANDARD.decode(ciphertext_b64).ok()?;
    let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, api_v3_key.as_bytes()).ok()?;
    let key = aead::LessSafeKey::new(unbound);
    let plaintext = key.open_in_place(aead::Nonce::assume_unique_for_key(nonce_bytes), aead::Aad::from(aad.as_bytes()), &mut data).ok()?;
    let text = std::str::from_utf8(plaintext).ok()?;
    let payload: Value = serde_json::from_str(text).ok()?;
    let order_number = payload.get("out_trade_no")?.as_str()?.to_string();
    let kind = if json.get("event_type").and_then(Value::as_str).map(|v| v.contains("REFUND")).unwrap_or(false)
        || payload.get("refund_status").is_some()
        || payload.get("trade_state").and_then(Value::as_str) == Some("REFUND")
    {
        "refund".to_string()
    } else {
        "pay".to_string()
    };
    Some((order_number, kind))
}

// ---------------- 订单动作 ----------------

async fn pay_url(conn: &mut PgConnection, auth: &AuthContext, channel: &str, order_number: &str) -> ApiResult<Value> {
    let order = get_order_by_number(conn, auth, order_number).await?;
    let status = order.get("orderStatus").and_then(|v| v.as_str()).unwrap_or("");
    if status == "已退款" {
        return bad("该订单已退款，无法发起支付");
    }
    if order.get("payType").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        util::exec(
            conn,
            "UPDATE pay_order SET pay_type = $1, update_time = NOW() WHERE order_number = $2 AND tenant_id = $3",
            &[Some(channel.to_string()), Some(order_number.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    let amount = order
        .get("actualAmount")
        .or_else(|| order.get("totalAmount"))
        .map(|v| match v {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
        .unwrap_or_default();
    let url = resolve_channel_url(channel, order_number, &amount).await.map_err(|err| ApiError::from(AppError::BadRequest(err)))?;
    okv(json!(url))
}

async fn pay_query(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> ApiResult<Value> {
    let order = get_order_by_number(conn, auth, order_number).await?;
    okv(order)
}

async fn pay_refund(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> ApiResult<Value> {
    let order = get_order_by_number(conn, auth, order_number).await?;
    let channel = order.get("payType").and_then(|v| v.as_str()).unwrap_or("");
    if channel.is_empty() {
        return bad("该订单尚未支付，无法退款");
    }
    let status = order.get("orderStatus").and_then(|v| v.as_str()).unwrap_or("");
    if status == "已退款" {
        return bad("该订单已退款，请勿重复操作");
    }
    if status != "已支付" {
        return bad(format!("订单状态为「{}」，仅已支付订单支持退款", status));
    }
    util::exec(
        conn,
        "UPDATE pay_order SET order_status = '已退款', update_time = NOW() WHERE order_number = $1 AND tenant_id = $2",
        &[Some(order_number.to_string()), Some(auth.tenant_id.clone())],
    )
    .await?;
    okv(get_order_by_number(conn, auth, order_number).await?)
}

async fn notify_apply(conn: &mut PgConnection, channel: &str, order_number: &str, kind: &str) -> Result<bool, ApiError> {
    let exists = util::scalar(
        conn,
        "SELECT order_id::text FROM pay_order WHERE order_number = $1 LIMIT 1",
        &[Some(order_number.to_string())],
    )
    .await?;
    if exists.is_none() {
        return Ok(false);
    }
    if kind == "refund" {
        util::exec(
            conn,
            "UPDATE pay_order SET order_status = '已退款', pay_type = COALESCE(NULLIF(pay_type,''), $1), update_time = NOW() \
             WHERE order_number = $2",
            &[Some(channel.to_string()), Some(order_number.to_string())],
        )
        .await?;
    } else {
        util::exec(
            conn,
            "UPDATE pay_order SET order_status = '已支付', pay_type = COALESCE(NULLIF(pay_type,''), $1), pay_time = COALESCE(pay_time, NOW()), \
             actual_amount = COALESCE(actual_amount, total_amount), update_time = NOW() WHERE order_number = $2",
            &[Some(channel.to_string()), Some(order_number.to_string())],
        )
        .await?;
    }
    Ok(true)
}

async fn handle_notify_map(state: &AppState, channel: &str, q: &HashMap<String, String>) -> Result<String, ApiError> {
    let ch_lower = channel.to_lowercase();
    // 支付宝真实异步通知：带 out_trade_no + sign，按支付宝 RSA2 规则验签并取 out_trade_no / 退款字段。
    let is_alipay_real = matches!(ch_lower.as_str(), "alipay" | "ali")
        && q.get("out_trade_no").map(|v| !v.is_empty()).unwrap_or(false)
        && q.get("sign").is_some()
        && alipay_platform_public_key().is_some();
    let (order_number, kind) = if is_alipay_real {
        if !alipay_notify_valid(q) {
            return Ok("fail".to_string());
        }
        let order_number = q.get("out_trade_no").cloned().unwrap_or_default();
        let status = q.get("trade_status").map(String::as_str).unwrap_or("");
        let kind = if q.get("refund_fee").map(|v| !v.is_empty()).unwrap_or(false)
            || (status == "TRADE_CLOSED" && q.get("gmt_refund").is_some())
            || q.get("type").map(|v| v == "refund").unwrap_or(false)
        {
            "refund".to_string()
        } else {
            "pay".to_string()
        };
        (order_number, kind)
    } else {
        let order_number = q.get("orderNumber").or_else(|| q.get("order_number")).cloned().unwrap_or_default();
        if order_number.is_empty() {
            return Ok("fail".to_string());
        }
        let kind = q.get("type").cloned().unwrap_or_else(|| "pay".to_string());
        let provided = q.get("sign").or_else(|| q.get("signature")).map(String::as_str).unwrap_or("");
        if !callback_signature_valid(channel, &order_number, &kind, provided) {
            return Ok("fail".to_string());
        }
        (order_number, kind)
    };
    if order_number.is_empty() {
        return Ok("fail".to_string());
    }
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    match notify_apply(&mut *conn, channel, &order_number, &kind).await {
        Ok(true) => Ok("success".to_string()),
        Ok(false) => Ok("fail".to_string()),
        Err(e) => Err(e),
    }
}

/// 支付通道回调（无需登录）：GET /api/v1/pay/{channel}/notify?orderNumber=...&type=pay|refund
/// 支付宝真实通知参数（out_trade_no/sign/trade_status...）也可走 GET 或 POST。
pub async fn notify_public(
    State(state): State<AppState>,
    Path(channel): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<String, ApiError> {
    handle_notify_map(&state, &channel, &q).await
}

/// POST 回调：微信支付 APIv3（验签+AES-256-GCM 解密）或支付宝表单/查询串回调。
pub async fn notify_public_post(
    State(state): State<AppState>,
    Path(channel): Path<String>,
    headers: HeaderMap,
    body: String,
) -> Result<axum::Json<Value>, ApiError> {
    if headers.get("wechatpay-signature").is_some() || channel.eq_ignore_ascii_case("wechat") && body.trim_start().starts_with('{') {
        let Some((order_number, kind)) = verify_wechat_v3_notify(&headers, &body) else {
            return Ok(axum::Json(json!({"code": "FAIL", "message": "验签或解密失败"})));
        };
        let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
        let applied = notify_apply(&mut *conn, "wechat", &order_number, &kind).await?;
        return Ok(axum::Json(if applied {
            json!({"code": "SUCCESS", "message": "成功"})
        } else {
            json!({"code": "FAIL", "message": "订单不存在"})
        }));
    }
    let q = parse_query(&body);
    let result = handle_notify_map(&state, &channel, &q).await?;
    Ok(axum::Json(json!({"code": if result == "success" { "SUCCESS" } else { "FAIL" }, "message": result})))
}

async fn order_list(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let keyword = q.get("keyword").or_else(|| q.get("orderNumber")).cloned().unwrap_or_default();
    let status = q.get("orderStatus").cloned().unwrap_or_default();
    let pay_type = q.get("payType").cloned().unwrap_or_default();
    let rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {ORDER_COLS} FROM pay_order \
             WHERE tenant_id = $1 AND COALESCE(del_flag,'0') = '0' AND ($2 = '' OR order_number ILIKE '%'||$2||'%' OR order_content ILIKE '%'||$2||'%') \
             AND ($3 = '' OR order_status = $3) AND ($4 = '' OR pay_type = $4) ORDER BY order_id DESC LIMIT 500) x"
        ),
        &[
            Some(auth.tenant_id.clone()),
            Some(keyword),
            Some(status),
            Some(pay_type),
        ],
    )
    .await?;
    okv(json!({ "rows": rows, "total": rows.len() }))
}

async fn order_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let order_number = body_str(body, &["orderNumber", "order_number"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("PO{:x}{:x}", now_millis(), auth.user_id));
    let total = body_money(body, &["totalAmount", "total_amount"]).unwrap_or_else(|| "0.00".to_string());
    let actual = body_money(body, &["actualAmount", "actual_amount"]).unwrap_or_else(|| total.clone());
    let content = body_str(body, &["orderContent", "order_content"]).unwrap_or_default();
    let message = body_str(body, &["orderMessage", "order_message"]);
    let pay_type = body_str(body, &["payType", "pay_type"]).unwrap_or_default();
    let status = body_str(body, &["orderStatus", "order_status"]).unwrap_or_else(|| "待支付".to_string());
    let biz_type = body_str(body, &["bizType", "biz_type"]);
    let biz_id = body_i64(body, &["bizId", "biz_id"]);
    let client_id = body_i64(body, &["clientId", "client_id"]);
    let remark = body_str(body, &["remark"]);
    let id = util::scalar(
        conn,
        "INSERT INTO pay_order (order_id, order_number, order_status, biz_type, biz_id, client_id, total_amount, actual_amount, \
         order_content, order_message, pay_type, tenant_id, create_by, create_time, update_by, update_time, remark, del_flag) \
         VALUES ((SELECT COALESCE(MAX(order_id), 0) + 1 FROM pay_order), $1, $2, $3, CAST($4 AS bigint), CAST($5 AS bigint), CAST($6 AS numeric), CAST($7 AS numeric), $8, $9, NULLIF($10,''), \
         $11, CAST($12 AS bigint), NOW(), CAST($12 AS bigint), NOW(), $13, '0') RETURNING order_id::text",
        &[
            Some(order_number.clone()),
            Some(status),
            biz_type,
            biz_id.map(|v| v.to_string()),
            client_id.map(|v| v.to_string()),
            Some(total),
            Some(actual),
            Some(content),
            message,
            Some(pay_type),
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            remark,
        ],
    )
    .await?
    .and_then(|v| v.parse::<i64>().ok())
    .unwrap_or(0);
    okv(get_order(conn, auth, id).await?)
}

async fn order_update(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let order_id = body_i64(body, &["orderId", "order_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("orderId不能为空".into())))?;
    let cur = get_order(conn, auth, order_id).await?;
    let status = body_str(body, &["orderStatus", "order_status"])
        .unwrap_or_else(|| cur.get("orderStatus").and_then(|v| v.as_str()).unwrap_or("待支付").to_string());
    let total = body_money(body, &["totalAmount", "total_amount"])
        .unwrap_or_else(|| cur.get("totalAmount").map(|v| v.to_string()).unwrap_or_else(|| "0".to_string()));
    let actual = body_money(body, &["actualAmount", "actual_amount"])
        .unwrap_or_else(|| cur.get("actualAmount").map(|v| v.to_string()).unwrap_or_else(|| total.clone()));
    let content = body_str(body, &["orderContent", "order_content"])
        .or_else(|| cur.get("orderContent").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let message = body_str(body, &["orderMessage", "order_message"])
        .or_else(|| cur.get("orderMessage").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let pay_type = body_str(body, &["payType", "pay_type"])
        .unwrap_or_else(|| cur.get("payType").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let remark = body_str(body, &["remark"])
        .or_else(|| cur.get("remark").and_then(|v| v.as_str()).map(|s| s.to_string()));
    util::exec(
        conn,
        "UPDATE pay_order SET order_status = $1, total_amount = CAST($2 AS numeric), actual_amount = CAST($3 AS numeric), \
         order_content = $4, order_message = $5, pay_type = NULLIF($6,''), remark = $7, update_by = CAST($8 AS bigint), \
         update_time = NOW() WHERE order_id = CAST($9 AS bigint) AND tenant_id = $10",
        &[
            Some(status),
            Some(total),
            Some(actual),
            content,
            message,
            Some(pay_type),
            remark,
            Some(auth.user_id.to_string()),
            Some(order_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(get_order(conn, auth, order_id).await?)
}

async fn order_delete(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let raw_id = url_decode(raw_id);
    let mut affected = 0u64;
    for id in raw_id.split(',').filter_map(|s| s.trim().parse::<i64>().ok()) {
        affected += util::exec(
            conn,
            "UPDATE pay_order SET del_flag = '1', update_time = NOW() WHERE order_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    okv(json!({ "affected": affected, "deleted": true }))
}

async fn order_delete_by_number(conn: &mut PgConnection, auth: &AuthContext, order_number: &str) -> ApiResult<Value> {
    let order_number = url_decode(order_number);
    let affected = util::exec(
        conn,
        "UPDATE pay_order SET del_flag = '1', update_time = NOW() WHERE order_number = $1 AND tenant_id = $2",
        &[Some(order_number.clone()), Some(auth.tenant_id.clone())],
    )
    .await?;
    if affected == 0 {
        return not_found("支付订单不存在");
    }
    okv(json!({ "orderNumber": order_number, "affected": affected, "deleted": true }))
}

async fn order_export(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let r = order_list(conn, auth, q).await?;
    let rows = r.0.data.as_ref().and_then(|d| d.get("rows")).cloned().unwrap_or(json!([]));
    let count = rows.as_array().map(|a| a.len()).unwrap_or(0);
    okv(json!({ "rows": rows, "total": count, "exported": true }))
}

// ---------------- 发票 ----------------

async fn invoice_list(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let keyword = q.get("keyword").or_else(|| q.get("invoiceHeader")).cloned().unwrap_or_default();
    let order_number = q.get("orderNumber").cloned().unwrap_or_default();
    let rows = util::rows(
        conn,
        &format!(
            "SELECT row_to_json(x)::text FROM (SELECT {INVOICE_COLS} FROM pay_invoice \
             WHERE tenant_id = $1 AND ($2 = '' OR invoice_header ILIKE '%'||$2||'%' OR invoice_number ILIKE '%'||$2||'%' OR order_number ILIKE '%'||$2||'%') \
             AND ($3 = '' OR order_number = $3) ORDER BY invoice_id DESC LIMIT 500) x"
        ),
        &[Some(auth.tenant_id.clone()), Some(keyword), Some(order_number)],
    )
    .await?;
    okv(json!({ "rows": rows, "total": rows.len() }))
}

async fn invoice_create(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let id = util::next_id(conn, "pay_invoice", "invoice_id").await?;
    let order_number = body_str(body, &["orderNumber", "order_number"]);
    let invoice_type = body_str(body, &["invoiceType", "invoice_type"]);
    let header = body_str(body, &["invoiceHeader", "invoice_header"]).unwrap_or_default();
    let number = body_str(body, &["invoiceNumber", "invoice_number"]);
    let phone = body_str(body, &["invoicePhone", "invoice_phone"]);
    let email = body_str(body, &["invoiceEmail", "invoice_email"]);
    let remark = body_str(body, &["invoiceRemark", "invoice_remark", "remark"]);
    util::exec(
        conn,
        "INSERT INTO pay_invoice (invoice_id, order_number, invoice_type, invoice_header, invoice_number, invoice_phone, \
         invoice_email, invoice_remark, tenant_id, create_by, create_time, update_by, update_time) \
         VALUES (CAST($1 AS bigint), $2, $3, $4, $5, $6, $7, $8, $9, CAST($10 AS bigint), NOW(), CAST($10 AS bigint), NOW())",
        &[
            Some(id.to_string()),
            order_number,
            invoice_type,
            Some(header),
            number,
            phone,
            email,
            remark,
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
        ],
    )
    .await?;
    okv(get_invoice(conn, auth, id).await?)
}

async fn invoice_update(conn: &mut PgConnection, auth: &AuthContext, body: &Value) -> ApiResult<Value> {
    let id = body_i64(body, &["invoiceId", "invoice_id"]).ok_or_else(|| ApiError::from(AppError::BadRequest("invoiceId不能为空".into())))?;
    let cur = get_invoice(conn, auth, id).await?;
    let order_number = body_str(body, &["orderNumber", "order_number"])
        .or_else(|| cur.get("orderNumber").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let invoice_type = body_str(body, &["invoiceType", "invoice_type"])
        .or_else(|| cur.get("invoiceType").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let header = body_str(body, &["invoiceHeader", "invoice_header"])
        .unwrap_or_else(|| cur.get("invoiceHeader").and_then(|v| v.as_str()).unwrap_or("").to_string());
    let number = body_str(body, &["invoiceNumber", "invoice_number"])
        .or_else(|| cur.get("invoiceNumber").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let phone = body_str(body, &["invoicePhone", "invoice_phone"])
        .or_else(|| cur.get("invoicePhone").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let email = body_str(body, &["invoiceEmail", "invoice_email"])
        .or_else(|| cur.get("invoiceEmail").and_then(|v| v.as_str()).map(|s| s.to_string()));
    let remark = body_str(body, &["invoiceRemark", "invoice_remark", "remark"])
        .or_else(|| cur.get("invoiceRemark").and_then(|v| v.as_str()).map(|s| s.to_string()));
    util::exec(
        conn,
        "UPDATE pay_invoice SET order_number = $1, invoice_type = $2, invoice_header = $3, invoice_number = $4, \
         invoice_phone = $5, invoice_email = $6, invoice_remark = $7, update_by = CAST($8 AS bigint), update_time = NOW() \
         WHERE invoice_id = CAST($9 AS bigint) AND tenant_id = $10",
        &[
            order_number,
            invoice_type,
            Some(header),
            number,
            phone,
            email,
            remark,
            Some(auth.user_id.to_string()),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    okv(get_invoice(conn, auth, id).await?)
}

async fn invoice_delete(conn: &mut PgConnection, auth: &AuthContext, raw_id: &str) -> ApiResult<Value> {
    let raw_id = url_decode(raw_id);
    let mut affected = 0u64;
    for id in raw_id.split(',').filter_map(|s| s.trim().parse::<i64>().ok()) {
        affected += util::exec(
            conn,
            "DELETE FROM pay_invoice WHERE invoice_id = CAST($1 AS bigint) AND tenant_id = $2",
            &[Some(id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
    }
    okv(json!({ "affected": affected, "deleted": true }))
}

async fn invoice_export(conn: &mut PgConnection, auth: &AuthContext, q: &HashMap<String, String>) -> ApiResult<Value> {
    let r = invoice_list(conn, auth, q).await?;
    let rows = r.0.data.as_ref().and_then(|d| d.get("rows")).cloned().unwrap_or(json!([]));
    let count = rows.as_array().map(|a| a.len()).unwrap_or(0);
    okv(json!({ "rows": rows, "total": count, "exported": true }))
}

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
        // 支付动作：/{channel}/url/{orderNumber}、/query/{orderNumber}、/refund/{orderNumber}
        ("GET", [channel, "url", order_number]) => pay_url(conn, auth, channel, &url_decode(order_number)).await,
        ("POST", ["query", order_number]) => pay_query(conn, auth, &url_decode(order_number)).await,
        ("POST", ["refund", order_number]) => pay_refund(conn, auth, &url_decode(order_number)).await,
        // 订单
        ("GET", ["order", "list"]) => order_list(conn, auth, q).await,
        ("POST", ["order", "export"]) => order_export(conn, auth, q).await,
        ("GET", ["order", id]) if id.parse::<i64>().is_ok() => okv(get_order(conn, auth, id.parse::<i64>().unwrap_or(0)).await?),
        ("POST", ["order"]) => order_create(conn, auth, body).await,
        ("PUT", ["order"]) => order_update(conn, auth, body).await,
        ("DELETE", ["order", id]) => order_delete(conn, auth, id).await,
        ("DELETE", ["order", "orderNumber", num]) => order_delete_by_number(conn, auth, num).await,
        // 发票
        ("GET", ["invoice", "list"]) => invoice_list(conn, auth, q).await,
        ("POST", ["invoice", "export"]) => invoice_export(conn, auth, q).await,
        ("GET", ["invoice", id]) if id.parse::<i64>().is_ok() => okv(get_invoice(conn, auth, id.parse::<i64>().unwrap_or(0)).await?),
        ("POST", ["invoice"]) => invoice_create(conn, auth, body).await,
        ("PUT", ["invoice"]) => invoice_update(conn, auth, body).await,
        ("DELETE", ["invoice", id]) => invoice_delete(conn, auth, id).await,
        _ => okv(Value::Null),
    }
}

pub async fn maybe(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rel = path.strip_prefix("/api/v1/pay/")?;
    let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let handled = match segs.as_slice() {
        ["order", "list"] | ["order", "export"] | ["invoice", "list"] | ["invoice", "export"] => true,
        ["order", id] => id.parse::<i64>().is_ok() || id.split(',').all(|s| s.parse::<i64>().is_ok()),
        ["order", "orderNumber", _] => true,
        ["invoice", id] => id.parse::<i64>().is_ok() || id.split(',').all(|s| s.parse::<i64>().is_ok()),
        ["order"] | ["invoice"] => true,
        ["query", _] | ["refund", _] => true,
        [_, "url", _] => true,
        _ => false,
    };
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
#[cfg(test)]
mod rsa_tests {
    use super::*;

    const TEST_PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAtqUB642ZPKS/ahh7mpG3\nLedJZEK0NuehtS9Ofo/nt17AG3WmWJCiZvymtBO1FFyfFv1uOGUlP8vGhUNslPVA\nFc2SDG1Qy5lXIV/lj05AMD1yzF/H98Z5hDtooHWZhbZq4ItMAp/HR+9gypcHyHeC\nyvXosSu3feuj2by2blTa2edhooUYMHa4jG02DiZKOvLyjMJSyhit0b8qBNawaUiR\nytRZsqzgeQivOyNcLsThS+oKeermkFwoRFuq2Z1ho7bDJ4vaQNxZpqvodg4sJgnK\nF+W12lTgt9FQgRsGFRPj4fy04O3qu+7IRqaRMAlCiyZPWSVHShuVQCjLFZr/QB5m\nOwIDAQAB\n-----END PUBLIC KEY-----\n";
    const TEST_SIGNATURE_B64: &str = "qbUnrrHvnAACujLasqLley82kb8hKJwpkRB4vAcq5lziuBcWyGsVQIAZhlk1+USQQwxEZ08pClM40yNLGy8NoDgZ7wKskeClPVoW95BC9jGZPF1ECgu5Q53ild9yar7VIVRILSW4oAxMLQAbc80FMAryhSyLQSzA3AFONmr5PN02oKDSWnTX0GRhOzS0BuMHaeR8L0izTFJAryw3hHucQRvYFjAlxBn5SIlrNwTwbLuML+lKiGJ0/li39W26zXTOt5VbjaEyvTPm0hlRWjpwmQOYLfR/IPn0lf4VhKt29QfrY4EAC/vttuE2qgmI7Urgha2HUwvaUKvgpNIRNKqzaA==";

    #[test]
    fn rsa2_spki_public_key_verifies_signature() {
        let key = parse_rsa_public_key_pkcs1_der(TEST_PUBLIC_KEY_PEM).expect("parse public key");
        assert!(rsa_callback_signature_valid(&key, "alipay", "ORDER-RSA-1", "pay", TEST_SIGNATURE_B64));
        assert!(rsa_callback_signature_valid(&key, "ALIPAY", "ORDER-RSA-1", "pay", TEST_SIGNATURE_B64));
        assert!(!rsa_callback_signature_valid(&key, "alipay", "ORDER-RSA-1", "refund", TEST_SIGNATURE_B64));
        assert!(!rsa_callback_signature_valid(&key, "alipay", "ORDER-RSA-1", "pay", "not-base64!!"));
    }

    #[test]
    fn rsa2_accepts_urlsafe_unpadded_signature() {
        let key = parse_rsa_public_key_pkcs1_der(TEST_PUBLIC_KEY_PEM).expect("parse public key");
        let alt = TEST_SIGNATURE_B64.replace('+', "-").replace('/', "_").replace('=', "");
        assert!(rsa_callback_signature_valid(&key, "alipay", "ORDER-RSA-1", "pay", &alt));
    }
}
