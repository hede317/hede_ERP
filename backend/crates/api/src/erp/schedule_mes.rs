//! Day 5（Wave 2 扩展）：排程计划（prd_schedule_plan）与 MES 派工单（pro_dispatch）——配置驱动，基于 `bill` 通用单据引擎。

use crate::bill_api;

use super::bill::{Action, BillSpec, Effect, Field, Kind};

static SCHEDULE_FIELDS: &[Field] = &[
    Field { col: "plan_name", kind: Kind::Text, required: true },
    Field { col: "workshop_name", kind: Kind::Text, required: false },
    Field { col: "start_date", kind: Kind::Date, required: true },
    Field { col: "horizon_days", kind: Kind::Int, required: false },
    Field { col: "strategy", kind: Kind::Text, required: false },
    Field { col: "wo_count", kind: Kind::Int, required: false },
    Field { col: "task_count", kind: Kind::Int, required: false },
    Field { col: "total_hours", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static SCHEDULE_ACTIONS: &[Action] = &[
    Action { name: "confirm", from: &["DRAFT"], to: "CONFIRMED", effect: Effect::None, stamp_now: &[] },
    Action { name: "solve", from: &["DRAFT"], to: "CONFIRMED", effect: Effect::None, stamp_now: &[] },
    Action { name: "release", from: &["CONFIRMED"], to: "RELEASED", effect: Effect::None, stamp_now: &[] },
    Action { name: "cancel", from: &["DRAFT"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static SCHEDULE_PLAN: BillSpec = BillSpec {
    table: "prd_schedule_plan",
    pk: "plan_id",
    no_col: "plan_no",
    no_letter: "SP",
    status_col: "status",
    initial_status: "DRAFT",
    editable: &["DRAFT"],
    select: "plan_id, plan_no, plan_name, workshop_name, start_date, horizon_days, strategy, wo_count, task_count, total_hours, makespan_date, status, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR plan_no ILIKE '%' || $1 || '%' OR plan_name ILIKE '%' || $1 || '%' OR workshop_name ILIKE '%' || $1 || '%' OR strategy ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: SCHEDULE_FIELDS,
    lines: None,
    sums: &[],
    actions: SCHEDULE_ACTIONS,
};

static DISPATCH_FIELDS: &[Field] = &[
    Field { col: "mes_wo_id", kind: Kind::Int, required: true },
    Field { col: "process_id", kind: Kind::Int, required: true },
    Field { col: "wo_no", kind: Kind::Text, required: false },
    Field { col: "process_code", kind: Kind::Text, required: false },
    Field { col: "process_name", kind: Kind::Text, required: false },
    Field { col: "workcenter_code", kind: Kind::Text, required: false },
    Field { col: "operator_name", kind: Kind::Text, required: false },
    Field { col: "planned_qty", kind: Kind::Num, required: true },
    Field { col: "good_qty", kind: Kind::Num, required: false },
    Field { col: "scrap_qty", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static DISPATCH_ACTIONS: &[Action] = &[
    Action { name: "start", from: &["PENDING"], to: "IN_PROGRESS", effect: Effect::None, stamp_now: &["actual_start_time"] },
    Action { name: "complete", from: &["IN_PROGRESS"], to: "COMPLETED", effect: Effect::None, stamp_now: &["actual_end_time"] },
    Action { name: "cancel", from: &["PENDING"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
];
static DISPATCH: BillSpec = BillSpec {
    table: "pro_dispatch",
    pk: "dispatch_id",
    no_col: "dispatch_no",
    no_letter: "PD",
    status_col: "dispatch_status",
    initial_status: "PENDING",
    editable: &["PENDING"],
    select: "dispatch_id, dispatch_no, mes_wo_id, wo_no, process_id, process_code, process_name, workcenter_code, operator_name, planned_qty, good_qty, scrap_qty, dispatch_status, actual_start_time, actual_end_time, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR dispatch_no ILIKE '%' || $1 || '%' OR wo_no ILIKE '%' || $1 || '%' OR process_name ILIKE '%' || $1 || '%' OR operator_name ILIKE '%' || $1 || '%' OR workcenter_code ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: DISPATCH_FIELDS,
    lines: None,
    sums: &[],
    actions: DISPATCH_ACTIONS,
};

bill_api!(SCHEDULE_PLAN, schedule_list, schedule_get, schedule_create, schedule_update, schedule_remove, schedule_action);
bill_api!(DISPATCH, dispatch_list, dispatch_get, dispatch_create, dispatch_update, dispatch_remove, dispatch_action);
