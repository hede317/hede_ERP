//! Day 7（未做模块补齐）：MES 质量检验（qc_iqc）、设备台账（eq_equipment）、IoT 设备（iot_device）、
//! AI 知识库文档（ai_knowledge_document）、IM 消息（im_message）、支付订单（pay_order）——配置驱动，基于 `bill` 通用单据引擎。

use crate::bill_api;

use super::bill::{Action, BillSpec, Effect, Field, Kind, Lookup};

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
    select: "iqc_id, iqc_no, material_id, material_code, material_name, vendor_id, vendor_name, quantity, sample_qty, defect_qty, inspect_result, inspector_name, inspect_time, status, remark, create_time",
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

bill_api!(IQC, iqc_list, iqc_get, iqc_create, iqc_update, iqc_remove, iqc_action);
bill_api!(EQUIPMENT, equipment_list, equipment_get, equipment_create, equipment_update, equipment_remove, equipment_action);
bill_api!(IOT_DEVICE, iot_list, iot_get, iot_create, iot_update, iot_remove, iot_action);
bill_api!(AI_DOC, aidoc_list, aidoc_get, aidoc_create, aidoc_update, aidoc_remove, aidoc_action);
bill_api!(IM_MESSAGE, im_list, im_get, im_create, im_update, im_remove, im_action);
bill_api!(PAY_ORDER, pay_list, pay_get, pay_create, pay_update, pay_remove, pay_action);
