//! Day 14/15：全局搜索 —— 物料 / 客户 / 销售订单 / 生产工单 / 菜单。
//! GET /api/v1/search?keyword=&limit=5，按分组返回命中结果（每组最多 limit 条）。
//! Day 15 安全收口：按当前用户的模块权限点决定可见分组；菜单仅返回角色被授予的菜单（admin 全部）。

use std::collections::HashMap;

use axum::extract::{Extension, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};

use crate::auth::allowed_menu_ids;
use crate::erp::util;
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

/// 是否拥有任意一个权限前缀（admin 视为拥有全部权限）。
fn allowed_prefixes(auth: &AuthContext, prefixes: &[&str]) -> bool {
    auth.is_admin
        || prefixes
            .iter()
            .any(|prefix| auth.perms.iter().any(|perm| perm.starts_with(prefix)))
}

pub async fn global_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(params): Query<HashMap<String, String>>,
) -> crate::error::ApiResult<Value> {
    let loc = locale::resolve(&headers, params.get("lang").map(String::as_str));
    let keyword = params
        .get("keyword")
        .or_else(|| params.get("q"))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let Some(keyword) = keyword else {
        return Err(util::bad(loc, "bill.required"));
    };
    let limit = params
        .get("limit")
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(5)
        .clamp(1, 20);
    let like_param = Some(format!("%{keyword}%"));
    let limit_param = util::opt(limit);
    let mut conn = state.pool.acquire().await?;

    let can_materials = allowed_prefixes(&auth, &["erp:material:"]);
    let can_clients = allowed_prefixes(&auth, &["erp:client:"]);
    let can_sales_orders = allowed_prefixes(&auth, &["erp:so:", "so:"]);
    let can_work_orders = allowed_prefixes(&auth, &["prd:"]);

    let materials = if can_materials {
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec, material_type \
             FROM bd_material WHERE del_flag = '0' AND tenant_id = $1 \
               AND (material_code ILIKE $2 OR material_name ILIKE $2) ORDER BY material_id LIMIT CAST($3 AS bigint)) t",
            &[util::opt(&auth.tenant_id), like_param.clone(), limit_param.clone()],
        )
        .await?
    } else {
        Vec::new()
    };
    let clients = if can_clients {
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT client_id, client_code, client_name \
             FROM bd_client WHERE del_flag = '0' AND tenant_id = $1 \
               AND (client_code ILIKE $2 OR client_name ILIKE $2) ORDER BY client_id LIMIT CAST($3 AS bigint)) t",
            &[util::opt(&auth.tenant_id), like_param.clone(), limit_param.clone()],
        )
        .await?
    } else {
        Vec::new()
    };
    let sales_orders = if can_sales_orders {
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, client_name, order_status, total_amount::text AS total_amount, order_date \
             FROM so_sales_order_header WHERE del_flag = '0' AND tenant_id = $1 \
               AND (so_no ILIKE $2 OR COALESCE(client_name, '') ILIKE $2) ORDER BY so_id DESC LIMIT CAST($3 AS bigint)) t",
            &[util::opt(&auth.tenant_id), like_param.clone(), limit_param.clone()],
        )
        .await?
    } else {
        Vec::new()
    };
    let work_orders = if can_work_orders {
        util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT wo_id, wo_no, material_code, material_name, wo_status, \
                planned_qty::text AS planned_qty, completed_qty::text AS completed_qty \
             FROM prd_work_order WHERE del_flag = '0' AND tenant_id = $1 \
               AND (wo_no ILIKE $2 OR COALESCE(material_code, '') ILIKE $2 OR COALESCE(material_name, '') ILIKE $2) \
             ORDER BY wo_id DESC LIMIT CAST($3 AS bigint)) t",
            &[util::opt(&auth.tenant_id), like_param.clone(), limit_param.clone()],
        )
        .await?
    } else {
        Vec::new()
    };
    let menus = search_menus(&state, &auth, &like_param, limit).await?;

    let total = materials.len() + clients.len() + sales_orders.len() + work_orders.len() + menus.len();
    Ok(Json(ApiEnvelope::ok(json!({
        "keyword": keyword,
        "total": total,
        "groups": {
            "materials": materials,
            "clients": clients,
            "salesOrders": sales_orders,
            "workOrders": work_orders,
            "menus": menus,
        },
    }))))
}

/// 菜单搜索：admin 返回全部启用的目录/页面；普通用户仅返回角色-菜单授权范围内的条目。
async fn search_menus(
    state: &AppState,
    auth: &AuthContext,
    like_param: &Option<String>,
    limit: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    let mut conn = state.pool.acquire().await?;
    if auth.is_admin {
        return util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, path, component, menu_type, perms \
             FROM sys_menu WHERE status = '0' AND menu_type IN ('M', 'C') \
               AND (menu_name ILIKE $1 OR COALESCE(perms, '') ILIKE $1 OR COALESCE(path, '') ILIKE $1) \
             ORDER BY menu_id LIMIT CAST($2 AS bigint)) t",
            &[like_param.clone(), util::opt(limit)],
        )
        .await;
    }
    let Some(allowed) = allowed_menu_ids(&state.pool, auth.user_id).await else {
        return util::rows(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, path, component, menu_type, perms \
             FROM sys_menu WHERE status = '0' AND menu_type IN ('M', 'C') \
               AND (menu_name ILIKE $1 OR COALESCE(perms, '') ILIKE $1 OR COALESCE(path, '') ILIKE $1) \
             ORDER BY menu_id LIMIT CAST($2 AS bigint)) t",
            &[like_param.clone(), util::opt(limit)],
        )
        .await;
    };
    // 角色授权菜单：先取匹配结果（上限放宽到 500 便于按授权集过滤），再截取 limit 条。
    let all = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT menu_id, menu_name, path, component, menu_type, perms \
         FROM sys_menu WHERE status = '0' AND menu_type IN ('M', 'C') \
           AND (menu_name ILIKE $1 OR COALESCE(perms, '') ILIKE $1 OR COALESCE(path, '') ILIKE $1) \
         ORDER BY menu_id LIMIT 500) t",
        &[like_param.clone()],
    )
    .await?;
    Ok(all
        .into_iter()
        .filter(|row| {
            row.get("menu_id")
                .and_then(Value::as_i64)
                .map(|menu_id| allowed.contains(&menu_id))
                .unwrap_or(false)
        })
        .take(limit.max(0) as usize)
        .collect())
}
