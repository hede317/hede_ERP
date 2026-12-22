//! 销售完整版单据（配置驱动，基于 `bill` 通用单据引擎）：
//! 销售报价单（so_quotation）、销售合同（so_contract）、价格表（so_price_list）、销售退货（so_return）、销售发票（so_invoice）。

use crate::bill_api;

use super::bill::{Action, BillSpec, Effect, Field, Kind, LineAmount, LineSpec, Lookup, SumRule};

static UOM_COLS: &[(&str, &str)] = &[
    ("material_code", "code"),
    ("material_name", "name"),
    ("material_spec", "spec"),
    ("base_uom_id", "uom_id"),
    ("base_uom_name", "unit"),
];
static UNIT_COLS: &[(&str, &str)] = &[
    ("material_code", "code"),
    ("material_name", "name"),
    ("material_spec", "spec"),
    ("unit", "unit"),
];
static CLIENT_LOOKUP: &[Lookup] = &[Lookup { fk: "client_id", code_col: "", name_col: "client_name", source: "client" }];

// ==================== 销售报价单 ====================
static QUOTATION_FIELDS: &[Field] = &[
    Field { col: "client_id", kind: Kind::Int, required: true },
    Field { col: "sales_rep_name", kind: Kind::Text, required: false },
    Field { col: "quotation_date", kind: Kind::Date, required: false },
    Field { col: "valid_until", kind: Kind::OptDate, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "exchange_rate", kind: Kind::Num, required: false },
    Field { col: "payment_terms", kind: Kind::Text, required: false },
    Field { col: "delivery_terms", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static QUOTATION_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "tax_rate", kind: Kind::Num, required: false },
    Field { col: "delivery_date", kind: Kind::OptDate, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static QUOTATION_SUMS: &[SumRule] = &[
    SumRule { header_col: "total_amount", line_col: "amount" },
    SumRule { header_col: "tax_amount", line_col: "tax_amount" },
];
static QUOTATION_ACTIONS: &[Action] = &[
    Action { name: "send", from: &["DRAFT"], to: "SENT", effect: Effect::None, stamp_now: &[] },
    Action { name: "accept", from: &["SENT"], to: "ACCEPTED", effect: Effect::None, stamp_now: &[] },
    Action { name: "reject", from: &["SENT"], to: "REJECTED", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT", "SENT", "REJECTED"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static QUOTATION: BillSpec = BillSpec {
    table: "so_quotation",
    pk: "quotation_id",
    no_col: "quotation_no",
    no_letter: "SQ",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "quotation_id, quotation_no, client_id, client_name, sales_rep_id, sales_rep_name, quotation_date, valid_until, currency, exchange_rate, total_amount, tax_amount, discount_amount, discount_rate, payment_terms, delivery_terms, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM so_quotation_line l WHERE l.quotation_id = so_quotation.quotation_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR quotation_no ILIKE '%' || $1 || '%' OR client_name ILIKE '%' || $1 || '%' OR sales_rep_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: CLIENT_LOOKUP,
    fields: QUOTATION_FIELDS,
    lines: Some(LineSpec {
        table: "so_quotation_line",
        pk: "line_id",
        fk: "quotation_id",
        select: "line_id, quotation_id, material_id, material_code, material_name, material_spec, base_uom_name, quantity, unit_price, amount, tax_rate, tax_amount, delivery_date, remark",
        fields: QUOTATION_LINE_FIELDS,
        material: true,
        material_cols: UOM_COLS,
        amount: LineAmount::QtyPriceTaxPair { qty: "quantity", price: "unit_price", rate: "tax_rate", net: "amount", tax: "tax_amount" },
    }),
    sums: QUOTATION_SUMS,
    actions: QUOTATION_ACTIONS,
};

// ==================== 销售合同 ====================
static SCONTRACT_FIELDS: &[Field] = &[
    Field { col: "contract_name", kind: Kind::Text, required: true },
    Field { col: "client_id", kind: Kind::Int, required: true },
    Field { col: "contract_type", kind: Kind::Text, required: false },
    Field { col: "sign_date", kind: Kind::Date, required: false },
    Field { col: "effective_date", kind: Kind::OptDate, required: false },
    Field { col: "expiry_date", kind: Kind::OptDate, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "payment_terms", kind: Kind::Text, required: false },
    Field { col: "sales_rep_name", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SCONTRACT_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "tax_rate", kind: Kind::Num, required: false },
    Field { col: "delivery_date", kind: Kind::OptDate, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SCONTRACT_SUMS: &[SumRule] = &[SumRule { header_col: "total_amount", line_col: "line_amount" }];
static SCONTRACT_ACTIONS: &[Action] = &[
    Action { name: "activate", from: &["DRAFT"], to: "ACTIVE", effect: Effect::None, stamp_now: &[] },
    Action { name: "complete", from: &["ACTIVE"], to: "COMPLETED", effect: Effect::None, stamp_now: &[] },
    Action { name: "terminate", from: &["ACTIVE"], to: "TERMINATED", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static SCONTRACT: BillSpec = BillSpec {
    table: "so_contract",
    pk: "contract_id",
    no_col: "contract_no",
    no_letter: "SC",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "contract_id, contract_no, contract_name, contract_type, client_id, client_name, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, sales_rep_id, sales_rep_name, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM so_contract_line l WHERE l.contract_id = so_contract.contract_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR contract_no ILIKE '%' || $1 || '%' OR contract_name ILIKE '%' || $1 || '%' OR client_name ILIKE '%' || $1 || '%' OR sales_rep_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: CLIENT_LOOKUP,
    fields: SCONTRACT_FIELDS,
    lines: Some(LineSpec {
        table: "so_contract_line",
        pk: "line_id",
        fk: "contract_id",
        select: "line_id, contract_id, material_id, material_code, material_name, material_spec, unit, quantity, unit_price, line_amount, tax_rate, tax_amount, delivery_date, remark",
        fields: SCONTRACT_LINE_FIELDS,
        material: true,
        material_cols: UNIT_COLS,
        amount: LineAmount::QtyPriceTaxPair { qty: "quantity", price: "unit_price", rate: "tax_rate", net: "line_amount", tax: "tax_amount" },
    }),
    sums: SCONTRACT_SUMS,
    actions: SCONTRACT_ACTIONS,
};

// ==================== 价格表 ====================
static PRICELIST_FIELDS: &[Field] = &[
    Field { col: "list_code", kind: Kind::Text, required: true },
    Field { col: "list_name", kind: Kind::Text, required: true },
    Field { col: "list_type", kind: Kind::Text, required: true },
    Field { col: "client_id", kind: Kind::Int, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "priority", kind: Kind::Int, required: false },
    Field { col: "valid_from", kind: Kind::Date, required: false },
    Field { col: "valid_to", kind: Kind::OptDate, required: false },
];
static PRICELIST_LINE_FIELDS: &[Field] = &[
    Field { col: "unit_price", kind: Kind::Num, required: true },
    Field { col: "min_qty", kind: Kind::Num, required: true },
    Field { col: "max_qty", kind: Kind::Num, required: false },
    Field { col: "discount_rate", kind: Kind::Num, required: false },
];
static PRICELIST_ACTIONS: &[Action] = &[
    Action { name: "activate", from: &["DRAFT"], to: "ACTIVE", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static PRICELIST: BillSpec = BillSpec {
    table: "so_price_list",
    pk: "price_list_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "price_list_id, list_code, list_name, list_type, client_id, (SELECT c.client_name FROM bd_client c WHERE c.client_id = so_price_list.client_id) AS client_name, currency, priority, valid_from, valid_to, status, active_price_scope, create_time",
    extra_select: "(SELECT COUNT(*) FROM so_price_list_line l WHERE l.price_list_id = so_price_list.price_list_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR list_code ILIKE '%' || $1 || '%' OR list_name ILIKE '%' || $1 || '%' OR list_type ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: PRICELIST_FIELDS,
    lines: Some(LineSpec {
        table: "so_price_list_line",
        pk: "line_id",
        fk: "price_list_id",
        select: "line_id, price_list_id, material_id, (SELECT m.material_code FROM bd_material m WHERE m.material_id = so_price_list_line.material_id) AS material_code, (SELECT m.material_name FROM bd_material m WHERE m.material_id = so_price_list_line.material_id) AS material_name, unit_price, min_qty, max_qty, discount_rate",
        fields: PRICELIST_LINE_FIELDS,
        material: true,
        material_cols: &[],
        amount: LineAmount::None,
    }),
    sums: &[],
    actions: PRICELIST_ACTIONS,
};

// ==================== 销售退货 ====================
static SRETURN_FIELDS: &[Field] = &[
    Field { col: "client_id", kind: Kind::Int, required: true },
    Field { col: "sales_rep_name", kind: Kind::Text, required: false },
    Field { col: "return_date", kind: Kind::Date, required: false },
    Field { col: "return_type", kind: Kind::Text, required: false },
    Field { col: "return_reason", kind: Kind::Text, required: false },
    Field { col: "warehouse_id", kind: Kind::Int, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SRETURN_LOOKUPS: &[Lookup] = &[
    Lookup { fk: "client_id", code_col: "", name_col: "client_name", source: "client" },
    Lookup { fk: "warehouse_id", code_col: "warehouse_code", name_col: "warehouse_name", source: "warehouse" },
];
static SRETURN_LINE_FIELDS: &[Field] = &[
    Field { col: "return_quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "tax_rate", kind: Kind::Num, required: false },
    Field { col: "return_reason", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SRETURN_SUMS: &[SumRule] = &[
    SumRule { header_col: "total_amount", line_col: "amount" },
    SumRule { header_col: "tax_amount", line_col: "tax_amount" },
];
static SRETURN_ACTIONS: &[Action] = &[
    Action { name: "confirm", from: &["DRAFT"], to: "CONFIRMED", effect: Effect::InQty { doc_type: "SO_RETURN", tx_type: "SALES_RETURN", qty_col: "return_quantity" }, stamp_now: &[] },
    Action { name: "complete", from: &["CONFIRMED"], to: "COMPLETED", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT", "CONFIRMED"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static SRETURN: BillSpec = BillSpec {
    table: "so_return",
    pk: "return_id",
    no_col: "return_no",
    no_letter: "SRT",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "return_id, return_no, client_id, client_name, sales_rep_id, sales_rep_name, return_date, return_type, return_reason, total_amount, tax_amount, refund_amount, warehouse_id, warehouse_code, warehouse_name, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM so_return_line l WHERE l.return_id = so_return.return_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR return_no ILIKE '%' || $1 || '%' OR client_name ILIKE '%' || $1 || '%' OR return_reason ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: SRETURN_LOOKUPS,
    fields: SRETURN_FIELDS,
    lines: Some(LineSpec {
        table: "so_return_line",
        pk: "line_id",
        fk: "return_id",
        select: "line_id, return_id, material_id, material_code, material_name, material_spec, base_uom_name, return_quantity, unit_price, amount, tax_rate, tax_amount, return_reason, remark",
        fields: SRETURN_LINE_FIELDS,
        material: true,
        material_cols: UOM_COLS,
        amount: LineAmount::QtyPriceTaxPair { qty: "return_quantity", price: "unit_price", rate: "tax_rate", net: "amount", tax: "tax_amount" },
    }),
    sums: SRETURN_SUMS,
    actions: SRETURN_ACTIONS,
};

// ==================== 销售发票核销 ====================
static SINVOICE_FIELDS: &[Field] = &[
    Field { col: "invoice_type", kind: Kind::Text, required: false },
    Field { col: "client_id", kind: Kind::Int, required: true },
    Field { col: "invoice_date", kind: Kind::Date, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SINVOICE_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "tax_rate", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SINVOICE_SUMS: &[SumRule] = &[
    SumRule { header_col: "amount", line_col: "line_amount" },
    SumRule { header_col: "tax_amount", line_col: "tax_amount" },
    SumRule { header_col: "total_amount", line_col: "total_amount" },
];
static SINVOICE_ACTIONS: &[Action] = &[
    Action { name: "verify", from: &["DRAFT"], to: "VERIFIED", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static SINVOICE: BillSpec = BillSpec {
    table: "so_invoice",
    pk: "invoice_id",
    no_col: "invoice_no",
    no_letter: "SIV",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "invoice_id, invoice_no, invoice_type, client_id, client_name, invoice_date, currency, amount, tax_amount, total_amount, verified_amount, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM so_invoice_line l WHERE l.invoice_id = so_invoice.invoice_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR invoice_no ILIKE '%' || $1 || '%' OR client_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: CLIENT_LOOKUP,
    fields: SINVOICE_FIELDS,
    lines: Some(LineSpec {
        table: "so_invoice_line",
        pk: "line_id",
        fk: "invoice_id",
        select: "line_id, invoice_id, material_id, material_code, material_name, material_spec, quantity, unit, unit_price, line_amount, tax_rate, tax_amount, total_amount, remark",
        fields: SINVOICE_LINE_FIELDS,
        material: true,
        material_cols: UNIT_COLS,
        amount: LineAmount::QtyPriceTax {
            qty: "quantity",
            price: "unit_price",
            rate: "tax_rate",
            net: "line_amount",
            tax: "tax_amount",
            total: "total_amount",
        },
    }),
    sums: SINVOICE_SUMS,
    actions: SINVOICE_ACTIONS,
};

bill_api!(QUOTATION, quotation_list, quotation_get, quotation_create, quotation_update, quotation_remove, quotation_action);
bill_api!(SCONTRACT, scontract_list, scontract_get, scontract_create, scontract_update, scontract_remove, scontract_action);
bill_api!(PRICELIST, pricelist_list, pricelist_get, pricelist_create, pricelist_update, pricelist_remove, pricelist_action);
bill_api!(SRETURN, sreturn_list, sreturn_get, sreturn_create, sreturn_update, sreturn_remove, sreturn_action);
bill_api!(SINVOICE, sinvoice_list, sinvoice_get, sinvoice_create, sinvoice_update, sinvoice_remove, sinvoice_action);
