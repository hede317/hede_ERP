//! 业务单据页面共用的下拉选项：供应商 / 客户 / 物料 / 仓库 / BOM / 车间 / 库存流水类型。

use axum::extract::{Extension, State};
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::ApiResult;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::util;

async fn agg(conn: &mut PgConnection, sql: &str) -> Result<Value, sqlx::Error> {
    let text = util::scalar(
        conn,
        &format!("SELECT COALESCE(json_agg(t), '[]'::json)::text FROM ({sql}) t"),
        &[],
    )
    .await?
    .unwrap_or_else(|| "[]".to_string());
    Ok(serde_json::from_str(&text).unwrap_or_else(|_| json!([])))
}

pub async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let tenant = auth.tenant_id.replace('\'', "''");
    let vendors_sql = format!(
        "SELECT vendor_id, vendor_code, vendor_name FROM bd_vendor WHERE del_flag = '0' AND tenant_id = '{tenant}' ORDER BY vendor_code NULLS LAST, vendor_id"
    );
    let vendors = agg(&mut conn, &vendors_sql).await?;
    let clients_sql = format!(
        "SELECT client_id, client_code, client_name FROM bd_client WHERE del_flag = '0' AND tenant_id = '{tenant}' ORDER BY client_code NULLS LAST, client_id"
    );
    let clients = agg(&mut conn, &clients_sql).await?;
    let materials_sql = format!(
        "SELECT m.material_id, m.material_code, m.material_name, m.material_spec, u.uom_name AS unit, m.reference_price \
         FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id \
         WHERE m.del_flag = '0' AND m.tenant_id = '{tenant}' ORDER BY m.material_code NULLS LAST, m.material_id"
    );
    let materials = agg(&mut conn, &materials_sql).await?;
    let warehouses_sql = format!(
        "SELECT warehouse_id, warehouse_code, warehouse_name FROM wm_warehouse WHERE del_flag = '0' AND tenant_id = '{tenant}' ORDER BY warehouse_code NULLS LAST, warehouse_id"
    );
    let warehouses = agg(&mut conn, &warehouses_sql).await?;
    let boms_sql = format!(
        "SELECT b.bom_id, b.bom_name, b.bom_version, b.parent_material_id, m.material_code, m.material_name \
         FROM bd_bom b LEFT JOIN bd_material m ON m.material_id = b.parent_material_id \
         WHERE b.del_flag = '0' AND b.tenant_id = '{tenant}' ORDER BY b.bom_id DESC"
    );
    let boms = agg(&mut conn, &boms_sql).await?;
    let categories_sql = format!(
        "SELECT category_id, category_code, category_name FROM bd_material_category \
         WHERE del_flag = '0' AND tenant_id = '{tenant}' ORDER BY category_code NULLS LAST, category_id"
    );
    let categories = agg(&mut conn, &categories_sql).await?;
    let tx_sql = format!(
        "SELECT DISTINCT tx_type FROM wm_material_stock_tx WHERE tx_type IS NOT NULL AND tx_type <> '' AND tenant_id = '{tenant}' ORDER BY tx_type"
    );
    let tx_types = agg(&mut conn, &tx_sql).await?;
    let workshops_sql = format!(
        "SELECT DISTINCT workshop_name FROM prd_work_order WHERE workshop_name IS NOT NULL AND workshop_name <> '' AND tenant_id = '{tenant}' ORDER BY workshop_name"
    );
    let workshops = agg(&mut conn, &workshops_sql).await?;
    Ok(Json(ApiEnvelope::ok(json!({
        "vendors": vendors,
        "clients": clients,
        "materials": materials,
        "warehouses": warehouses,
        "categories": categories,
        "boms": boms,
        "stockTxTypes": tx_types,
        "workshops": workshops,
    }))))
}
