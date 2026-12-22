//! Day 27 补充：erp/po 部门请购单 1:1（PoRequisitionController 6 接口）。
//! 复用通用主数据引擎：列表/导出/详情/新增/修改/批量删除，抬头 + 明细行。

use super::bill::{BillSpec, Field, Kind, LineAmount, LineSpec};

static PO_FIELDS: &[Field] = &[
    Field { col: "dept_id", kind: Kind::Int, required: false },
    Field { col: "dept_name", kind: Kind::Text, required: false },
    Field { col: "applicant_id", kind: Kind::Int, required: false },
    Field { col: "applicant_name", kind: Kind::Text, required: false },
    Field { col: "required_date", kind: Kind::OptDate, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];

static PO_LINE_FIELDS: &[Field] = &[
    Field { col: "required_quantity", kind: Kind::Num, required: true },
    Field { col: "issued_quantity", kind: Kind::Num, required: false },
    Field { col: "stock_quantity", kind: Kind::Num, required: false },
    Field { col: "shortage_quantity", kind: Kind::Num, required: false },
    Field { col: "required_date", kind: Kind::OptDate, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
    Field { col: "source_type", kind: Kind::Text, required: false },
];

static PO_MATERIAL_COLS: &[(&str, &str)] = &[
    ("material_code", "code"),
    ("material_name", "name"),
    ("material_spec", "spec"),
    ("unit", "unit"),
];

pub static PO_REQUISITION: BillSpec = BillSpec {
    table: "po_requisition",
    pk: "requisition_id",
    no_col: "requisition_no",
    no_letter: "PR",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "requisition_id, requisition_no, status, dept_id, dept_name, applicant_id, applicant_name, required_date, remark, create_time",
    extra_select: "(SELECT COUNT(*) FROM po_requisition_detail d WHERE d.requisition_id = po_requisition.requisition_id AND d.del_flag = '0') AS line_count",
    search: "(CAST($1 AS text) IS NULL OR requisition_no ILIKE '%' || $1 || '%' OR COALESCE(dept_name, '') ILIKE '%' || $1 || '%' OR COALESCE(applicant_name, '') ILIKE '%' || $1 || '%' OR COALESCE(remark, '') ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: PO_FIELDS,
    lines: Some(LineSpec {
        table: "po_requisition_detail",
        pk: "detail_id",
        fk: "requisition_id",
        select: "detail_id, requisition_id, material_id, material_code, material_name, material_spec, unit, required_quantity, issued_quantity, stock_quantity, shortage_quantity, required_date, status, remark, source_type",
        fields: PO_LINE_FIELDS,
        material: true,
        material_cols: PO_MATERIAL_COLS,
        amount: LineAmount::None,
    }),
    sums: &[],
    actions: &[],
};

crate::master_api!(
    PO_REQUISITION,
    po_requisition_list,
    po_requisition_get,
    po_requisition_create,
    po_requisition_update,
    po_requisition_remove,
    po_requisition_export
);