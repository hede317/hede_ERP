//! Day 7（未做模块补齐）：MES 质量检验（qc_iqc）、设备台账（eq_equipment）、IoT 设备（iot_device）、
//! AI 知识库文档（ai_knowledge_document）、IM 消息（im_message）、支付订单（pay_order）——配置驱动，基于 `bill` 通用单据引擎。

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Extension;
use axum::Json;
use hede_ERP_common::ApiEnvelope;
use serde_json::Value;

use crate::bill_api;
use crate::error::ApiResult;
use crate::locale;
use crate::rbac::AuthContext;
use crate::routes::AppState;

use super::bill::{Action, BillSpec, Effect, Field, Kind, Lookup};
use super::util::{self, ListQuery};

// ==================== MES 质量检验（来料检验 IQC） ====================
static IQC_FIELDS: &[Field] = &[
    Field { col: "material_id", kind: Kind::Int, required: true },
    Field { col: "vendor_id", kind: Kind::Int, required: false },
    Field { col: "quantity", kind: Kind::Num, required: true },
    Field { col: "sample_qty", kind: Kind::Num, required: false },
    Field { col: "defect_qty", kind: Kind::Num, required: false },
    Field { col: "inspect_result", kind: Kind::Text, required: false },
    Field { col: "inspector_name", kind: Kind::Text, required: false },
    Field { col: "inspect_time", kind: Kind::Date, required: false },
    Field { col: "sampling_plan_id", kind: Kind::Int, required: false },
    Field { col: "sampling_plan_code", kind: Kind::Text, required: false },
    Field { col: "aql", kind: Kind::Text, required: false },
    Field { col: "accept_qty", kind: Kind::Num, required: false },
    Field { col: "reject_qty", kind: Kind::Num, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static IQC_ACTIONS: &[Action] = &[
    Action { name: "pass", from: &["PENDING"], to: "PASS", effect: Effect::None, stamp_now: &[] },
    Action { name: "fail", from: &["PENDING"], to: "FAIL", effect: Effect::None, stamp_now: &[] },
];
static IQC: BillSpec = BillSpec {
    table: "qc_iqc",
    pk: "iqc_id",
    no_col: "iqc_no",
    no_letter: "IQC",
    status_col: "status",
    initial_status: "PENDING",
    editable: &["PENDING"],
    select: "iqc_id, iqc_no, material_id, material_code, material_name, vendor_id, vendor_name, quantity, sample_qty, defect_qty, inspect_result, inspector_name, inspect_time, status, sampling_plan_id, sampling_plan_code, aql, accept_qty, reject_qty, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR iqc_no ILIKE '%' || $1 || '%' OR material_code ILIKE '%' || $1 || '%' OR material_name ILIKE '%' || $1 || '%' OR vendor_name ILIKE '%' || $1 || '%' OR remark ILIKE '%' || $1 || '%')",
    lookups: &[
        Lookup { fk: "material_id", code_col: "material_code", name_col: "material_name", source: "material" },
        Lookup { fk: "vendor_id", code_col: "", name_col: "vendor_name", source: "vendor" },
    ],
    fields: IQC_FIELDS,
    lines: None,
    sums: &[],
    actions: IQC_ACTIONS,
};

// ==================== 设备台账 ====================
static EQUIPMENT_FIELDS: &[Field] = &[
    Field { col: "equipment_code", kind: Kind::Text, required: true },
    Field { col: "equipment_name", kind: Kind::Text, required: true },
    Field { col: "equipment_type", kind: Kind::Text, required: false },
    Field { col: "model", kind: Kind::Text, required: false },
    Field { col: "manufacturer", kind: Kind::Text, required: false },
    Field { col: "location", kind: Kind::Text, required: false },
    Field { col: "workcenter_code", kind: Kind::Text, required: false },
    Field { col: "purchase_date", kind: Kind::OptDate, required: false },
    Field { col: "warranty_date", kind: Kind::OptDate, required: false },
];
static EQUIPMENT: BillSpec = BillSpec {
    table: "eq_equipment",
    pk: "equipment_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "ACTIVE",
    editable: &[],
    select: "equipment_id, equipment_code, equipment_name, equipment_type, model, manufacturer, location, workcenter_code, purchase_date, warranty_date, status, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR equipment_code ILIKE '%' || $1 || '%' OR equipment_name ILIKE '%' || $1 || '%' OR equipment_type ILIKE '%' || $1 || '%' OR manufacturer ILIKE '%' || $1 || '%' OR location ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: EQUIPMENT_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

// ==================== IoT 设备 ====================
static IOT_DEVICE_FIELDS: &[Field] = &[
    Field { col: "device_code", kind: Kind::Text, required: true },
    Field { col: "device_name", kind: Kind::Text, required: true },
    Field { col: "product_id", kind: Kind::Int, required: true },
    Field { col: "product_name", kind: Kind::Text, required: false },
    Field { col: "protocol_type", kind: Kind::Text, required: false },
    Field { col: "connection_status", kind: Kind::Text, required: false },
    Field { col: "ip_address", kind: Kind::Text, required: false },
    Field { col: "firmware_version", kind: Kind::Text, required: false },
    Field { col: "location", kind: Kind::Text, required: false },
    Field { col: "remark", kind: Kind::Text, required: false },
];
static IOT_DEVICE: BillSpec = BillSpec {
    table: "iot_device",
    pk: "device_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "device_id, device_code, device_name, product_id, product_name, protocol_type, connection_status, ip_address, firmware_version, location, remark, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR device_code ILIKE '%' || $1 || '%' OR device_name ILIKE '%' || $1 || '%' OR product_name ILIKE '%' || $1 || '%' OR protocol_type ILIKE '%' || $1 || '%' OR ip_address ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: IOT_DEVICE_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

// ==================== AI 知识库文档 ====================
static AI_DOC_FIELDS: &[Field] = &[
    Field { col: "knowledge_id", kind: Kind::Int, required: true },
    Field { col: "file_name", kind: Kind::Text, required: true },
    Field { col: "file_path", kind: Kind::Text, required: false },
    Field { col: "file_size", kind: Kind::Num, required: false },
    Field { col: "chunk_count", kind: Kind::Int, required: false },
    Field { col: "error_message", kind: Kind::Text, required: false },
];
static AI_DOC: BillSpec = BillSpec {
    table: "ai_knowledge_document",
    pk: "id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "id, knowledge_id, file_name, file_path, file_size, chunk_count, error_message, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR file_name ILIKE '%' || $1 || '%' OR file_path ILIKE '%' || $1 || '%' OR error_message ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: AI_DOC_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

// ==================== IM 站内消息 ====================
static IM_MSG_FIELDS: &[Field] = &[
    Field { col: "from_user_id", kind: Kind::Int, required: true },
    Field { col: "to_user_id", kind: Kind::Int, required: false },
    Field { col: "content", kind: Kind::Text, required: true },
    Field { col: "msg_type", kind: Kind::Text, required: false },
    Field { col: "is_read", kind: Kind::Text, required: false },
];
static IM_MESSAGE: BillSpec = BillSpec {
    table: "im_message",
    pk: "message_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "message_id, from_user_id, to_user_id, content, msg_type, is_read, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR content ILIKE '%' || $1 || '%' OR msg_type ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: IM_MSG_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

// ==================== 支付订单（模拟支付网关） ====================
static PAY_FIELDS: &[Field] = &[
    Field { col: "biz_type", kind: Kind::Text, required: false },
    Field { col: "biz_id", kind: Kind::Int, required: false },
    Field { col: "client_id", kind: Kind::Int, required: false },
    Field { col: "total_amount", kind: Kind::Num, required: false },
    Field { col: "actual_amount", kind: Kind::Num, required: false },
    Field { col: "order_content", kind: Kind::Text, required: false },
    Field { col: "pay_type", kind: Kind::Text, required: false },
];
static PAY_ACTIONS: &[Action] = &[
    Action { name: "pay", from: &["UNPAID"], to: "PAID", effect: Effect::None, stamp_now: &["pay_time"] },
    Action { name: "cancel", from: &["UNPAID"], to: "CANCELLED", effect: Effect::None, stamp_now: &[] },
    Action { name: "refund", from: &["PAID"], to: "REFUNDED", effect: Effect::None, stamp_now: &[] },
];
static PAY_ORDER: BillSpec = BillSpec {
    table: "pay_order",
    pk: "order_id",
    no_col: "order_number",
    no_letter: "PAY",
    status_col: "order_status",
    initial_status: "UNPAID",
    editable: &["UNPAID"],
    select: "order_id, order_number, third_number, order_status, biz_type, biz_id, client_id, total_amount, actual_amount, order_content, pay_type, pay_time, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR order_number ILIKE '%' || $1 || '%' OR order_status ILIKE '%' || $1 || '%' OR biz_type ILIKE '%' || $1 || '%' OR order_content ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: PAY_FIELDS,
    lines: None,
    sums: &[],
    actions: PAY_ACTIONS,
};

crate::scoped_bill_api!(IQC, iqc_list, iqc_get, iqc_create, iqc_update, iqc_remove, iqc_action, "qc_iqc", "create_by");

fn json_text(body: &Value, camel_key: &str, snake_key: &str) -> Option<String> {
    match body.get(camel_key).or_else(|| body.get(snake_key)) {
        Some(Value::String(text)) => Some(text.trim().to_string()).filter(|v| !v.is_empty()),
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn json_f64(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
        Some(Value::Number(number)) => number.as_f64(),
        _ => None,
    }
}

/// Day 101：IQC 创建（AQL 抽样联动）——未显式提供 sampleQty 且未关闭 autoAql（`autoAql=false`）时，
/// 按 materialId + quantity(批量) 用 `resolve_sampling_plan` 匹配 IQC/ALL 的 ACTIVE 抽样方案，
/// 自动带入 sampleQty / acceptQty / rejectQty / samplingPlanId / samplingPlanCode / aql；无匹配方案则按原样创建。
pub async fn iqc_create_auto(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ListQuery>,
    Json(mut body): Json<Value>,
) -> ApiResult<Value> {
    let auto_disabled = match body.get("autoAql").or_else(|| body.get("auto_aql")) {
        Some(Value::Bool(false)) => true,
        Some(Value::String(text)) => matches!(text.trim(), "false" | "0" | "no"),
        Some(Value::Number(number)) => number.as_i64() == Some(0),
        _ => false,
    };
    let has_sample = body
        .get("sampleQty")
        .or_else(|| body.get("sample_qty"))
        .is_some_and(|value| !value.is_null() && !matches!(value, Value::String(s) if s.trim().is_empty() || s.trim() == "0"));
    if !auto_disabled && !has_sample {
        let material_id = json_text(&body, "materialId", "material_id").and_then(|text| text.parse::<i64>().ok());
        let lot_size = json_f64(body.get("quantity").or_else(|| body.get("lotSize"))).unwrap_or(0.0);
        if let Some(material_id) = material_id {
            let mut conn = state.pool.acquire().await?;
            if let Some(plan) = super::mes_ext::resolve_sampling_plan(&mut conn, &auth.tenant_id, Some(material_id), Some("IQC"), lot_size).await? {
                if let Some(obj) = body.as_object_mut() {
                    let pairs = [
                        ("sample_size", "sampleQty"),
                        ("accept_qty", "acceptQty"),
                        ("reject_qty", "rejectQty"),
                        ("plan_id", "samplingPlanId"),
                        ("plan_code", "samplingPlanCode"),
                        ("aql", "aql"),
                    ];
                    for (src, dst) in pairs {
                        if let Some(value) = plan.get(src) {
                            if !value.is_null() {
                                obj.insert(dst.to_string(), value.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    crate::erp::bill::create_scoped(State(state), headers, Query(query), body, &IQC, &auth.tenant_id, &auth, "create_by").await
}

/// Day 101：IQC AQL 判定（POST /api/v1/erp/qc/iqcs/{id}/judge，body 可带 `defectQty` / `inspectorName`）。
/// 仅 PENDING 可判定；按抽样阈值判定：defect <= accept_qty → PASS；defect >= reject_qty → FAIL；
/// 介于 accept_qty 与 reject_qty 之间按拒收处理（FAIL）；缺少抽样阈值返回 `qc.aql_basis_missing`。
pub async fn iqc_judge(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<i64>,
    Query(query): Query<ListQuery>,
    Json(body): Json<Value>,
) -> ApiResult<Value> {
    let locale = locale::resolve(&headers, query.lang.as_deref());
    let mut tx = state.pool.begin().await?;
    let conn = &mut *tx;
    crate::erp::bill::ensure_scoped_access(conn, &state.pool, locale, &IQC, id, &auth.tenant_id, &auth, "qc_iqc", "create_by", "create_dept").await?;
    let Some(row) = util::one(
        conn,
        "SELECT row_to_json(t)::text FROM (SELECT iqc_id, status, quantity::text AS quantity, sample_qty::text AS sample_qty, \
            defect_qty::text AS defect_qty, accept_qty::text AS accept_qty, reject_qty::text AS reject_qty \
         FROM qc_iqc WHERE iqc_id = CAST($1 AS bigint) AND tenant_id = $2 AND del_flag = '0') t",
        &[util::opt(id), util::opt(&auth.tenant_id)],
    )
    .await?
    else {
        return Err(util::not_found(locale, "bill.not_found"));
    };
    if row.get("status").and_then(Value::as_str) != Some("PENDING") {
        return Err(util::bad(locale, "bill.invalid_status"));
    }
    let sample = json_f64(row.get("sample_qty"));
    let accept = json_f64(row.get("accept_qty"));
    let reject = json_f64(row.get("reject_qty"));
    let (Some(sample), Some(accept), Some(reject)) = (sample, accept, reject) else {
        return Err(util::bad(locale, "qc.aql_basis_missing"));
    };
    let defect = match body.get("defectQty").or_else(|| body.get("defect_qty")) {
        Some(value) if !value.is_null() => json_f64(Some(value)).ok_or_else(|| util::bad(locale, "bill.line_invalid"))?,
        _ => json_f64(row.get("defect_qty")).unwrap_or(0.0),
    };
    if defect < 0.0 || defect > sample {
        return Err(util::bad(locale, "bill.line_invalid"));
    }
    let verdict = if defect <= accept { "PASS" } else { "FAIL" };
    let inspector = json_text(&body, "inspectorName", "inspector_name");
    util::exec(
        conn,
        "UPDATE qc_iqc SET status = $2, defect_qty = CAST($3 AS numeric), inspect_result = $4, \
             inspector_name = COALESCE($5, inspector_name, 'AQL-AUTO'), inspect_time = now(), update_time = now() \
         WHERE iqc_id = CAST($1 AS bigint) AND tenant_id = $6",
        &[
            util::opt(id),
            util::opt(verdict),
            util::opt(format!("{defect:.6}")),
            util::opt(verdict),
            inspector,
            util::opt(&auth.tenant_id),
        ],
    )
    .await?;
    let updated = crate::erp::bill::detail(conn, locale, &IQC, id, &auth.tenant_id).await?;
    let _ = reject;
    tx.commit().await?;
    Ok(Json(ApiEnvelope::ok(updated)))
}
crate::scoped_bill_api!(EQUIPMENT, equipment_list, equipment_get, equipment_create, equipment_update, equipment_remove, equipment_action, "eq_equipment", "create_by");
bill_api!(IOT_DEVICE, iot_list, iot_get, iot_create, iot_update, iot_remove, iot_action);
bill_api!(AI_DOC, aidoc_list, aidoc_get, aidoc_create, aidoc_update, aidoc_remove, aidoc_action);
bill_api!(IM_MESSAGE, im_list, im_get, im_create, im_update, im_remove, im_action);
bill_api!(PAY_ORDER, pay_list, pay_get, pay_create, pay_update, pay_remove, pay_action);
