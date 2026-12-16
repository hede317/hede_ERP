use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// 原表 bd_material 的 Rust 映射（当前 API 使用的字段子集）。
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    pub material_id: i64,
    pub tenant_id: Option<String>,
    pub material_code: String,
    pub material_name: String,
    pub material_spec: Option<String>,
    pub material_desc: Option<String>,
    pub category_id: i64,
    pub base_uom_id: Option<i64>,
    pub purchase_uom_id: Option<i64>,
    pub inventory_uom_id: Option<i64>,
    pub sale_uom_id: Option<i64>,
    pub material_type: i16,
    pub source_type: Option<String>,
    pub is_batch_manage: Option<i16>,
    pub is_serial_manage: Option<i16>,
    pub safety_stock: Option<Decimal>,
    pub min_stock: Option<Decimal>,
    pub max_stock: Option<Decimal>,
    pub standard_cost: Option<Decimal>,
    pub reference_price: Option<Decimal>,
    pub status: Option<i16>,
    pub quality_status: Option<String>,
    pub shelf_life: Option<i32>,
    pub weight: Option<Decimal>,
    pub volume: Option<Decimal>,
    pub remark: Option<String>,
    pub create_time: Option<DateTime<Utc>>,
    pub update_time: Option<DateTime<Utc>>,
    pub del_flag: Option<String>,
    pub inspection_required: Option<i32>,
    pub allow_mixed_lot: i16,
    pub tracking_version: i64,
    pub tracking_stage: String,
    pub sn_rule_id: Option<i64>,
    pub batch_rule_id: Option<i64>,
}

/// 新增物料请求体，字段名对齐原项目 Java BO 的 camelCase。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialCreate {
    pub material_code: Option<String>,
    pub material_name: String,
    pub material_spec: Option<String>,
    pub material_desc: Option<String>,
    pub category_id: i64,
    pub base_uom_id: Option<i64>,
    pub purchase_uom_id: Option<i64>,
    pub inventory_uom_id: Option<i64>,
    pub sale_uom_id: Option<i64>,
    pub material_type: Option<i16>,
    pub source_type: Option<String>,
    pub is_batch_manage: Option<i16>,
    pub is_serial_manage: Option<i16>,
    pub safety_stock: Option<Decimal>,
    pub min_stock: Option<Decimal>,
    pub max_stock: Option<Decimal>,
    pub standard_cost: Option<Decimal>,
    pub reference_price: Option<Decimal>,
    pub status: Option<i16>,
    pub quality_status: Option<String>,
    pub shelf_life: Option<i32>,
    pub weight: Option<Decimal>,
    pub volume: Option<Decimal>,
    pub remark: Option<String>,
    pub inspection_required: Option<i32>,
    pub allow_mixed_lot: Option<i16>,
    pub sn_rule_id: Option<i64>,
    pub batch_rule_id: Option<i64>,
}

/// 修改物料请求体；None 表示保留原值。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialUpdate {
    pub material_id: i64,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub material_spec: Option<String>,
    pub material_desc: Option<String>,
    pub category_id: Option<i64>,
    pub base_uom_id: Option<i64>,
    pub purchase_uom_id: Option<i64>,
    pub inventory_uom_id: Option<i64>,
    pub sale_uom_id: Option<i64>,
    pub material_type: Option<i16>,
    pub source_type: Option<String>,
    pub is_batch_manage: Option<i16>,
    pub is_serial_manage: Option<i16>,
    pub safety_stock: Option<Decimal>,
    pub min_stock: Option<Decimal>,
    pub max_stock: Option<Decimal>,
    pub standard_cost: Option<Decimal>,
    pub reference_price: Option<Decimal>,
    pub status: Option<i16>,
    pub quality_status: Option<String>,
    pub shelf_life: Option<i32>,
    pub weight: Option<Decimal>,
    pub volume: Option<Decimal>,
    pub remark: Option<String>,
    pub inspection_required: Option<i32>,
    pub allow_mixed_lot: Option<i16>,
    pub sn_rule_id: Option<i64>,
    pub batch_rule_id: Option<i64>,
}

/// 原表 so_sales_order_header 的 Rust 映射（当前 API 使用的字段子集）。
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SalesOrderHeader {
    pub so_id: i64,
    pub tenant_id: Option<String>,
    pub so_no: String,
    pub co_id: Option<i64>,
    pub client_id: Option<i64>,
    pub client_name: Option<String>,
    pub sales_rep_id: Option<i64>,
    pub sales_rep_name: Option<String>,
    pub order_date: Option<DateTime<Utc>>,
    pub promise_date: Option<DateTime<Utc>>,
    pub requested_date: Option<DateTime<Utc>>,
    pub delivery_address: Option<String>,
    pub invoice_address: Option<String>,
    pub payment_terms: Option<String>,
    pub currency: Option<String>,
    pub exchange_rate: Option<Decimal>,
    pub total_amount: Option<Decimal>,
    pub tax_amount: Option<Decimal>,
    pub discount_amount: Option<Decimal>,
    pub discount_rate: Option<Decimal>,
    pub credit_status: Option<String>,
    pub credit_check_time: Option<DateTime<Utc>>,
    pub order_status: Option<String>,
    pub confirmed_time: Option<DateTime<Utc>>,
    pub fulfilled_time: Option<DateTime<Utc>>,
    pub closed_time: Option<DateTime<Utc>>,
    pub cancelled_time: Option<DateTime<Utc>>,
    pub cancelled_reason: Option<String>,
    pub close_reason: Option<String>,
    pub select_flow_id: Option<i64>,
    pub draft_revision: i64,
    pub remark: Option<String>,
    pub create_time: Option<DateTime<Utc>>,
    pub del_flag: Option<String>,
}

/// 原表 so_sales_order_line 的 Rust 映射（当前 API 使用的字段子集）。
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SalesOrderLine {
    pub line_id: i64,
    pub tenant_id: Option<String>,
    pub so_id: i64,
    pub line_no: Option<String>,
    pub material_id: Option<i64>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub material_spec: Option<String>,
    pub ordered_qty: Option<Decimal>,
    pub delivered_qty: Option<Decimal>,
    pub invoiced_qty: Option<Decimal>,
    pub returned_qty: Option<Decimal>,
    pub unit: Option<String>,
    pub unit_price: Option<Decimal>,
    pub line_amount: Option<Decimal>,
    pub tax_rate: Option<Decimal>,
    pub tax_amount: Option<Decimal>,
    pub discount_percent: Option<Decimal>,
    pub discount_amount: Option<Decimal>,
    pub requested_date: Option<DateTime<Utc>>,
    pub promise_date: Option<DateTime<Utc>>,
    pub fulfilled_qty: Option<Decimal>,
    pub production_qty: Option<Decimal>,
    pub purchase_qty: Option<Decimal>,
    pub reserved_qty: Option<Decimal>,
    pub line_status: Option<String>,
    pub linked_mo_id: Option<i64>,
    pub warehouse_id: Option<i64>,
    pub sort_order: Option<i64>,
    pub remark: Option<String>,
    pub create_time: Option<DateTime<Utc>>,
    pub del_flag: Option<String>,
}

/// 销售订单行入参，对齐原项目 SoSalesOrderLineBo。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesOrderLineInput {
    pub line_id: Option<i64>,
    pub line_no: Option<String>,
    pub material_id: Option<i64>,
    pub material_code: Option<String>,
    pub material_name: Option<String>,
    pub material_spec: Option<String>,
    pub ordered_qty: Option<Decimal>,
    pub unit: Option<String>,
    pub unit_price: Option<Decimal>,
    pub discount_percent: Option<Decimal>,
    pub tax_rate: Option<Decimal>,
    pub requested_date: Option<DateTime<Utc>>,
    pub promise_date: Option<DateTime<Utc>>,
    pub remark: Option<String>,
}

/// 新增销售订单请求体，对齐原项目 SoSalesOrderHeaderBo。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesOrderCreate {
    pub so_no: Option<String>,
    pub co_id: Option<i64>,
    pub client_id: Option<i64>,
    pub client_name: Option<String>,
    pub sales_rep_id: Option<i64>,
    pub sales_rep_name: Option<String>,
    pub order_date: Option<DateTime<Utc>>,
    pub promise_date: Option<DateTime<Utc>>,
    pub requested_date: Option<DateTime<Utc>>,
    pub delivery_address: Option<String>,
    pub invoice_address: Option<String>,
    pub payment_terms: Option<String>,
    pub currency: Option<String>,
    pub exchange_rate: Option<Decimal>,
    pub discount_rate: Option<Decimal>,
    pub remark: Option<String>,
    pub select_flow_id: Option<i64>,
    pub so_sales_order_line_list: Option<Vec<SalesOrderLineInput>>,
}

/// 修改销售订单请求体；`so_sales_order_line_list` 为 None 表示不改明细。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SalesOrderUpdate {
    pub so_id: i64,
    pub co_id: Option<i64>,
    pub client_id: Option<i64>,
    pub client_name: Option<String>,
    pub sales_rep_id: Option<i64>,
    pub sales_rep_name: Option<String>,
    pub order_date: Option<DateTime<Utc>>,
    pub promise_date: Option<DateTime<Utc>>,
    pub requested_date: Option<DateTime<Utc>>,
    pub delivery_address: Option<String>,
    pub invoice_address: Option<String>,
    pub payment_terms: Option<String>,
    pub currency: Option<String>,
    pub exchange_rate: Option<Decimal>,
    pub discount_rate: Option<Decimal>,
    pub remark: Option<String>,
    pub select_flow_id: Option<i64>,
    pub so_sales_order_line_list: Option<Vec<SalesOrderLineInput>>,
}

/// 订单详情：表头 + 明细。
#[derive(Debug, Clone, Serialize)]
pub struct SalesOrderDetail {
    pub header: SalesOrderHeader,
    pub lines: Vec<SalesOrderLine>,
}
