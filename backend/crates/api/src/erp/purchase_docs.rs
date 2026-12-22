//! 采购完整版单据（配置驱动，基于 `bill` 通用单据引擎）：
//! 采购合同（pu_contract）、采购发票（pu_invoice）、采购退货（pu_purchase_return）、供应商评价（pu_vendor_evaluation）。

use crate::bill_api;

use super::bill::{Action, BillSpec, Effect, Field, Kind, LineAmount, LineSpec, Lookup, SumRule};

// ==================== 采购合同 ====================
static CONTRACT_FIELDS: &[Field] = &[
    Field { col: "contract_name", kind: Kind::Text, required: true },
    Field { col: "vendor_id", kind: Kind::Int, required: true },
    Field { col: "contract_type", kind: Kind::Text, required: false },
    Field { col: "sign_date", kind: Kind::Date, required: false },
    Field { col: "effective_date", kind: Kind::OptDate, required: false },
    Field { col: "expiry_date", kind: Kind::OptDate, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "payment_terms", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static CONTRACT_LOOKUPS: &[Lookup] = &[Lookup {
    fk: "vendor_id",
    code_col: "vendor_code",
    name_col: "vendor_name",
    source: "vendor",
}];
static CONTRACT_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "delivery_date", kind: Kind::OptDate, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static UNIT_COLS: &[(&str, &str)] = &[
    ("material_code", "code"),
    ("material_name", "name"),
    ("material_spec", "spec"),
    ("unit", "unit"),
];
static CONTRACT_SUMS: &[SumRule] = &[SumRule { header_col: "total_amount", line_col: "line_amount" }];
static CONTRACT_ACTIONS: &[Action] = &[
    Action { name: "activate", from: &["DRAFT"], to: "ACTIVE", effect: Effect::None, stamp_now: &[] },
    Action { name: "complete", from: &["ACTIVE"], to: "COMPLETED", effect: Effect::None, stamp_now: &[] },
    Action { name: "terminate", from: &["ACTIVE"], to: "TERMINATED", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static CONTRACT: BillSpec = BillSpec {
    table: "pu_contract",
    pk: "contract_id",
    no_col: "contract_no",
    no_letter: "PUC",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "contract_id, contract_no, contract_name, vendor_id, vendor_code, vendor_name, contract_type, sign_date, effective_date, expiry_date, total_amount, currency, payment_terms, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM pu_contract_line l WHERE l.contract_id = pu_contract.contract_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR contract_no ILIKE '%' || $1 || '%' OR contract_name ILIKE '%' || $1 || '%' OR vendor_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: CONTRACT_LOOKUPS,
    fields: CONTRACT_FIELDS,
    lines: Some(LineSpec {
        table: "pu_contract_line",
        pk: "line_id",
        fk: "contract_id",
        select: "line_id, contract_id, material_id, material_code, material_name, material_spec, unit, quantity, unit_price, line_amount, delivery_date, remark",
        fields: CONTRACT_LINE_FIELDS,
        material: true,
        material_cols: UNIT_COLS,
        amount: LineAmount::QtyPrice { qty: "quantity", price: "unit_price", amount: "line_amount" },
    }),
    sums: CONTRACT_SUMS,
    actions: CONTRACT_ACTIONS,
};

// ==================== 采购发票 ====================
static INVOICE_FIELDS: &[Field] = &[
    Field { col: "supplier_invoice_no", kind: Kind::Text, required: true },
    Field { col: "invoice_type", kind: Kind::Text, required: false },
    Field { col: "vendor_id", kind: Kind::Int, required: true },
    Field { col: "invoice_date", kind: Kind::Date, required: false },
    Field { col: "currency", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static INVOICE_LOOKUPS: &[Lookup] = &[Lookup {
    fk: "vendor_id",
    code_col: "",
    name_col: "vendor_name",
    source: "vendor",
}];
static INVOICE_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "tax_rate", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static INVOICE_SUMS: &[SumRule] = &[
    SumRule { header_col: "amount", line_col: "line_amount" },
    SumRule { header_col: "tax_amount", line_col: "tax_amount" },
    SumRule { header_col: "total_amount", line_col: "total_amount" },
];
static INVOICE_ACTIONS: &[Action] = &[
    Action { name: "verify", from: &["DRAFT"], to: "VERIFIED", effect: Effect::None, stamp_now: &["cert_date"] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static INVOICE: BillSpec = BillSpec {
    table: "pu_invoice",
    pk: "invoice_id",
    no_col: "invoice_no",
    no_letter: "PIV",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "invoice_id, invoice_no, supplier_invoice_no, invoice_type, vendor_id, vendor_name, invoice_date, currency, amount, tax_amount, total_amount, verified_amount, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM pu_invoice_line l WHERE l.invoice_id = pu_invoice.invoice_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR invoice_no ILIKE '%' || $1 || '%' OR supplier_invoice_no ILIKE '%' || $1 || '%' OR vendor_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: INVOICE_LOOKUPS,
    fields: INVOICE_FIELDS,
    lines: Some(LineSpec {
        table: "pu_invoice_line",
        pk: "line_id",
        fk: "invoice_id",
        select: "line_id, invoice_id, material_id, material_code, material_name, material_spec, quantity, unit, unit_price, line_amount, tax_rate, tax_amount, total_amount, remark",
        fields: INVOICE_LINE_FIELDS,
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
    sums: INVOICE_SUMS,
    actions: INVOICE_ACTIONS,
};

// ==================== 采购退货 ====================
static RETURN_FIELDS: &[Field] = &[
    Field { col: "vendor_id", kind: Kind::Int, required: true },
    Field { col: "return_date", kind: Kind::Date, required: false },
    Field { col: "return_reason", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static RETURN_LOOKUPS: &[Lookup] = &[Lookup {
    fk: "vendor_id",
    code_col: "vendor_code",
    name_col: "vendor_name",
    source: "vendor",
}];
static RETURN_LINE_FIELDS: &[Field] = &[
    Field { col: "return_quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "tax_rate", kind: Kind::Num, required: false },
    Field { col: "return_reason", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static RETURN_SUMS: &[SumRule] = &[
    SumRule { header_col: "total_amount", line_col: "amount" },
    SumRule { header_col: "tax_amount", line_col: "tax_amount" },
    SumRule { header_col: "amount_excluding_tax", line_col: "amount_excluding_tax" },
];
static RETURN_ACTIONS: &[Action] = &[
    Action { name: "confirm", from: &["DRAFT", "SUBMITTED"], to: "CONFIRMED", effect: Effect::OutQty { doc_type: "PU_RETURN", tx_type: "PURCHASE_RETURN", qty_col: "return_quantity" }, stamp_now: &[] },
    Action { name: "complete", from: &["CONFIRMED"], to: "COMPLETED", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT", "CONFIRMED"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
pub(crate) static PURCHASE_RETURN: BillSpec = BillSpec {
    table: "pu_purchase_return",
    pk: "return_id",
    no_col: "return_no",
    no_letter: "PRT",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "return_id, return_no, vendor_id, vendor_code, vendor_name, return_date, return_reason, total_amount, tax_amount, amount_excluding_tax, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM pu_purchase_return_line l WHERE l.return_id = pu_purchase_return.return_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR return_no ILIKE '%' || $1 || '%' OR vendor_name ILIKE '%' || $1 || '%' OR return_reason ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: RETURN_LOOKUPS,
    fields: RETURN_FIELDS,
    lines: Some(LineSpec {
        table: "pu_purchase_return_line",
        pk: "line_id",
        fk: "return_id",
        select: "line_id, return_id, material_id, material_code, material_name, material_spec, unit, return_quantity, unit_price, tax_rate, amount, tax_amount, amount_excluding_tax, return_reason, remark",
        fields: RETURN_LINE_FIELDS,
        material: true,
        material_cols: UNIT_COLS,
        amount: LineAmount::QtyPriceTax {
            qty: "return_quantity",
            price: "unit_price",
            rate: "tax_rate",
            net: "amount_excluding_tax",
            tax: "tax_amount",
            total: "amount",
        },
    }),
    sums: RETURN_SUMS,
    actions: RETURN_ACTIONS,
};

// ==================== 供应商评价 ====================
static EVALUATION_FIELDS: &[Field] = &[
    Field { col: "vendor_id", kind: Kind::Int, required: true },
    Field { col: "eval_period", kind: Kind::Text, required: true },
    Field { col: "delivery_rate", kind: Kind::Num, required: false },
    Field { col: "quality_rate", kind: Kind::Num, required: false },
    Field { col: "price_score", kind: Kind::Num, required: false },
    Field { col: "total_score", kind: Kind::Num, required: false },
    Field { col: "eval_level", kind: Kind::Text, required: false },
    Field { col: "total_orders", kind: Kind::Int, required: false },
    Field { col: "on_time_orders", kind: Kind::Int, required: false },
    Field { col: "total_received_qty", kind: Kind::Num, required: false },
    Field { col: "qualified_qty", kind: Kind::Num, required: false },
    Field { col: "return_qty", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static EVALUATION_LOOKUPS: &[Lookup] = &[Lookup {
    fk: "vendor_id",
    code_col: "vendor_code",
    name_col: "vendor_name",
    source: "vendor",
}];
pub(crate) static EVALUATION: BillSpec = BillSpec {
    table: "pu_vendor_evaluation",
    pk: "evaluation_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "evaluation_id, vendor_id, vendor_code, vendor_name, eval_period, delivery_rate, quality_rate, price_score, total_score, eval_level, total_orders, on_time_orders, total_received_qty, qualified_qty, return_qty, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR vendor_name ILIKE '%' || $1 || '%' OR eval_period ILIKE '%' || $1 || '%' OR eval_level ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: EVALUATION_LOOKUPS,
    fields: EVALUATION_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

bill_api!(CONTRACT, contract_list, contract_get, contract_create, contract_update, contract_remove, contract_action);
bill_api!(INVOICE, invoice_list, invoice_get, invoice_create, invoice_update, invoice_remove, invoice_action);
bill_api!(PURCHASE_RETURN, return_list, return_get, return_create, return_update, return_remove, return_action);
bill_api!(EVALUATION, evaluation_list, evaluation_get, evaluation_create, evaluation_update, evaluation_remove, evaluation_action);
