use std::collections::{HashMap, HashSet};

use chrono::Utc;
use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::AppError;
use hede_ERP_domain::amounts::{self, LineAmount, LineInput};
use hede_ERP_domain::erp::{
    SalesOrderCreate, SalesOrderDetail, SalesOrderHeader, SalesOrderLine, SalesOrderLineInput,
    SalesOrderUpdate,
};
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool};

use super::stock_reservation;

const HEADER_COLS: &str = "so_id, tenant_id, so_no, co_id, client_id, client_name, sales_rep_id, \
    sales_rep_name, order_date, promise_date, requested_date, delivery_address, invoice_address, \
    payment_terms, currency, exchange_rate, total_amount, tax_amount, discount_amount, discount_rate, \
    credit_status, credit_check_time, order_status, confirmed_time, fulfilled_time, closed_time, \
    cancelled_time, cancelled_reason, close_reason, select_flow_id, draft_revision, remark, \
    create_time, del_flag";

const LINE_COLS: &str = "line_id, tenant_id, so_id, line_no, material_id, material_code, \
    material_name, material_spec, ordered_qty, delivered_qty, invoiced_qty, returned_qty, unit, \
    unit_price, line_amount, tax_rate, tax_amount, discount_percent, discount_amount, \
    requested_date, promise_date, fulfilled_qty, production_qty, purchase_qty, reserved_qty, \
    line_status, linked_mo_id, warehouse_id, sort_order, remark, create_time, del_flag";

const HEADER_LIST_FILTER: &str = "del_flag = '0' AND tenant_id = $1 \
    AND (CAST($2 AS text) IS NULL OR so_no ILIKE '%' || $2 || '%' OR COALESCE(client_name,'') ILIKE '%' || $2 || '%') \
    AND (CAST($3 AS text) IS NULL OR order_status = $3) \
    AND (CAST($4 AS bigint[]) IS NULL OR sales_rep_id = ANY($4) OR (CAST($5 AS bigint[]) IS NOT NULL AND dept_id = ANY($5)))";

fn amount_inputs(lines: &[SalesOrderLineInput]) -> Vec<LineInput> {
    lines
        .iter()
        .map(|line| LineInput {
            quantity: line.ordered_qty,
            unit_price: line.unit_price,
            discount_percent: line.discount_percent,
            tax_rate: line.tax_rate,
        })
        .collect()
}

fn default_line_no(index: usize) -> String {
    format!("{:04}", (index + 1) * 10)
}

pub async fn list(
    pool: &PgPool,
    tenant_id: &str,
    keyword: Option<String>,
    status: Option<String>,
    user_ids: Option<Vec<i64>>,
    dept_ids: Option<Vec<i64>>,
    page: i64,
    page_size: i64,
) -> Result<(Vec<SalesOrderHeader>, i64), sqlx::Error> {
    let offset = (page - 1) * page_size;
    let sql = format!(
        "SELECT {HEADER_COLS} FROM so_sales_order_header WHERE {HEADER_LIST_FILTER} \
         ORDER BY so_id DESC LIMIT $6 OFFSET $7"
    );
    let items = sqlx::query_as::<_, SalesOrderHeader>(sqlx::AssertSqlSafe(sql))
        .bind(tenant_id)
        .bind(keyword.clone())
        .bind(status.clone())
        .bind(user_ids.clone())
        .bind(dept_ids.clone())
        .bind(page_size)
        .bind(offset)
        .fetch_all(pool)
        .await?;

    let count_sql =
        format!("SELECT COUNT(*) FROM so_sales_order_header WHERE {HEADER_LIST_FILTER}");
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql))
        .bind(tenant_id)
        .bind(keyword)
        .bind(status)
        .bind(user_ids)
        .bind(dept_ids)
        .fetch_one(pool)
        .await?;
    Ok((items, total))
}

async fn fetch_header(
    pool: &PgPool,
    so_id: i64,
) -> Result<Option<SalesOrderHeader>, sqlx::Error> {
    let sql = format!(
        "SELECT {HEADER_COLS} FROM so_sales_order_header WHERE so_id = $1 AND del_flag = '0'"
    );
    sqlx::query_as::<_, SalesOrderHeader>(sqlx::AssertSqlSafe(sql))
        .bind(so_id)
        .fetch_optional(pool)
        .await
}

async fn lock_header(
    conn: &mut PgConnection,
    so_id: i64,
) -> Result<Option<SalesOrderHeader>, sqlx::Error> {
    let sql = format!(
        "SELECT {HEADER_COLS} FROM so_sales_order_header \
         WHERE so_id = $1 AND del_flag = '0' FOR UPDATE"
    );
    sqlx::query_as::<_, SalesOrderHeader>(sqlx::AssertSqlSafe(sql))
        .bind(so_id)
        .fetch_optional(&mut *conn)
        .await
}

async fn fetch_lines(pool: &PgPool, so_id: i64) -> Result<Vec<SalesOrderLine>, sqlx::Error> {
    let sql = format!(
        "SELECT {LINE_COLS} FROM so_sales_order_line \
         WHERE so_id = $1 AND del_flag = '0' ORDER BY COALESCE(sort_order, line_id), line_id"
    );
    sqlx::query_as::<_, SalesOrderLine>(sqlx::AssertSqlSafe(sql))
        .bind(so_id)
        .fetch_all(pool)
        .await
}

async fn lock_lines(
    conn: &mut PgConnection,
    so_id: i64,
) -> Result<Vec<SalesOrderLine>, sqlx::Error> {
    let sql = format!(
        "SELECT {LINE_COLS} FROM so_sales_order_line \
         WHERE so_id = $1 AND del_flag = '0' ORDER BY COALESCE(sort_order, line_id), line_id FOR UPDATE"
    );
    sqlx::query_as::<_, SalesOrderLine>(sqlx::AssertSqlSafe(sql))
        .bind(so_id)
        .fetch_all(&mut *conn)
        .await
}

pub async fn detail(pool: &PgPool, so_id: i64, locale: Locale) -> Result<SalesOrderDetail, AppError> {
    let header = fetch_header(pool, so_id)
        .await?
        .ok_or_else(|| AppError::NotFound(t(locale, "so.not_found").to_string()))?;
    let lines = fetch_lines(pool, so_id).await?;
    Ok(SalesOrderDetail { header, lines })
}

pub async fn get_line(
    pool: &PgPool,
    line_id: i64,
) -> Result<Option<SalesOrderLine>, sqlx::Error> {
    let sql = format!(
        "SELECT {LINE_COLS} FROM so_sales_order_line WHERE line_id = $1 AND del_flag = '0'"
    );
    sqlx::query_as::<_, SalesOrderLine>(sqlx::AssertSqlSafe(sql))
        .bind(line_id)
        .fetch_optional(pool)
        .await
}

pub async fn list_lines_by_so_no(
    pool: &PgPool,
    so_no: &str,
    locale: Locale,
) -> Result<Vec<SalesOrderLine>, AppError> {
    let so_id: Option<i64> = sqlx::query_scalar(
        "SELECT so_id FROM so_sales_order_header WHERE so_no = $1 AND del_flag = '0'",
    )
    .bind(so_no)
    .fetch_optional(pool)
    .await?;
    let so_id = so_id.ok_or_else(|| AppError::NotFound(t(locale, "so.not_found").to_string()))?;
    Ok(fetch_lines(pool, so_id).await?)
}

pub async fn create_order(
    pool: &PgPool,
    input: SalesOrderCreate,
    locale: Locale,
) -> Result<SalesOrderDetail, AppError> {
    let lines = input.so_sales_order_line_list.clone().unwrap_or_default();
    let discount_rate = input.discount_rate.unwrap_or(Decimal::ZERO);
    let calc = amounts::calculate(&amount_inputs(&lines), discount_rate)
        .map_err(|err| AppError::BadRequest(t(locale, err.key()).to_string()))?;

    let mut tx = pool.begin().await?;
    let so_id: i64 = sqlx::query_scalar(
        "SELECT nextval(pg_get_serial_sequence('so_sales_order_header','so_id'))",
    )
    .fetch_one(&mut *tx)
    .await?;

    let so_no = match input.so_no.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => format!("SO-{so_id:06}"),
    };
    let currency = input
        .currency
        .as_deref()
        .unwrap_or("CNY")
        .trim()
        .to_uppercase();
    let exchange_rate = input.exchange_rate.or(if currency == "CNY" {
        Some(Decimal::ONE)
    } else {
        None
    });
    let order_date = input.order_date.unwrap_or_else(Utc::now);

    let insert_header = "INSERT INTO so_sales_order_header \
        (so_id, tenant_id, so_no, co_id, client_id, client_name, sales_rep_id, sales_rep_name, \
         order_date, promise_date, requested_date, delivery_address, invoice_address, payment_terms, \
         currency, exchange_rate, total_amount, tax_amount, discount_amount, discount_rate, \
         credit_status, order_status, select_flow_id, remark, draft_revision) \
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20, \
                'NOT_CHECKED','DRAFT',$21,$22,0)";

    let result = sqlx::query(insert_header)
        .bind(so_id)
        .bind("000000")
        .bind(&so_no)
        .bind(input.co_id)
        .bind(input.client_id)
        .bind(&input.client_name)
        .bind(input.sales_rep_id)
        .bind(&input.sales_rep_name)
        .bind(order_date)
        .bind(input.promise_date)
        .bind(input.requested_date)
        .bind(&input.delivery_address)
        .bind(&input.invoice_address)
        .bind(&input.payment_terms)
        .bind(&currency)
        .bind(exchange_rate)
        .bind(calc.total_amount)
        .bind(calc.tax_amount)
        .bind(calc.order_discount_amount)
        .bind(discount_rate)
        .bind(input.select_flow_id)
        .bind(&input.remark)
        .execute(&mut *tx)
        .await;

    match result {
        Ok(_) => {}
        Err(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505") => {
            return Err(AppError::BadRequest(t(locale, "so.code_exists").to_string()));
        }
        Err(err) => return Err(err.into()),
    }

    for (index, line) in lines.iter().enumerate() {
        let line_no = line
            .line_no
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| default_line_no(index));
        insert_line(
            &mut tx,
            so_id,
            &line_no,
            line,
            &calc.lines[index],
            ((index as i64) + 1) * 10,
        )
        .await?;
    }

    tx.commit().await?;
    detail(pool, so_id, locale).await
}

#[allow(clippy::too_many_arguments)]
async fn insert_line(
    conn: &mut PgConnection,
    so_id: i64,
    line_no: &str,
    line: &SalesOrderLineInput,
    amount: &LineAmount,
    sort_order: i64,
) -> Result<(), sqlx::Error> {
    let line_id: i64 = sqlx::query_scalar(
        "SELECT nextval(pg_get_serial_sequence('so_sales_order_line','line_id'))",
    )
    .fetch_one(&mut *conn)
    .await?;

    let sql = "INSERT INTO so_sales_order_line \
        (line_id, tenant_id, so_id, line_no, material_id, material_code, material_name, material_spec, \
         ordered_qty, delivered_qty, invoiced_qty, returned_qty, unit, unit_price, line_amount, tax_rate, \
         tax_amount, discount_percent, discount_amount, requested_date, promise_date, fulfilled_qty, \
         production_qty, purchase_qty, reserved_qty, line_status, sort_order, remark) \
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,0,0,0,$10,$11,$12,$13,$14,$15,$16,$17,$18,0,0,0,0, \
                'PENDING',$19,$20)";

    sqlx::query(sql)
        .bind(line_id)
        .bind("000000")
        .bind(so_id)
        .bind(line_no)
        .bind(line.material_id)
        .bind(&line.material_code)
        .bind(&line.material_name)
        .bind(&line.material_spec)
        .bind(line.ordered_qty.unwrap_or(Decimal::ZERO))
        .bind(&line.unit)
        .bind(line.unit_price.unwrap_or(Decimal::ZERO))
        .bind(amount.original_amount)
        .bind(line.tax_rate)
        .bind(amount.tax_amount)
        .bind(line.discount_percent)
        .bind(amount.line_discount_amount)
        .bind(line.requested_date)
        .bind(line.promise_date)
        .bind(sort_order)
        .bind(&line.remark)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn update_line(
    conn: &mut PgConnection,
    so_id: i64,
    existing: &SalesOrderLine,
    line: &SalesOrderLineInput,
    amount: &LineAmount,
    line_no: &str,
) -> Result<(), sqlx::Error> {
    let sql = "UPDATE so_sales_order_line SET \
        line_no=$2, material_id=$3, material_code=$4, material_name=$5, material_spec=$6, \
        ordered_qty=$7, unit=$8, unit_price=$9, line_amount=$10, tax_rate=$11, tax_amount=$12, \
        discount_percent=$13, discount_amount=$14, requested_date=$15, promise_date=$16, remark=$17, \
        update_time=now() \
        WHERE line_id=$1 AND so_id=$18 AND del_flag='0'";

    sqlx::query(sql)
        .bind(existing.line_id)
        .bind(line_no)
        .bind(line.material_id.or(existing.material_id))
        .bind(line.material_code.clone().or_else(|| existing.material_code.clone()))
        .bind(line.material_name.clone().or_else(|| existing.material_name.clone()))
        .bind(line.material_spec.clone().or_else(|| existing.material_spec.clone()))
        .bind(line.ordered_qty.or(existing.ordered_qty).unwrap_or(Decimal::ZERO))
        .bind(line.unit.clone().or_else(|| existing.unit.clone()))
        .bind(line.unit_price.or(existing.unit_price).unwrap_or(Decimal::ZERO))
        .bind(amount.original_amount)
        .bind(line.tax_rate.or(existing.tax_rate))
        .bind(amount.tax_amount)
        .bind(line.discount_percent.or(existing.discount_percent))
        .bind(amount.line_discount_amount)
        .bind(line.requested_date.or(existing.requested_date))
        .bind(line.promise_date.or(existing.promise_date))
        .bind(line.remark.clone().or_else(|| existing.remark.clone()))
        .bind(so_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn update_order(
    pool: &PgPool,
    input: SalesOrderUpdate,
    locale: Locale,
) -> Result<SalesOrderDetail, AppError> {
    let mut tx = pool.begin().await?;
    let existing = lock_header(&mut tx, input.so_id)
        .await?
        .ok_or_else(|| AppError::NotFound(t(locale, "so.not_found").to_string()))?;
    let status = existing.order_status.clone().unwrap_or_default();
    if status != "DRAFT" && status != "REJECTED" {
        return Err(AppError::BadRequest(t(locale, "so.not_editable").to_string()));
    }

    let client_id = input.client_id.or(existing.client_id);
    let client_name = input.client_name.or_else(|| existing.client_name.clone());
    let co_id = input.co_id.or(existing.co_id);
    let sales_rep_id = input.sales_rep_id.or(existing.sales_rep_id);
    let sales_rep_name = input.sales_rep_name.or_else(|| existing.sales_rep_name.clone());
    let order_date = input.order_date.or(existing.order_date);
    let promise_date = input.promise_date.or(existing.promise_date);
    let requested_date = input.requested_date.or(existing.requested_date);
    let delivery_address = input.delivery_address.or_else(|| existing.delivery_address.clone());
    let invoice_address = input.invoice_address.or_else(|| existing.invoice_address.clone());
    let payment_terms = input.payment_terms.or_else(|| existing.payment_terms.clone());
    let currency = input
        .currency
        .map(|value| value.trim().to_uppercase())
        .or_else(|| existing.currency.clone())
        .unwrap_or_else(|| "CNY".to_string());
    let exchange_rate = input
        .exchange_rate
        .or(existing.exchange_rate)
        .or(if currency == "CNY" {
            Some(Decimal::ONE)
        } else {
            None
        });
    let select_flow_id = input.select_flow_id.or(existing.select_flow_id);
    let remark = input.remark.or_else(|| existing.remark.clone());

    let (total_amount, tax_amount, discount_amount, discount_rate) =
        if let Some(lines) = input.so_sales_order_line_list.clone() {
            let rate = input.discount_rate.unwrap_or(Decimal::ZERO);
            let calc = amounts::calculate(&amount_inputs(&lines), rate)
                .map_err(|err| AppError::BadRequest(t(locale, err.key()).to_string()))?;

            let existing_lines = lock_lines(&mut tx, input.so_id).await?;
            let existing_map: HashMap<i64, SalesOrderLine> = existing_lines
                .iter()
                .cloned()
                .map(|line| (line.line_id, line))
                .collect();
            let mut kept = HashSet::new();

            for (index, line) in lines.iter().enumerate() {
                let line_no = line
                    .line_no
                    .clone()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| default_line_no(index));
                if let Some(existing_line) =
                    line.line_id.and_then(|line_id| existing_map.get(&line_id))
                {
                    update_line(
                        &mut tx,
                        input.so_id,
                        existing_line,
                        line,
                        &calc.lines[index],
                        &line_no,
                    )
                    .await?;
                    kept.insert(existing_line.line_id);
                } else {
                    insert_line(
                        &mut tx,
                        input.so_id,
                        &line_no,
                        line,
                        &calc.lines[index],
                        ((index as i64) + 1) * 10,
                    )
                    .await?;
                }
            }

            for existing_line in &existing_lines {
                if kept.contains(&existing_line.line_id) {
                    continue;
                }
                let linked = existing_line.linked_mo_id.is_some()
                    || existing_line.production_qty.unwrap_or(Decimal::ZERO) > Decimal::ZERO
                    || existing_line.delivered_qty.unwrap_or(Decimal::ZERO) > Decimal::ZERO;
                if linked {
                    return Err(AppError::BadRequest(t(locale, "so.line_linked").to_string()));
                }
                sqlx::query(
                    "UPDATE so_sales_order_line SET del_flag = '1', update_time = now() \
                     WHERE line_id = $1 AND so_id = $2",
                )
                .bind(existing_line.line_id)
                .bind(input.so_id)
                .execute(&mut *tx)
                .await?;
            }

            (
                Some(calc.total_amount),
                Some(calc.tax_amount),
                Some(calc.order_discount_amount),
                Some(rate),
            )
        } else {
            (
                existing.total_amount,
                existing.tax_amount,
                existing.discount_amount,
                existing.discount_rate,
            )
        };

    let update_header = "UPDATE so_sales_order_header SET \
        co_id=$2, client_id=$3, client_name=$4, sales_rep_id=$5, sales_rep_name=$6, \
        order_date=$7, promise_date=$8, requested_date=$9, delivery_address=$10, invoice_address=$11, \
        payment_terms=$12, currency=$13, exchange_rate=$14, total_amount=$15, tax_amount=$16, \
        discount_amount=$17, discount_rate=$18, select_flow_id=$19, remark=$20, \
        draft_revision = draft_revision + 1, update_time = now() \
        WHERE so_id=$1 AND order_status=$21 AND draft_revision=$22 AND del_flag='0'";

    let done = sqlx::query(update_header)
        .bind(input.so_id)
        .bind(co_id)
        .bind(client_id)
        .bind(&client_name)
        .bind(sales_rep_id)
        .bind(&sales_rep_name)
        .bind(order_date)
        .bind(promise_date)
        .bind(requested_date)
        .bind(&delivery_address)
        .bind(&invoice_address)
        .bind(&payment_terms)
        .bind(&currency)
        .bind(exchange_rate)
        .bind(total_amount)
        .bind(tax_amount)
        .bind(discount_amount)
        .bind(discount_rate)
        .bind(select_flow_id)
        .bind(&remark)
        .bind(&status)
        .bind(existing.draft_revision)
        .execute(&mut *tx)
        .await?;

    if done.rows_affected() != 1 {
        return Err(AppError::Conflict(t(locale, "so.concurrent").to_string()));
    }

    tx.commit().await?;
    detail(pool, input.so_id, locale).await
}

pub async fn confirm_order(pool: &PgPool, so_id: i64, locale: Locale) -> Result<SalesOrderDetail, AppError> {
    let mut tx = pool.begin().await?;
    let header = lock_header(&mut tx, so_id)
        .await?
        .ok_or_else(|| AppError::NotFound(t(locale, "so.not_found").to_string()))?;
    let status = header.order_status.clone().unwrap_or_default();
    if status != "DRAFT" && status != "APPROVED" {
        return Err(AppError::BadRequest(t(locale, "so.confirm_not_allowed").to_string()));
    }
    if status == "DRAFT" && header.select_flow_id.is_some() {
        return Err(AppError::BadRequest(t(locale, "so.approval_pending").to_string()));
    }
    if header.client_id.is_none() {
        return Err(AppError::BadRequest(t(locale, "so.credit_missing").to_string()));
    }
    let currency = header
        .currency
        .clone()
        .unwrap_or_else(|| "CNY".to_string())
        .trim()
        .to_uppercase();
    let exchange_rate = header.exchange_rate.unwrap_or(if currency == "CNY" {
        Decimal::ONE
    } else {
        Decimal::ZERO
    });
    if currency != "CNY" && exchange_rate <= Decimal::ZERO {
        return Err(AppError::BadRequest(t(locale, "so.fx_missing").to_string()));
    }

    // Day 13：客户信用额度校验与冻结（仅当该客户在 bd_client_credit 配置了有效额度时生效）。
    // 占用口径：FROZEN + USED 合计；订单折算人民币金额 = total_amount * exchange_rate（CNY 订单即原值）。
    // 校验通过后写入/刷新 so_credit_usage（FROZEN），取消/关闭订单时释放 FROZEN。
    let tenant_id = header.tenant_id.clone().unwrap_or_else(|| "000000".to_string());
    let client_id = header.client_id.unwrap_or(0);
    let credit_limit: Option<i32> = sqlx::query_scalar(
        "SELECT COALESCE(client_credit, 0) FROM bd_client_credit \
         WHERE tenant_id = $1 AND client_id = $2 AND del_flag = '0' LIMIT 1",
    )
    .bind(&tenant_id)
    .bind(client_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(limit_raw) = credit_limit {
        let limit = Decimal::from(limit_raw);
        let order_amount = header.total_amount.unwrap_or(Decimal::ZERO);
        let base_amount = if currency == "CNY" || exchange_rate <= Decimal::ZERO {
            order_amount.round_dp(2)
        } else {
            (order_amount * exchange_rate).round_dp(2)
        };
        let occupied_text: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount), 0)::text FROM so_credit_usage \
             WHERE tenant_id = $1 AND client_id = $2 AND status IN ('FROZEN', 'USED') AND so_id <> $3",
        )
        .bind(&tenant_id)
        .bind(client_id)
        .bind(so_id)
        .fetch_one(&mut *tx)
        .await?;
        let occupied: Decimal = occupied_text
            .as_deref()
            .and_then(|text| text.parse::<Decimal>().ok())
            .unwrap_or(Decimal::ZERO);
        if base_amount > limit - occupied {
            return Err(AppError::BadRequest(t(locale, "so.credit_limit_exceeded").to_string()));
        }
        sqlx::query(
            "DELETE FROM so_credit_usage WHERE tenant_id = $1 AND so_id = $2 AND status = 'FROZEN'",
        )
        .bind(&tenant_id)
        .bind(so_id)
        .execute(&mut *tx)
        .await?;
        if base_amount > Decimal::ZERO {
            sqlx::query(
                "INSERT INTO so_credit_usage \
                 (usage_id, tenant_id, client_id, so_id, amount, status, freeze_time, frozen_amount, used_amount, create_dept, create_by, create_time) \
                 VALUES ((SELECT COALESCE(MAX(usage_id), 0) + 1 FROM so_credit_usage), $1, $2, $3, $4, 'FROZEN', now(), $4, 0, NULL, NULL, now())",
            )
            .bind(&tenant_id)
            .bind(client_id)
            .bind(so_id)
            .bind(base_amount)
            .execute(&mut *tx)
            .await?;
        }
    }

    let done = sqlx::query(
        "UPDATE so_sales_order_header SET order_status='CONFIRMED', confirmed_time=now(), \
         credit_status='CHECKED_OK', credit_check_time=now(), currency=$2, exchange_rate=$3 \
         WHERE so_id=$1 AND order_status=$4 AND draft_revision=$5 AND del_flag='0'",
    )
    .bind(so_id)
    .bind(&currency)
    .bind(exchange_rate)
    .bind(&status)
    .bind(header.draft_revision)
    .execute(&mut *tx)
    .await?;

    if done.rows_affected() != 1 {
        return Err(AppError::Conflict(t(locale, "so.concurrent").to_string()));
    }

    // Day 92：确认成功时在同一事务内按订单明细自动预留库存；可用量不足则整体回滚。
    stock_reservation::reserve_for_sales_order(&mut tx, &tenant_id, &header.so_no, so_id, locale)
        .await?;

    tx.commit().await?;
    detail(pool, so_id, locale).await
}

pub async fn cancel_order(
    pool: &PgPool,
    so_id: i64,
    reason: Option<String>,
    locale: Locale,
) -> Result<SalesOrderDetail, AppError> {
    let mut tx = pool.begin().await?;
    let header = lock_header(&mut tx, so_id)
        .await?
        .ok_or_else(|| AppError::NotFound(t(locale, "so.not_found").to_string()))?;
    let status = header.order_status.clone().unwrap_or_default();
    if status == "CANCELLED" {
        tx.commit().await?;
        return detail(pool, so_id, locale).await;
    }
    if !matches!(status.as_str(), "DRAFT" | "REJECTED" | "APPROVED" | "CONFIRMED") {
        return Err(AppError::BadRequest(t(locale, "so.action_not_allowed").to_string()));
    }
    // Day 13：取消订单时释放该订单的 FROZEN 信用占用
    let tenant_id = header.tenant_id.clone().unwrap_or_else(|| "000000".to_string());
    let released = sqlx::query(
        "UPDATE so_credit_usage SET status = 'RELEASED', release_time = now(), frozen_amount = 0, update_time = now() \
         WHERE tenant_id = $1 AND so_id = $2 AND status = 'FROZEN'",
    )
    .bind(&tenant_id)
    .bind(so_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    // Day 92：取消订单时释放仍为 ACTIVE 的库存预留并回退 reserved_quantity。
    stock_reservation::release_for_sales_order(&mut tx, &tenant_id, &header.so_no).await?;
    sqlx::query(
        "UPDATE so_sales_order_header SET order_status='CANCELLED', cancelled_time=now(), \
         cancelled_reason=$2, \
         credit_status = CASE WHEN $3::bigint > 0 AND credit_status = 'CHECKED_OK' THEN 'RELEASED' ELSE credit_status END, \
         update_time=now() WHERE so_id=$1 AND del_flag='0'",
    )
    .bind(so_id)
    .bind(&reason)
    .bind(released as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    detail(pool, so_id, locale).await
}

pub async fn close_order(
    pool: &PgPool,
    so_id: i64,
    reason: Option<String>,
    locale: Locale,
) -> Result<SalesOrderDetail, AppError> {
    let mut tx = pool.begin().await?;
    let header = lock_header(&mut tx, so_id)
        .await?
        .ok_or_else(|| AppError::NotFound(t(locale, "so.not_found").to_string()))?;
    let status = header.order_status.clone().unwrap_or_default();
    if status == "CLOSED" {
        tx.commit().await?;
        return detail(pool, so_id, locale).await;
    }
    if status != "CONFIRMED" && status != "FULFILLED" {
        return Err(AppError::BadRequest(t(locale, "so.action_not_allowed").to_string()));
    }
    // Day 13：关闭订单时释放该订单的 FROZEN 信用占用
    let tenant_id = header.tenant_id.clone().unwrap_or_else(|| "000000".to_string());
    let released = sqlx::query(
        "UPDATE so_credit_usage SET status = 'RELEASED', release_time = now(), frozen_amount = 0, update_time = now() \
         WHERE tenant_id = $1 AND so_id = $2 AND status = 'FROZEN'",
    )
    .bind(&tenant_id)
    .bind(so_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    // Day 92：关闭订单时释放仍为 ACTIVE 的库存预留并回退 reserved_quantity。
    stock_reservation::release_for_sales_order(&mut tx, &tenant_id, &header.so_no).await?;
    sqlx::query(
        "UPDATE so_sales_order_header SET order_status='CLOSED', closed_time=now(), \
         close_reason=$2, \
         credit_status = CASE WHEN $3::bigint > 0 AND credit_status = 'CHECKED_OK' THEN 'RELEASED' ELSE credit_status END, \
         update_time=now() WHERE so_id=$1 AND del_flag='0'",
    )
    .bind(so_id)
    .bind(&reason)
    .bind(released as i64)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    detail(pool, so_id, locale).await
}
