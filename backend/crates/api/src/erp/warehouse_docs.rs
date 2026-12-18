//! 仓储完整版单据（配置驱动，基于 `bill` 通用单据引擎）：
//! 其他入库（wm_misc_recpt，确认即增加库存并写 OTHER_IN 流水）、其他出库（wm_misc_issue，确认即扣减库存并写 OTHER_OUT 流水）、
//! 调拨（wm_transfer，执行即源仓扣减 + 目标仓增加，写 TRANSFER_OUT/TRANSFER_IN 流水）、批次（wm_batch）。

use crate::bill_api;

use super::bill::{Action, BillSpec, Effect, Field, Kind, LineAmount, LineSpec, Lookup, SumRule};

static WAREHOUSE_UOM: &[(&str, &str)] = &[
    ("material_code", "code"),
    ("material_name", "name"),
    ("material_spec", "spec"),
    ("base_uom_id", "uom_id"),
    ("base_uom_name", "unit"),
];

// ==================== 其他入库 ====================
static MISC_RECPT_FIELDS: &[Field] = &[
    Field { col: "recpt_type", kind: Kind::Text, required: false },
    Field { col: "warehouse_id", kind: Kind::Int, required: true },
    Field { col: "recpt_date", kind: Kind::Date, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static MISC_RECPT_LOOKUPS: &[Lookup] = &[Lookup {
    fk: "warehouse_id",
    code_col: "warehouse_code",
    name_col: "warehouse_name",
    source: "warehouse",
}];
static MISC_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static MISC_RECPT_ACTIONS: &[Action] = &[
    Action {
        name: "confirm",
        from: &["DRAFT"],
        to: "CONFIRMED",
        effect: Effect::In { doc_type: "WM_MISC_RECPT", tx_type: "OTHER_IN" },
        stamp_now: &[],
    },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static MISC_RECPT: BillSpec = BillSpec {
    table: "wm_misc_recpt",
    pk: "recpt_id",
    no_col: "recpt_code",
    no_letter: "MR",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "recpt_id, recpt_code, recpt_type, warehouse_id, warehouse_code, warehouse_name, recpt_date, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM wm_misc_recpt_line l WHERE l.recpt_id = wm_misc_recpt.recpt_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR recpt_code ILIKE '%' || $1 || '%' OR recpt_type ILIKE '%' || $1 || '%' OR warehouse_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: MISC_RECPT_LOOKUPS,
    fields: MISC_RECPT_FIELDS,
    lines: Some(LineSpec {
        table: "wm_misc_recpt_line",
        pk: "line_id",
        fk: "recpt_id",
        select: "line_id, recpt_id, material_id, material_code, material_name, material_spec, base_uom_name, quantity, unit_price, amount, remark",
        fields: MISC_LINE_FIELDS,
        material: true,
        material_cols: WAREHOUSE_UOM,
        amount: LineAmount::QtyPrice { qty: "quantity", price: "unit_price", amount: "amount" },
    }),
    sums: &[],
    actions: MISC_RECPT_ACTIONS,
};

// ==================== 其他出库 ====================
static MISC_ISSUE_FIELDS: &[Field] = &[
    Field { col: "issue_type", kind: Kind::Text, required: false },
    Field { col: "warehouse_id", kind: Kind::Int, required: true },
    Field { col: "issue_date", kind: Kind::Date, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static MISC_ISSUE_LOOKUPS: &[Lookup] = &[Lookup {
    fk: "warehouse_id",
    code_col: "warehouse_code",
    name_col: "warehouse_name",
    source: "warehouse",
}];
static MISC_ISSUE_ACTIONS: &[Action] = &[
    Action {
        name: "confirm",
        from: &["DRAFT"],
        to: "CONFIRMED",
        effect: Effect::Out { doc_type: "WM_MISC_ISSUE", tx_type: "OTHER_OUT" },
        stamp_now: &[],
    },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static MISC_ISSUE: BillSpec = BillSpec {
    table: "wm_misc_issue",
    pk: "issue_id",
    no_col: "issue_code",
    no_letter: "MI",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "issue_id, issue_code, issue_type, warehouse_id, warehouse_code, warehouse_name, issue_date, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM wm_misc_issue_line l WHERE l.issue_id = wm_misc_issue.issue_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR issue_code ILIKE '%' || $1 || '%' OR issue_type ILIKE '%' || $1 || '%' OR warehouse_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: MISC_ISSUE_LOOKUPS,
    fields: MISC_ISSUE_FIELDS,
    lines: Some(LineSpec {
        table: "wm_misc_issue_line",
        pk: "line_id",
        fk: "issue_id",
        select: "line_id, issue_id, material_id, material_code, material_name, material_spec, base_uom_name, quantity, unit_price, amount, remark",
        fields: MISC_LINE_FIELDS,
        material: true,
        material_cols: WAREHOUSE_UOM,
        amount: LineAmount::QtyPrice { qty: "quantity", price: "unit_price", amount: "amount" },
    }),
    sums: &[],
    actions: MISC_ISSUE_ACTIONS,
};

// ==================== 调拨 ====================
static TRANSFER_FIELDS: &[Field] = &[
    Field { col: "from_warehouse_id", kind: Kind::Int, required: true },
    Field { col: "to_warehouse_id", kind: Kind::Int, required: true },
    Field { col: "transfer_type", kind: Kind::Text, required: false },
    Field { col: "operator_name", kind: Kind::Text, required: false },
    Field { col: "transfer_date", kind: Kind::Date, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static TRANSFER_LOOKUPS: &[Lookup] = &[
    Lookup { fk: "from_warehouse_id", code_col: "from_warehouse_code", name_col: "from_warehouse_name", source: "warehouse" },
    Lookup { fk: "to_warehouse_id", code_col: "to_warehouse_code", name_col: "to_warehouse_name", source: "warehouse" },
];
static TRANSFER_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static TRANSFER_SUMS: &[SumRule] = &[SumRule { header_col: "total_quantity", line_col: "quantity" }];
static TRANSFER_ACTIONS: &[Action] = &[
    Action { name: "execute", from: &["DRAFT"], to: "EXECUTED", effect: Effect::Transfer, stamp_now: &["execute_date"] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static TRANSFER: BillSpec = BillSpec {
    table: "wm_transfer",
    pk: "transfer_id",
    no_col: "transfer_no",
    no_letter: "TR",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "transfer_id, transfer_no, from_warehouse_id, from_warehouse_code, from_warehouse_name, to_warehouse_id, to_warehouse_code, to_warehouse_name, transfer_type, total_quantity, operator_name, transfer_date, execute_date, status, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM wm_transfer_line l WHERE l.transfer_id = wm_transfer.transfer_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR transfer_no ILIKE '%' || $1 || '%' OR from_warehouse_name ILIKE '%' || $1 || '%' OR to_warehouse_name ILIKE '%' || $1 || '%' OR operator_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: TRANSFER_LOOKUPS,
    fields: TRANSFER_FIELDS,
    lines: Some(LineSpec {
        table: "wm_transfer_line",
        pk: "line_id",
        fk: "transfer_id",
        select: "line_id, transfer_id, material_id, material_code, material_name, material_spec, base_uom_name, quantity, remark",
        fields: TRANSFER_LINE_FIELDS,
        material: true,
        material_cols: WAREHOUSE_UOM,
        amount: LineAmount::None,
    }),
    sums: TRANSFER_SUMS,
    actions: TRANSFER_ACTIONS,
};

// ==================== 批次 ====================
static BATCH_FIELDS: &[Field] = &[
    Field { col: "batch_code", kind: Kind::Text, required: true },
    Field { col: "material_id", kind: Kind::Int, required: true },
    Field { col: "warehouse_id", kind: Kind::Int, required: false },
    Field { col: "production_date", kind: Kind::OptDate, required: false },
    Field { col: "expiry_date", kind: Kind::OptDate, required: false },
    Field { col: "quantity", kind: Kind::Num, required: false },
    Field { col: "received_qty", kind: Kind::Num, required: false },
    Field { col: "issued_qty", kind: Kind::Num, required: false },
    Field { col: "qc_status", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static BATCH_LOOKUPS: &[Lookup] = &[
    Lookup { fk: "material_id", code_col: "material_code", name_col: "material_name", source: "material" },
    Lookup { fk: "warehouse_id", code_col: "warehouse_code", name_col: "warehouse_name", source: "warehouse" },
];
static BATCH: BillSpec = BillSpec {
    table: "wm_batch",
    pk: "batch_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &[],
    select: "batch_id, batch_code, material_id, material_code, material_name, material_spec, warehouse_id, warehouse_code, warehouse_name, production_date, expiry_date, quantity, received_qty, issued_qty, qc_status, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR batch_code ILIKE '%' || $1 || '%' OR material_code ILIKE '%' || $1 || '%' OR material_name ILIKE '%' || $1 || '%' OR warehouse_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: BATCH_LOOKUPS,
    fields: BATCH_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

bill_api!(MISC_RECPT, misc_recpt_list, misc_recpt_get, misc_recpt_create, misc_recpt_update, misc_recpt_remove, misc_recpt_action);
bill_api!(MISC_ISSUE, misc_issue_list, misc_issue_get, misc_issue_create, misc_issue_update, misc_issue_remove, misc_issue_action);
bill_api!(TRANSFER, transfer_list, transfer_get, transfer_create, transfer_update, transfer_remove, transfer_action);
bill_api!(BATCH, batch_list, batch_get, batch_create, batch_update, batch_remove, batch_action);
