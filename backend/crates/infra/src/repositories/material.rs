use hede_ERP_common::i18n::{t, Locale};
use hede_ERP_common::AppError;
use hede_ERP_domain::erp::{Material, MaterialCreate, MaterialUpdate};
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};

const COLS: &str = "material_id, tenant_id, material_code, material_name, material_spec, material_desc, category_id, base_uom_id, purchase_uom_id, inventory_uom_id, sale_uom_id, material_type, source_type, is_batch_manage, is_serial_manage, safety_stock, min_stock, max_stock, standard_cost, reference_price, status, quality_status, shelf_life, weight, volume, remark, create_time, update_time, del_flag, inspection_required, allow_mixed_lot, tracking_version, tracking_stage, sn_rule_id, batch_rule_id";

const LIST_FILTER: &str = "del_flag = '0' AND tenant_id = $3 \
    AND ($1::text IS NULL OR material_code ILIKE '%' || $1 || '%' OR material_name ILIKE '%' || $1 || '%') \
    AND ($2::smallint IS NULL OR status = $2)";

pub async fn list(
    pool: &PgPool,
    keyword: Option<String>,
    status: Option<i16>,
    page: i64,
    page_size: i64,
    tenant: &str,
) -> Result<(Vec<Material>, i64), sqlx::Error> {
    let offset = (page - 1) * page_size;
    let sql = format!(
        "SELECT {COLS} FROM bd_material WHERE {LIST_FILTER} ORDER BY material_id DESC LIMIT $4 OFFSET $5"
    );
    let items = sqlx::query_as::<_, Material>(sqlx::AssertSqlSafe(sql))
        .bind(keyword.clone())
        .bind(status)
        .bind(tenant)
        .bind(page_size)
        .bind(offset)
        .fetch_all(pool)
        .await?;

    let count_sql = format!("SELECT COUNT(*) FROM bd_material WHERE {LIST_FILTER}");
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql))
        .bind(keyword)
        .bind(status)
        .bind(tenant)
        .fetch_one(pool)
        .await?;
    Ok((items, total))
}

pub async fn get(pool: &PgPool, id: i64, tenant: &str) -> Result<Option<Material>, sqlx::Error> {
    let sql = format!("SELECT {COLS} FROM bd_material WHERE material_id = $1 AND tenant_id = $2 AND del_flag = '0'");
    sqlx::query_as::<_, Material>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(tenant)
        .fetch_optional(pool)
        .await
}

pub async fn create(pool: &PgPool, input: MaterialCreate, tenant: &str, locale: Locale) -> Result<Material, AppError> {
    let name = input.material_name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest(t(locale, "material.name_required").to_string()));
    }
    let material_type = input.material_type.unwrap_or(1);
    if !(1..=4).contains(&material_type) {
        return Err(AppError::BadRequest(t(locale, "material.type_invalid").to_string()));
    }
    if input.category_id <= 0 {
        return Err(AppError::BadRequest(t(locale, "material.category_required").to_string()));
    }

    let mut tx: Transaction<'_, Postgres> = pool.begin().await?;
    // 迁移数据中的物料主键为雪花 ID，先把序列对齐到当前最大值再取下一个，避免主键冲突
    let _ = sqlx::query(
        "SELECT setval(pg_get_serial_sequence('bd_material','material_id'), \
         GREATEST((SELECT COALESCE(MAX(material_id), 0) FROM bd_material), 1), true)",
    )
    .execute(&mut *tx)
    .await?;
    let id: i64 = sqlx::query_scalar(
        "SELECT nextval(pg_get_serial_sequence('bd_material','material_id'))",
    )
    .fetch_one(&mut *tx)
    .await?;

    let code = match input.material_code.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => value.to_string(),
        _ => format!("MAT-{id:06}"),
    };

    let sql = "INSERT INTO bd_material \
        (material_id, tenant_id, material_code, material_name, material_spec, material_desc, category_id, \
         base_uom_id, purchase_uom_id, inventory_uom_id, sale_uom_id, material_type, source_type, \
         is_batch_manage, is_serial_manage, safety_stock, min_stock, max_stock, standard_cost, reference_price, \
         status, quality_status, shelf_life, weight, volume, remark, inspection_required, allow_mixed_lot, \
         tracking_version, tracking_stage, sn_rule_id, batch_rule_id) \
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,1,'AUDIT',$29,$30)";

    let result = sqlx::query(sql)
        .bind(id)
        .bind(tenant)
        .bind(&code)
        .bind(&name)
        .bind(&input.material_spec)
        .bind(&input.material_desc)
        .bind(input.category_id)
        .bind(input.base_uom_id)
        .bind(input.purchase_uom_id)
        .bind(input.inventory_uom_id)
        .bind(input.sale_uom_id)
        .bind(material_type)
        .bind(input.source_type.as_deref().unwrap_or("PROCESS"))
        .bind(input.is_batch_manage.unwrap_or(0))
        .bind(input.is_serial_manage.unwrap_or(0))
        .bind(input.safety_stock.unwrap_or(Decimal::ZERO))
        .bind(input.min_stock.unwrap_or(Decimal::ZERO))
        .bind(input.max_stock.unwrap_or(Decimal::ZERO))
        .bind(input.standard_cost.unwrap_or(Decimal::ZERO))
        .bind(input.reference_price.unwrap_or(Decimal::ZERO))
        .bind(input.status.unwrap_or(1))
        .bind(&input.quality_status)
        .bind(input.shelf_life.unwrap_or(0))
        .bind(input.weight.unwrap_or(Decimal::ZERO))
        .bind(input.volume.unwrap_or(Decimal::ZERO))
        .bind(&input.remark)
        .bind(input.inspection_required.unwrap_or(0))
        .bind(input.allow_mixed_lot.unwrap_or(1))
        .bind(input.sn_rule_id)
        .bind(input.batch_rule_id)
        .execute(&mut *tx)
        .await;

    match result {
        Ok(_) => {}
        Err(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505") => {
            return Err(AppError::BadRequest(t(locale, "material.code_exists").to_string()));
        }
        Err(err) => return Err(err.into()),
    }

    tx.commit().await?;
    get(pool, id, tenant)
        .await?
        .ok_or_else(|| AppError::Internal(t(locale, "material.create_missing").to_string()))
}

pub async fn update(pool: &PgPool, input: MaterialUpdate, tenant: &str, locale: Locale) -> Result<Material, AppError> {
    let mut tx = pool.begin().await?;
    let sql = format!(
        "SELECT {COLS} FROM bd_material WHERE material_id = $1 AND tenant_id = $2 AND del_flag = '0' FOR UPDATE"
    );
    let existing = sqlx::query_as::<_, Material>(sqlx::AssertSqlSafe(sql))
        .bind(input.material_id)
        .bind(tenant)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(t(locale, "material.not_found").to_string()))?;

    let material_name = input
        .material_name
        .unwrap_or_else(|| existing.material_name.clone());
    if material_name.trim().is_empty() {
        return Err(AppError::BadRequest(t(locale, "material.name_required").to_string()));
    }
    let material_code = input
        .material_code
        .unwrap_or_else(|| existing.material_code.clone());
    let material_type = input.material_type.unwrap_or(existing.material_type);
    if !(1..=4).contains(&material_type) {
        return Err(AppError::BadRequest(t(locale, "material.type_invalid").to_string()));
    }

    let sql = "UPDATE bd_material SET \
        tenant_id=$2, material_code=$3, material_name=$4, material_spec=$5, material_desc=$6, \
        category_id=$7, base_uom_id=$8, purchase_uom_id=$9, inventory_uom_id=$10, sale_uom_id=$11, \
        material_type=$12, source_type=$13, is_batch_manage=$14, is_serial_manage=$15, \
        safety_stock=$16, min_stock=$17, max_stock=$18, standard_cost=$19, reference_price=$20, \
        status=$21, quality_status=$22, shelf_life=$23, weight=$24, volume=$25, remark=$26, \
        inspection_required=$27, allow_mixed_lot=$28, sn_rule_id=$29, batch_rule_id=$30, \
        tracking_version = tracking_version + 1, update_time = now() \
        WHERE material_id=$1 AND tracking_version=$31 AND del_flag='0' AND tenant_id=$32";

    let result = sqlx::query(sql)
        .bind(input.material_id)
        .bind(existing.tenant_id.as_deref().unwrap_or("000000"))
        .bind(&material_code)
        .bind(&material_name)
        .bind(input.material_spec.or_else(|| existing.material_spec.clone()))
        .bind(input.material_desc.or_else(|| existing.material_desc.clone()))
        .bind(input.category_id.unwrap_or(existing.category_id))
        .bind(input.base_uom_id.or(existing.base_uom_id))
        .bind(input.purchase_uom_id.or(existing.purchase_uom_id))
        .bind(input.inventory_uom_id.or(existing.inventory_uom_id))
        .bind(input.sale_uom_id.or(existing.sale_uom_id))
        .bind(material_type)
        .bind(input.source_type.or_else(|| existing.source_type.clone()))
        .bind(input.is_batch_manage.or(existing.is_batch_manage))
        .bind(input.is_serial_manage.or(existing.is_serial_manage))
        .bind(input.safety_stock.or(existing.safety_stock))
        .bind(input.min_stock.or(existing.min_stock))
        .bind(input.max_stock.or(existing.max_stock))
        .bind(input.standard_cost.or(existing.standard_cost))
        .bind(input.reference_price.or(existing.reference_price))
        .bind(input.status.or(existing.status))
        .bind(input.quality_status.or_else(|| existing.quality_status.clone()))
        .bind(input.shelf_life.or(existing.shelf_life))
        .bind(input.weight.or(existing.weight))
        .bind(input.volume.or(existing.volume))
        .bind(input.remark.or_else(|| existing.remark.clone()))
        .bind(input.inspection_required.or(existing.inspection_required))
        .bind(input.allow_mixed_lot.unwrap_or(existing.allow_mixed_lot))
        .bind(input.sn_rule_id.or(existing.sn_rule_id))
        .bind(input.batch_rule_id.or(existing.batch_rule_id))
        .bind(existing.tracking_version)
        .bind(tenant)
        .execute(&mut *tx)
        .await;

    match result {
        Ok(done) if done.rows_affected() == 0 => {
            return Err(AppError::Conflict(t(locale, "material.concurrent").to_string()));
        }
        Ok(_) => {}
        Err(sqlx::Error::Database(db)) if db.code().as_deref() == Some("23505") => {
            return Err(AppError::BadRequest(t(locale, "material.code_exists").to_string()));
        }
        Err(err) => return Err(err.into()),
    }

    tx.commit().await?;
    get(pool, input.material_id, tenant)
        .await?
        .ok_or_else(|| AppError::Internal(t(locale, "material.update_missing").to_string()))
}

pub async fn soft_delete(pool: &PgPool, ids: &[i64], tenant: &str) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE bd_material SET del_flag = '1', update_time = now() \
         WHERE material_id = ANY($1) AND tenant_id = $2 AND del_flag = '0'",
    )
    .bind(ids)
    .bind(tenant)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// 保留给后续 BOM / 库存等模块复用的连接级查询。
pub async fn get_with_conn(
    conn: &mut PgConnection,
    id: i64,
) -> Result<Option<Material>, sqlx::Error> {
    let sql = format!("SELECT {COLS} FROM bd_material WHERE material_id = $1 AND del_flag = '0'");
    sqlx::query_as::<_, Material>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
}
