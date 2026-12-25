//! 全局鉴权与 RBAC 中间件（Wave 0）：
//! - 除公共接口（健康检查、登录/验证码/租户、i18n 公共词条/语言清单、OpenAPI）外，全部请求必须携带有效 JWT；
//! - 按模块前缀 / 权限点校验 RBAC（admin 角色拥有全部权限）；
//! - 写操作（POST/PUT/DELETE/PATCH）自动记录 `sys_oper_log` 操作日志；
//! - 把 `AuthContext` 注入请求扩展，供处理器读取当前用户。

use std::collections::HashSet;
#[cfg(test)]
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use hede_ERP_common::i18n::t;
use hede_ERP_common::ApiEnvelope;
use serde_json::Value;
use sqlx::{PgPool, Row};

use crate::auth;
use crate::cache::SessionInfo;
use crate::locale;
use crate::routes::AppState;

#[derive(Clone, Debug)]
pub struct AuthContext {
    pub user_id: i64,
    pub tenant_id: String,
    pub user_name: String,
    pub is_admin: bool,
    /// 当前用户全部角色 key（用于字段级权限匹配；admin 为通配）
    pub role_keys: Vec<String>,
    pub perms: Arc<HashSet<String>>,
}

impl AuthContext {
    pub fn has_perm(&self, perm: &str) -> bool {
        self.is_admin || self.perms.contains(perm)
    }
}

/// 加载用户上下文：校验账号启用状态，读取角色与菜单权限点（admin 为通配）。
pub async fn load_context(pool: &PgPool, user_id: i64) -> Option<AuthContext> {
    let row = sqlx::query(
        "SELECT user_id, tenant_id, user_name, status, del_flag FROM sys_user WHERE user_id = $1 LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
    .ok()??;
    let status: Option<String> = row.try_get("status").ok();
    let del_flag: Option<String> = row.try_get("del_flag").ok();
    if status.as_deref().unwrap_or("0") != "0" || del_flag.as_deref().unwrap_or("0") != "0" {
        return None;
    }
    let roles = auth::user_roles(pool, user_id).await;
    let role_keys: Vec<String> = roles.iter().map(|(_, key, _)| key.clone()).collect();
    let is_admin = roles.iter().any(|(_, key, _)| key == "admin");
    let mut perms: HashSet<String> = HashSet::new();
    if !is_admin {
        let rows = sqlx::query(
            "SELECT DISTINCT m.perms FROM sys_menu m \
             JOIN sys_role_menu rm ON rm.menu_id = m.menu_id \
             JOIN sys_user_role ur ON ur.role_id = rm.role_id \
             JOIN sys_role r ON r.role_id = ur.role_id \
             WHERE ur.user_id = $1 AND r.status = '0' AND r.del_flag = '0' \
               AND m.status = '0' AND m.perms IS NOT NULL AND m.perms <> ''",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();
        for item in rows {
            if let Ok(perm) = item.try_get::<String, _>("perms") {
                if !perm.trim().is_empty() {
                    perms.insert(perm);
                }
            }
        }
    }
    Some(AuthContext {
        user_id,
        tenant_id: row.try_get::<String, _>("tenant_id").unwrap_or_default(),
        user_name: row.try_get::<String, _>("user_name").unwrap_or_default(),
        is_admin,
        role_keys,
        perms: Arc::new(perms),
    })
}

fn is_public(method: &Method, path: &str) -> bool {
    matches!(path, "/health" | "/openapi.json")
        || path.starts_with("/auth/")
        || matches!(
            path,
            "/api/v1/app/auth/login"
                | "/api/v1/app/auth/smsCode"
                | "/api/v1/app/auth/smsLogin"
                | "/api/v1/app/auth/socialLogin"
                | "/api/v1/app/auth/xcxLogin"
                | "/api/v1/app/auth/tenant/list"
                | "/api/v1/auth/register"
                | "/api/v1/auth/social/callback"
                | "/api/v1/resource/email/code"
                | "/api/v1/resource/sms/code"
        )
        || path == "/api/v1/i18n/locales"
        || (method == Method::GET && path == "/api/v1/i18n/entries")
        || (path.starts_with("/api/v1/pay/") && path.ends_with("/notify"))
        || matches!(
            path,
            "/api/v1/iot/video/callbacks/stream"
                | "/api/v1/iot/video/callbacks/publish"
                | "/api/v1/iot/video/callbacks/play"
                | "/api/v1/iot/video/callbacks/http-access"
        )
        || path.starts_with("/api/v1/ai/engineering/connector/")
        || (method == Method::POST && path == "/api/v1/erp/pay/gateway/callback")
}

enum Requirement {
    /// 任意已登录用户
    Any,
    /// 仅 admin 角色
    Admin,
    /// 需要列出的任意一个精确权限点
    Perms(&'static [&'static str]),
    /// 需要单个精确权限点（运行时拼接，用于通用单据引擎资源）
    Perm(String),
    /// 需要任意一个权限点前缀（如 "fin:"）
    Prefixes(&'static [&'static str]),
}

/// 按钮级权限：业务写操作映射到具体按钮权限点（add/edit/delete/confirm/...），
/// admin 以通配通过；普通角色需在角色-菜单中被授予对应按钮权限。
fn write_perm(method: &Method, path: &str) -> Option<&'static [&'static str]> {
    let is_post = method == Method::POST;
    let is_del = method == Method::DELETE;
    // Day 122：排程/考勤、过程/出货检验、设备点检、MES 安灯等非通用路由的按钮权限强制补漏
    if path.starts_with("/api/v1/erp/sch/") {
        if path.starts_with("/api/v1/erp/sch/teamSchedule") {
            if path.ends_with("/export") { return Some(&["sch:employeeSchedule:list"]); }
            if path == "/api/v1/erp/sch/teamSchedule" { return Some(if is_post { &["sch:employeeSchedule:add"] } else { &["sch:employeeSchedule:edit"] }); }
            if is_del { return Some(&["sch:employeeSchedule:remove"]); }
            return Some(&["sch:employeeSchedule:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/planteam") {
            if path.ends_with("/export") { return Some(&["sch:plan:list"]); }
            if path == "/api/v1/erp/sch/planteam" { return Some(if is_post { &["sch:plan:add"] } else { &["sch:plan:edit"] }); }
            if is_del { return Some(&["sch:plan:remove"]); }
            return Some(&["sch:plan:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/plan") {
            if path.ends_with("/export") { return Some(&["sch:plan:list"]); }
            if path.ends_with("/close") { return Some(&["sch:plan:close"]); }
            if path.ends_with("/preview") { return Some(&["sch:plan:preview"]); }
            if path.ends_with("/publish") { return Some(&["sch:plan:publish"]); }
            if path.ends_with("/freeze-future") || path.ends_with("/matrix") { return Some(&["sch:plan:edit"]); }
            if path == "/api/v1/erp/sch/plan" { return Some(if is_post { &["sch:plan:add"] } else { &["sch:plan:edit"] }); }
            if is_del { return Some(&["sch:plan:remove"]); }
            return Some(&["sch:plan:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/employeeSchedule") {
            if path.ends_with("/export") { return Some(&["sch:employeeSchedule:list"]); }
            if path.ends_with("/generate") { return Some(&["sch:employeeSchedule:generate"]); }
            if path == "/api/v1/erp/sch/employeeSchedule" { return Some(if is_post { &["sch:employeeSchedule:add"] } else { &["sch:employeeSchedule:edit"] }); }
            if is_del { return Some(&["sch:employeeSchedule:remove"]); }
            return Some(&["sch:employeeSchedule:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/attendance") {
            if path.ends_with("/export") { return Some(&["sch:attendance:list"]); }
            if path.contains("/face/mark-") { return Some(&["sch:attendance:mark"]); }
            if path == "/api/v1/erp/sch/attendance" { return Some(if is_post { &["sch:attendance:add"] } else { &["sch:attendance:edit"] }); }
            if is_del { return Some(&["sch:attendance:remove"]); }
            return Some(&["sch:attendance:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/shift") {
            if path.ends_with("/export") { return Some(&["sch:shift:list"]); }
            if path == "/api/v1/erp/sch/shift" { return Some(if is_post { &["sch:shift:add"] } else { &["sch:shift:edit"] }); }
            if is_del { return Some(&["sch:shift:remove"]); }
            return Some(&["sch:shift:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/team") {
            if path.ends_with("/export") { return Some(&["sch:team:list"]); }
            if path.ends_with("/overlap") { return Some(&["sch:team:overlap"]); }
            if path == "/api/v1/erp/sch/team" { return Some(if is_post { &["sch:team:add"] } else { &["sch:team:edit"] }); }
            if is_del { return Some(&["sch:team:remove"]); }
            return Some(&["sch:team:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/holiday") {
            if path.ends_with("/export") { return Some(&["sch:holiday:list"]); }
            if path.ends_with("/batch") || path.ends_with("/batch-preview") { return Some(&["sch:holiday:batch"]); }
            if path == "/api/v1/erp/sch/holiday" { return Some(if is_post { &["sch:holiday:add"] } else { &["sch:holiday:edit"] }); }
            if is_del { return Some(&["sch:holiday:remove"]); }
            return Some(&["sch:holiday:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/punchRule") {
            if path.ends_with("/export") { return Some(&["sch:punchRule:list"]); }
            if path.ends_with("/preview") { return Some(&["sch:punchRule:preview"]); }
            if path == "/api/v1/erp/sch/punchRule" { return Some(if is_post { &["sch:punchRule:add"] } else { &["sch:punchRule:edit"] }); }
            if is_del { return Some(&["sch:punchRule:remove"]); }
            return Some(&["sch:punchRule:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/worker") {
            if path.ends_with("/export") { return Some(&["sch:worker:list"]); }
            if path.ends_with("/certificates") { return Some(&["sch:worker:cert"]); }
            if path == "/api/v1/erp/sch/worker" { return Some(if is_post { &["sch:worker:add"] } else { &["sch:worker:edit"] }); }
            if is_del { return Some(&["sch:worker:remove"]); }
            return Some(&["sch:worker:edit"]);
        }
        if path.starts_with("/api/v1/erp/sch/apply") {
            if path.ends_with("/retry") { return Some(&["sch:apply:add"]); }
            return Some(&["sch:apply:add"]);
        }
        return Some(&["sch:plan:edit"]);
    }
    // IPQC/OQC/设备点检/安灯在 sys_menu 中仅有列表权限，无独立按钮权限点；
    // 写操作分别落到同模块已存在的按钮权限（QC 判定/设备/派工），避免退回读权限前缀放行。
    if path.starts_with("/api/v1/erp/qc/ipqc") {
        if path.ends_with("/export") { return Some(&["qc:ipqc:list"]); }
        if path.ends_with("/judge") { return Some(&["qc:iqc:pass", "qc:iqc:fail"]); }
        if path.ends_with("/actions/pass") { return Some(&["qc:iqc:pass"]); }
        if path.ends_with("/actions/fail") { return Some(&["qc:iqc:fail"]); }
        if path == "/api/v1/erp/qc/ipqc" { return Some(if is_post { &["qc:iqc:add"] } else { &["qc:iqc:edit"] }); }
        if is_del { return Some(&["qc:iqc:delete"]); }
        return Some(&["qc:iqc:edit"]);
    }
    if path.starts_with("/api/v1/erp/qc/oqc") {
        if path.ends_with("/export") { return Some(&["qc:oqc:list"]); }
        if path.ends_with("/judge") { return Some(&["qc:iqc:pass", "qc:iqc:fail"]); }
        if path.ends_with("/actions/pass") { return Some(&["qc:iqc:pass"]); }
        if path.ends_with("/actions/fail") { return Some(&["qc:iqc:fail"]); }
        if path == "/api/v1/erp/qc/oqc" { return Some(if is_post { &["qc:iqc:add"] } else { &["qc:iqc:edit"] }); }
        if is_del { return Some(&["qc:iqc:delete"]); }
        return Some(&["qc:iqc:edit"]);
    }
    if path.starts_with("/api/v1/erp/qc/sampling-plans") {
        if path.ends_with("/export") || path.ends_with("/resolve") { return Some(&["qc:sampling:list"]); }
        if path == "/api/v1/erp/qc/sampling-plans" { return Some(if is_post { &["qc:sampling:add"] } else { &["qc:sampling:edit"] }); }
        if is_del { return Some(&["qc:sampling:delete"]); }
        return Some(&["qc:sampling:edit"]);
    }
    if path.starts_with("/api/v1/erp/qc/iqcs") && path.ends_with("/judge") {
        return Some(&["qc:iqc:pass", "qc:iqc:fail"]);
    }
    if path.starts_with("/api/v1/erp/eq/inspections") {
        if path.ends_with("/export") { return Some(&["eq:inspection:list"]); }
        if path == "/api/v1/erp/eq/inspections" { return Some(if is_post { &["eq:equipment:add"] } else { &["eq:equipment:edit"] }); }
        if is_del { return Some(&["eq:equipment:delete"]); }
        return Some(&["eq:equipment:edit"]);
    }
    if path.starts_with("/api/v1/erp/mes/andon") {
        if path.ends_with("/export") { return Some(&["mes:andon:list"]); }
        if path == "/api/v1/erp/mes/andon" { return Some(if is_post { &["mes:dispatch:add"] } else { &["mes:dispatch:edit"] }); }
        if is_del { return Some(&["mes:dispatch:delete"]); }
        return Some(&["mes:dispatch:edit"]);
    }
    // Day 117：按钮权限后端强制补漏——销售/采购单数路径、财务实际路径与原版按钮权限对齐
    if path == "/api/v1/erp/so/quotation" || path.starts_with("/api/v1/erp/so/quotation/") {
        if path.ends_with("/export") {
            return Some(&["so:quotation:list", "so:quotation:export"]);
        }
        if path.contains("/confirm/") {
            return Some(&["so:quotation:accept", "so:quotation:edit"]);
        }
        if path.contains("/convertToOrder/") {
            return Some(&["so:quotation:accept", "so:quotation:add"]);
        }
        if path == "/api/v1/erp/so/quotation" {
            return Some(if is_post { &["so:quotation:add"] } else { &["so:quotation:edit"] });
        }
        if is_del {
            return Some(&["so:quotation:delete"]);
        }
        return Some(&["so:quotation:edit"]);
    }
    if path == "/api/v1/erp/so/contract" || path.starts_with("/api/v1/erp/so/contract/") {
        if path.ends_with("/export") {
            return Some(&["so:contract:list", "so:contract:export"]);
        }
        if path.ends_with("/submit") {
            return Some(&["so:contract:activate", "so:contract:edit"]);
        }
        if path.ends_with("/terminate") {
            return Some(&["so:contract:terminate"]);
        }
        if path == "/api/v1/erp/so/contract" {
            return Some(if is_post { &["so:contract:add"] } else { &["so:contract:edit"] });
        }
        if is_del {
            return Some(&["so:contract:delete"]);
        }
        return Some(&["so:contract:edit"]);
    }
    if path == "/api/v1/erp/so/return" || path.starts_with("/api/v1/erp/so/return/") {
        if path.ends_with("/export") {
            return Some(&["so:return:list", "so:return:export"]);
        }
        if path.contains("/confirm/") || path.ends_with("/submit") {
            return Some(&["so:return:confirm", "so:return:edit"]);
        }
        if path.contains("/execute/") {
            return Some(&["so:return:complete"]);
        }
        if path == "/api/v1/erp/so/return" {
            return Some(if is_post { &["so:return:add"] } else { &["so:return:edit"] });
        }
        if is_del {
            return Some(&["so:return:delete"]);
        }
        return Some(&["so:return:edit"]);
    }
    if path == "/api/v1/erp/so/invoice" || path.starts_with("/api/v1/erp/so/invoice/") {
        if path.ends_with("/export") {
            return Some(&["so:invoice:list", "so:invoice:export"]);
        }
        if path.contains("/cancel/") || path.contains("/redFlush/") {
            return Some(&["so:invoice:cancel"]);
        }
        if path.contains("/verify/") {
            return Some(&["so:invoice:verify"]);
        }
        if path.contains("/draft-from-order/") {
            return Some(&["so:invoice:add"]);
        }
        if path.ends_with("/submit") {
            return Some(&["so:invoice:verify", "so:invoice:edit"]);
        }
        if path == "/api/v1/erp/so/invoice" {
            return Some(if is_post { &["so:invoice:add"] } else { &["so:invoice:edit"] });
        }
        if is_del {
            return Some(&["so:invoice:delete"]);
        }
        return Some(&["so:invoice:edit"]);
    }
    if path == "/api/v1/erp/pu/contract" || path.starts_with("/api/v1/erp/pu/contract/") {
        if path.ends_with("/export") {
            return Some(&["pu:contract:list", "pu:contract:export"]);
        }
        if path.ends_with("/submit") {
            return Some(&["pu:contract:activate", "pu:contract:edit"]);
        }
        if path.contains("/createOrder/") {
            return Some(&["pu:contract:complete", "pu:contract:activate"]);
        }
        if path == "/api/v1/erp/pu/contract" {
            return Some(if is_post { &["pu:contract:add"] } else { &["pu:contract:edit"] });
        }
        if is_del {
            return Some(&["pu:contract:delete"]);
        }
        return Some(&["pu:contract:edit"]);
    }
    if path == "/api/v1/erp/pu/invoice" || path.starts_with("/api/v1/erp/pu/invoice/") {
        if path.ends_with("/export") {
            return Some(&["pu:invoice:list", "pu:invoice:export"]);
        }
        if path.ends_with("/receipt-candidates") || path.contains("/match/") || path.contains("/vendor-billing/") {
            return Some(&["pu:invoice:list"]);
        }
        if path.contains("/generateFromPo/") || path.ends_with("/generateFromReceipts") {
            return Some(&["pu:invoice:add"]);
        }
        if path.contains("/cancel/") || path.contains("/redFlush/") {
            return Some(&["pu:invoice:cancel"]);
        }
        if path.contains("/verify/") || path.contains("/certify/") {
            return Some(&["pu:invoice:verify"]);
        }
        if path == "/api/v1/erp/pu/invoice" {
            return Some(if is_post { &["pu:invoice:add"] } else { &["pu:invoice:edit"] });
        }
        if is_del {
            return Some(&["pu:invoice:delete"]);
        }
        return Some(&["pu:invoice:edit"]);
    }
    if path == "/api/v1/erp/pu/return" || path.starts_with("/api/v1/erp/pu/return/") {
        if path.ends_with("/export") {
            return Some(&["pu:return:list", "pu:return:export"]);
        }
        if path.ends_with("/sources") || path.contains("/sources/") || path.contains("/receipts") {
            return Some(&["pu:return:list"]);
        }
        if path.contains("/confirm/") || path.ends_with("/submit") {
            return Some(&["pu:return:confirm", "pu:return:edit"]);
        }
        if path.contains("/execute/") {
            return Some(&["pu:return:complete"]);
        }
        if path == "/api/v1/erp/pu/return" {
            return Some(if is_post { &["pu:return:add"] } else { &["pu:return:edit"] });
        }
        if is_del {
            return Some(&["pu:return:delete"]);
        }
        return Some(&["pu:return:edit"]);
    }
    if path == "/api/v1/erp/fin/gl/account" || path.starts_with("/api/v1/erp/fin/gl/account/") {
        if path.ends_with("/export") {
            return Some(&["fin:account:list", "fin:account:export"]);
        }
        if path == "/api/v1/erp/fin/gl/account" {
            return Some(if is_post { &["fin:account:add"] } else { &["fin:account:edit"] });
        }
        if is_del {
            return Some(&["fin:account:delete"]);
        }
        return Some(&["fin:account:edit"]);
    }
    if path == "/api/v1/erp/fin/gl/voucher" || path.starts_with("/api/v1/erp/fin/gl/voucher/") {
        if path.ends_with("/export") {
            return Some(&["fin:voucher:list", "fin:voucher:export"]);
        }
        if path.contains("/post/") {
            return Some(&["fin:voucher:post"]);
        }
        if path.contains("/unpost/") {
            return Some(&["fin:voucher:unpost"]);
        }
        if path.contains("/cancel/") {
            return Some(&["fin:voucher:delete", "fin:voucher:edit", "fin:voucher:post"]);
        }
        if path == "/api/v1/erp/fin/gl/voucher" {
            return Some(if is_post { &["fin:voucher:add"] } else { &["fin:voucher:edit"] });
        }
        if is_del {
            return Some(&["fin:voucher:delete"]);
        }
        return Some(&["fin:voucher:edit"]);
    }
    if path == "/api/v1/erp/fin/arap/receipt" || path.starts_with("/api/v1/erp/fin/arap/receipt/") {
        if path.ends_with("/export") {
            return Some(&["fin:receipt:list", "fin:receipt:export"]);
        }
        if path.ends_with("/partner-options") {
            return Some(&["fin:receipt:list"]);
        }
        return Some(&["fin:receipt:add"]);
    }
    // Day 26 / Batch P-4：生产工单 / 直接件补链原版路径按钮权限（兼容旧 prd:wo:* 按钮）
    if path == "/erp/prd/work" || path.starts_with("/erp/prd/work/") {
        if path == "/erp/prd/work/export" {
            return Some(&["prd:work:export", "prd:work:list"]);
        }
        if path == "/erp/prd/work" {
            return Some(if is_post { &["prd:work:add", "prd:wo:add"] } else { &["prd:work:edit", "prd:wo:edit"] });
        }
        if path == "/erp/prd/work/with-resources" {
            return Some(if is_post {
                &["prd:work:add", "prd:wo:add", "prd:workOrderResource:add"]
            } else {
                &["prd:work:edit", "prd:wo:edit"]
            });
        }
        if path.ends_with("/prepare-issue") || path.ends_with("/direct-component-link") {
            return Some(&["prd:work:edit", "prd:requirement:edit", "prd:wo:edit"]);
        }
        if path.ends_with("/submit") || path.contains("/release/") || path.contains("/start/")
            || path.contains("/complete/") || path.contains("/close/") || path.contains("/mes-dispatch/retry")
            || path.ends_with("/bind-trace-number-rules")
        {
            return Some(&["prd:work:edit", "prd:wo:edit"]);
        }
        if is_del {
            return Some(&["prd:work:remove", "prd:wo:delete"]);
        }
        return Some(&["prd:work:edit", "prd:wo:edit"]);
    }
    // Day 25 / Batch P-3：生产计划 / 物料需求原版路径按钮权限
    if path == "/erp/prd/plan" || path.starts_with("/erp/prd/plan/") {
        if path == "/erp/prd/plan/export" {
            return Some(&["prd:plan:export", "prd:plan:list"]);
        }
        if path == "/erp/prd/plan" {
            return Some(if is_post { &["prd:plan:add"] } else { &["prd:plan:edit"] });
        }
        if is_del {
            return Some(&["prd:plan:remove", "prd:plan:delete"]);
        }
        return Some(&["prd:plan:edit"]);
    }
    if path == "/erp/prd/requirement" || path.starts_with("/erp/prd/requirement/") {
        if path == "/erp/prd/requirement/export" {
            return Some(&["prd:requirement:export", "prd:requirement:list"]);
        }
        if path == "/erp/prd/requirement" {
            return Some(if is_post { &["prd:requirement:add"] } else { &["prd:requirement:edit"] });
        }
        if is_del {
            return Some(&["prd:requirement:remove"]);
        }
        if path.ends_with("/importBomDetails") {
            return Some(&["prd:requirement:query", "prd:requirement:list"]);
        }
        return Some(&["prd:requirement:list"]);
    }
    // Day 24 / Batch P-2：生产报工 / 工单资源 / 产能日历 / 返工订单原版路径按钮权限
    if path.starts_with("/erp/prd/report") {
        if path.ends_with("/export") {
            return Some(&["prd:report:export", "prd:report:list"]);
        }
        if path == "/erp/prd/report" {
            return Some(if is_post { &["prd:report:add"] } else { &["prd:report:edit"] });
        }
        if is_del {
            return Some(&["prd:report:remove"]);
        }
    }
    if path.starts_with("/erp/prd/workOrderResource") {
        if path.ends_with("/export") {
            return Some(&["prd:workOrderResource:export", "prd:workOrderResource:list"]);
        }
        if path == "/erp/prd/workOrderResource" {
            return Some(if is_post { &["prd:workOrderResource:add"] } else { &["prd:workOrderResource:edit"] });
        }
        if path.contains("/batch/") {
            return Some(&["prd:workOrderResource:add"]);
        }
        if is_del {
            return Some(&["prd:workOrderResource:remove"]);
        }
        return Some(&["prd:workOrderResource:edit"]);
    }
    if path.starts_with("/erp/prd/capacityCalendar") {
        if path.ends_with("/export") {
            return Some(&["prd:capacityCalendar:export", "prd:capacityCalendar:list"]);
        }
        if path.ends_with("/generate") {
            return Some(&["prd:capacityCalendar:edit"]);
        }
        if path == "/erp/prd/capacityCalendar" {
            return Some(if is_post { &["prd:capacityCalendar:add"] } else { &["prd:capacityCalendar:edit"] });
        }
        if is_del {
            return Some(&["prd:capacityCalendar:remove"]);
        }
        return Some(&["prd:capacityCalendar:edit"]);
    }
    if path.starts_with("/erp/prd/rework") {
        if path.ends_with("/export") {
            return Some(&["prd:rework:export", "prd:rework:list"]);
        }
        if path.contains("/start/") {
            return Some(&["prd:rework:start", "prd:rework:edit"]);
        }
        if path.contains("/complete/") {
            return Some(&["prd:rework:complete", "prd:rework:edit"]);
        }
        if path.contains("/issue/") {
            return Some(&["prd:rework:issue", "prd:rework:edit"]);
        }
        if path.contains("/receive/") {
            return Some(&["prd:rework:receive", "prd:rework:edit"]);
        }
        if path == "/erp/prd/rework" {
            return Some(if is_post { &["prd:rework:add"] } else { &["prd:rework:edit"] });
        }
        if is_del {
            return Some(&["prd:rework:remove"]);
        }
        return Some(&["prd:rework:edit"]);
    }
    // Day 24 / Batch P-1：委外订单原版路径按钮权限
    if path == "/erp/prd/subcontract" || path.starts_with("/erp/prd/subcontract/") {
        if path == "/erp/prd/subcontract/export" {
            return Some(&["prd:subcontract:export", "prd:subcontract:list"]);
        }
        if path == "/erp/prd/subcontract" {
            return Some(if is_post { &["prd:subcontract:add"] } else { &["prd:subcontract:edit"] });
        }
        if path.starts_with("/erp/prd/subcontract/quote") || path.starts_with("/erp/prd/subcontract/doc")
            || path.ends_with("/release") || path.contains("/release/")
            || path.contains("/start/") || path.contains("/complete/") || path.contains("/close/")
            || path.contains("/issue/") || path.contains("/receive/") || path.contains("/generate-snapshot/")
            || path.contains("/submit/")
        {
            return Some(&["prd:subcontract:edit"]);
        }
        if is_del {
            return Some(&["prd:subcontract:remove", "prd:subcontract:delete"]);
        }
    }
    // Day 23 / Batch B-9：认证到货 / 收货原版路径按钮权限
    if path.starts_with("/erp/wm/arrivalnotice/certified") {
        if path.ends_with("/submit") || path.ends_with("/synchronize") {
            return Some(&["wm:arrivalnotice:submit"]);
        }
        return Some(&["wm:arrivalnotice:add"]);
    }
    if path.starts_with("/erp/wm/receive/certified") {
        if path.ends_with("/submit") {
            return Some(&["wm:receive:submit"]);
        }
        if path.ends_with("/shelf-data") || path.contains("/shelf/") {
            return Some(&["wm:receive:shelf"]);
        }
        if path.contains("/execute/") {
            return Some(&["wm:receive:execute"]);
        }
        return Some(&["wm:receive:add"]);
    }
    // Day 21 / Batch B-6：erp/wm 原版路径按钮级权限点（@SaCheckPermission 对齐）
    if path == "/api/v1/erp/wm/stock" || path.starts_with("/api/v1/erp/wm/stock/") {
        if path.ends_with("/export") {
            return Some(&["wm:stock:export", "erp:stock:list"]);
        }
        if path == "/api/v1/erp/wm/stock" && is_post {
            return Some(&["wm:stock:add", "erp:stock:list"]);
        }
        if is_del {
            return Some(&["wm:stock:remove", "erp:stock:list"]);
        }
        return Some(&["wm:stock:edit", "erp:stock:list"]);
    }
    if path == "/api/v1/erp/wm/stocktx" || path.starts_with("/api/v1/erp/wm/stocktx/") {
        return Some(&["wm:stocktx:list", "erp:stock-tx:list", "erp:stock:list"]);
    }
    if path == "/api/v1/erp/wm/miscissue" || path.starts_with("/api/v1/erp/wm/miscissue/") {
        if path.ends_with("/export") {
            return Some(&["wm:miscissue:export", "wm:issue:list", "wm:issue:export"]);
        }
        if path == "/api/v1/erp/wm/miscissue" && is_post {
            return Some(&["wm:miscissue:add", "wm:issue:add"]);
        }
        if is_del {
            return Some(&["wm:miscissue:remove", "wm:issue:delete"]);
        }
        return Some(&["wm:miscissue:edit", "wm:issue:edit"]);
    }
    if path == "/api/v1/erp/wm/miscrecpt" || path.starts_with("/api/v1/erp/wm/miscrecpt/") {
        if path.ends_with("/export") {
            return Some(&["wm:miscrecpt:export", "wm:recpt:list", "wm:recpt:export"]);
        }
        if path == "/api/v1/erp/wm/miscrecpt" && is_post {
            return Some(&["wm:miscrecpt:add", "wm:recpt:add"]);
        }
        if is_del {
            return Some(&["wm:miscrecpt:remove", "wm:recpt:delete"]);
        }
        return Some(&["wm:miscrecpt:edit", "wm:recpt:edit"]);
    }
    if path == "/api/v1/erp/wm/transfer" || path.starts_with("/api/v1/erp/wm/transfer/") {
        if path.ends_with("/export") {
            return Some(&["wm:transfer:export", "wm:transfer:list"]);
        }
        if path.ends_with("/takeoff/cancel") {
            return Some(&["wm:transfer:cancelTakeoff"]);
        }
        if path == "/api/v1/erp/wm/transfer" && is_post {
            return Some(&["wm:transfer:add"]);
        }
        if is_del {
            return Some(&["wm:transfer:remove", "wm:transfer:delete"]);
        }
        return Some(&["wm:transfer:edit"]);
    }
    if path == "/api/v1/erp/wm/salesIssue" || path.starts_with("/api/v1/erp/wm/salesIssue/") {
        if path.ends_with("/export") {
            return Some(&["wm:salesIssue:export", "erp:issue:list"]);
        }
        if path.starts_with("/api/v1/erp/wm/salesIssue/confirm/") {
            return Some(&["wm:salesIssue:confirm", "erp:issue:confirm"]);
        }
        if path.starts_with("/api/v1/erp/wm/salesIssue/complete/") {
            return Some(&["wm:salesIssue:complete", "erp:issue:complete"]);
        }
        if path.ends_with("/oqc") && is_post {
            return Some(&["wm:salesIssue:confirm", "erp:issue:confirm"]);
        }
        if path == "/api/v1/erp/wm/salesIssue" && is_post {
            return Some(&["wm:salesIssue:add", "erp:issue:add"]);
        }
        if is_del {
            return Some(&["wm:salesIssue:remove", "erp:issue:delete"]);
        }
        return Some(&["wm:salesIssue:edit", "erp:issue:edit"]);
    }
    if path == "/api/v1/erp/wm/reservation" || path.starts_with("/api/v1/erp/wm/reservation/") {
        if path.ends_with("/reserve") && is_post {
            return Some(&["wm:reservation:add"]);
        }
        return Some(&["wm:reservation:edit", "wm:reservation:release"]);
    }
    // Day 22 / Batch B-7：SN 身份 / 序列选择 / 追溯授权 / 收货金额更正（细粒度权限在处理器内二次校验）
    if path == "/api/v1/erp/wm/sn/reserve" {
        return Some(&["wm:sn:add", "erp:sn:add"]);
    }
    if path.starts_with("/api/v1/erp/wm/sn/") && path.ends_with("/retire") {
        return Some(&["wm:sn:add", "wm:sn:remove", "erp:sn:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/sn/") && path.ends_with("/aliases") {
        return Some(&["wm:sn:edit", "erp:sn:edit"]);
    }
    if path == "/api/v1/erp/wm/serial-selections" {
        return Some(&[
            "wm:salesIssue:edit", "wm:productionissue:edit", "wm:receive:edit", "wm:miscissue:edit",
            "wm:miscrecpt:edit", "wm:transfer:edit", "wm:stocktaking:edit", "wm:materialReturn:edit",
            "wm:materialHandover:edit", "so:return:edit", "pu:return:edit", "prd:rework:edit",
            "wm:subcontractIssue:edit", "wm:subcontractReceive:edit", "erp:issue:edit", "wm:issue:edit",
            "wm:recpt:edit", "erp:stock:edit", "wm:stock:edit",
        ]);
    }
    if path == "/api/v1/erp/wm/trace-authorization/backflush-reservation" {
        return Some(&["wm:productionissue:edit", "prd:workorder:edit"]);
    }
    if path == "/api/v1/erp/wm/trace-authorization/production-lot" {
        return Some(&["wm:productionrecpt:add"]);
    }
    if path == "/api/v1/erp/wm/receipt-amount-correction" {
        return Some(&["wm:receive:amountCorrection"]);
    }
    // Day 23 / Batch B-8：委外发料 / 委外收货（原版权限点 prd:subcontract:issue / receive，兼容既有委外编辑权限）
    if path == "/api/v1/erp/wm/sc-issue" || path.starts_with("/api/v1/erp/wm/sc-issue/") {
        return Some(&[
            "prd:subcontract:issue", "prd:subcontract:edit", "wm:subcontractIssue:edit", "wm:subcontractIssue:add",
        ]);
    }
    if path == "/api/v1/erp/wm/sc-receive" || path.starts_with("/api/v1/erp/wm/sc-receive/") {
        return Some(&[
            "prd:subcontract:receive", "prd:subcontract:edit", "wm:subcontractReceive:edit", "wm:subcontractReceive:add",
        ]);
    }
    // 字典 / 参数管理（读权限由 requirement 的 system:dict:/system:config: 前缀控制）
    if path.starts_with("/api/v1/system/dicts") {
        if is_post {
            return Some(&["system:dict:add"]);
        }
        if is_del {
            return Some(&["system:dict:delete"]);
        }
        return Some(&["system:dict:edit"]);
    }
    if path == "/api/v1/system/configs" || path.starts_with("/api/v1/system/configs/") {
        if is_post {
            return Some(&["system:config:add"]);
        }
        if is_del {
            return Some(&["system:config:delete"]);
        }
        return Some(&["system:config:edit"]);
    }
    // 采购申请
    if path.starts_with("/api/v1/erp/pu/requisitions") {
        if path.ends_with("/submit") {
            return Some(&["pu:requisition:submit"]);
        }
        if path.ends_with("/approve") || path.ends_with("/reject") {
            return Some(&["pu:requisition:approve"]);
        }
        if path.ends_with("/cancel") {
            return Some(&["pu:requisition:cancel"]);
        }
        if path.ends_with("/convert") {
            return Some(&["pu:requisition:convert"]);
        }
        if path == "/api/v1/erp/pu/requisitions" && is_post {
            return Some(&["pu:requisition:add"]);
        }
        if is_del {
            return Some(&["pu:requisition:delete"]);
        }
        return Some(&["pu:requisition:edit"]);
    }
    // 采购订单
    if path.starts_with("/api/v1/erp/pu/orders") {
        if path.ends_with("/confirm") {
            return Some(&["pu:order:confirm"]);
        }
        if path.ends_with("/cancel") {
            return Some(&["pu:order:cancel"]);
        }
        if path.ends_with("/close") {
            return Some(&["pu:order:close"]);
        }
        if path.ends_with("/receive") {
            return Some(&["pu:order:receive"]);
        }
        if path == "/api/v1/erp/pu/orders" && is_post {
            return Some(&["pu:order:add"]);
        }
        if is_del {
            return Some(&["pu:order:delete"]);
        }
        return Some(&["pu:order:edit"]);
    }
    // 销售出库
    if path.starts_with("/api/v1/erp/wm/sales-issues") {
        if path.ends_with("/confirm") {
            return Some(&["erp:issue:confirm"]);
        }
        if path.ends_with("/complete") {
            return Some(&["erp:issue:complete"]);
        }
        if path.ends_with("/cancel") {
            return Some(&["erp:issue:cancel"]);
        }
        if path == "/api/v1/erp/wm/sales-issues" && is_post {
            return Some(&["erp:issue:add"]);
        }
        if is_del {
            return Some(&["erp:issue:delete"]);
        }
        return Some(&["erp:issue:edit"]);
    }
    // 生产工单
    if path.starts_with("/api/v1/erp/prd/work-orders") {
        if path.ends_with("/release") {
            return Some(&["prd:wo:release"]);
        }
        if path.ends_with("/start") {
            return Some(&["prd:wo:start"]);
        }
        if path.ends_with("/complete") {
            return Some(&["prd:wo:complete"]);
        }
        if path.ends_with("/close") {
            return Some(&["prd:wo:close"]);
        }
        if path.ends_with("/cancel") {
            return Some(&["prd:wo:cancel"]);
        }
        if path == "/api/v1/erp/prd/work-orders" && is_post {
            return Some(&["prd:wo:add"]);
        }
        if is_del {
            return Some(&["prd:wo:delete"]);
        }
        return Some(&["prd:wo:edit"]);
    }
    // 财务：凭证 / 收付款单 / 科目
    if path == "/api/v1/erp/fin/vouchers" && is_post {
        return Some(&["fin:voucher:add"]);
    }
    if path.starts_with("/api/v1/erp/fin/vouchers/") {
        if path.ends_with("/post") {
            return Some(&["fin:voucher:post"]);
        }
        if path.ends_with("/unpost") {
            return Some(&["fin:voucher:unpost"]);
        }
        if is_del {
            return Some(&["fin:voucher:delete"]);
        }
        return Some(&["fin:voucher:edit"]);
    }
    if path == "/api/v1/erp/fin/receipts" && is_post {
        return Some(&["fin:receipt:add"]);
    }
    if path == "/api/v1/erp/fin/accounts" && is_post {
        return Some(&["fin:account:add"]);
    }
    if path.starts_with("/api/v1/erp/fin/accounts/") {
        if is_del {
            return Some(&["fin:account:delete"]);
        }
        return Some(&["fin:account:edit"]);
    }
    // Day 8：自动折旧 / 往来核销 / MRP 展开 / 序列号生成
    if path == "/api/v1/erp/fin/depreciations/run" && is_post {
        return Some(&["fin:depreciation:run"]);
    }
    if path == "/api/v1/erp/fin/depreciations/post" && is_post {
        return Some(&["fin:depreciation:post"]);
    }
    if path == "/api/v1/erp/fin/settlements" && is_post {
        return Some(&["fin:settlement:add"]);
    }
    if path.starts_with("/api/v1/erp/fin/settlements/") && is_del {
        return Some(&["fin:settlement:delete"]);
    }
    if path == "/api/v1/erp/prd/mrps/explode" && is_post {
        return Some(&["prd:mrp:explode"]);
    }
    if path == "/api/v1/erp/wm/sns/generate" && is_post {
        return Some(&["wm:sn:generate"]);
    }
    // Day 10：BOM 多版本生效切换 / 替代料维护
    if path.starts_with("/api/v1/erp/prd/boms/") && path.ends_with("/activate") && is_post {
        return Some(&["prd:bom:activate"]);
    }
    if path.starts_with("/api/v1/erp/prd/boms/") && path.ends_with("/alternatives") && is_post {
        return Some(&["prd:bom:alternate"]);
    }
    if path.starts_with("/api/v1/erp/prd/bom-alternatives/") && is_del {
        return Some(&["prd:bom:alternate"]);
    }
    // Day 16：erp/wm 仓储核心模块按钮级权限点（与原版 @SaCheckPermission 对齐）
    if path.starts_with("/api/v1/erp/wm/warehouse") {
        if path.ends_with("/regenerate-code") {
            return Some(&["wm:warehouse:edit"]);
        }
        if path.ends_with("/export") {
            return Some(&["wm:warehouse:export"]);
        }
        if path == "/api/v1/erp/wm/warehouse" && is_post {
            return Some(&["wm:warehouse:add"]);
        }
        if is_del {
            return Some(&["wm:warehouse:remove"]);
        }
        return Some(&["wm:warehouse:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/storagearea") {
        if path.ends_with("/export") {
            return Some(&["wm:storagearea:export"]);
        }
        if path == "/api/v1/erp/wm/storagearea" && is_post {
            return Some(&["wm:storagearea:add"]);
        }
        if is_del {
            return Some(&["wm:storagearea:remove"]);
        }
        return Some(&["wm:storagearea:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/storagelocation") {
        if path.ends_with("/batch-generate") {
            return Some(&["wm:storagelocation:add"]);
        }
        if path.ends_with("/export") {
            return Some(&["wm:storagelocation:export"]);
        }
        if path == "/api/v1/erp/wm/storagelocation" && is_post {
            return Some(&["wm:storagelocation:add"]);
        }
        if is_del {
            return Some(&["wm:storagelocation:remove"]);
        }
        return Some(&["wm:storagelocation:edit"]);
    }
    if path == "/api/v1/erp/wm/arrivalnotice" || path.starts_with("/api/v1/erp/wm/arrivalnotice/") {
        if path.ends_with("/submit") {
            return Some(&["wm:arrivalnotice:submit"]);
        }
        if path.ends_with("/receive") {
            return Some(&["wm:arrivalnotice:query", "wm:receive:list", "wm:receive:query", "wm:receive:add"]);
        }
        if path.ends_with("/close-remainder") {
            return Some(&["wm:arrivalnotice:edit"]);
        }
        if path.ends_with("/export") {
            return Some(&["wm:arrivalnotice:export"]);
        }
        if path == "/api/v1/erp/wm/arrivalnotice" && is_post {
            return Some(&["wm:arrivalnotice:add"]);
        }
        if is_del {
            return Some(&["wm:arrivalnotice:remove"]);
        }
        return Some(&["wm:arrivalnotice:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/arrivalnoticeline") {
        if path.ends_with("/export") {
            return Some(&["wm:arrivalnotice:export"]);
        }
        if path == "/api/v1/erp/wm/arrivalnoticeline" && is_post {
            return Some(&["wm:arrivalnotice:add"]);
        }
        if is_del {
            return Some(&["wm:arrivalnotice:remove"]);
        }
        return Some(&["wm:arrivalnotice:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/putawayrule") || path.starts_with("/api/v1/erp/wm/putaway-rule") {
        if path.ends_with("/recommendation") {
            return Some(&["wm:putawayRule:query"]);
        }
        if path.ends_with("/export") {
            return Some(&["wm:putawayRule:export"]);
        }
        if path == "/api/v1/erp/wm/putawayrule" && is_post {
            return Some(&["wm:putawayRule:add"]);
        }
        if is_del {
            return Some(&["wm:putawayRule:remove"]);
        }
        return Some(&["wm:putawayRule:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/pickingrule") || path.starts_with("/api/v1/erp/wm/picking-rule") {
        if path.ends_with("/export") {
            return Some(&["wm:pickingRule:export"]);
        }
        if path == "/api/v1/erp/wm/pickingrule" && is_post {
            return Some(&["wm:pickingRule:add"]);
        }
        if is_del {
            return Some(&["wm:pickingRule:remove"]);
        }
        return Some(&["wm:pickingRule:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/barcode") {
        if path.ends_with("/export") {
            return Some(&["wm:barcode:export"]);
        }
        if path == "/api/v1/erp/wm/barcode" && is_post {
            return Some(&["wm:barcode:add"]);
        }
        if is_del {
            return Some(&["wm:barcode:remove"]);
        }
        return Some(&["wm:barcode:edit"]);
    }
    if path == "/api/v1/erp/wm/sn" || path.starts_with("/api/v1/erp/wm/sn/") {
        if path.ends_with("/export") {
            return Some(&["wm:sn:export"]);
        }
        if is_del {
            return Some(&["wm:sn:remove"]);
        }
        return Some(&["wm:sn:edit"]);
    }
    // Day 19 / Batch B-4：批次管理 + 生产发料 + 生产入库 + 普通生产入库
    if path == "/api/v1/erp/wm/batch" || path.starts_with("/api/v1/erp/wm/batch/") {
        if path.ends_with("/export") {
            return Some(&["wm:batch:export"]);
        }
        if path.ends_with("/createBatch") {
            return Some(&["wm:batch:add"]);
        }
        if is_del {
            return Some(&["wm:batch:remove"]);
        }
        if path == "/api/v1/erp/wm/batch" && is_post {
            return Some(&["wm:batch:add"]);
        }
        if path.ends_with("/updateQuantity") || path.ends_with("/changeStatus") || path.ends_with("/checkExpiry") {
            return Some(&["wm:batch:edit"]);
        }
        return Some(&["wm:batch:edit"]);
    }
    if path == "/api/v1/erp/wm/productionissue" || path.starts_with("/api/v1/erp/wm/productionissue/") {
        if path.ends_with("/export") {
            return Some(&["wm:productionissue:export"]);
        }
        if path == "/api/v1/erp/wm/productionissue" && is_post {
            return Some(&["wm:productionissue:add"]);
        }
        if is_del {
            return Some(&["wm:productionissue:remove"]);
        }
        return Some(&["wm:productionissue:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/productionrecpt-ordinary/") {
        return Some(&["wm:productionrecpt:edit"]);
    }
    if path == "/api/v1/erp/wm/productionrecpt" || path.starts_with("/api/v1/erp/wm/productionrecpt/") {
        if path.ends_with("/export") {
            return Some(&["wm:productionrecpt:export"]);
        }
        if path == "/api/v1/erp/wm/productionrecpt" && is_post {
            return Some(&["wm:productionrecpt:add"]);
        }
        if is_del {
            return Some(&["wm:productionrecpt:remove"]);
        }
        return Some(&["wm:productionrecpt:edit"]);
    }
    // Day 18 / Batch B-3：物料收货单 / 收货行 / 上架明细 + PDA 收货与盘点
    if path == "/api/v1/erp/wm/receive" || path.starts_with("/api/v1/erp/wm/receive/") {
        if path.ends_with("/export") {
            return Some(&["wm:receive:export"]);
        }
        if path.ends_with("/submit") {
            return Some(&["wm:receive:submit"]);
        }
        if path.contains("/shelf/") || path.ends_with("/serial-location") {
            return Some(&["wm:receive:shelf"]);
        }
        if path.contains("/execute/") || path.ends_with("/purchase-writeback") {
            return Some(&["wm:receive:execute"]);
        }
        if path == "/api/v1/erp/wm/receive" && is_post {
            return Some(&["wm:receive:add"]);
        }
        if path == "/api/v1/erp/wm/receive" && !is_del {
            return Some(&["wm:receive:edit"]);
        }
        if is_del {
            return Some(&["wm:receive:remove"]);
        }
        return Some(&["wm:receive:edit"]);
    }
    if path == "/api/v1/erp/wm/receiveline" || path.starts_with("/api/v1/erp/wm/receiveline/") {
        if path.ends_with("/export") {
            return Some(&["wm:receive:export"]);
        }
        if path == "/api/v1/erp/wm/receiveline" && is_post {
            return Some(&["wm:receive:add"]);
        }
        if is_del {
            return Some(&["wm:receive:remove"]);
        }
        return Some(&["wm:receive:edit"]);
    }
    if path == "/api/v1/erp/wm/detail" || path.starts_with("/api/v1/erp/wm/detail/") {
        if path.ends_with("/export") {
            return Some(&["wm:detail:export"]);
        }
        if path == "/api/v1/erp/wm/detail" && is_post {
            return Some(&["wm:detail:add"]);
        }
        if is_del {
            return Some(&["wm:detail:remove"]);
        }
        return Some(&["wm:detail:edit"]);
    }
    // Day 17 / Batch B-2：erp/wm 第二批按钮级权限点
    if path.starts_with("/api/v1/app/pda/") {
        if path.ends_with("/recount") {
            return Some(&["wm:stocktaking:recount"]);
        }
        if path.starts_with("/api/v1/app/pda/wm/sales-issue/") {
            if path.ends_with("/location") {
                return Some(&["erp:issue:edit"]);
            }
            return Some(&["erp:issue:complete"]);
        }
        if path.starts_with("/api/v1/app/pda/wm/issue/") {
            return Some(&["wm:productionissue:edit"]);
        }
        if path.starts_with("/api/v1/app/pda/wm/return/") {
            return Some(&["wm:materialReturn:edit"]);
        }
        if path.starts_with("/api/v1/app/pda/wm/handover/") {
            return Some(&["wm:materialHandover:edit"]);
        }
        if path.starts_with("/api/v1/app/pda/wm/transfer/") {
            if path.ends_with("/takeoff/cancel") {
                return Some(&["wm:transfer:cancelTakeoff"]);
            }
            return Some(&["wm:transfer:edit"]);
        }
        if path.starts_with("/api/v1/app/pda/wm/receive/") {
            if path.ends_with("/finish") {
                return Some(&["wm:receive:execute"]);
            }
            if path.ends_with("/shelf") {
                return Some(&["wm:receive:shelf"]);
            }
            return Some(&["wm:receive:edit"]);
        }
        if path.starts_with("/api/v1/app/pda/wm/stocktaking/") {
            if path.ends_with("/create") {
                return Some(&["wm:stocktaking:add"]);
            }
            return Some(&["wm:stocktaking:edit"]);
        }
        return Some(&["wm:stocktaking:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/stocktaking") {
        if path.ends_with("/recount") {
            return Some(&["wm:stocktaking:recount"]);
        }
        if path.ends_with("/export") {
            return Some(&["wm:stocktaking:export"]);
        }
        if path == "/api/v1/erp/wm/stocktaking" && is_post {
            return Some(&["wm:stocktaking:add"]);
        }
        if is_del {
            return Some(&["wm:stocktaking:remove"]);
        }
        return Some(&["wm:stocktaking:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/reconciliation") {
        if path.ends_with("/export") {
            return Some(&["wm:reconciliation:export"]);
        }
        if is_del {
            return Some(&["wm:reconciliation:remove"]);
        }
        return Some(&["wm:reconciliation:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/valuation") {
        if path.ends_with("/export") {
            return Some(&["wm:valuation:export"]);
        }
        return Some(&["wm:valuation:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/stock-alert") {
        if path.ends_with("/export") {
            return Some(&["wm:stockAlert:export"]);
        }
        if is_del {
            return Some(&["wm:stockAlert:remove"]);
        }
        return Some(&["wm:stockAlert:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/return-quality") {
        return Some(&["wm:materialReturn:qualityRelease"]);
    }
    if path == "/api/v1/erp/wm/return" || path.starts_with("/api/v1/erp/wm/return/") {
        if path == "/api/v1/erp/wm/return" && is_post {
            return Some(&["wm:materialReturn:add"]);
        }
        return Some(&["wm:materialReturn:edit"]);
    }
    if path == "/api/v1/erp/wm/handover" || path.starts_with("/api/v1/erp/wm/handover/") {
        if path == "/api/v1/erp/wm/handover" && is_post {
            return Some(&["wm:materialHandover:add"]);
        }
        return Some(&["wm:materialHandover:edit"]);
    }
    if path.starts_with("/api/v1/erp/wm/trace/repair/audit") {
        return Some(&["wm:trace:audit"]);
    }
    None
}

/// 通用单据引擎资源的写权限映射：`POST 集合` → add，`DELETE 单项` → delete，`POST /{id}/actions/{action}` → {action}，
/// 其余写操作（PUT 单项 / POST 单项）→ edit。
const GENERIC_RESOURCES: &[(&str, &str)] = &[
    ("/api/v1/erp/pu/contracts", "pu:contract"),
    ("/api/v1/erp/pu/invoices", "pu:invoice"),
    ("/api/v1/erp/pu/returns", "pu:return"),
    ("/api/v1/erp/pu/evaluations", "pu:evaluation"),
    ("/api/v1/erp/wm/misc-recpts", "wm:recpt"),
    ("/api/v1/erp/wm/misc-issues", "wm:issue"),
    ("/api/v1/erp/wm/transfers", "wm:transfer"),
    ("/api/v1/erp/wm/counts", "wm:count"),
    ("/api/v1/erp/wm/alerts", "wm:alert"),
    ("/api/v1/erp/wm/batches", "wm:batch"),
    ("/api/v1/erp/so/quotations", "so:quotation"),
    ("/api/v1/erp/so/contracts", "so:contract"),
    ("/api/v1/erp/so/price-lists", "so:price_list"),
    ("/api/v1/erp/so/credit-limits", "so:credit"),
    ("/api/v1/erp/so/credits", "so:credit"),
    ("/api/v1/erp/so/returns", "so:return"),
    ("/api/v1/erp/so/invoices", "so:invoice"),
    ("/api/v1/erp/prd/plans", "prd:plan"),
    ("/api/v1/erp/prd/mrps", "prd:mrp"),
    ("/api/v1/erp/prd/work-reports", "prd:workreport"),
    ("/api/v1/erp/prd/subcontracts", "prd:subcontract"),
    ("/api/v1/erp/prd/boms", "prd:bom"),
    ("/api/v1/erp/wm/prd-issues", "wm:prdissue"),
    ("/api/v1/erp/wm/prd-returns", "wm:prdreturn"),
    ("/api/v1/erp/fin/currency-rates", "fin:rate"),
    ("/api/v1/erp/fin/assets", "fin:asset"),
    ("/api/v1/erp/fin/periods", "fin:period"),
    ("/api/v1/erp/wm/reservations", "wm:reservation"),
    ("/api/v1/erp/wm/sn-rules", "wm:snrule"),
    ("/api/v1/erp/wm/sns", "wm:sn"),
    ("/api/v1/erp/prd/schedule-plans", "prd:schedule"),
    ("/api/v1/erp/mes/dispatches", "mes:dispatch"),
    ("/api/v1/erp/rpt/definitions", "rpt:def"),
    ("/api/v1/erp/wf/flows", "wf:flow"),
    ("/api/v1/erp/wf/tasks", "wf:task"),
    ("/api/v1/erp/qc/iqcs", "qc:iqc"),
    ("/api/v1/erp/eq/equipments", "eq:equipment"),
    ("/api/v1/erp/iot/devices", "iot:device"),
    ("/api/v1/erp/ai/knowledge-docs", "ai:doc"),
    ("/api/v1/erp/im/messages", "im:message"),
    ("/api/v1/erp/pay/orders", "pay:order"),
];

fn generic_write_perm(method: &Method, path: &str) -> Option<String> {
    let is_post = method == Method::POST;
    let is_del = method == Method::DELETE;
    for (resource, perm) in GENERIC_RESOURCES {
        let rest = if path == *resource {
            ""
        } else if let Some(rest) = path.strip_prefix(*resource).and_then(|r| r.strip_prefix('/')) {
            rest
        } else {
            continue;
        };
        let segments: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        if segments.len() == 3 && segments[1] == "actions" && is_post {
            return Some(format!("{perm}:{}", segments[2]));
        }
        if rest.is_empty() {
            if is_post {
                return Some(format!("{perm}:add"));
            }
            return None;
        }
        if is_del && segments.len() == 1 {
            return Some(format!("{perm}:delete"));
        }
        return Some(format!("{perm}:edit"));
    }
    None
}

fn requirement(method: &Method, path: &str) -> Requirement {
    // 个人中心：任意登录用户均可读写自己的资料/密码/头像
    if path == "/api/v1/system/user/profile" || path.starts_with("/api/v1/system/user/profile/") || path == "/api/v1/system/menu/getRouters" {
        return Requirement::Any;
    }
    let is_write = method == Method::POST || method == Method::PUT || method == Method::DELETE || method == Method::PATCH;
    if is_write {
        if let Some(perm) = write_perm(method, path) {
            return Requirement::Perms(perm);
        }
        if let Some(perm) = generic_write_perm(method, path) {
            return Requirement::Perm(perm);
        }
    }
    // 个人语言偏好：任意登录用户
    if path == "/api/v1/system/profile/language" {
        return Requirement::Any;
    }
    // 翻译工作台：拥有翻译管理权限点或 admin
    if path == "/api/v1/system/i18n" || path.starts_with("/api/v1/system/i18n/") {
        return Requirement::Perms(&["system:translation:manage"]);
    }
    // 字典 / 参数管理：读操作按列表权限点（system:dict: / system:config:），写操作由 write_perm 映射到按钮权限
    if path.starts_with("/api/v1/system/dicts") || path == "/api/v1/system/configs" || path.starts_with("/api/v1/system/configs/") {
        if path.starts_with("/api/v1/system/dicts") {
            return Requirement::Prefixes(&["system:dict:"]);
        }
        return Requirement::Prefixes(&["system:config:"]);
    }
    // 其他系统管理接口：仅 admin
    if path == "/api/v1/system" || path.starts_with("/api/v1/system/") {
        return Requirement::Admin;
    }
    // 财务
    if path.starts_with("/api/v1/erp/fin/") {
        return Requirement::Prefixes(&["fin:"]);
    }
    // 采购
    if path.starts_with("/api/v1/erp/pu/") {
        return Requirement::Prefixes(&["pu:"]);
    }
    // 生产
    if path.starts_with("/api/v1/erp/prd/") {
        return Requirement::Prefixes(&["prd:"]);
    }
    // MES（Day 5）：读按 mes: 前缀，写由 generic_write_perm 映射按钮权限点
    if path.starts_with("/api/v1/erp/mes/") {
        return Requirement::Prefixes(&["mes:"]);
    }
    // 报表中心（SQL 数据集报表）：读按 rpt: 前缀，写由 generic_write_perm 映射按钮权限点
    if path.starts_with("/api/v1/erp/rpt/") {
        return Requirement::Prefixes(&["rpt:"]);
    }
    // Day 7：工作流 / 质量 / 设备 / IoT / AI / IM / 支付 / 成本（读按各自前缀，写由 generic_write_perm 映射按钮权限）
    if path.starts_with("/api/v1/erp/wf/") {
        return Requirement::Prefixes(&["wf:"]);
    }
    if path.starts_with("/api/v1/erp/qc/") {
        return Requirement::Prefixes(&["qc:"]);
    }
    if path.starts_with("/api/v1/erp/eq/") {
        return Requirement::Prefixes(&["eq:"]);
    }
    if path.starts_with("/api/v1/erp/iot/") {
        return Requirement::Prefixes(&["iot:"]);
    }
    if path.starts_with("/api/v1/erp/ai/") {
        return Requirement::Prefixes(&["ai:"]);
    }
    if path.starts_with("/api/v1/erp/im/") {
        return Requirement::Prefixes(&["im:"]);
    }
    if path.starts_with("/api/v1/erp/pay/") {
        return Requirement::Prefixes(&["pay:"]);
    }
    if path.starts_with("/api/v1/erp/cost/") {
        return Requirement::Prefixes(&["cost:"]);
    }
    // 仓储与库存
    if path.starts_with("/api/v1/erp/wm/sales-issues") {
        return Requirement::Prefixes(&["erp:issue:"]);
    }
    if path.starts_with("/api/v1/erp/wm/stock-tx") {
        return Requirement::Prefixes(&["erp:stock-tx:", "erp:stock:"]);
    }
    if path.starts_with("/api/v1/erp/wm/stock") {
        return Requirement::Prefixes(&["erp:stock:"]);
    }
    // 其他仓储单据（通用单据引擎）：读操作按 wm: 前缀，写操作由 generic_write_perm 映射到按钮权限点
    if path.starts_with("/api/v1/erp/wm/") {
        return Requirement::Prefixes(&["wm:"]);
    }
    // PDA 端（Day 18）：读操作按 wm: 前缀，写操作由 write_perm 映射按钮权限点
    if path.starts_with("/api/v1/app/pda/") {
        return Requirement::Prefixes(&["wm:"]);
    }
    // 销售单据（报价/合同/价格表/信用额度/退货/发票核销）：读按 so: 前缀，写由 generic_write_perm 映射
    if path.starts_with("/api/v1/erp/so/") {
        return Requirement::Prefixes(&["so:"]);
    }
    if path.starts_with("/api/v1/erp/iot/") {
        return Requirement::Prefixes(&["iot:"]);
    }
    if path.starts_with("/api/v1/erp/ai/") {
        return Requirement::Prefixes(&["ai:"]);
    }
    if path.starts_with("/api/v1/erp/im/") {
        return Requirement::Prefixes(&["im:"]);
    }
    if path.starts_with("/api/v1/erp/pay/") {
        return Requirement::Prefixes(&["pay:"]);
    }
    if path.starts_with("/api/v1/erp/base/") {
        return Requirement::Prefixes(&["system:campus:"]);
    }
    if path.starts_with("/api/v1/erp/events/") {
        return Requirement::Prefixes(&["system:event:"]);
    }
    if path == "/api/v1/erp/common/options" {
        return Requirement::Any;
    }
    if path == "/erp/prd/work" || path.starts_with("/erp/prd/work/") {
        return Requirement::Prefixes(&["prd:work:", "prd:wo:", "prd:"]);
    }
    if path.starts_with("/erp/prd/plan") {
        return Requirement::Prefixes(&["prd:plan:", "prd:"]);
    }
    if path.starts_with("/erp/prd/requirement") {
        return Requirement::Prefixes(&["prd:requirement:", "prd:"]);
    }
    if path.starts_with("/erp/prd/report") {
        return Requirement::Prefixes(&["prd:report:", "prd:"]);
    }
    if path.starts_with("/erp/prd/workOrderResource") {
        return Requirement::Prefixes(&["prd:workOrderResource:", "prd:"]);
    }
    if path.starts_with("/erp/prd/capacityCalendar") {
        return Requirement::Prefixes(&["prd:capacityCalendar:", "prd:"]);
    }
    if path.starts_with("/erp/prd/rework") {
        return Requirement::Prefixes(&["prd:rework:", "prd:"]);
    }
    if path.starts_with("/erp/prd/subcontract") {
        return Requirement::Prefixes(&["prd:subcontract:"]);
    }
    if path.starts_with("/erp/wm/arrivalnotice/certified") || path.starts_with("/erp/wm/receive/certified") {
        return Requirement::Prefixes(&["wm:arrivalnotice:", "wm:receive:"]);
    }
    if path.starts_with("/api/v1/erp/bd/") || path.starts_with("/erp/bd/") {
        return Requirement::Prefixes(&["erp:material:"]);
    }
    if path.starts_with("/erp/so/orderheader") {
        return Requirement::Prefixes(&["erp:so:"]);
    }
    // 通用数据访问：按目标表映射到模块权限；未登记的表仅 admin（system:table:*）
    if let Some(rest) = path.strip_prefix("/api/v1/generic/") {
        let table = rest.split('/').next().unwrap_or("");
        let prefixes: &'static [&'static str] = match table {
            "bd_material" => &["erp:material:"],
            "bd_client" => &["erp:client:"],
            "bd_vendor" => &["erp:vendor:"],
            "wm_warehouse" => &["erp:warehouse:"],
            "wm_sales_issue" | "wm_sales_issue_line" => &["erp:issue:"],
            "wm_material_stock" | "wm_material_stock_tx" => &["erp:stock:"],
            "so_invoice" => &["erp:invoice:"],
            "bd_bom" | "bd_bom_detail" => &["prd:bom:"],
            "pu_purchase_order" | "pu_purchase_order_line" => &["pu:"],
            "prd_work_order" => &["prd:"],
            "gl_account" | "gl_voucher" | "fin_receipt" => &["fin:"],
            _ => &["system:table:"],
        };
        return Requirement::Prefixes(prefixes);
    }
    // 元数据、i18n、模块清单、对接层等：任意已登录用户
    Requirement::Any
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(ApiEnvelope::<()>::err(message))).into_response()
}

fn query_lang(query: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key == "lang" && !value.is_empty() {
            Some(value.to_string())
        } else {
            None
        }
    })
}

fn header_str(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}


// ---------------------------------------------------------------------------
// Day 11：字段级权限全局中间件（覆盖全部专用业务接口的响应脱敏与写请求字段剔除）
// ---------------------------------------------------------------------------

fn perm_camel(col: &str) -> String {
    col.split('_')
        .enumerate()
        .map(|(idx, part)| {
            if idx == 0 {
                part.to_string()
            } else {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect()
}

fn path_matches_prefix(path: &str, prefix: &str) -> bool {
    path == prefix
        || path
            .strip_prefix(prefix)
            .map(|rest| rest.starts_with('/'))
            .unwrap_or(false)
}

/// 字段级权限的表级作用域：把 sys_field_perm.table_name 精确映射到对应业务接口路径。
/// 通用数据接口 `/api/v1/generic/{table}` 天然按表匹配；业务专用接口按表的前缀清单匹配；
/// 未登记表名的规则不会作用到无关接口。
fn table_matches_path(table: &str, path: &str) -> bool {
    if let Some(rest) = path.strip_prefix("/api/v1/generic/") {
        let target = rest.split('/').next().unwrap_or("");
        return target == table;
    }
    let prefixes: &[&str] = match table {
        "bd_material" => &["/api/v1/erp/bd/material"],
        "bd_client" => &["/api/v1/erp/bd/client"],
        "bd_vendor" => &["/api/v1/erp/bd/vendor"],
        "bd_bom" | "bd_bom_detail" => &["/api/v1/erp/prd/boms", "/api/v1/erp/bd/bom"],
        "wm_material_stock" | "wm_material_stock_tx" => &["/api/v1/erp/wm/stock", "/api/v1/erp/wm/stock-tx"],
        "wm_batch" => &["/api/v1/erp/wm/batches"],
        "wm_sales_issue" | "wm_sales_issue_line" => &["/api/v1/erp/wm/sales-issues"],
        "wm_prd_issue" => &["/api/v1/erp/wm/prd-issues"],
        "wm_prd_return" => &["/api/v1/erp/wm/prd-returns"],
        "wm_misc_recpt" => &["/api/v1/erp/wm/misc-recpts"],
        "wm_misc_issue" => &["/api/v1/erp/wm/misc-issues"],
        "wm_transfer" => &["/api/v1/erp/wm/transfers"],
        "wm_count" => &["/api/v1/erp/wm/counts"],
        "wm_alert" => &["/api/v1/erp/wm/alerts"],
        "wm_reservation" => &["/api/v1/erp/wm/reservations"],
        "so_quotation" => &["/api/v1/erp/so/quotations"],
        "so_contract" => &["/api/v1/erp/so/contracts"],
        "so_price_list" => &["/api/v1/erp/so/price-lists"],
        "so_credit_usage" => &["/api/v1/erp/so/credits"],
        "bd_client_credit" => &["/api/v1/erp/so/credit-limits", "/api/v1/erp/so/credit-summary"],
        "so_return" => &["/api/v1/erp/so/returns"],
        "so_invoice" => &["/api/v1/erp/so/invoices"],
        "so_sales_order_header" => &["/api/v1/erp/so/orderheader"],
        "pu_contract" => &["/api/v1/erp/pu/contracts"],
        "pu_invoice" => &["/api/v1/erp/pu/invoices"],
        "pu_return" => &["/api/v1/erp/pu/returns"],
        "pu_evaluation" => &["/api/v1/erp/pu/evaluations"],
        "pu_purchase_order" | "pu_purchase_order_line" => &["/api/v1/erp/pu/orders"],
        "prd_work_order" => &["/api/v1/erp/prd/work-orders"],
        "prd_plan" => &["/api/v1/erp/prd/plans"],
        "prd_mrp" => &["/api/v1/erp/prd/mrps"],
        "prd_work_report" => &["/api/v1/erp/prd/work-reports"],
        "prd_subcontract" => &["/api/v1/erp/prd/subcontracts"],
        "prd_schedule_plan" => &["/api/v1/erp/prd/schedule-plans"],
        "eq_equipment" => &["/api/v1/erp/eq/equipments"],
        "ext_eq_inspection" => &["/api/v1/erp/eq/inspections"],
        "qc_iqc" => &["/api/v1/erp/qc/iqcs"],
        "qc_ipqc" => &["/api/v1/erp/qc/ipqc"],
        "qc_oqc" => &["/api/v1/erp/qc/oqc"],
        "gl_account" => &["/api/v1/erp/fin/accounts"],
        "gl_voucher" => &["/api/v1/erp/fin/vouchers"],
        "fin_receipt" => &["/api/v1/erp/fin/receipts"],
        _ => return false,
    };
    prefixes.iter().any(|prefix| path_matches_prefix(path, prefix))
}

async fn load_scoped_field_perms(
    pool: &PgPool,
    tenant: &str,
    role_keys: &[String],
    path: &str,
) -> (HashSet<String>, HashSet<String>, HashSet<String>) {
    let mut hidden: HashSet<String> = HashSet::new();
    let mut write_blocked: HashSet<String> = HashSet::new();
    let mut masked: HashSet<String> = HashSet::new();
    if role_keys.is_empty() {
        return (hidden, write_blocked, masked);
    }
    let roles: HashSet<&str> = role_keys.iter().map(String::as_str).collect();
    let rows = sqlx::query(
        "SELECT role_key, table_name, field_name, perm_type FROM sys_field_perm WHERE tenant_id = $1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    for row in rows {
        let role: String = row.try_get("role_key").unwrap_or_default();
        if !roles.contains(role.as_str()) {
            continue;
        }
        let table: String = row.try_get("table_name").unwrap_or_default();
        if !table_matches_path(&table, path) {
            continue;
        }
        let field: String = row.try_get("field_name").unwrap_or_default();
        let perm_type: String = row.try_get::<String, _>("perm_type").unwrap_or_default().to_uppercase();
        for variant in [field.clone(), perm_camel(&field)] {
            match perm_type.as_str() {
                "HIDDEN" => {
                    hidden.insert(variant.clone());
                    write_blocked.insert(variant);
                }
                "MASK" => {
                    masked.insert(variant.clone());
                    write_blocked.insert(variant);
                }
                _ => {
                    write_blocked.insert(variant);
                }
            }
        }
    }
    (hidden, write_blocked, masked)
}

/// Day 14：字段脱敏值 —— 字符串保留首尾各 2 个字符（短文本保留首字符），其余类型统一为 `****`。
pub(crate) fn mask_value(value: &Value) -> Value {
    match value {
        Value::Null => Value::Null,
        Value::String(text) => {
            let chars: Vec<char> = text.chars().collect();
            let masked = if chars.len() > 4 {
                format!(
                    "{}****{}",
                    chars[..2].iter().collect::<String>(),
                    chars[chars.len() - 2..].iter().collect::<String>()
                )
            } else if !chars.is_empty() {
                format!("{}****", chars[0])
            } else {
                String::new()
            };
            Value::String(masked)
        }
        _ => Value::String("****".to_string()),
    }
}

pub(crate) fn mask_json_keys(value: &mut Value, keys: &HashSet<String>) {
    if keys.is_empty() {
        return;
    }
    match value {
        Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                if keys.contains(key) {
                    *child = mask_value(child);
                } else {
                    mask_json_keys(child, keys);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                mask_json_keys(item, keys);
            }
        }
        _ => {}
    }
}

/// 行级数据权限范围：ALL 不限制；Restricted 仅允许指定用户/部门的数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataScope {
    All,
    Restricted {
        user_ids: Vec<i64>,
        dept_ids: Vec<i64>,
    },
}

async fn dept_subtree(pool: &PgPool, tenant_id: &str, root_ids: &[i64]) -> Vec<i64> {
    if root_ids.is_empty() {
        return Vec::new();
    }
    let rows = sqlx::query(
        "WITH RECURSIVE tree AS ( \
            SELECT dept_id FROM sys_dept WHERE tenant_id = $1 AND dept_id = ANY($2) \
            UNION \
            SELECT d.dept_id FROM sys_dept d JOIN tree t ON d.parent_id = t.dept_id WHERE d.tenant_id = $1 \
        ) SELECT dept_id FROM tree ORDER BY dept_id",
    )
    .bind(tenant_id)
    .bind(root_ids)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    rows.into_iter()
        .filter_map(|row| row.try_get::<i64, _>("dept_id").ok())
        .collect()
}

async fn custom_role_dept_ids(
    pool: &PgPool,
    tenant_id: &str,
    role_keys: &[String],
) -> Vec<i64> {
    if role_keys.is_empty() {
        return Vec::new();
    }
    let rows = sqlx::query(
        "SELECT DISTINCT rd.dept_id \
         FROM sys_role_dept rd \
         JOIN sys_role r ON r.role_id = rd.role_id \
         WHERE r.tenant_id = $1 AND r.role_key = ANY($2) AND COALESCE(r.del_flag, '0') = '0'",
    )
    .bind(tenant_id)
    .bind(role_keys)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    rows.into_iter()
        .filter_map(|row| row.try_get::<i64, _>("dept_id").ok())
        .collect()
}

async fn user_ids_in_depts(pool: &PgPool, tenant_id: &str, dept_ids: &[i64]) -> Vec<i64> {
    if dept_ids.is_empty() {
        return Vec::new();
    }
    let rows = sqlx::query(
        "SELECT user_id FROM sys_user \
         WHERE tenant_id = $1 AND COALESCE(del_flag, '0') = '0' AND dept_id = ANY($2) \
         ORDER BY user_id",
    )
    .bind(tenant_id)
    .bind(dept_ids)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    rows.into_iter()
        .filter_map(|row| row.try_get::<i64, _>("user_id").ok())
        .collect()
}

/// 解析用户在某资源上的行级数据范围：
/// - ALL 优先（多角色任一命中 ALL 即不限制）；
/// - SELF：仅本人（sales_rep_id / create_by 等归属人字段）；
/// - DEPT：本人所属部门及全部下级部门；
/// - CUSTOM：`sys_role_dept` 为当前角色配置的部门（无配置时回退本人部门）；
/// - 未配置任何规则时默认 ALL。
pub async fn resolve_data_scope(pool: &PgPool, auth: &AuthContext, resource: &str) -> DataScope {
    if auth.is_admin || auth.role_keys.is_empty() {
        return DataScope::All;
    }
    let rows = sqlx::query(
        "SELECT role_key, scope_type FROM sys_data_scope WHERE tenant_id = $1 AND resource = $2",
    )
    .bind(&auth.tenant_id)
    .bind(resource)
    .fetch_all(pool)
    .await
    .unwrap_or_default();
    let roles: HashSet<&str> = auth.role_keys.iter().map(String::as_str).collect();
    let mut self_only = false;
    let mut dept_only = false;
    let mut custom = false;
    for row in rows {
        let role: String = row.try_get("role_key").unwrap_or_default();
        if !roles.contains(role.as_str()) {
            continue;
        }
        let scope: String = row
            .try_get::<String, _>("scope_type")
            .unwrap_or_default()
            .to_uppercase();
        match scope.as_str() {
            "ALL" => return DataScope::All,
            "SELF" => self_only = true,
            "DEPT" | "DEPT_AND_CHILD" => dept_only = true,
            "CUSTOM" => custom = true,
            _ => {}
        }
    }
    if !self_only && !dept_only && !custom {
        return DataScope::All;
    }

    let mut user_ids: Vec<i64> = Vec::new();
    if self_only {
        user_ids.push(auth.user_id);
    }
    let mut dept_ids: Vec<i64> = Vec::new();
    if dept_only || custom {
        let user_dept: Option<i64> = sqlx::query_scalar(
            "SELECT dept_id FROM sys_user WHERE user_id = $1 AND tenant_id = $2 LIMIT 1",
        )
        .bind(auth.user_id)
        .bind(&auth.tenant_id)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .flatten();
        let mut root_depts: Vec<i64> = Vec::new();
        if dept_only {
            if let Some(dept_id) = user_dept {
                root_depts.push(dept_id);
            }
        }
        if custom {
            let assigned = custom_role_dept_ids(pool, &auth.tenant_id, &auth.role_keys).await;
            if assigned.is_empty() {
                if let Some(dept_id) = user_dept {
                    root_depts.push(dept_id);
                }
            } else {
                root_depts.extend(assigned);
            }
        }
        root_depts.sort_unstable();
        root_depts.dedup();
        if root_depts.is_empty() {
            // 命中 DEPT/CUSTOM 却无法解析部门（用户无部门且无自定义授权）时，返回空范围（拒绝越权）
            return DataScope::Restricted {
                user_ids: if self_only { user_ids } else { Vec::new() },
                dept_ids: Vec::new(),
            };
        }
        dept_ids = dept_subtree(pool, &auth.tenant_id, &root_depts).await;
        let members = user_ids_in_depts(pool, &auth.tenant_id, &dept_ids).await;
        user_ids.extend(members);
    }
    user_ids.sort_unstable();
    user_ids.dedup();
    dept_ids.sort_unstable();
    dept_ids.dedup();
    DataScope::Restricted { user_ids, dept_ids }
}

/// Day 103：把资源的数据作用域解析成列表查询用的 (归属用户ID列表, 部门ID列表)；
/// None 表示不过滤，Restricted 时用于 SQL `owner_col = ANY($u) OR dept_col = ANY($d)`。
pub async fn scoped_owners(
    pool: &PgPool,
    auth: &AuthContext,
    resource: &str,
) -> (Option<Vec<i64>>, Option<Vec<i64>>) {
    match resolve_data_scope(pool, auth, resource).await {
        DataScope::All => (None, None),
        DataScope::Restricted { user_ids, dept_ids } => (
            Some(user_ids),
            if dept_ids.is_empty() { None } else { Some(dept_ids) },
        ),
    }
}

/// 通用业务表的行级数据作用域上下文（覆盖 generic 与 table_core 全部表）。
#[derive(Clone, Debug)]
pub struct TableScope {
    pub owner_col: Option<&'static str>,
    pub dept_col: Option<&'static str>,
    pub owners: Option<Vec<i64>>,
    pub depts: Option<Vec<i64>>,
}

impl TableScope {
    pub fn is_all(&self) -> bool {
        self.owners.is_none() && self.depts.is_none()
    }

    pub fn allows(&self, owner: Option<i64>, dept: Option<i64>) -> bool {
        if self.is_all() {
            return true;
        }
        let owner_ok = self
            .owner_col
            .and_then(|_| owner)
            .zip(self.owners.as_ref())
            .map(|(v, list)| list.contains(&v))
            .unwrap_or(false);
        let dept_ok = self
            .dept_col
            .and_then(|_| dept)
            .zip(self.depts.as_ref())
            .map(|(v, list)| list.contains(&v))
            .unwrap_or(false);
        owner_ok || dept_ok
    }

    /// 向外部 SQL 参数列表追加两个 bigint[] 数组参数并返回过滤条件；无限制时返回 None。
    pub fn bind_condition(&self, binds: &mut Vec<Option<String>>) -> Option<String> {
        if self.is_all() {
            return None;
        }
        let mut ors: Vec<String> = Vec::new();
        if let (Some(col), Some(_)) = (self.owner_col, self.owners.as_ref()) {
            binds.push(ids_literal(self.owners.clone()));
            let idx = binds.len();
            ors.push(format!("\"{col}\" = ANY(CAST(${idx} AS bigint[]))"));
        }
        if let (Some(col), Some(_)) = (self.dept_col, self.depts.as_ref()) {
            binds.push(ids_literal(self.depts.clone()));
            let idx = binds.len();
            ors.push(format!("\"{col}\" = ANY(CAST(${idx} AS bigint[]))"));
        }
        if ors.is_empty() {
            Some("FALSE".to_string())
        } else {
            Some(format!("({})", ors.join(" OR ")))
        }
    }
}

/// 解析某张业务表的行级数据作用域；规则以表名为 resource 配置在 sys_data_scope。
/// 未配置规则、admin 角色或表没有归属列时返回全量；受限但表无可用归属列时按拒绝处理。
pub async fn table_scope(pool: &PgPool, auth: &AuthContext, table: &str, cols: &[String]) -> TableScope {
    let has = |name: &str| cols.iter().any(|c| c == name);
    let (owner_col, dept_col): (Option<&'static str>, Option<&'static str>) = if table == "sys_user" {
        (
            has("user_id").then_some("user_id"),
            has("dept_id").then_some("dept_id"),
        )
    } else {
        (
            has("create_by").then_some("create_by"),
            has("create_dept").then_some("create_dept"),
        )
    };
    if owner_col.is_none() && dept_col.is_none() {
        return TableScope { owner_col, dept_col, owners: None, depts: None };
    }
    let (owners, depts) = scoped_owners(pool, auth, table).await;
    if owners.is_none() && depts.is_none() {
        return TableScope { owner_col, dept_col, owners: None, depts: None };
    }
    TableScope { owner_col, dept_col, owners, depts }
}

/// 从 JSON 行中读取归属 ID（兼容数字与字符串）。
pub fn json_id(row: &serde_json::Value, col: &str) -> Option<i64> {
    row.get(col).and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    })
}

/// 查询用户所属部门 ID（写入通用表 create_dept 用）。
pub async fn user_dept_id(pool: &PgPool, user_id: i64, tenant_id: &str) -> Option<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(dept_id, 0)::bigint FROM sys_user WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1",
    )
    .bind(user_id.to_string())
    .bind(tenant_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .filter(|dept| *dept > 0)
}

/// Day 103：把 ID 列表转成 PostgreSQL 数组字面量文本（`{1,2}`），用于 `CAST($n AS bigint[])` 绑定。
pub fn ids_literal(ids: Option<Vec<i64>>) -> Option<String> {
    ids.map(|list| format!("{{{}}}", list.iter().map(|value| value.to_string()).collect::<Vec<_>>().join(",")))
}

/// 请求防重放 nonce 记录：同一 key 在有效期内只允许一次（纯逻辑单测保留；运行时走 CacheStore::set_nx）。
#[cfg(test)]
fn remember_nonce(map: &mut HashMap<String, i64>, key: &str, now: i64) -> bool {
    map.retain(|_, expires| *expires > now);
    if map.contains_key(key) {
        return false;
    }
    map.insert(key.to_string(), now + 600);
    true
}

/// 滑动窗口限流纯逻辑（单测保留；运行时走 CacheStore::incr 固定分钟窗口）。
#[cfg(test)]
fn rate_limit_allow(map: &mut HashMap<i64, Vec<i64>>, user_id: i64, now: i64, limit: i64) -> bool {
    if map.len() > 50_000 {
        map.clear();
    }
    let entry = map.entry(user_id).or_default();
    entry.retain(|stamp| now - *stamp < 60);
    if limit > 0 && entry.len() as i64 >= limit {
        return false;
    }
    entry.push(now);
    true
}

/// Day 15：导出等旁路接口复用字段级权限——按用户角色加载其全部 HIDDEN / MASK 字段（不区分表作用域路径）。
/// 返回 (hidden, masked)，键同时包含下划线与驼峰两种写法。
pub(crate) async fn load_role_field_perms(
    pool: &PgPool,
    tenant: &str,
    role_keys: &[String],
) -> (HashSet<String>, HashSet<String>) {
    let mut hidden: HashSet<String> = HashSet::new();
    let mut masked: HashSet<String> = HashSet::new();
    if role_keys.is_empty() {
        return (hidden, masked);
    }
    let roles: HashSet<&str> = role_keys.iter().map(String::as_str).collect();
    let rows = sqlx::query("SELECT role_key, field_name, perm_type FROM sys_field_perm WHERE tenant_id = $1")
        .bind(tenant)
        .fetch_all(pool)
        .await
        .unwrap_or_default();
    for row in rows {
        let role: String = row.try_get("role_key").unwrap_or_default();
        if !roles.contains(role.as_str()) {
            continue;
        }
        let field: String = row.try_get("field_name").unwrap_or_default();
        let perm_type: String = row.try_get::<String, _>("perm_type").unwrap_or_default().to_uppercase();
        for variant in [field.clone(), perm_camel(&field)] {
            match perm_type.as_str() {
                "HIDDEN" => {
                    hidden.insert(variant);
                }
                "MASK" => {
                    masked.insert(variant);
                }
                _ => {}
            }
        }
    }
    (hidden, masked)
}

/// Day 15：把 HIDDEN / MASK 规则应用到查询结果行（供报表/导出等不经过中间件 JSON 脱敏的路径复用）。
pub(crate) fn apply_field_perms_to_rows(
    rows: &mut [Value],
    hidden: &HashSet<String>,
    masked: &HashSet<String>,
) {
    if hidden.is_empty() && masked.is_empty() {
        return;
    }
    for row in rows.iter_mut() {
        strip_json_keys(row, hidden);
        mask_json_keys(row, masked);
    }
}

/// Day 15：从列清单中剔除 HIDDEN 列（报表 CSV/XLSX 表头同步隐藏）。
pub(crate) fn strip_hidden_columns(columns: &mut Vec<String>, hidden: &HashSet<String>) {
    if hidden.is_empty() {
        return;
    }
    columns.retain(|column| !hidden.contains(column));
}

fn strip_json_keys(value: &mut Value, keys: &HashSet<String>) {
    if keys.is_empty() {
        return;
    }
    match value {
        Value::Object(map) => {
            map.retain(|key, _| !keys.contains(key));
            for (_, child) in map.iter_mut() {
                strip_json_keys(child, keys);
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                strip_json_keys(item, keys);
            }
        }
        _ => {}
    }
}

fn request_ip(headers: &HeaderMap) -> String {
    header_str(headers, "x-forwarded-for")
        .and_then(|value| value.split(',').next().map(|s| s.trim().to_string()))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

fn business_type(path: &str) -> i32 {
    // 0 其它 1 新增 2 修改 3 删除 4 授权 5 导出 6 导入 7 强退 8 生成代码 9 清空
    if path.ends_with("/login") {
        0
    } else if path.contains("/delete") || path.contains("/remove") || path.contains("/cancel") || path.contains("/close") {
        3
    } else {
        1
    }
}

pub async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    if is_public(&method, &path) {
        return next.run(request).await;
    }
    let query = request.uri().query().unwrap_or("").to_string();
    let headers = request.headers().clone();
    let locale = locale::resolve(
        &headers,
        query_lang(&query).as_deref(),
    );
    let claims = match auth::bearer_claims(&headers) {
        Ok(claims) => claims,
        Err(key) => return error_response(StatusCode::UNAUTHORIZED, t(locale, key)),
    };
    if !claims.jti.is_empty() && state.cache.is_revoked(&claims.jti) {
        return error_response(StatusCode::UNAUTHORIZED, t(locale, "auth.expired"));
    }
    let user_id: i64 = claims.sub.parse().unwrap_or(0);
    let Some(ctx) = load_context(&state.pool, user_id).await else {
        return error_response(StatusCode::UNAUTHORIZED, t(locale, "auth.unauthorized"));
    };
    if !claims.jti.is_empty() {
        let login_time = chrono::DateTime::from_timestamp(claims.iat as i64, 0)
            .map(|value| value.to_rfc3339())
            .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
        let ip = request_ip(&headers);
        state.cache.touch_session(&SessionInfo {
            jti: claims.jti.clone(),
            user_id: ctx.user_id,
            username: ctx.user_name.clone(),
            tenant_id: ctx.tenant_id.clone(),
            ip,
            login_time,
            last_seen: String::new(),
            exp: claims.exp as i64,
        });
    }
    let allowed = match requirement(&method, &path) {
        Requirement::Any => true,
        Requirement::Admin => ctx.is_admin,
        Requirement::Perms(perms) => perms.iter().any(|perm| ctx.has_perm(perm)),
        Requirement::Perm(perm) => ctx.has_perm(&perm),
        Requirement::Prefixes(prefixes) => {
            ctx.is_admin
                || prefixes
                    .iter()
                    .any(|prefix| ctx.perms.iter().any(|perm| perm.starts_with(prefix)))
        }
    };
    if !allowed {
        return error_response(StatusCode::FORBIDDEN, t(locale, "auth.forbidden"));
    }

    let is_write = method == Method::POST || method == Method::PUT || method == Method::DELETE || method == Method::PATCH;
    // Day 14：可选请求防重放（X-Request-Timestamp + X-Request-Nonce，时间窗 ±300 秒，nonce 10 分钟内不可重复）
    if is_write && (headers.contains_key("x-request-timestamp") || headers.contains_key("x-request-nonce")) {
        let timestamp = header_str(&headers, "x-request-timestamp").and_then(|value| value.trim().parse::<i64>().ok());
        let nonce = header_str(&headers, "x-request-nonce")
            .map(|value| value.trim().to_string())
            .filter(|value| value.len() >= 8);
        let now = chrono::Utc::now().timestamp();
        let (Some(timestamp), Some(nonce)) = (timestamp, nonce) else {
            return error_response(StatusCode::BAD_REQUEST, t(locale, "security.replay"));
        };
        if (now - timestamp).abs() > 300 {
            return error_response(StatusCode::BAD_REQUEST, t(locale, "security.replay"));
        }
        // Day 15：nonce 经 CacheStore::set_nx 落 Redis（未配置 Redis 时回退内存），多实例同样生效。
        let nonce_key = format!("{}{}:{}", crate::cache::NONCE_PREFIX, ctx.user_id, nonce);
        if !state.cache.set_nx(&nonce_key, "1", 600) {
            return error_response(StatusCode::BAD_REQUEST, t(locale, "security.replay"));
        }
    }
    // Day 14/15：可选接口限流（HEDE_ERP_RATE_LIMIT_PER_MIN > 0 时按用户每分钟固定窗口计数，Redis INCR 原子实现）
    let rate_limit = std::env::var("HEDE_ERP_RATE_LIMIT_PER_MIN")
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0);
    if rate_limit > 0 {
        let window = chrono::Utc::now().timestamp() / 60;
        let rate_key = format!("{}{}:{}", crate::cache::RATE_LIMIT_PREFIX, ctx.user_id, window);
        if state.cache.incr(&rate_key, 60) > rate_limit {
            return error_response(StatusCode::TOO_MANY_REQUESTS, t(locale, "security.rate_limited"));
        }
    }
    let ip = request_ip(&headers);
    let started = Instant::now();
    let tenant_id = ctx.tenant_id.clone();
    let user_name = ctx.user_name.clone();
    let method_text = method.as_str().to_string();
    // Day 11/13/14：非 admin 用户按角色加载字段级权限（HIDDEN / READONLY / MASK），并按当前请求路径做表级作用域过滤
    let (hidden_keys, write_blocked_keys, masked_keys) = if ctx.is_admin {
        (HashSet::new(), HashSet::new(), HashSet::new())
    } else {
        load_scoped_field_perms(&state.pool, &ctx.tenant_id, &ctx.role_keys, &path).await
    };
    let mut request = request;
    request.extensions_mut().insert(ctx);
    // 写请求 JSON 体剔除 HIDDEN / READONLY 字段
    if is_write && !write_blocked_keys.is_empty() {
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        if content_type.contains("application/json") {
            let (mut parts, body) = request.into_parts();
            if let Ok(bytes) = to_bytes(body, 10 * 1024 * 1024).await {
                let mut out = bytes.to_vec();
                if let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) {
                    strip_json_keys(&mut value, &write_blocked_keys);
                    out = serde_json::to_vec(&value).unwrap_or_else(|_| bytes.to_vec());
                }
                parts.headers.remove(header::CONTENT_LENGTH);
                parts.headers.remove(header::TRANSFER_ENCODING);
                request = Request::from_parts(parts, Body::from(out));
            } else {
                request = Request::from_parts(parts, Body::empty());
            }
        }
    }
    let response = next.run(request).await;
    // 响应 JSON 递归剔除 HIDDEN 字段并按 MASK 规则脱敏
    let response = if !hidden_keys.is_empty() || !masked_keys.is_empty() {
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        if content_type.contains("application/json") {
            let (parts, body) = response.into_parts();
            match to_bytes(body, 20 * 1024 * 1024).await {
                Ok(bytes) => {
                    if let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) {
                        strip_json_keys(&mut value, &hidden_keys);
                        mask_json_keys(&mut value, &masked_keys);
                        let out = serde_json::to_vec(&value).unwrap_or_else(|_| bytes.to_vec());
                        Response::from_parts(parts, Body::from(out))
                    } else {
                        Response::from_parts(parts, Body::from(bytes))
                    }
                }
                Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, t(locale, "auth.forbidden")),
            }
        } else {
            response
        }
    } else {
        response
    };
    if is_write && !path.starts_with("/auth/") {
        let status_code = response.status();
        let cost_ms = started.elapsed().as_millis() as i64;
        let ok = status_code.is_success();
        let title: String = format!(
            "{} {}",
            method_text,
            path.split('/').filter(|s| !s.is_empty()).take(5).collect::<Vec<_>>().join("/")
        );
        let _ = sqlx::query(
            "INSERT INTO sys_oper_log \
             (oper_id, tenant_id, title, business_type, method, request_method, operator_type, oper_name, oper_url, oper_ip, \
              oper_param, json_result, status, error_msg, oper_time, cost_time) \
             VALUES ((SELECT COALESCE(MAX(oper_id), 0) + 1 FROM sys_oper_log), $1, $2, $3, $4, $5, 1, $6, $7, $8, $9, '', $10, $11, now(), $12)",
        )
        .bind(&tenant_id)
        .bind(&title)
        .bind(business_type(&path))
        .bind(&path)
        .bind(&method_text)
        .bind(&user_name)
        .bind(&path)
        .bind(&ip)
        .bind(&query)
        .bind(if ok { 0 } else { 1 })
        .bind(if ok { String::new() } else { format!("HTTP {}", status_code.as_u16()) })
        .bind(cost_ms)
        .execute(&state.pool)
        .await;
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_replay_and_expiry() {
        let mut map = HashMap::new();
        assert!(remember_nonce(&mut map, "1:abc12345", 1000));
        assert!(!remember_nonce(&mut map, "1:abc12345", 1005));
        assert!(remember_nonce(&mut map, "1:other999", 1006));
        assert!(remember_nonce(&mut map, "1:abc12345", 2000));
    }

    #[test]
    fn rate_limit_window() {
        let mut map = HashMap::new();
        assert!(rate_limit_allow(&mut map, 7, 100, 2));
        assert!(rate_limit_allow(&mut map, 7, 105, 2));
        assert!(!rate_limit_allow(&mut map, 7, 110, 2));
        assert!(rate_limit_allow(&mut map, 7, 161, 2));
        assert!(rate_limit_allow(&mut map, 8, 110, 2));
    }

    #[test]
    fn mask_value_keeps_edges() {
        assert_eq!(mask_value(&Value::String("深沟球轴承 6204-2RS".into())), Value::String("深沟****RS".into()));
        assert_eq!(mask_value(&Value::String("abc".into())), Value::String("a****".into()));
        assert_eq!(mask_value(&Value::Number(123.into())), Value::String("****".into()));
        assert_eq!(mask_value(&Value::Null), Value::Null);
    }
}
