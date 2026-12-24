//! Day 92：销售订单确认自动预留 / 取消关闭释放（仓储预留联动）。
//! 逻辑直接落在 infra 层，供 sales_order 仓储在事务内调用。

use std::collections::HashMap;

use chrono::Utc;
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::AppError;
use rust_decimal::Decimal;
use sqlx::{FromRow, PgConnection};

#[derive(Debug, FromRow)]
struct OrderNeedLine {
    material_id: i64,
    material_code: Option<String>,
    material_name: Option<String>,
    material_spec: Option<String>,
    unit: Option<String>,
    ordered_qty: Decimal,
}

#[derive(Debug, FromRow)]
struct WarehouseRow {
    warehouse_id: i64,
    warehouse_code: String,
    warehouse_name: String,
    available: Decimal,
}

#[derive(Debug, FromRow)]
struct StockRow {
    stock_id: i64,
    stock_quantity: Decimal,
    reserved_quantity: Decimal,
    batch_id: Option<i64>,
    batch_code: Option<String>,
    expire_date: Option<chrono::DateTime<Utc>>,
}

/// Day 94：同一仓库内按批次（库存行）实际占用的明细，用于逐条落预留记录。
struct TakenRow {
    batch_id: Option<i64>,
    batch_code: Option<String>,
    expire_date: Option<chrono::DateTime<Utc>>,
    quantity: Decimal,
}

#[derive(Debug, FromRow)]
struct ReservedRow {
    stock_id: i64,
    reserved_quantity: Decimal,
}

#[derive(Debug, FromRow)]
struct ReleasedReservation {
    material_id: i64,
    warehouse_id: i64,
    quantity: Decimal,
    batch_id: Option<i64>,
    batch_code: Option<String>,
}

struct Need {
    material_id: i64,
    material_code: Option<String>,
    material_name: Option<String>,
    material_spec: Option<String>,
    unit: Option<String>,
    quantity: Decimal,
}

async fn next_reservation_id(conn: &mut PgConnection) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COALESCE(MAX(reservation_id), 0) + 1 FROM wm_stock_reservation")
        .fetch_one(&mut *conn)
        .await
}

async fn next_reservation_no(conn: &mut PgConnection, prefix: &str) -> Result<String, sqlx::Error> {
    let seq: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(CAST(SUBSTRING(reservation_no FROM LENGTH($1) + 1) AS bigint)), 0) + 1 \
         FROM wm_stock_reservation WHERE reservation_no LIKE $1 || '%' \
           AND SUBSTRING(reservation_no FROM LENGTH($1) + 1) ~ '^[0-9]+$'",
    )
    .bind(prefix)
    .fetch_one(&mut *conn)
    .await?;
    Ok(format!("{prefix}{seq:04}"))
}

/// Day 94：在指定仓库按"效期近先出"（expire_date ASC NULLS LAST, stock_id ASC）锁定库存行到
/// reserved_quantity，返回每个库存行实际占用的批次明细；可用量不足返回 None（调用方回滚）。
async fn reserve_in_warehouse(
    conn: &mut PgConnection,
    tenant_id: &str,
    material_id: i64,
    warehouse_id: i64,
    quantity: Decimal,
) -> Result<Option<Vec<TakenRow>>, sqlx::Error> {
    let stocks = sqlx::query_as::<_, StockRow>(
        "SELECT stock_id, COALESCE(stock_quantity, 0) AS stock_quantity, \
                COALESCE(reserved_quantity, 0) AS reserved_quantity, \
                batch_id, batch_code, expire_date \
         FROM wm_material_stock \
         WHERE del_flag = '0' AND tenant_id = $1 AND material_id = $2 AND warehouse_id = $3 \
           AND COALESCE(frozen_flag, 0) = 0 \
           AND (expire_date IS NULL OR expire_date >= now()) \
           AND COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0) > 0 \
         ORDER BY expire_date ASC NULLS LAST, production_date ASC NULLS LAST, recpt_date ASC NULLS LAST, stock_id ASC FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(material_id)
    .bind(warehouse_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut remaining = quantity;
    let mut taken: Vec<TakenRow> = Vec::new();
    for stock in &stocks {
        if remaining <= Decimal::ZERO {
            break;
        }
        let usable = stock.stock_quantity - stock.reserved_quantity;
        if usable <= Decimal::ZERO {
            continue;
        }
        let take = if usable < remaining { usable } else { remaining };
        let after = stock.reserved_quantity + take;
        sqlx::query(
            "UPDATE wm_material_stock SET reserved_quantity = $2, update_time = now() WHERE stock_id = $1",
        )
        .bind(stock.stock_id)
        .bind(after)
        .execute(&mut *conn)
        .await?;
        taken.push(TakenRow {
            batch_id: stock.batch_id,
            batch_code: stock.batch_code.clone(),
            expire_date: stock.expire_date,
            quantity: take,
        });
        remaining -= take;
    }
    if remaining > Decimal::ZERO {
        return Ok(None);
    }
    Ok(Some(taken))
}

/// Day 94：按批次定位库存行回退 reserved_quantity（最多回退到 0）；找不到批次行返回 false 供回退旧逻辑。
async fn release_in_batch(
    conn: &mut PgConnection,
    tenant_id: &str,
    material_id: i64,
    warehouse_id: i64,
    batch_id: Option<i64>,
    batch_code: Option<&str>,
    quantity: Decimal,
) -> Result<bool, sqlx::Error> {
    if quantity <= Decimal::ZERO {
        return Ok(true);
    }
    let stocks = sqlx::query_as::<_, ReservedRow>(
        "SELECT stock_id, COALESCE(reserved_quantity, 0) AS reserved_quantity \
         FROM wm_material_stock \
         WHERE del_flag = '0' AND tenant_id = $1 AND material_id = $2 AND warehouse_id = $3 \
           AND COALESCE(reserved_quantity, 0) > 0 \
           AND ((CAST($4 AS bigint) IS NOT NULL AND batch_id = CAST($4 AS bigint)) \
             OR (CAST($4 AS bigint) IS NULL AND batch_code = $5)) \
         ORDER BY stock_id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(material_id)
    .bind(warehouse_id)
    .bind(batch_id)
    .bind(batch_code)
    .fetch_all(&mut *conn)
    .await?;
    if stocks.is_empty() {
        return Ok(false);
    }

    let mut remaining = quantity;
    for stock in &stocks {
        if remaining <= Decimal::ZERO {
            break;
        }
        if stock.reserved_quantity <= Decimal::ZERO {
            continue;
        }
        let take = if stock.reserved_quantity < remaining {
            stock.reserved_quantity
        } else {
            remaining
        };
        let after = stock.reserved_quantity - take;
        sqlx::query(
            "UPDATE wm_material_stock SET reserved_quantity = $2, update_time = now() WHERE stock_id = $1",
        )
        .bind(stock.stock_id)
        .bind(after)
        .execute(&mut *conn)
        .await?;
        remaining -= take;
    }
    Ok(true)
}

/// 按库存行顺序回退 reserved_quantity，最多回退到 0。
async fn release_in_warehouse(
    conn: &mut PgConnection,
    tenant_id: &str,
    material_id: i64,
    warehouse_id: i64,
    quantity: Decimal,
) -> Result<(), sqlx::Error> {
    if quantity <= Decimal::ZERO {
        return Ok(());
    }
    let stocks = sqlx::query_as::<_, ReservedRow>(
        "SELECT stock_id, COALESCE(reserved_quantity, 0) AS reserved_quantity \
         FROM wm_material_stock \
         WHERE del_flag = '0' AND tenant_id = $1 AND material_id = $2 AND warehouse_id = $3 \
           AND COALESCE(reserved_quantity, 0) > 0 \
         ORDER BY stock_id FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(material_id)
    .bind(warehouse_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut remaining = quantity;
    for stock in &stocks {
        if remaining <= Decimal::ZERO {
            break;
        }
        if stock.reserved_quantity <= Decimal::ZERO {
            continue;
        }
        let take = if stock.reserved_quantity < remaining {
            stock.reserved_quantity
        } else {
            remaining
        };
        let after = stock.reserved_quantity - take;
        sqlx::query(
            "UPDATE wm_material_stock SET reserved_quantity = $2, update_time = now() WHERE stock_id = $1",
        )
        .bind(stock.stock_id)
        .bind(after)
        .execute(&mut *conn)
        .await?;
        remaining -= take;
    }
    Ok(())
}

/// 销售订单确认时自动预留：按订单明细（同物料合并）锁定库存并生成 ACTIVE 预留单。
/// 已存在 ACTIVE 预留的部分不重复预留；任一物料可用量不足则返回错误（调用方事务回滚）。
pub async fn reserve_for_sales_order(
    conn: &mut PgConnection,
    tenant_id: &str,
    so_no: &str,
    so_id: i64,
    locale: Locale,
) -> Result<(), AppError> {
    // 序列化预留单 ID/编号生成，避免并发 MAX+1 冲突。
    sqlx::query("SELECT pg_advisory_xact_lock(9201)")
        .execute(&mut *conn)
        .await?;

    let lines = sqlx::query_as::<_, OrderNeedLine>(
        "SELECT material_id, material_code, material_name, material_spec, unit, \
                ordered_qty \
         FROM so_sales_order_line \
         WHERE so_id = $1 AND del_flag = '0' AND material_id IS NOT NULL \
           AND COALESCE(ordered_qty, 0) > 0 \
         ORDER BY COALESCE(sort_order, line_id), line_id",
    )
    .bind(so_id)
    .fetch_all(&mut *conn)
    .await?;
    if lines.is_empty() {
        return Ok(());
    }

    let existing = sqlx::query_as::<_, (i64, Decimal)>(
        "SELECT material_id, COALESCE(SUM(quantity), 0) \
         FROM wm_stock_reservation \
         WHERE tenant_id = $1 AND source_doc_no = $2 AND status = 'ACTIVE' AND del_flag = '0' \
         GROUP BY material_id",
    )
    .bind(tenant_id)
    .bind(so_no)
    .fetch_all(&mut *conn)
    .await?;
    let mut already: HashMap<i64, Decimal> = HashMap::new();
    for (material_id, qty) in existing {
        already.insert(material_id, qty);
    }

    let mut needs: Vec<Need> = Vec::new();
    let mut index: HashMap<i64, usize> = HashMap::new();
    for line in lines {
        if let Some(pos) = index.get(&line.material_id) {
            needs[*pos].quantity += line.ordered_qty;
        } else {
            index.insert(line.material_id, needs.len());
            needs.push(Need {
                material_id: line.material_id,
                material_code: line.material_code,
                material_name: line.material_name,
                material_spec: line.material_spec,
                unit: line.unit,
                quantity: line.ordered_qty,
            });
        }
    }

    for need in &needs {
        let already_qty = already.get(&need.material_id).copied().unwrap_or(Decimal::ZERO);
        let mut remaining = need.quantity - already_qty;
        if remaining <= Decimal::ZERO {
            continue;
        }

        let warehouses = sqlx::query_as::<_, WarehouseRow>(
            "SELECT s.warehouse_id, \
                    COALESCE(MAX(s.warehouse_code), '') AS warehouse_code, \
                    COALESCE(MAX(s.warehouse_name), '') AS warehouse_name, \
                    SUM(COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0))::numeric AS available \
             FROM wm_material_stock s \
             WHERE s.del_flag = '0' AND s.tenant_id = $1 AND s.material_id = $2 \
               AND COALESCE(s.frozen_flag, 0) = 0 \
               AND (s.expire_date IS NULL OR s.expire_date >= now()) \
             GROUP BY s.warehouse_id \
             HAVING SUM(COALESCE(s.stock_quantity, 0) - COALESCE(s.reserved_quantity, 0)) > 0 \
             ORDER BY s.warehouse_id",
        )
        .bind(tenant_id)
        .bind(need.material_id)
        .fetch_all(&mut *conn)
        .await?;

        for warehouse in &warehouses {
            if remaining <= Decimal::ZERO {
                break;
            }
            let take = if warehouse.available < remaining {
                warehouse.available
            } else {
                remaining
            };
            if take <= Decimal::ZERO {
                continue;
            }
            let taken = match reserve_in_warehouse(
                conn,
                tenant_id,
                need.material_id,
                warehouse.warehouse_id,
                take,
            )
            .await?
            {
                Some(rows) => rows,
                None => {
                    return Err(AppError::BadRequest(
                        t(locale, "so.stock_not_enough").to_string(),
                    ))
                }
            };

            // Day 94：按库存行（批次/效期）逐条落预留记录。
            for item in &taken {
                let reservation_id = next_reservation_id(conn).await?;
                let prefix = format!("RSV{}", Utc::now().format("%Y%m%d"));
                let reservation_no = next_reservation_no(conn, &prefix).await?;
                sqlx::query(
                    "INSERT INTO wm_stock_reservation \
                     (reservation_id, tenant_id, reservation_no, material_id, material_code, material_name, \
                      material_spec, base_uom_name, warehouse_id, warehouse_code, warehouse_name, quantity, \
                      status, source_doc_type, source_doc_no, remark, create_dept, create_by, create_time, \
                      update_time, del_flag, batch_id, batch_code, expire_date) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, \
                             'ACTIVE', 'SALES_ORDER', $13, 'AUTO-CONFIRM', NULL, NULL, now(), now(), '0', \
                             $14, $15, $16)",
                )
                .bind(reservation_id)
                .bind(tenant_id)
                .bind(&reservation_no)
                .bind(need.material_id)
                .bind(need.material_code.as_deref())
                .bind(need.material_name.as_deref())
                .bind(need.material_spec.as_deref())
                .bind(need.unit.as_deref())
                .bind(warehouse.warehouse_id)
                .bind(warehouse.warehouse_code.as_str())
                .bind(warehouse.warehouse_name.as_str())
                .bind(item.quantity)
                .bind(so_no)
                .bind(item.batch_id)
                .bind(item.batch_code.as_deref())
                .bind(item.expire_date)
                .execute(&mut *conn)
                .await?;
            }

            remaining -= take;
        }

        if remaining > Decimal::ZERO {
            return Err(AppError::BadRequest(
                t(locale, "so.stock_not_enough").to_string(),
            ));
        }
    }
    Ok(())
}

/// 销售订单取消/关闭时释放该订单仍为 ACTIVE 的预留，并回退库存 reserved_quantity。
pub async fn release_for_sales_order(
    conn: &mut PgConnection,
    tenant_id: &str,
    so_no: &str,
) -> Result<u64, sqlx::Error> {
    let released = sqlx::query_as::<_, ReleasedReservation>(
        "UPDATE wm_stock_reservation SET status = 'RELEASED', release_time = now(), update_time = now() \
         WHERE tenant_id = $1 AND source_doc_no = $2 AND status = 'ACTIVE' AND del_flag = '0' \
         RETURNING material_id, warehouse_id, quantity, batch_id, batch_code",
    )
    .bind(tenant_id)
    .bind(so_no)
    .fetch_all(&mut *conn)
    .await?;

    for row in &released {
        // Day 94：带批次信息的预留按对应批次库存行回退；历史无批次数据回退旧逻辑（按物料+仓库汇总）。
        let batch_code = row.batch_code.as_deref().map(str::trim).filter(|v| !v.is_empty());
        let has_batch = row.batch_id.is_some() || batch_code.is_some();
        let mut done = false;
        if has_batch {
            done = release_in_batch(
                conn,
                tenant_id,
                row.material_id,
                row.warehouse_id,
                row.batch_id,
                batch_code,
                row.quantity,
            )
            .await?;
        }
        if !done {
            release_in_warehouse(
                conn,
                tenant_id,
                row.material_id,
                row.warehouse_id,
                row.quantity,
            )
            .await?;
        }
    }
    Ok(released.len() as u64)
}

// ---------------------------------------------------------------------------
// Day 97：手工指定批次预留 / 改派（仓库指定批次占用与回退）
// ---------------------------------------------------------------------------

/// Day 97：指定批次预留的结果（批次元信息 + 本次占用数量）。
#[derive(Debug, Clone)]
pub struct BatchAllocation {
    pub batch_id: Option<i64>,
    pub batch_code: Option<String>,
    pub expire_date: Option<chrono::DateTime<Utc>>,
    pub quantity: Decimal,
}

/// Day 97：在指定仓库的指定批次（`batch_id` 优先，其次 `batch_code`）内按 FEFO 顺序锁定库存行；
/// 过滤规则与自动预留一致（未冻结、未过期、可用量 > 0）。批次不存在或无可用量时返回 `None`。
pub async fn reserve_in_specific_batch(
    conn: &mut PgConnection,
    tenant_id: &str,
    material_id: i64,
    warehouse_id: i64,
    batch_id: Option<i64>,
    batch_code: Option<&str>,
    quantity: Decimal,
) -> Result<Option<BatchAllocation>, sqlx::Error> {
    if quantity <= Decimal::ZERO || (batch_id.is_none() && batch_code.map(str::trim).unwrap_or("").is_empty()) {
        return Ok(None);
    }
    let batch_code = batch_code.map(str::trim).filter(|v| !v.is_empty());
    let stocks = sqlx::query_as::<_, StockRow>(
        "SELECT stock_id, COALESCE(stock_quantity, 0) AS stock_quantity, \
                COALESCE(reserved_quantity, 0) AS reserved_quantity, \
                batch_id, batch_code, expire_date \
         FROM wm_material_stock \
         WHERE del_flag = '0' AND tenant_id = $1 AND material_id = $2 AND warehouse_id = $3 \
           AND COALESCE(frozen_flag, 0) = 0 \
           AND (expire_date IS NULL OR expire_date >= now()) \
           AND COALESCE(stock_quantity, 0) - COALESCE(reserved_quantity, 0) > 0 \
           AND ((CAST($4 AS bigint) IS NOT NULL AND batch_id = CAST($4 AS bigint)) \
             OR (CAST($4 AS bigint) IS NULL AND batch_code = $5)) \
         ORDER BY expire_date ASC NULLS LAST, production_date ASC NULLS LAST, recpt_date ASC NULLS LAST, stock_id ASC FOR UPDATE",
    )
    .bind(tenant_id)
    .bind(material_id)
    .bind(warehouse_id)
    .bind(batch_id)
    .bind(batch_code)
    .fetch_all(&mut *conn)
    .await?;

    let total: Decimal = stocks
        .iter()
        .map(|s| s.stock_quantity - s.reserved_quantity)
        .filter(|q| *q > Decimal::ZERO)
        .sum();
    if total < quantity {
        return Ok(None);
    }

    let mut remaining = quantity;
    let mut result: Option<BatchAllocation> = None;
    for stock in &stocks {
        if remaining <= Decimal::ZERO {
            break;
        }
        let usable = stock.stock_quantity - stock.reserved_quantity;
        if usable <= Decimal::ZERO {
            continue;
        }
        let take = if usable < remaining { usable } else { remaining };
        let after = stock.reserved_quantity + take;
        sqlx::query(
            "UPDATE wm_material_stock SET reserved_quantity = $2, update_time = now() WHERE stock_id = $1",
        )
        .bind(stock.stock_id)
        .bind(after)
        .execute(&mut *conn)
        .await?;
        if result.is_none() {
            result = Some(BatchAllocation {
                batch_id: stock.batch_id,
                batch_code: stock.batch_code.clone(),
                expire_date: stock.expire_date,
                quantity,
            });
        }
        remaining -= take;
    }
    Ok(result)
}

/// Day 97：按指定批次回退 reserved_quantity；找不到该批次已预留行时返回 `false` 供调用方回退旧逻辑。
pub async fn release_from_specific_batch(
    conn: &mut PgConnection,
    tenant_id: &str,
    material_id: i64,
    warehouse_id: i64,
    batch_id: Option<i64>,
    batch_code: Option<&str>,
    quantity: Decimal,
) -> Result<bool, sqlx::Error> {
    release_in_batch(conn, tenant_id, material_id, warehouse_id, batch_id, batch_code, quantity).await
}
