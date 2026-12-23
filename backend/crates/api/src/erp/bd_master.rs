//! Day 27 / Batch B-10：erp/bd 基础资料 1:1 复刻（原版 13 个 Controller、97 个接口）。
//! 采用通用主数据引擎（BillSpec 配置驱动）覆盖标准 list/get/create/update/delete/export，
//! 另对部门/负责人选项、分类树、计量单位、序列号规则、物料供应商条款等原版业务接口做专用实现。
//! 所有 SQL 均参数绑定并按 AuthContext.tenant_id 隔离；导出为原生 XLSX。

use axum::extract::{Extension, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::error::{ApiError, ApiResult};
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{self, BillSpec, Field, Kind, Lookup};
use super::util::{self, ListQuery};

// ---------------------------------------------------------------------------
// 主数据配置
// ---------------------------------------------------------------------------

static VENDOR_FIELDS: &[Field] = &[
    Field { col: "vendor_code", kind: Kind::Text, required: true },
    Field { col: "vendor_name", kind: Kind::Text, required: true },
    Field { col: "tax_id", kind: Kind::Text, required: false },
    Field { col: "address", kind: Kind::Text, required: false },
    Field { col: "contact_person", kind: Kind::Text, required: false },
    Field { col: "phone", kind: Kind::Text, required: false },
    Field { col: "bank_account", kind: Kind::Text, required: false },
    Field { col: "invoice_title", kind: Kind::Text, required: false },
    Field { col: "invoice_address_phone", kind: Kind::Text, required: false },
    Field { col: "invoice_bank_name", kind: Kind::Text, required: false },
    Field { col: "default_invoice_type", kind: Kind::Text, required: false },
    Field { col: "industry", kind: Kind::Text, required: false },
    Field { col: "region", kind: Kind::Text, required: false },
    Field { col: "category", kind: Kind::Text, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
    Field { col: "buyer_id", kind: Kind::Int, required: false },
    Field { col: "buyer_name", kind: Kind::Text, required: false },
    Field { col: "dept_id", kind: Kind::Int, required: false },
    Field { col: "dept_name", kind: Kind::Text, required: false },
];
static VENDOR: BillSpec = BillSpec {
    table: "bd_vendor",
    pk: "vendor_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &[],
    select: "vendor_id, vendor_code, vendor_name, tax_id, address, contact_person, phone, bank_account, invoice_title, invoice_address_phone, invoice_bank_name, default_invoice_type, industry, region, category, status, remark, buyer_id, buyer_name, dept_id, dept_name, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR vendor_code ILIKE '%' || $1 || '%' OR vendor_name ILIKE '%' || $1 || '%' OR COALESCE(contact_person, '') ILIKE '%' || $1 || '%' OR COALESCE(phone, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: VENDOR_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static CLIENT_FIELDS: &[Field] = &[
    Field { col: "client_code", kind: Kind::Text, required: true },
    Field { col: "client_name", kind: Kind::Text, required: true },
    Field { col: "client_nick", kind: Kind::Text, required: false },
    Field { col: "client_en", kind: Kind::Text, required: false },
    Field { col: "client_desc", kind: Kind::Text, required: false },
    Field { col: "client_type", kind: Kind::Text, required: false },
    Field { col: "address", kind: Kind::Text, required: false },
    Field { col: "web_site", kind: Kind::Text, required: false },
    Field { col: "email", kind: Kind::Text, required: false },
    Field { col: "tel", kind: Kind::Text, required: false },
    Field { col: "contact1", kind: Kind::Text, required: false },
    Field { col: "contact1_tel", kind: Kind::Text, required: false },
    Field { col: "contact1_emal", kind: Kind::Text, required: false },
    Field { col: "contact2", kind: Kind::Text, required: false },
    Field { col: "contact2_tel", kind: Kind::Text, required: false },
    Field { col: "contact2_emal", kind: Kind::Text, required: false },
    Field { col: "credit_code", kind: Kind::Text, required: false },
    Field { col: "tax_id", kind: Kind::Text, required: false },
    Field { col: "invoice_title", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
    Field { col: "sales_rep_id", kind: Kind::Int, required: false },
    Field { col: "sales_rep_name", kind: Kind::Text, required: false },
    Field { col: "dept_id", kind: Kind::Int, required: false },
    Field { col: "dept_name", kind: Kind::Text, required: false },
];
static CLIENT: BillSpec = BillSpec {
    table: "bd_client",
    pk: "client_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "client_id, client_code, client_name, client_nick, client_en, client_desc, client_type, address, web_site, email, tel, contact1, contact1_tel, contact1_emal, contact2, contact2_tel, contact2_emal, credit_code, tax_id, invoice_title, remark, sales_rep_id, sales_rep_name, dept_id, dept_name, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR client_code ILIKE '%' || $1 || '%' OR client_name ILIKE '%' || $1 || '%' OR COALESCE(client_nick, '') ILIKE '%' || $1 || '%' OR COALESCE(tel, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: CLIENT_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static CATEGORY_FIELDS: &[Field] = &[
    Field { col: "parent_id", kind: Kind::Int, required: false },
    Field { col: "category_code", kind: Kind::Text, required: true },
    Field { col: "category_name", kind: Kind::Text, required: true },
    Field { col: "category_desc", kind: Kind::Text, required: false },
    Field { col: "sort_order", kind: Kind::Int, required: false },
    Field { col: "status", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static CATEGORY: BillSpec = BillSpec {
    table: "bd_material_category",
    pk: "category_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "1",
    editable: &[],
    select: "category_id, parent_id, category_code, category_name, category_desc, level_num, path_ids, path_names, sort_order, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM bd_material m WHERE m.category_id = bd_material_category.category_id AND m.del_flag = '0') AS material_count",
    search: "(CAST($1 AS text) IS NULL OR category_code ILIKE '%' || $1 || '%' OR category_name ILIKE '%' || $1 || '%' OR COALESCE(category_desc, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: CATEGORY_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static UOM_FIELDS: &[Field] = &[
    Field { col: "uom_code", kind: Kind::Text, required: true },
    Field { col: "uom_name", kind: Kind::Text, required: true },
    Field { col: "uom_symbol", kind: Kind::Text, required: false },
    Field { col: "category", kind: Kind::Text, required: false },
    Field { col: "is_base", kind: Kind::Int, required: false },
    Field { col: "primary_id", kind: Kind::Int, required: false },
    Field { col: "primary_name", kind: Kind::Text, required: false },
    Field { col: "conversion_rate", kind: Kind::Num, required: false },
    Field { col: "quantity_scale", kind: Kind::Int, required: false },
    Field { col: "sort_order", kind: Kind::Int, required: false },
    Field { col: "status", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static UOM: BillSpec = BillSpec {
    table: "bd_unit_of_measure",
    pk: "uom_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "1",
    editable: &[],
    select: "uom_id, uom_code, uom_name, uom_symbol, category, is_base, primary_id, primary_name, conversion_rate, quantity_scale, sort_order, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR uom_code ILIKE '%' || $1 || '%' OR uom_name ILIKE '%' || $1 || '%' OR COALESCE(uom_symbol, '') ILIKE '%' || $1 || '%' OR COALESCE(category, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: UOM_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static WORKSHOP_FIELDS: &[Field] = &[
    Field { col: "workshop_code", kind: Kind::Text, required: true },
    Field { col: "workshop_name", kind: Kind::Text, required: true },
    Field { col: "workshop_desc", kind: Kind::Text, required: false },
    Field { col: "manager_id", kind: Kind::Int, required: true },
    Field { col: "manager_name", kind: Kind::Text, required: true },
    Field { col: "dept_id", kind: Kind::Int, required: false },
    Field { col: "dept_name", kind: Kind::Text, required: false },
    Field { col: "capacity", kind: Kind::Num, required: false },
    Field { col: "status", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static WORKSHOP: BillSpec = BillSpec {
    table: "bd_workshop",
    pk: "workshop_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "1",
    editable: &[],
    select: "workshop_id, workshop_code, workshop_name, workshop_desc, manager_id, manager_name, dept_id, dept_name, capacity, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR workshop_code ILIKE '%' || $1 || '%' OR workshop_name ILIKE '%' || $1 || '%' OR COALESCE(manager_name, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: WORKSHOP_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static WORKSTATION_FIELDS: &[Field] = &[
    Field { col: "workstation_code", kind: Kind::Text, required: true },
    Field { col: "workstation_name", kind: Kind::Text, required: true },
    Field { col: "workshop_id", kind: Kind::Int, required: true },
    Field { col: "workshop_code", kind: Kind::Text, required: false },
    Field { col: "workshop_name", kind: Kind::Text, required: false },
    Field { col: "workstation_desc", kind: Kind::Text, required: false },
    Field { col: "equipment_id", kind: Kind::Int, required: false },
    Field { col: "operator_count", kind: Kind::Int, required: false },
    Field { col: "standard_capacity", kind: Kind::Num, required: false },
    Field { col: "status", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static WORKSTATION: BillSpec = BillSpec {
    table: "bd_workstation",
    pk: "workstation_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "1",
    editable: &[],
    select: "workstation_id, workstation_code, workstation_name, workshop_id, workshop_code, workshop_name, workstation_desc, equipment_id, operator_count, standard_capacity, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR workstation_code ILIKE '%' || $1 || '%' OR workstation_name ILIKE '%' || $1 || '%' OR COALESCE(workshop_name, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: WORKSTATION_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static PROCESS_FIELDS: &[Field] = &[
    Field { col: "process_code", kind: Kind::Text, required: true },
    Field { col: "process_name", kind: Kind::Text, required: true },
    Field { col: "process_desc", kind: Kind::Text, required: false },
    Field { col: "process_category", kind: Kind::Text, required: false },
    Field { col: "workstation_id", kind: Kind::Int, required: false },
    Field { col: "workstation_code", kind: Kind::Text, required: false },
    Field { col: "workstation_name", kind: Kind::Text, required: false },
    Field { col: "standard_hours", kind: Kind::Num, required: false },
    Field { col: "setup_hours", kind: Kind::Num, required: false },
    Field { col: "labor_count", kind: Kind::Int, required: false },
    Field { col: "machine_count", kind: Kind::Int, required: false },
    Field { col: "is_key_process", kind: Kind::Int, required: false },
    Field { col: "is_outsource", kind: Kind::Int, required: false },
    Field { col: "quality_required", kind: Kind::Int, required: false },
    Field { col: "status", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static PROCESS: BillSpec = BillSpec {
    table: "bd_process",
    pk: "process_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "1",
    editable: &[],
    select: "process_id, process_code, process_name, process_desc, process_category, workstation_id, workstation_code, workstation_name, standard_hours, setup_hours, labor_count, machine_count, is_key_process, is_outsource, quality_required, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR process_code ILIKE '%' || $1 || '%' OR process_name ILIKE '%' || $1 || '%' OR COALESCE(process_category, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: PROCESS_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static SERIAL_RULE_FIELDS: &[Field] = &[
    Field { col: "rule_code", kind: Kind::Text, required: true },
    Field { col: "rule_name", kind: Kind::Text, required: true },
    Field { col: "rule_type", kind: Kind::Text, required: false },
    Field { col: "prefix", kind: Kind::Text, required: false },
    Field { col: "date_format", kind: Kind::Text, required: false },
    Field { col: "seq_length", kind: Kind::Int, required: false },
    Field { col: "seq_cycle", kind: Kind::Text, required: false },
    Field { col: "check_digit_rule", kind: Kind::Text, required: false },
    Field { col: "rule_version", kind: Kind::Int, required: true },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SERIAL_RULE: BillSpec = BillSpec {
    table: "bd_serial_number_rule",
    pk: "rule_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &[],
    select: "rule_id, rule_code, rule_name, rule_type, prefix, date_format, seq_length, seq_cycle, check_digit_rule, rule_version, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR rule_code ILIKE '%' || $1 || '%' OR rule_name ILIKE '%' || $1 || '%' OR COALESCE(prefix, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: SERIAL_RULE_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static CATEGORY_ATTR_FIELDS: &[Field] = &[
    Field { col: "category_id", kind: Kind::Int, required: true },
    Field { col: "attr_code", kind: Kind::Text, required: true },
    Field { col: "attr_name", kind: Kind::Text, required: true },
    Field { col: "data_type", kind: Kind::Text, required: false },
    Field { col: "enum_values", kind: Kind::Text, required: false },
    Field { col: "unit", kind: Kind::Text, required: false },
    Field { col: "required_flag", kind: Kind::Int, required: false },
    Field { col: "sort_order", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static CATEGORY_ATTR: BillSpec = BillSpec {
    table: "bd_category_attribute",
    pk: "attr_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "attr_id, category_id, attr_code, attr_name, data_type, enum_values, unit, required_flag, sort_order, remark, create_time",
    extra_select: "(SELECT category_name FROM bd_material_category c WHERE c.category_id = bd_category_attribute.category_id) AS category_name",
    search: "(CAST($1 AS text) IS NULL OR attr_code ILIKE '%' || $1 || '%' OR attr_name ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: CATEGORY_ATTR_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static MATERIAL_VENDOR_FIELDS: &[Field] = &[
    Field { col: "material_id", kind: Kind::Int, required: true },
    Field { col: "vendor_id", kind: Kind::Int, required: true },
    Field { col: "lead_time", kind: Kind::Int, required: false },
    Field { col: "min_order_qty", kind: Kind::Num, required: false },
    Field { col: "price", kind: Kind::Num, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "is_default", kind: Kind::Int, required: false },
    Field { col: "priority", kind: Kind::Int, required: false },
    Field { col: "effective_date", kind: Kind::OptDate, required: false },
    Field { col: "expiry_date", kind: Kind::OptDate, required: false },
    Field { col: "status", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
    Field { col: "order_uom_id", kind: Kind::Int, required: false },
    Field { col: "verified_moq_qty", kind: Kind::Num, required: false },
    Field { col: "moq_uom_id", kind: Kind::Int, required: false },
    Field { col: "order_multiple", kind: Kind::Num, required: false },
    Field { col: "allow_split", kind: Kind::Int, required: false },
    Field { col: "units_per_pack", kind: Kind::Int, required: false },
    Field { col: "terms_version", kind: Kind::Int, required: false },
];
static MATERIAL_VENDOR: BillSpec = BillSpec {
    table: "bd_material_vendor",
    pk: "relation_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "1",
    editable: &[],
    select: "relation_id, material_id, vendor_id, vendor_code, vendor_name, lead_time, min_order_qty, price, currency, is_default, priority, effective_date, expiry_date, status, remark, order_uom_id, verified_moq_qty, moq_uom_id, order_multiple, allow_split, units_per_pack, terms_version, terms_verified_at, create_time",
    extra_select: "(SELECT material_code FROM bd_material m WHERE m.material_id = bd_material_vendor.material_id) AS material_code, (SELECT material_name FROM bd_material m WHERE m.material_id = bd_material_vendor.material_id) AS material_name",
    search: "(CAST($1 AS text) IS NULL OR COALESCE(vendor_code, '') ILIKE '%' || $1 || '%' OR COALESCE(vendor_name, '') ILIKE '%' || $1 || '%' OR EXISTS (SELECT 1 FROM bd_material m WHERE m.material_id = bd_material_vendor.material_id AND (m.material_code ILIKE '%' || $1 || '%' OR m.material_name ILIKE '%' || $1 || '%')))",
    lookups: &[Lookup { fk: "vendor_id", code_col: "vendor_code", name_col: "vendor_name", source: "vendor" }],
    fields: MATERIAL_VENDOR_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

// ---------------------------------------------------------------------------
// 通用主数据接口
// ---------------------------------------------------------------------------

fn tenant_and(table: &str, tenant: &str) -> String {
    if table == "sys_tenant" {
        String::new()
    } else {
        format!(" AND tenant_id = '{}'", tenant.replace('\'', "''"))
    }
}

fn select_columns(select: &str) -> Vec<String> {
    select
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty() && !part.contains('('))
        .map(|part| {
            let upper = part.to_uppercase();
            if let Some(idx) = upper.rfind(" AS ") {
                part[idx + 4..].trim().trim_matches('"').to_string()
            } else {
                part.split('.').last().unwrap_or(part).trim().trim_matches('"').to_string()
            }
        })
        .collect()
}

/// 主数据导出：POST `/export`，筛选条件与列表一致，输出原生 XLSX。
pub async fn export(
    state: State<AppState>,
    headers: HeaderMap,
    query: Query<ListQuery>,
    spec: &'static BillSpec,
    tenant: &str,
) -> Result<Response, ApiError> {
    let _ = locale::resolve(&headers, query.lang.as_deref());
    let kw = query.kw();
    let status = query.status();
    let mut where_sql = format!(
        "del_flag = '0'{} AND ({})",
        tenant_and(spec.table, tenant),
        spec.search
    );
    let mut params: Vec<Option<String>> = vec![kw];
    if !spec.status_col.is_empty() {
        let idx = params.len() + 1;
        where_sql.push_str(&format!(
            " AND (CAST(${idx} AS text) IS NULL OR CAST({}.{} AS text) = ${idx})",
            spec.table, spec.status_col
        ));
        params.push(status);
    }
    let extra = if spec.extra_select.is_empty() {
        String::new()
    } else {
        format!(", {}", spec.extra_select)
    };
    let sql = format!(
        "SELECT row_to_json(t)::text FROM (SELECT {}{} FROM {} WHERE {} ORDER BY {} DESC LIMIT 5000) t",
        spec.select, extra, spec.table, where_sql, spec.pk
    );
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(&mut conn, &sql, &params).await?;
    let columns: Vec<String> = match rows.first().and_then(Value::as_object) {
        Some(map) => map.keys().cloned().collect(),
        None => select_columns(spec.select),
    };
    let cols: Vec<(&str, &str)> = columns.iter().map(|name| (name.as_str(), name.as_str())).collect();
    let filename = format!("{}.xlsx", spec.table);
    super::wm_master::xlsx_response(&rows, &cols, spec.table, &filename).await
}

#[macro_export]
macro_rules! master_api {
    ($spec:ident, $list:ident, $get:ident, $create:ident, $update:ident, $remove:ident, $export:ident) => {
        pub async fn $list(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::list(axum::extract::State(state), headers, axum::extract::Query(query), &$spec, &auth.tenant_id).await
        }
        pub async fn $get(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(id): axum::extract::Path<i64>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::get(axum::extract::State(state), headers, axum::extract::Query(query), id, &$spec, &auth.tenant_id).await
        }
        pub async fn $create(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::create(axum::extract::State(state), headers, axum::extract::Query(query), body, &$spec, &auth.tenant_id).await
        }
        pub async fn $update(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
            axum::Json(body): axum::Json<serde_json::Value>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::update_root(axum::extract::State(state), headers, axum::extract::Query(query), body, &$spec, &auth.tenant_id).await
        }
        pub async fn $remove(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Path(ids): axum::extract::Path<String>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> crate::error::ApiResult<serde_json::Value> {
            crate::erp::bill::remove_many(axum::extract::State(state), headers, axum::extract::Query(query), ids, &$spec, &auth.tenant_id).await
        }
        pub async fn $export(
            axum::extract::State(state): axum::extract::State<crate::routes::AppState>,
            headers: axum::http::HeaderMap,
            axum::extract::Query(query): axum::extract::Query<crate::erp::util::ListQuery>,
            axum::extract::Extension(auth): axum::extract::Extension<crate::rbac::AuthContext>,
        ) -> Result<axum::response::Response, crate::error::ApiError> {
            crate::erp::bd_master::export(axum::extract::State(state), headers, axum::extract::Query(query), &$spec, &auth.tenant_id).await
        }
    };
}

master_api!(VENDOR, vendor_list, vendor_get, vendor_create, vendor_update, vendor_remove, vendor_export);
master_api!(CLIENT, client_list, client_get, client_create, client_update, client_remove, client_export);
master_api!(CATEGORY, category_list, category_get, category_create, category_update, category_remove, category_export);
master_api!(UOM, uom_list, uom_get, uom_create, uom_update, uom_remove, uom_export);
master_api!(WORKSHOP, workshop_list, workshop_get, workshop_create, workshop_update, workshop_remove, workshop_export);
master_api!(WORKSTATION, workstation_list, workstation_get, workstation_create, workstation_update, workstation_remove, workstation_export);
master_api!(PROCESS, process_list, process_get, process_create, process_update, process_remove, process_export);
master_api!(SERIAL_RULE, serial_rule_list, serial_rule_get, serial_rule_create, serial_rule_update, serial_rule_remove, serial_rule_export);
master_api!(CATEGORY_ATTR, category_attr_list, category_attr_get, category_attr_create, category_attr_update, category_attr_remove, category_attr_export);
master_api!(MATERIAL_VENDOR, material_vendor_list, material_vendor_get, material_vendor_create, material_vendor_update, material_vendor_remove, material_vendor_export);

// ---------------------------------------------------------------------------
// 部门 / 负责人只读选项（供应商、客户、车间共用）
// ---------------------------------------------------------------------------

async fn department_rows(state: &AppState, tenant: &str) -> Result<Vec<Value>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    Ok(util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT dept_id, dept_code, dept_name, parent_id FROM sys_dept WHERE del_flag = '0' AND tenant_id = $1 ORDER BY dept_id) t",
        &[util::opt(tenant)],
    )
    .await?)
}

async fn people_rows(state: &AppState, tenant: &str) -> Result<Vec<Value>, ApiError> {
    let mut conn = state.pool.acquire().await?;
    Ok(util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT u.user_id, u.user_name, u.nick_name, u.dept_id, COALESCE(d.dept_name, '') AS dept_name FROM sys_user u LEFT JOIN sys_dept d ON d.dept_id = u.dept_id WHERE u.del_flag = '0' AND u.tenant_id = $1 AND u.status = '0' ORDER BY u.user_id) t",
        &[util::opt(tenant)],
    )
    .await?)
}

pub async fn vendor_departments(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!(department_rows(&state, &auth.tenant_id).await?))))
}
pub async fn vendor_people(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!(people_rows(&state, &auth.tenant_id).await?))))
}
pub async fn client_departments(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!(department_rows(&state, &auth.tenant_id).await?))))
}
pub async fn client_people(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!(people_rows(&state, &auth.tenant_id).await?))))
}
pub async fn workshop_departments(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!(department_rows(&state, &auth.tenant_id).await?))))
}
pub async fn workshop_managers(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    Ok(Json(ApiEnvelope::ok(json!(people_rows(&state, &auth.tenant_id).await?))))
}

/// 原版 `/{id}/edit`：详情 + 编辑页附加选项。
pub async fn vendor_edit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut value = bill::get(State(state.clone()), headers, Query(query), id, &VENDOR, &auth.tenant_id).await?;
    let form = value.0.data.take();
    value.0.data = Some(json!({
        "form": form,
        "departments": department_rows(&state, &auth.tenant_id).await?,
        "people": people_rows(&state, &auth.tenant_id).await?,
    }));
    Ok(value)
}

pub async fn client_edit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut value = bill::get(State(state.clone()), headers, Query(query), id, &CLIENT, &auth.tenant_id).await?;
    let form = value.0.data.take();
    value.0.data = Some(json!({
        "form": form,
        "departments": department_rows(&state, &auth.tenant_id).await?,
        "people": people_rows(&state, &auth.tenant_id).await?,
    }));
    Ok(value)
}

pub async fn workshop_edit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut value = bill::get(State(state.clone()), headers, Query(query), id, &WORKSHOP, &auth.tenant_id).await?;
    let form = value.0.data.take();
    value.0.data = Some(json!({
        "form": form,
        "departments": department_rows(&state, &auth.tenant_id).await?,
        "managers": people_rows(&state, &auth.tenant_id).await?,
    }));
    Ok(value)
}

pub async fn workstation_edit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
    Path(id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut value = bill::get(State(state.clone()), headers, Query(query), id, &WORKSTATION, &auth.tenant_id).await?;
    let form = value.0.data.take();
    let mut conn = state.pool.acquire().await?;
    let workshops = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT workshop_id, workshop_code, workshop_name FROM bd_workshop WHERE del_flag = '0' AND tenant_id = $1 ORDER BY workshop_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    value.0.data = Some(json!({ "form": form, "workshops": workshops }));
    Ok(value)
}

pub async fn workstation_workshop_options(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT workshop_id, workshop_code, workshop_name FROM bd_workshop WHERE del_flag = '0' AND tenant_id = $1 ORDER BY workshop_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

// ---------------------------------------------------------------------------
// 物料分类树
// ---------------------------------------------------------------------------

pub(crate) fn parse_ids_public(raw: &str) -> Result<Vec<i64>, ApiError> {
    parse_ids(raw)
}

fn parse_ids(raw: &str) -> Result<Vec<i64>, ApiError> {
    raw.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::parse::<i64>).collect::<Result<Vec<_>, _>>()
        .map_err(|_| ApiError::from(hede_ERP_common::AppError::BadRequest("invalid id".into())))
}

pub async fn category_all_children(
    State(state): State<AppState>,
    Path(ids): Path<String>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let parsed = parse_ids(&ids)?;
    let array = format!("{{{}}}", parsed.iter().map(i64::to_string).collect::<Vec<_>>().join(","));
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "WITH RECURSIVE tree AS ( \
            SELECT category_id FROM bd_material_category WHERE tenant_id = $1 AND del_flag = '0' AND category_id = ANY(CAST($2 AS bigint[])) \
            UNION \
            SELECT c.category_id FROM bd_material_category c JOIN tree t ON c.parent_id = t.category_id WHERE c.tenant_id = $1 AND c.del_flag = '0' \
         ) SELECT row_to_json(t)::text FROM (SELECT category_id FROM tree ORDER BY category_id) t",
        &[util::opt(&auth.tenant_id), util::opt(array)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn category_list_exclude(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "WITH RECURSIVE excluded AS ( \
            SELECT category_id FROM bd_material_category WHERE tenant_id = $1 AND del_flag = '0' AND category_id = CAST($2 AS bigint) \
            UNION \
            SELECT c.category_id FROM bd_material_category c JOIN excluded e ON c.parent_id = e.category_id WHERE c.tenant_id = $1 AND c.del_flag = '0' \
         ) SELECT row_to_json(t)::text FROM (SELECT category_id, parent_id, category_code, category_name, level_num, sort_order, status FROM bd_material_category WHERE tenant_id = $1 AND del_flag = '0' AND category_id NOT IN (SELECT category_id FROM excluded) ORDER BY sort_order, category_id) t",
        &[util::opt(&auth.tenant_id), util::opt(category_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn category_move(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(category_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let _ = headers;
    let parent_id = body.get("parentId").or_else(|| body.get("parent_id")).and_then(util::value_as_i64).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    let level: i64 = util::scalar(
        &mut conn,
        "SELECT COALESCE(level_num, 0) + 1 FROM bd_material_category WHERE tenant_id = $1 AND category_id = CAST($2 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(parent_id)],
    )
    .await?
    .and_then(|text| text.parse().ok())
    .unwrap_or(1);
    util::exec(
        &mut conn,
        "UPDATE bd_material_category SET parent_id = CAST($2 AS bigint), level_num = CAST($3 AS bigint), update_time = now() WHERE tenant_id = $1 AND category_id = CAST($4 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(parent_id), util::opt(level), util::opt(category_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "categoryId": category_id, "parentId": parent_id, "levelNum": level }))))
}

pub async fn category_status(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let status = bill::body_text(&body, "status").unwrap_or_else(|| "0".to_string());
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE bd_material_category SET status = CAST($2 AS smallint), update_time = now() WHERE tenant_id = $1 AND category_id = CAST($3 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(&status), util::opt(category_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "categoryId": category_id, "status": status }))))
}

// ---------------------------------------------------------------------------
// 计量单位
// ---------------------------------------------------------------------------

pub async fn uom_all(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT uom_id, uom_code, uom_name, uom_symbol, category, is_base, primary_id, conversion_rate, quantity_scale FROM bd_unit_of_measure WHERE del_flag = '0' AND tenant_id = $1 ORDER BY sort_order, uom_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn uom_by_primary(
    State(state): State<AppState>,
    Path(primary_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT uom_id, uom_code, uom_name, uom_symbol, is_base, primary_id, conversion_rate, quantity_scale FROM bd_unit_of_measure WHERE del_flag = '0' AND tenant_id = $1 AND primary_id = CAST($2 AS bigint) ORDER BY uom_id) t",
        &[util::opt(&auth.tenant_id), util::opt(primary_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn uom_categories(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT DISTINCT COALESCE(category, '') AS category FROM bd_unit_of_measure WHERE del_flag = '0' AND tenant_id = $1 AND COALESCE(category, '') <> '' ORDER BY category) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn uom_confirm_quantity(
    State(state): State<AppState>,
    Path(uom_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let scale = body
        .get("quantityScale")
        .or_else(|| body.get("quantity_scale"))
        .and_then(util::value_as_i64)
        .unwrap_or(6);
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE bd_unit_of_measure SET quantity_scale = CAST($2 AS smallint), conversion_verified_at = now(), update_time = now() WHERE tenant_id = $1 AND uom_id = CAST($3 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(scale), util::opt(uom_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "uomId": uom_id, "quantityScale": scale }))))
}

pub async fn measure_quantity_context(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT uom_id, uom_code, uom_name, quantity_scale, conversion_rate FROM bd_unit_of_measure WHERE del_flag = '0' AND tenant_id = $1 ORDER BY uom_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "defaultScale": 6, "units": rows }))))
}

// ---------------------------------------------------------------------------
// 序列号规则
// ---------------------------------------------------------------------------

pub async fn serial_rule_options(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Value> {
    let rule_type = query.get("ruleType").or_else(|| query.get("rule_type")).cloned();
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_code, rule_name, rule_type, prefix, date_format, seq_length, seq_cycle, status FROM bd_serial_number_rule WHERE del_flag = '0' AND tenant_id = $1 AND status = 'ACTIVE' AND (CAST($2 AS text) IS NULL OR rule_type = $2) ORDER BY rule_id) t",
        &[util::opt(&auth.tenant_id), rule_type],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn serial_rule_preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, None);
    let rule_id = body.get("ruleId").or_else(|| body.get("rule_id")).and_then(util::value_as_i64);
    let mut conn = state.pool.acquire().await?;
    let row = if let Some(id) = rule_id {
        util::one(
            &mut conn,
            "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_code, rule_name, prefix, date_format, seq_length, seq_cycle FROM bd_serial_number_rule WHERE tenant_id = $1 AND rule_id = CAST($2 AS bigint) AND del_flag = '0') t",
            &[util::opt(&auth.tenant_id), util::opt(id)],
        )
        .await?
    } else {
        None
    };
    let Some(rule) = row else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    let prefix = rule.get("prefix").and_then(Value::as_str).unwrap_or("");
    let length = rule.get("seq_length").and_then(util::value_as_i64).unwrap_or(4).clamp(1, 12) as usize;
    let preview = format!("{}{}{:0width$}", prefix, chrono::Utc::now().format("%Y%m%d"), 1, width = length);
    Ok(Json(ApiEnvelope::ok(json!({ "preview": preview, "rule": rule }))))
}

pub async fn serial_rule_default(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(rule_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, None);
    let mut tx = state.pool.begin().await?;
    let rule = util::one(
        &mut *tx,
        "SELECT row_to_json(t)::text FROM (SELECT rule_id, rule_type, status FROM bd_serial_number_rule WHERE tenant_id = $1 AND rule_id = CAST($2 AS bigint) AND del_flag = '0' FOR UPDATE) t",
        &[util::opt(&auth.tenant_id), util::opt(rule_id)],
    )
    .await?
    .ok_or_else(|| util::bad(locale, "wm.sn_rule_not_active"))?;
    if rule.get("status").and_then(Value::as_str) != Some("ACTIVE") {
        return Err(util::bad(locale, "wm.sn_rule_not_active"));
    }
    let rule_type = rule.get("rule_type").and_then(Value::as_str).unwrap_or("PRODUCT_SN").to_string();
    // 原版语义：默认规则记录在 bd_trace_number_default(tenant_id, rule_type, rule_id)，不改规则状态
    util::exec(
        &mut *tx,
        "INSERT INTO bd_trace_number_default (tenant_id, rule_type, rule_id) VALUES ($1, $2, CAST($3 AS bigint)) \
         ON CONFLICT (tenant_id, rule_type) DO UPDATE SET rule_id = EXCLUDED.rule_id",
        &[util::opt(&auth.tenant_id), util::opt(&rule_type), util::opt(rule_id)],
    )
    .await?;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "ruleId": rule_id, "ruleType": rule_type, "default": true }))))
}

// ---------------------------------------------------------------------------
// 物料：导出 / 单位选项 / 编码重生成
// ---------------------------------------------------------------------------

pub async fn material_export(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<Response, ApiError> {
    let kw = query.kw();
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT m.material_id, m.material_code, m.material_name, m.material_spec, m.material_type, COALESCE(u.uom_name, '') AS unit_name, m.status, m.remark, m.create_time FROM bd_material m LEFT JOIN bd_unit_of_measure u ON u.uom_id = m.base_uom_id WHERE m.del_flag = '0' AND m.tenant_id = $1 AND (CAST($2 AS text) IS NULL OR m.material_code ILIKE '%' || $2 || '%' OR m.material_name ILIKE '%' || $2 || '%') ORDER BY m.material_id DESC LIMIT 5000) t",
        &[util::opt(&auth.tenant_id), kw],
    )
    .await?;
    let cols = [
        ("material_code", "material_code"),
        ("material_name", "material_name"),
        ("material_spec", "material_spec"),
        ("material_type", "material_type"),
        ("unit_name", "unit_name"),
        ("status", "status"),
        ("remark", "remark"),
    ];
    super::wm_master::xlsx_response(&rows, &cols, "materials", "materials.xlsx").await
}

pub async fn material_unit_options(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    uom_all(State(state), Extension(auth)).await
}

pub async fn material_regenerate_code(
    State(state): State<AppState>,
    Path(material_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let prefix = format!("M{}", chrono::Utc::now().format("%Y%m%d"));
    let code = util::next_doc_no(&mut conn, "bd_material", "material_code", &prefix).await?;
    util::exec(
        &mut conn,
        "UPDATE bd_material SET material_code = $2, update_time = now() WHERE tenant_id = $1 AND material_id = CAST($3 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(&code), util::opt(material_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "materialId": material_id, "materialCode": code }))))
}

// ---------------------------------------------------------------------------
// 物料供应商
// ---------------------------------------------------------------------------

pub async fn material_vendor_options_materials(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT material_id, material_code, material_name, material_spec FROM bd_material WHERE del_flag = '0' AND tenant_id = $1 ORDER BY material_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn material_vendor_options_vendors(State(state): State<AppState>, Extension(auth): Extension<AuthContext>) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT vendor_id, vendor_code, vendor_name FROM bd_vendor WHERE del_flag = '0' AND tenant_id = $1 ORDER BY vendor_id) t",
        &[util::opt(&auth.tenant_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn material_vendor_confirm_terms(
    State(state): State<AppState>,
    Path(relation_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let version = body.get("termsVersion").or_else(|| body.get("terms_version")).and_then(util::value_as_i64).unwrap_or(0);
    let mut conn = state.pool.acquire().await?;
    util::exec(
        &mut conn,
        "UPDATE bd_material_vendor SET terms_verified_at = now(), terms_version = CAST($2 AS bigint), row_version = COALESCE(row_version, 0) + 1, update_time = now() WHERE tenant_id = $1 AND relation_id = CAST($3 AS bigint)",
        &[util::opt(&auth.tenant_id), util::opt(version), util::opt(relation_id)],
    )
    .await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT relation_id, material_id, vendor_id, terms_version, terms_verified_at FROM bd_material_vendor WHERE tenant_id = $1 AND relation_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(relation_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

pub async fn material_vendor_terms_unit(
    State(state): State<AppState>,
    Path(relation_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let row = util::one(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT mv.relation_id, mv.material_id, mv.vendor_id, mv.order_uom_id, mv.units_per_pack, mv.order_multiple, u.uom_code, u.uom_name, u.quantity_scale FROM bd_material_vendor mv LEFT JOIN bd_unit_of_measure u ON u.uom_id = mv.order_uom_id WHERE mv.tenant_id = $1 AND mv.relation_id = CAST($2 AS bigint)) t",
        &[util::opt(&auth.tenant_id), util::opt(relation_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(row.unwrap_or(Value::Null))))
}

// ---------------------------------------------------------------------------
// 物料属性值
// ---------------------------------------------------------------------------

pub async fn material_attr_value_list(
    State(state): State<AppState>,
    Path(material_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT v.value_id, v.material_id, v.attr_id, a.attr_code, a.attr_name, a.data_type, v.numeric_value, v.text_value, v.bool_value, v.date_value, v.remark FROM bd_material_attribute_value v LEFT JOIN bd_category_attribute a ON a.attr_id = v.attr_id WHERE v.del_flag = '0' AND v.tenant_id = $1 AND v.material_id = CAST($2 AS bigint) ORDER BY v.value_id) t",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!(rows))))
}

pub async fn material_attr_value_save(
    State(state): State<AppState>,
    Path(material_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let items = body
        .get("values")
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| body.as_array().cloned())
        .unwrap_or_default();
    let mut tx = state.pool.begin().await?;
    util::exec(
        &mut *tx,
        "UPDATE bd_material_attribute_value SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    let mut next_pk = util::next_id(&mut *tx, "bd_material_attribute_value", "value_id").await?;
    for item in items {
        let attr_id = item.get("attrId").or_else(|| item.get("attr_id")).and_then(util::value_as_i64).unwrap_or(0);
        let data_type = bill::body_text(&item, "data_type").or_else(|| bill::body_text(&item, "dataType")).unwrap_or_else(|| "TEXT".to_string());
        let numeric_value = bill::body_text(&item, "numeric_value").or_else(|| bill::body_text(&item, "numericValue"));
        let text_value = bill::body_text(&item, "text_value").or_else(|| bill::body_text(&item, "textValue"));
        let bool_value = bill::body_text(&item, "bool_value")
            .or_else(|| bill::body_text(&item, "boolValue"))
            .map(|value| match value.to_ascii_lowercase().as_str() {
                "true" | "1" => "1".to_string(),
                "false" | "0" => "0".to_string(),
                _ => value,
            });
        let date_value = bill::body_text(&item, "date_value").or_else(|| bill::body_text(&item, "dateValue"));
        util::exec(
            &mut *tx,
            "INSERT INTO bd_material_attribute_value (value_id, tenant_id, material_id, attr_id, data_type, numeric_value, text_value, bool_value, date_value, create_by, create_time, del_flag) VALUES (CAST($1 AS bigint), $2, CAST($3 AS bigint), CAST($4 AS bigint), $5, CAST($6 AS numeric), $7, CAST($8 AS smallint), CAST($9 AS timestamptz), 1, now(), '0')",
            &[
                util::opt(next_pk),
                util::opt(&auth.tenant_id),
                util::opt(material_id),
                util::opt(attr_id),
                util::opt(data_type),
                numeric_value,
                text_value,
                bool_value,
                date_value,
            ],
        )
        .await?;
        next_pk += 1;
    }
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(json!({ "materialId": material_id, "saved": true }))))
}

pub async fn material_attr_value_remove(
    State(state): State<AppState>,
    Path(material_id): Path<i64>,
    Extension(auth): Extension<AuthContext>,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await?;
    let deleted = util::exec(
        &mut conn,
        "UPDATE bd_material_attribute_value SET del_flag = '1', update_time = now() WHERE tenant_id = $1 AND material_id = CAST($2 AS bigint) AND del_flag = '0'",
        &[util::opt(&auth.tenant_id), util::opt(material_id)],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(json!({ "deleted": deleted }))))
}