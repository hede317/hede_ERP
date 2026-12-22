//! Day 27 补充：erp/dashboard 首页统计（ErpDashboardController 1 接口）。
//! 返回本月销售、进行中订单、客户/物料数量、库存预警、最新订单与近 6 个月销售趋势。

use axum::extract::{Extension, State};
use axum::Json;
use serde_json::{json, Value};

use hede_ERP_common::ApiEnvelope;

use crate::error::ApiResult;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;

pub async fn stats(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let month_sales = util::scalar(
        &mut conn,
        "SELECT COALESCE(SUM(total_amount), 0)::text FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND create_time >= DATE_TRUNC('month', now()) AND COALESCE(order_status, '') NOT IN ('CANCELLED', 'REJECTED')",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .unwrap_or_else(|| "0".to_string());
    let active_orders = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND COALESCE(order_status, '') NOT IN ('CANCELLED', 'REJECTED', 'FULFILLED', 'CLOSED')",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    let customers = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM bd_client WHERE tenant_id = $1 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    let materials = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM bd_material WHERE tenant_id = $1 AND del_flag = '0'",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    let stock_alerts = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM ( \
            SELECT m.material_id FROM bd_material m \
            LEFT JOIN (SELECT material_id, SUM(stock_quantity) AS qty FROM wm_material_stock WHERE tenant_id = $1 AND del_flag = '0' GROUP BY material_id) s ON s.material_id = m.material_id \
            WHERE m.tenant_id = $1 AND m.del_flag = '0' AND COALESCE(m.safety_stock, 0) > 0 AND COALESCE(s.qty, 0) < m.safety_stock \
         ) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?
    .and_then(|text| text.parse::<i64>().ok())
    .unwrap_or(0);
    let latest_orders = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT so_id, so_no, client_name, total_amount, order_status AS status, create_time FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' ORDER BY so_id DESC LIMIT 8) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    let sales_trend = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM ( \
            SELECT TO_CHAR(DATE_TRUNC('month', create_time), 'YYYY-MM') AS month, COALESCE(SUM(total_amount), 0) AS amount, COUNT(*) AS order_count \
            FROM so_sales_order_header WHERE tenant_id = $1 AND del_flag = '0' AND create_time >= DATE_TRUNC('month', now()) - INTERVAL '5 months' \
            GROUP BY 1 ORDER BY 1) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "monthSales": month_sales,
        "activeOrders": active_orders,
        "customers": customers,
        "materials": materials,
        "stockAlerts": stock_alerts,
        "latestOrders": latest_orders,
        "salesTrend": sales_trend,
    }))))
}