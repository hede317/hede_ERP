//! Wave 0 余项：部门（sys_dept）与租户（sys_tenant）——基于通用单据引擎的简单主数据管理。

use crate::bill_api;

use super::bill::{BillSpec, Field, Kind};

static DEPT_FIELDS: &[Field] = &[
    Field { col: "dept_name", kind: Kind::Text, required: true },
    Field { col: "parent_id", kind: Kind::Int, required: false },
    Field { col: "dept_category", kind: Kind::Text, required: false },
    Field { col: "order_num", kind: Kind::Int, required: false },
    Field { col: "phone", kind: Kind::Text, required: false },
    Field { col: "email", kind: Kind::Text, required: false },
    Field { col: "dept_code", kind: Kind::Text, required: false },
    Field { col: "dept_type", kind: Kind::Text, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
];
static DEPT: BillSpec = BillSpec {
    table: "sys_dept",
    pk: "dept_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "dept_id, parent_id, dept_name, dept_category, order_num, phone, email, status, dept_code, dept_type, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR dept_name ILIKE '%' || $1 || '%' OR dept_code ILIKE '%' || $1 || '%' OR phone ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: DEPT_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

static TENANT_FIELDS: &[Field] = &[
    Field { col: "tenant_id", kind: Kind::Text, required: true },
    Field { col: "company_name", kind: Kind::Text, required: true },
    Field { col: "contact_user_name", kind: Kind::Text, required: false },
    Field { col: "contact_phone", kind: Kind::Text, required: false },
    Field { col: "license_number", kind: Kind::Text, required: false },
    Field { col: "address", kind: Kind::Text, required: false },
    Field { col: "domain", kind: Kind::Text, required: false },
    Field { col: "expire_time", kind: Kind::OptDate, required: false },
    Field { col: "intro", kind: Kind::Text, required: false },
    Field { col: "status", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static TENANT: BillSpec = BillSpec {
    table: "sys_tenant",
    pk: "id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "id, tenant_id, contact_user_name, contact_phone, company_name, license_number, address, intro, domain, expire_time, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR tenant_id ILIKE '%' || $1 || '%' OR company_name ILIKE '%' || $1 || '%' OR contact_user_name ILIKE '%' || $1 || '%' OR domain ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: TENANT_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

bill_api!(DEPT, dept_list, dept_get, dept_create, dept_update, dept_remove, dept_action);
bill_api!(TENANT, tenant_list, tenant_get, tenant_create, tenant_update, tenant_remove, tenant_action);
