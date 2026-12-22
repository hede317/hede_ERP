//! 生产完整版单据（配置驱动，基于 `bill` 通用单据引擎）：
//! 生产计划（prd_production_plan）、物料需求 MRP（prd_material_requirement + detail）、生产报工（prd_work_report）、
//! 生产领料（wm_production_issue，确认扣减库存并写 PRD_ISSUE 流水）、委外（prd_subcontract）、BOM（bd_bom + bd_bom_detail）。

use crate::bill_api;

use super::bill::{Action, BillSpec, Effect, Field, Kind, LineAmount, LineSpec, Lookup, SumRule};

static WAREHOUSE_UOM: &[(&str, &str)] = &[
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

// ==================== 生产计划 ====================
static PLAN_FIELDS: &[Field] = &[
    Field { col: "plan_name", kind: Kind::Text, required: true },
    Field { col: "plan_type", kind: Kind::Text, required: false },
    Field { col: "plan_date", kind: Kind::Date, required: false },
    Field { col: "start_date", kind: Kind::OptDate, required: false },
    Field { col: "end_date", kind: Kind::OptDate, required: false },
    Field { col: "priority", kind: Kind::Int, required: false },
    Field { col: "planner_name", kind: Kind::Text, required: false },
    Field { col: "total_quantity", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static PLAN_ACTIONS: &[Action] = &[
    Action { name: "confirm", from: &["DRAFT"], to: "CONFIRMED", effect: Effect::None, stamp_now: &["confirmed_time"] },
    Action { name: "release", from: &["CONFIRMED"], to: "RELEASED", effect: Effect::None, stamp_now: &["released_time"] },
    Action { name: "close", from: &["RELEASED", "CONFIRMED"], to: "CLOSED", effect: Effect::None, stamp_now: &["closed_time"] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static PROD_PLAN: BillSpec = BillSpec {
    table: "prd_production_plan",
    pk: "plan_id",
    no_col: "plan_no",
    no_letter: "PP",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "plan_id, plan_no, plan_name, version, plan_type, plan_date, start_date, end_date, status, priority, planner_name, total_quantity, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR plan_no ILIKE '%' || $1 || '%' OR plan_name ILIKE '%' || $1 || '%' OR planner_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: PLAN_FIELDS,
    lines: None,
    sums: &[],
    actions: PLAN_ACTIONS,
};

// ==================== 物料需求（MRP） ====================
static MRP_FIELDS: &[Field] = &[
    Field { col: "plan_no", kind: Kind::Text, required: false },
    Field { col: "requirement_date", kind: Kind::Date, required: false },
    Field { col: "planner_name", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static MRP_LINE_FIELDS: &[Field] = &[
    Field { col: "required_quantity", kind: Kind::Num, required: true },
    Field { col: "stock_quantity", kind: Kind::Num, required: false },
    Field { col: "shortage_quantity", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static MRP_SUMS: &[SumRule] = &[SumRule { header_col: "total_required_quantity", line_col: "required_quantity" }];
static MRP_ACTIONS: &[Action] = &[
    Action { name: "confirm", from: &["DRAFT"], to: "CONFIRMED", effect: Effect::None, stamp_now: &["confirmed_time"] },
    Action { name: "issue", from: &["CONFIRMED"], to: "ISSUED", effect: Effect::None, stamp_now: &["issued_time"] },
    Action { name: "close", from: &["ISSUED", "CONFIRMED"], to: "CLOSED", effect: Effect::None, stamp_now: &["closed_time"] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static MRP: BillSpec = BillSpec {
    table: "prd_material_requirement",
    pk: "requirement_id",
    no_col: "requirement_no",
    no_letter: "MRP",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "requirement_id, requirement_no, plan_id, plan_no, requirement_date, total_material_types, total_required_quantity, source_type, status, planner_name, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM prd_material_requirement_detail l WHERE l.requirement_id = prd_material_requirement.requirement_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR requirement_no ILIKE '%' || $1 || '%' OR plan_no ILIKE '%' || $1 || '%' OR planner_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: MRP_FIELDS,
    lines: Some(LineSpec {
        table: "prd_material_requirement_detail",
        pk: "detail_id",
        fk: "requirement_id",
        select: "detail_id, requirement_id, material_id, material_code, material_name, material_spec, unit, required_quantity, stock_quantity, shortage_quantity, alt_material_id, alt_material_code, alt_material_name, alt_available_quantity, remark",
        fields: MRP_LINE_FIELDS,
        material: true,
        material_cols: UNIT_COLS,
        amount: LineAmount::None,
    }),
    sums: MRP_SUMS,
    actions: MRP_ACTIONS,
};

// ==================== 生产报工 ====================
static WORK_REPORT_FIELDS: &[Field] = &[
    Field { col: "wo_no", kind: Kind::Text, required: false },
    Field { col: "wo_name", kind: Kind::Text, required: false },
    Field { col: "process_name", kind: Kind::Text, required: false },
    Field { col: "worker_name", kind: Kind::Text, required: false },
    Field { col: "report_date", kind: Kind::Date, required: false },
    Field { col: "reported_qty", kind: Kind::Num, required: true },
    Field { col: "good_qty", kind: Kind::Num, required: false },
    Field { col: "scrap_qty", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static WORK_REPORT_ACTIONS: &[Action] = &[
    Action { name: "audit", from: &["DRAFT"], to: "AUDITED", effect: Effect::None, stamp_now: &["audit_time"] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static WORK_REPORT: BillSpec = BillSpec {
    table: "prd_work_report",
    pk: "report_id",
    no_col: "report_no",
    no_letter: "WR",
    status_col: "report_status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "report_id, report_no, report_type, report_status, wo_id, wo_no, wo_name, material_id, material_code, material_name, process_name, worker_name, report_date, reported_qty, good_qty, scrap_qty, audit_time, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR report_no ILIKE '%' || $1 || '%' OR wo_no ILIKE '%' || $1 || '%' OR wo_name ILIKE '%' || $1 || '%' OR worker_name ILIKE '%' || $1 || '%' OR process_name ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: WORK_REPORT_FIELDS,
    lines: None,
    sums: &[],
    actions: WORK_REPORT_ACTIONS,
};

// ==================== 生产领料 ====================
static ISSUE_FIELD_DEF: &[Field] = &[
    Field { col: "wo_no", kind: Kind::Text, required: false },
    Field { col: "warehouse_id", kind: Kind::Int, required: true },
    Field { col: "issuer_name", kind: Kind::Text, required: false },
    Field { col: "issue_date", kind: Kind::Date, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static ISSUE_LOOKUPS: &[Lookup] = &[Lookup { fk: "warehouse_id", code_col: "warehouse_code", name_col: "warehouse_name", source: "warehouse" }];
static ISSUE_LINE_FIELDS: &[Field] = &[
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static ISSUE_SUMS: &[SumRule] = &[SumRule { header_col: "total_qty", line_col: "quantity" }];
static ISSUE_ACTIONS: &[Action] = &[
    Action { name: "confirm", from: &["DRAFT"], to: "CONFIRMED", effect: Effect::Out { doc_type: "WM_PRD_ISSUE", tx_type: "PRD_ISSUE" }, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static PRD_ISSUE: BillSpec = BillSpec {
    table: "wm_production_issue",
    pk: "issue_id",
    no_col: "issue_code",
    no_letter: "PI",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "issue_id, issue_code, wo_id, wo_no, warehouse_id, warehouse_code, warehouse_name, issue_date, status, issuer_name, total_qty, total_amount, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM wm_production_issue_line l WHERE l.issue_id = wm_production_issue.issue_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR issue_code ILIKE '%' || $1 || '%' OR wo_no ILIKE '%' || $1 || '%' OR warehouse_name ILIKE '%' || $1 || '%' OR issuer_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: ISSUE_LOOKUPS,
    fields: ISSUE_FIELD_DEF,
    lines: Some(LineSpec {
        table: "wm_production_issue_line",
        pk: "line_id",
        fk: "issue_id",
        select: "line_id, issue_id, material_id, material_code, material_name, material_spec, base_uom_name, quantity, unit_price, amount, remark",
        fields: ISSUE_LINE_FIELDS,
        material: true,
        material_cols: WAREHOUSE_UOM,
        amount: LineAmount::QtyPrice { qty: "quantity", price: "unit_price", amount: "amount" },
    }),
    sums: ISSUE_SUMS,
    actions: ISSUE_ACTIONS,
};

// ==================== 委外 ====================
static SUBCONTRACT_FIELDS: &[Field] = &[
    Field { col: "vendor_id", kind: Kind::Int, required: true },
    Field { col: "material_id", kind: Kind::Int, required: true },
    Field { col: "planned_qty", kind: Kind::Num, required: true },
    Field { col: "unit_price", kind: Kind::Num, required: false },
    Field { col: "plan_start_date", kind: Kind::OptDate, required: false },
    Field { col: "plan_end_date", kind: Kind::OptDate, required: false },
    Field { col: "wo_no", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SUBCONTRACT_LOOKUPS: &[Lookup] = &[
    Lookup { fk: "vendor_id", code_col: "vendor_code", name_col: "vendor_name", source: "vendor" },
    Lookup { fk: "material_id", code_col: "material_code", name_col: "material_name", source: "material" },
];
static SUBCONTRACT_SUMS: &[SumRule] = &[];
static SUBCONTRACT_ACTIONS: &[Action] = &[
    Action { name: "release", from: &["DRAFT"], to: "RELEASED", effect: Effect::None, stamp_now: &[] },
    Action { name: "start", from: &["RELEASED"], to: "IN_PROGRESS", effect: Effect::None, stamp_now: &["actual_start_date"] },
    Action { name: "complete", from: &["IN_PROGRESS"], to: "COMPLETED", effect: Effect::None, stamp_now: &["actual_end_date"] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static SUBCONTRACT: BillSpec = BillSpec {
    table: "prd_subcontract",
    pk: "subcontract_id",
    no_col: "subcontract_no",
    no_letter: "SUB",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "subcontract_id, subcontract_no, vendor_id, vendor_code, vendor_name, material_id, material_code, material_name, material_spec, base_uom_name, planned_qty, actual_qty, unit_price, total_amount, plan_start_date, plan_end_date, actual_start_date, actual_end_date, wo_no, status, remark, create_time, target_warehouse_id, target_warehouse_name",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR subcontract_no ILIKE '%' || $1 || '%' OR vendor_name ILIKE '%' || $1 || '%' OR material_name ILIKE '%' || $1 || '%' OR wo_no ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: SUBCONTRACT_LOOKUPS,
    fields: SUBCONTRACT_FIELDS,
    lines: None,
    sums: SUBCONTRACT_SUMS,
    actions: SUBCONTRACT_ACTIONS,
};

// ==================== BOM ====================
static BOM_FIELDS: &[Field] = &[
    Field { col: "bom_name", kind: Kind::Text, required: true },
    Field { col: "parent_material_id", kind: Kind::Int, required: true },
    Field { col: "bom_version", kind: Kind::Text, required: true },
    Field { col: "bom_type", kind: Kind::Text, required: true },
    Field { col: "source_type", kind: Kind::Text, required: true },
    Field { col: "effective_date", kind: Kind::OptDate, required: false },
    Field { col: "expiry_date", kind: Kind::OptDate, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static BOM_LINE_FIELDS: &[Field] = &[
    Field { col: "child_material_id", kind: Kind::Int, required: true },
    Field { col: "quantity_per_parent", kind: Kind::Num, required: true },
    Field { col: "loss_rate", kind: Kind::Num, required: false },
    Field { col: "source_type", kind: Kind::Text, required: true },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static BOM: BillSpec = BillSpec {
    table: "bd_bom",
    pk: "bom_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "bom_id, parent_material_id, (SELECT m.material_code FROM bd_material m WHERE m.material_id = bd_bom.parent_material_id) AS material_code, (SELECT m.material_name FROM bd_material m WHERE m.material_id = bd_bom.parent_material_id) AS material_name, bom_version, bom_name, bom_type, COALESCE(is_current, 0) AS is_current, effective_date, expiry_date, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM bd_bom_detail l WHERE l.bom_id = bd_bom.bom_id AND l.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR bom_name ILIKE '%' || $1 || '%' OR bom_version ILIKE '%' || $1 || '%' OR bom_type ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: BOM_FIELDS,
    lines: Some(LineSpec {
        table: "bd_bom_detail",
        pk: "detail_id",
        fk: "bom_id",
        select: "detail_id, bom_id, child_material_id, (SELECT m.material_code FROM bd_material m WHERE m.material_id = bd_bom_detail.child_material_id) AS material_code, (SELECT m.material_name FROM bd_material m WHERE m.material_id = bd_bom_detail.child_material_id) AS material_name, quantity_per_parent, loss_rate, remark",
        fields: BOM_LINE_FIELDS,
        material: false,
        material_cols: &[],
        amount: LineAmount::None,
    }),
    sums: &[],
    actions: &[],
};

bill_api!(PROD_PLAN, prodplan_list, prodplan_get, prodplan_create, prodplan_update, prodplan_remove, prodplan_action);
bill_api!(MRP, mrp_list, mrp_get, mrp_create, mrp_update, mrp_remove, mrp_action);
bill_api!(WORK_REPORT, workreport_list, workreport_get, workreport_create, workreport_update, workreport_remove, workreport_action);
bill_api!(PRD_ISSUE, prdissue_list, prdissue_get, prdissue_create, prdissue_update, prdissue_remove, prdissue_action);
bill_api!(SUBCONTRACT, subcontract_list, subcontract_get, subcontract_create, subcontract_update, subcontract_remove, subcontract_action);
bill_api!(BOM, bom_list, bom_get, bom_create, bom_update, bom_remove, bom_action);
