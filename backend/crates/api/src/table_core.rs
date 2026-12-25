//! Day 41 / Batch T2-3：轻量兜底与只读承接升级为「通用真实表 CRUD」。
//!
//! 覆盖范围：mes（eq/pro/qc/sop/tg/lt/ncr/dhr/spc/dc/release/flash）、
//! iot（video/product/command/alertRule/deviceTag/deviceGroup/firmware/forwardRule/event/simulation）、
//! ai（mcp/token-usage/application/chat/assistant/memory/quality/sql-example/config 及 T3 资源）、
//! im/app、system（area/autocode/client/social + 用户/角色等）、resource/oss、monitor、pay。
//!
//! 行为：
//! - GET 列表：按 tenant_id / del_flag 过滤，支持 keyword、pageNum/pageSize，返回 `{items,total,pageNum,pageSize}`；
//! - GET 详情：按主键查真实行，不存在返回 null；
//! - POST：body 字段 ∩ 表列 做 INSERT，自动补 tenant_id / del_flag / create_time / update_time / 主键；
//! - PUT/PATCH：按主键 UPDATE；
//! - DELETE：有 del_flag 则软删，否则硬删；
//! - 动作型子路径（approve/send/export/统计等）仍返回 None，由 cover 兜底处理。

use std::collections::HashMap;

use axum::Json;
use serde_json::{json, Value};
use sqlx::{PgConnection, Row};

use hede_ERP_common::{ApiEnvelope, AppError};

use crate::error::{ApiError, ApiResult};
use crate::erp::util;
use crate::rbac::AuthContext;
use crate::routes::AppState;

#[derive(Clone)]
struct Hit {
    table: &'static str,
    consumed: usize,
    filter: Option<(&'static str, String)>,
    filter_path: Option<(&'static str, usize)>,
    filter_in: Option<(&'static str, String)>,
    filter_in_path: Option<(&'static str, usize)>,
    read_only: bool,
}

fn base_hit(table: &'static str, consumed: usize) -> Hit {
    Hit {
        table,
        consumed,
        filter: None,
        filter_path: None,
        filter_in: None,
        filter_in_path: None,
        read_only: false,
    }
}

fn hit(table: &'static str, consumed: usize) -> Option<Hit> {
    Some(base_hit(table, consumed))
}

fn hit_ro(table: &'static str, consumed: usize, col: &'static str, val: &str) -> Option<Hit> {
    let mut h = base_hit(table, consumed);
    h.filter = Some((col, val.to_string()));
    h.read_only = true;
    Some(h)
}

fn hit_path(table: &'static str, consumed: usize, col: &'static str, idx: usize) -> Option<Hit> {
    let mut h = base_hit(table, consumed);
    h.filter_path = Some((col, idx));
    Some(h)
}

fn hit_in(table: &'static str, consumed: usize, col: &'static str, idx: usize) -> Option<Hit> {
    let mut h = base_hit(table, consumed);
    h.filter_in_path = Some((col, idx));
    Some(h)
}

fn resolve(module: &str, segs: &[&str]) -> Option<Hit> {
    match module {
        "mes" => mes_hit(segs),
        "iot" => iot_hit(segs),
        "ai" => ai_hit(segs),
        "im" => im_hit(segs),
        "system" => system_hit(segs),
        "resource" => resource_hit(segs),
        "monitor" => monitor_hit(segs),
        "pay" => pay_hit(segs),
        _ => None,
    }
}

fn nested_resolve(module: &str, s: &[&str]) -> Option<Hit> {
    match module {
        "mes" => mes_nested(s),
        "iot" => iot_nested(s),
        "ai" => ai_nested(s),
        "system" => system_nested(s),
        "app" => app_nested(s),
        "resource" => resource_nested(s),
        _ => None,
    }
}

fn mes_nested(s: &[&str]) -> Option<Hit> {
    let a = *s.first()?;
    let b = *s.get(1)?;
    match (a, b) {
        ("dhr", _) if s.len() >= 3 && s[2] == "sections" => hit_path("dhr_section", 3, "dhr_id", 1),
        ("eq", "equipment") if s.len() >= 4 && s[3] == "bindings" => {
            hit_path("eq_iot_binding", 4, "equipment_id", 2)
        }
        ("eq", "equipment") if s.len() >= 4 && s[3] == "incidents" => {
            hit_path("eq_equipment_incident", 4, "equipment_id", 2)
        }
        ("eq", "maintenance-record") if s.get(2) == Some(&"equipment") && s.len() >= 4 => {
            hit_path("eq_maintenance_record", 4, "equipment_id", 3)
        }
        ("eq", "repair-spare") if s.get(2) == Some(&"repair") && s.len() >= 4 => {
            hit_path("eq_repair_spare", 4, "repair_id", 3)
        }
        ("eq", "patrol") if s.get(2) == Some(&"record") => match s.get(3) {
            Some(&"list") => hit("eq_patrol_record", 4),
            Some(&"task") if s.len() >= 5 => hit_path("eq_patrol_record", 5, "task_id", 4),
            _ => None,
        },
        ("qc", kind) if matches!(kind, "ipqc" | "iqc" | "oqc") => {
            if s.len() >= 4 && s[3] == "details" {
                hit_path("qc_inspect_detail", 4, "check_id", 2)
            } else if kind == "ipqc" && s.len() >= 6 && s[3] == "evidence" && s[5] == "observations" {
                hit_path("qc_ipqc_vision_observation", 6, "photo_id", 4)
            } else if kind == "ipqc" && s.len() >= 4 && s[3] == "evidence" {
                hit_path("qc_ipqc_evidence", 4, "ipqc_id", 2)
            } else {
                None
            }
        }
        ("tg", "tooling") if s.len() >= 4 && s[3] == "events" => {
            hit_path("tg_tooling_event", 4, "tooling_id", 2)
        }
        ("tg", "tooling") if s.len() >= 4 && s[3] == "fits" => {
            hit_path("tg_tooling_fit", 4, "tooling_id", 2)
        }
        ("pro", "flow-card") if s.len() >= 4 && s[3] == "stage-release" => {
            hit_path("pro_stage_release", 4, "card_id", 2)
        }
        ("pro", "flow-card") if s.len() >= 4 && s[3] == "steps" => {
            hit_path("pro_flow_card_step", 4, "card_id", 2)
        }
        ("pro", "flow-card") if s.get(2) == Some(&"by-barcode") && s.len() >= 4 => {
            hit_path("pro_flow_card", 4, "barcode", 3)
        }
        ("pro", "sn") if s.get(2) == Some(&"by-code") && s.len() >= 4 => {
            hit_path("pro_sn", 4, "sn_code", 3)
        }
        ("lt", "binding") => match s.get(2)? {
            &"by-lot" if s.len() >= 4 => hit_path("lt_sn_binding", 4, "lot_id", 3),
            &"by-sn" if s.len() >= 4 => hit_path("lt_sn_binding", 4, "sn_code", 3),
            _ => None,
        },
        ("lt", "lot") if s.get(2) == Some(&"by-code") && s.len() >= 4 => {
            hit_path("lt_lot", 4, "lot_code", 3)
        }
        ("lt", "consumption") => match s.get(2)? {
            &"by-lot" if s.len() >= 4 => hit_path("lt_wo_consumption", 4, "lot_id", 3),
            &"by-wo" if s.len() >= 4 => hit_path("lt_wo_consumption", 4, "wo_id", 3),
            _ => None,
        },
        ("sop", "binding") if s.get(2) == Some(&"by-process") && s.len() >= 4 => {
            hit_path("sop_process_binding", 4, "process_id", 3)
        }
        ("sop", "document") if s.get(2) == Some(&"by-process") && s.len() >= 4 => {
            hit_path("sop_process_binding", 4, "process_id", 3)
        }
        ("sop", "version") if s.get(2) == Some(&"by-sop") && s.len() >= 4 => {
            hit_path("sop_version", 4, "sop_id", 3)
        }
        ("spc", "data-point") if s.get(2) == Some(&"by-chart") && s.len() >= 4 => {
            hit_path("spc_data_point", 4, "chart_id", 3)
        }
        _ => None,
    }
}

fn iot_nested(s: &[&str]) -> Option<Hit> {
    let a = *s.first()?;
    let b = *s.get(1)?;
    match (a, b) {
        ("device", _) if s.len() >= 3 && s[2] == "latest" => {
            hit_path("iot_telemetry_latest", 3, "device_id", 1)
        }
        ("device", _) if s.len() >= 3 && s[2] == "data" => {
            hit_path("iot_device_data", 3, "device_id", 1)
        }
        ("gateway", _) if s.len() >= 3 && s[2] == "configs" => {
            hit_path("iot_gateway_config", 3, "gateway_id", 1)
        }
        ("gateway", _) if s.len() >= 3 && s[2] == "jobs" => {
            hit_path("iot_gateway_job", 3, "gateway_id", 1)
        }
        ("deviceGroup", _) if s.len() >= 3 && s[2] == "deviceIds" => {
            hit_path("iot_device_group_rel", 3, "group_id", 1)
        }
        ("firmware", _) if s.len() >= 3 && s[2] == "artifact" => {
            hit_path("iot_firmware_artifact", 3, "firmware_id", 1)
        }
        ("product", _) if s.len() >= 4 && s[2] == "model" && s[3] == "versions" => {
            hit_path("iot_product_model_version", 4, "product_id", 1)
        }
        ("product", _) if s.len() >= 4 && s[2] == "model" && s[3] == "draft" => {
            hit_path("iot_product_model_draft", 4, "product_id", 1)
        }
        ("ota", _) if s.len() >= 3 && s[2] == "execution" => {
            hit_path("iot_ota_execution", 3, "task_id", 1)
        }
        ("industrial", _) if s.len() >= 3 && s[2] == "deadLetters" => {
            hit("iot_industrial_dead_letter", 3)
        }
        ("industrial", _) if s.len() >= 3 && s[2] == "receipts" => hit("iot_compat_ingress", 3),
        ("industrial", _) if s.len() >= 4 && s[2] == "events" && s[3] == "list" => {
            hit("iot_device_event", 4)
        }
        ("alert", _) if s.len() >= 3 && s[2] == "notifyLog" => {
            hit_path("iot_alert_notify_log", 3, "alert_id", 1)
        }
        _ => None,
    }
}

fn ai_nested(s: &[&str]) -> Option<Hit> {
    let a = *s.first()?;
    match a {
        "knowledge" => match s.get(1)? {
            &"chunk" => match s.get(2)? {
                &"list" => hit("ai_knowledge_chunk", 3),
                &"listByDocument" if s.len() >= 4 => {
                    hit_path("ai_knowledge_chunk", 4, "document_id", 3)
                }
                &"listByKnowledge" if s.len() >= 4 => {
                    hit_path("ai_knowledge_chunk", 4, "knowledge_id", 3)
                }
                _ => None,
            },
            &"document" => match s.get(2)? {
                &"list" => hit("ai_knowledge_document", 3),
                &"listByKnowledge" if s.len() >= 4 => {
                    hit_path("ai_knowledge_document", 4, "knowledge_id", 3)
                }
                _ => None,
            },
            &"graph" => match s.get(2)? {
                &"entity" => hit("ai_kg_entity", 3),
                &"relation" => hit("ai_kg_relation", 3),
                &"community" => hit("ai_kg_community", 3),
                _ => None,
            },
            _ => None,
        },
        "assistant" => match s.get(1)? {
            &"presets" => {
                if s.len() >= 4 && s[3] == "versions" {
                    hit_path("ai_assistant_preset_version", 4, "application_id", 2)
                } else if s.len() >= 4 && s[3] == "sessions" {
                    hit_path("ai_assistant_preset_session", 4, "session_id", 3)
                } else {
                    None
                }
            }
            _ => None,
        },
        "memory" => {
            if s.len() >= 6
                && s[1] == "me"
                && s[2] == "workspace"
                && s[3] == "notes"
                && s[5] == "history"
            {
                hit_path("ai_memory_note_revision", 6, "note_id", 4)
            } else {
                None
            }
        }
        "ab-test" => match s.get(1)? {
            &"runs" => {
                if s.len() >= 4 && s[3] == "items" {
                    hit_path("ai_ab_test_result", 4, "test_id", 2)
                } else {
                    hit("ai_ab_test", 2)
                }
            }
            _ => None,
        },
        "decision" => match s.get(1)? {
            &"run" => match s.get(2)? {
                &"list" => hit("ai_decision_run", 3),
                id if is_id_like(id) && s.get(3) == Some(&"evidence") => {
                    hit_path("ai_decision_evidence", 4, "run_id", 2)
                }
                _ => None,
            },
            _ => None,
        },
        "engineering" => match s.get(1)? {
            &"devices" => hit("ai_engineering_device", 2),
            &"tasks" => {
                if s.len() >= 4 && s[3] == "manifest" {
                    hit_path("ai_engineering_artifact", 4, "task_id", 2)
                } else {
                    hit("ai_engineering_task", 2)
                }
            }
            _ => None,
        },
        "prompt" => {
            if s.get(1) == Some(&"release") && s.get(2) == Some(&"list") {
                hit("ai_prompt_publication", 3)
            } else {
                None
            }
        }
        "mcp" => {
            if s.len() >= 4 && s[1] == "market" && s[3] == "tools" {
                hit_path("ai_mcp_market_tool", 4, "market_id", 2)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn system_nested(s: &[&str]) -> Option<Hit> {
    let a = *s.first()?;
    match a {
        "area" if s.get(1) == Some(&"nextLevel") && s.len() >= 3 => {
            hit_path("sys_dic_area", 3, "parent_area_id", 2)
        }
        "post" if s.get(1) == Some(&"optionselect") => hit("sys_post", 2),
        "post" if s.get(1) == Some(&"deptTree") => hit("sys_dept", 2),
        _ => None,
    }
}

fn app_nested(s: &[&str]) -> Option<Hit> {
    let a = *s.first()?;
    match a {
        "notice" if s.get(1) == Some(&"latest") => hit("sys_notice", 2),
        "agreement" if s.get(1) == Some(&"agreed") => hit("app_user_agreement", 2),
        "pda" => {
            let b = *s.get(1)?;
            if b != "mes" {
                return None;
            }
            let c = *s.get(2)?;
            match c {
                "qc" => match s.get(3)? {
                    &"ipqc" => hit("qc_ipqc", 4),
                    &"iqc" => hit("qc_iqc", 4),
                    &"oqc" => hit("qc_oqc", 4),
                    _ => None,
                },
                "eq" => {
                    if s.len() >= 5 && s[4] == "inspection" {
                        hit_path("eq_inspection_record", 5, "equipment_id", 3)
                    } else if s.get(3) == Some(&"maint") {
                        hit("eq_maintenance_plan", 4)
                    } else {
                        hit("eq_equipment", 3)
                    }
                }
                "report" => hit("pro_work_order", 3),
                "schedule" if s.get(3) == Some(&"tasks") => hit("pro_work_order", 4),
                "sn" if s.get(3) == Some(&"query") => hit("pro_sn", 4),
                _ => None,
            }
        }
        _ => None,
    }
}

fn resource_nested(s: &[&str]) -> Option<Hit> {
    if s.first() == Some(&"oss") && s.get(1) == Some(&"listByIds") && s.len() >= 3 {
        hit_in("sys_oss", 3, "oss_id", 2)
    } else {
        None
    }
}

fn mes_hit(segs: &[&str]) -> Option<Hit> {
    let g = *segs.first()?;
    if g == "dhr" {
        return match segs.get(1) {
            Some(&"section") => hit("dhr_section", 2),
            _ => hit("dhr_record", 1),
        };
    }
    let r = *segs.get(1)?;
    match (g, r) {
        ("eq", "health") => hit("eq_health_record", 2),
        ("eq", "incident") => hit("eq_equipment_incident", 2),
        ("eq", "maintenance-plan") => hit("eq_maintenance_plan", 2),
        ("eq", "maintenance-record") => hit("eq_maintenance_record", 2),
        ("eq", "oee") => hit("eq_oee_record", 2),
        ("eq", "patrol") => match segs.get(2) {
            Some(&"route") => hit("eq_patrol_route", 3),
            Some(&"task") => hit("eq_patrol_task", 3),
            _ => None,
        },
        ("eq", "repair-spare") => hit("eq_repair_spare", 2),
        ("eq", "repair") => hit("eq_repair", 2),
        ("eq", "spare-part") => hit("eq_spare_part", 2),
        ("eq", "spare-return") => hit("eq_spare_return", 2),
        ("eq", "spare-stock-log") => hit("eq_spare_stock_log", 2),
        ("eq", "binding") => hit("eq_iot_binding", 2),
        ("eq", "recovery") => hit("eq_equipment_recovery_audit", 2),
        ("eq", "inspection") => hit("eq_inspection_record", 2),
        ("eq", "cycle-standard") => hit("eq_cycle_standard_v2", 2),
        ("eq", "equipment") => hit("eq_equipment", 2),
        ("pro", "mbom") => hit("mes_mbom", 2),
        ("pro", "andon") => hit("pro_andon", 2),
        ("pro", "dispatch") => hit("pro_dispatch", 2),
        ("pro", "flow-card") => hit("pro_flow_card", 2),
        ("pro", "parameter-limits") => hit("pro_parameter_limit", 2),
        ("pro", "sn") => hit("pro_sn", 2),
        ("pro", "step-check-rule") => hit("pro_step_check_rule", 2),
        ("pro", "step-guide") => hit("pro_step_guide", 2),
        ("pro", "completion-manifest") => hit("pro_completion_manifest", 2),
        ("pro", "work") | ("pro", "work-order") | ("pro", "workOrder") => hit("pro_work_order", 2),
        ("pro", "product-lot-output") => hit("pro_product_lot_output", 2),
        ("pro", "stage-release") => hit("pro_stage_release", 2),
        ("pro", "operator-skills") => hit("sch_worker_skill", 2),
        ("pro", "wip") => hit("pro_work_order_step", 2),
        ("pro", "trace") => match segs.get(2) {
            Some(&"consumptions") => hit("wm_trace_material_consumption", 3),
            _ => None,
        },
        ("qc", "ipqc") => hit("qc_ipqc", 2),
        ("qc", "iqc") => hit("qc_iqc", 2),
        ("qc", "oqc") => hit("qc_oqc", 2),
        ("qc", "template") => hit("qc_inspect_template", 2),
        ("qc", "item") => hit("qc_inspect_item", 2),
        ("qc", "basis") => hit("qc_inspect_basis", 2),
        ("qc", "detail") => hit("qc_inspect_detail", 2),
        ("qc", "evidence") => hit("qc_ipqc_evidence", 2),
        ("sop", "document") => hit("sop_document", 2),
        ("sop", "binding") => hit("sop_process_binding", 2),
        ("sop", "version") => hit("sop_version", 2),
        ("sop", "view-log") => hit("sop_view_log", 2),
        ("tg", "maintenance-plan") => hit("tg_maintenance_plan", 2),
        ("tg", "maintenance-record") => hit("tg_maintenance_record", 2),
        ("tg", "tooling") => hit("tg_tooling", 2),
        ("tg", "usage-record") => hit("tg_usage_record", 2),
        ("tg", "dispatch-tooling") => hit("tg_dispatch_tooling", 2),
        ("tg", "tooling-fit") => hit("tg_tooling_fit", 2),
        ("lt", "lot") => hit("lt_lot", 2),
        ("lt", "binding") => hit("lt_sn_binding", 2),
        ("lt", "consumption") => hit("lt_wo_consumption", 2),
        ("lt", "allocation") => hit("lt_lot_allocation", 2),
        ("lt", "guard") | ("lt", "sn-material-guard") => hit("lt_sn_material_guard", 2),
        ("ncr", "8d") => hit("ncr_8d_report", 2),
        ("ncr", "defect") => hit("ncr_defect", 2),
        ("ncr", "defect-code") => hit("ncr_defect_code", 2),
        ("ncr", "rework") => hit("ncr_rework_order", 2),
        ("ncr", "order") => hit("ncr_order", 2),
        ("spc", "control-chart") => hit("spc_control_chart", 2),
        ("spc", "data-point") => hit("spc_data_point", 2),
        ("dc", "collection-point") => hit("dc_collection_point", 2),
        ("dc", "data-record") => hit("dc_data_record", 2),
        ("dc", "execution-context") => hit("dc_execution_context", 2),
        ("release", "package") => hit("mes_release_package", 2),
        ("flash", "firmware") => hit("mes_firmware", 2),
        ("flash", "flash") => hit("mes_flash_record", 2),
        ("flash", "content") => hit("mes_content_file", 2),
        ("flash", "pool") => hit("mes_resource_pool", 2),
        ("flash", "test-item") => hit("mes_test_item", 2),
        ("flash", "test-record") => hit("mes_test_record", 2),
        ("label", "template") => hit("mes_label_print_log", 2),
        _ => None,
    }
}

fn iot_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "video" => match segs.get(1) {
            Some(&"devices") => hit("iot_video_device", 2),
            Some(&"channels") => hit("iot_video_channel", 2),
            Some(&"events") => hit("iot_video_event", 2),
            Some(&"links") => hit("iot_video_link", 2),
            Some(&"quota") => hit("iot_video_quota", 2),
            Some(&"recordings") => hit("iot_video_recording", 2),
            Some(&"sessions") => hit("iot_video_session", 2),
            _ => None,
        },
        "product" => hit("iot_product", 1),
        "command" => hit("iot_device_command", 1),
        "alertRule" => hit("iot_alert_rule", 1),
        "deviceTag" => hit("iot_device_tag", 1),
        "deviceGroup" => hit("iot_device_group", 1),
        "firmware" => match segs.get(1) {
            Some(&"artifact") => hit("iot_firmware_artifact", 2),
            _ => hit("iot_firmware", 1),
        },
        "forwardRule" => match segs.get(1) {
            Some(&"log") => hit("iot_forward_log", 2),
            _ => hit("iot_forward_rule", 1),
        },
        "event" => hit("iot_device_event", 1),
        "simulation" => match segs.get(1) {
            Some(&"runs") => hit("iot_simulation_run", 2),
            Some(&"workspaces") | Some(&"workspace") => hit("iot_simulation_workspace", 2),
            _ => None,
        },
        "device" => hit("iot_device", 1),
        "alert" => hit("iot_alert_record", 1),
        "gateway" => hit("iot_gateway", 1),
        "ota" => hit("iot_ota_task", 1),
        "industrial" => hit("iot_compat_ingress", 1),
        "ingress" => hit("iot_compat_ingress", 1),
        _ => None,
    }
}

fn ai_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "mcp" => match segs.get(1) {
            Some(&"market") => hit("ai_mcp_market", 2),
            Some(&"tool") => match segs.get(2) {
                Some(&"presets") => None,
                _ => hit("int_mcp_tool", 2),
            },
            _ => None,
        },
        "token-usage" => match segs.get(1) {
            Some(&"calls") => hit("ai_model_call", 2),
            Some(&"external-calls") => hit("ai_external_tool_call", 2),
            Some(&"budgets") => hit("ai_budget", 2),
            _ => hit("ai_token_usage", 1),
        },
        "application" => match segs.get(1) {
            Some(&"attachments") => hit("ai_chat_attachment", 2),
            Some(&"calls") => hit("ai_model_call", 2),
            _ => None,
        },
        "chat" => match segs.get(1) {
            Some(&"requests") => hit("ai_chat_request_idempotency", 2),
            Some(&"sessions") | Some(&"session") => hit("ai_session", 2),
            Some(&"history") => segs
                .get(2)
                .and_then(|sid| hit_ro("ai_message", 3, "session_id", sid)),
            Some(&"message") => hit("ai_message", 2),
            _ => None,
        },
        "assistant" => match segs.get(1) {
            Some(&"presets") => match segs.get(2) {
                Some(&"cases") => hit("ai_assistant_eval_case", 3),
                Some(&"versions") => hit("ai_assistant_preset_version", 3),
                _ => hit("ai_assistant_preset", 2),
            },
            _ => None,
        },
        "memory" => match segs.get(1) {
            Some(&"me") => match segs.get(2) {
                Some(&"settings") => hit("ai_memory_setting", 3),
                Some(&"suggestions") => hit("ai_memory_suggestion", 3),
                Some(&"preferences") => hit("ai_memory_scene_preference", 3),
                Some(&"workspace") => match segs.get(3) {
                    Some(&"notes") => hit("ai_memory_note", 4),
                    _ => None,
                },
                _ => hit("ai_user_memory", 2),
            },
            _ => None,
        },
        "quality" => match segs.get(1) {
            Some(&"imports") => hit("ai_quality_dataset_import", 2),
            Some(&"trials") => hit("ai_quality_trial", 2),
            _ => None,
        },
        "sql-example" => hit("ai_sql_example", 1),
        "config" => hit("ai_config", 1),
        "knowledge" => hit("ai_knowledge", 1),
        "model" => hit("ai_model", 1),
        "provider" => hit("ai_provider", 1),
        "session" => hit("ai_session", 1),
        "message" => hit("ai_message", 1),
        "tool" => hit("ai_tool", 1),
        "budget" => hit("ai_budget", 1),
        "flow" => hit("ai_flow", 1),
        "image" => hit("ai_image_record", 1),
        "document" => hit("ai_document_parse", 1),
        "engineering" => hit("ai_engineering_task", 1),
        "decision" => hit("ai_decision_run", 1),
        "prompt" => hit("ai_prompt_template", 1),
        "ab-test" => hit("ai_ab_test", 1),
        _ => None,
    }
}

fn im_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "app" => match segs.get(1) {
            Some(&"contact") => hit("im_friend", 2),
            Some(&"friend") => hit("im_friend", 2),
            Some(&"message") => hit("im_message", 2),
            Some(&"conversation") => hit("im_conversation_setting", 2),
            Some(&"group") => hit("im_group", 2),
            Some(&"favorite") => hit("im_favorite", 2),
            _ => None,
        },
        "chat" => match segs.get(1) {
            Some(&"conversations") => hit("im_conversation_setting", 2),
            Some(&"group") => hit("im_group", 2),
            _ => hit("im_message", 1),
        },
        "message" => hit("im_message", 1),
        "friend" => hit("im_friend", 1),
        "group" => hit("im_group", 1),
        "notification" => hit("sys_user_notification", 1),
        _ => None,
    }
}

fn system_hit(segs: &[&str]) -> Option<Hit> {
    let first = *segs.first()?;
    match first {
        "user" => hit("sys_user", 1),
        "role" => hit("sys_role", 1),
        "dept" => hit("sys_dept", 1),
        "menu" => hit("sys_menu", 1),
        "post" => hit("sys_post", 1),
        "dict" => match segs.get(1) {
            Some(&"data") => hit("sys_dict_data", 2),
            Some(&"type") => hit("sys_dict_type", 2),
            _ => hit("sys_dict_type", 1),
        },
        "config" => hit("sys_config", 1),
        "notice" => hit("sys_notice", 1),
        "tenant" => hit("sys_tenant", 1),
        "area" => hit("sys_dic_area", 1),
        "autocode" => match segs.get(1) {
            Some(&"rule") => hit("sys_auto_code_rule", 2),
            Some(&"part") => hit("sys_auto_code_part", 2),
            Some(&"result") => hit("sys_auto_code_result", 2),
            _ => None,
        },
        "client" => hit("sys_client", 1),
        "social" => hit("sys_social", 1),
        _ => None,
    }
}

fn resource_hit(segs: &[&str]) -> Option<Hit> {
    match *segs.first()? {
        "oss" => match segs.get(1) {
            Some(&"config") => hit("sys_oss_config", 2),
            _ => hit("sys_oss", 1),
        },
        _ => None,
    }
}

fn monitor_hit(segs: &[&str]) -> Option<Hit> {
    match *segs.first()? {
        "logininfor" => hit("sys_logininfor", 1),
        "operlog" => hit("sys_oper_log", 1),
        _ => None,
    }
}

fn pay_hit(segs: &[&str]) -> Option<Hit> {
    match *segs.first()? {
        "order" => hit("pay_order", 1),
        "invoice" => hit("pay_invoice", 1),
        "query" | "refund" => segs.get(1).and_then(|no| hit_ro("pay_order", 2, "order_number", no)),
        _ => None,
    }
}

enum Op {
    List,
    Detail(String),
    Insert,
    UpdateRoot,
    Update(String),
    Delete(String),
}

fn is_list_action(s: &str) -> bool {
    matches!(
        s,
        "list"
            | "listAll"
            | "all"
            | "options"
            | "optionList"
            | "listAllSimple"
            | "pageList"
            | "listNoPage"
            | "provinces"
            | "children"
            | "enabled"
            | "available"
            | "listChildren"
            | "todo"
    )
}

fn is_id_like(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    // uuid
    if s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return true;
    }
    false
}

pub async fn handle(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    query: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    let rest = path.strip_prefix("/api/v1/")?;
    let segs: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() < 2 {
        return None;
    }
    let m = method.to_ascii_uppercase();
    if m == "GET" {
        if let Some(res) = aggregate(state, auth, path, query).await {
            return Some(res);
        }
    }
    if m == "POST" || m == "PUT" || m == "PATCH" || m == "DELETE" {
        if let Some(res) = semantic_action(state, auth, &m, path, body).await {
            return Some(res);
        }
    }
    let module = segs[0];
    let after_module = &segs[1..];
    let mut hit = nested_resolve(module, after_module)
        .or_else(|| resolve(module, after_module))?;
    if hit.filter.is_none() {
        if let Some((col, idx)) = hit.filter_path {
            if let Some(v) = after_module.get(idx) {
                hit.filter = Some((col, v.to_string()));
            }
        }
    }
    if hit.filter_in.is_none() {
        if let Some((col, idx)) = hit.filter_in_path {
            if let Some(v) = after_module.get(idx) {
                hit.filter_in = Some((col, v.to_string()));
            }
        }
    }
    if after_module.len() < hit.consumed {
        return None;
    }
    let tail = &after_module[hit.consumed..];
    // 主键 + 子动作（如 /{id}/approve）或更深的子资源路径仍由 cover 兜底
    if tail.len() > 1 {
        return None;
    }
    let op = if tail.is_empty() {
        match m.as_str() {
            "GET" => Op::List,
            "POST" => Op::Insert,
            "PUT" | "PATCH" => Op::UpdateRoot,
            _ => return None,
        }
    } else {
        let first = tail[0];
        if is_list_action(first) {
            if m == "GET" {
                Op::List
            } else {
                return None;
            }
        } else if is_id_like(first) {
            match m.as_str() {
                "GET" => Op::Detail(first.to_string()),
                "PUT" | "PATCH" | "POST" => Op::Update(first.to_string()),
                "DELETE" => Op::Delete(first.to_string()),
                _ => return None,
            }
        } else {
            return None;
        }
    };
    if hit.read_only && !matches!(op, Op::List | Op::Detail(_)) {
        return None;
    }
    let mut conn = state.pool.acquire().await.ok()?;
    let cols = columns(&mut conn, hit.table).await.ok()?;
    if cols.is_empty() {
        return None;
    }
    let types = column_types(&mut conn, hit.table).await.unwrap_or_default();
    let pk = match pk_of(&mut conn, hit.table, &cols).await {
        Ok(p) => p,
        Err(_) => return None,
    };
    let table_scope = crate::rbac::table_scope(&state.pool, auth, hit.table, &cols).await;
    let res: Result<Option<Value>, ApiError> = match op {
        Op::List => list(&mut conn, auth, &hit, &cols, &types, &pk, query, &table_scope).await.map(Some),
        Op::Detail(id) => detail(&mut conn, auth, &hit, &cols, &pk, &id, &table_scope).await.map(Some),
        Op::Insert => insert(&mut conn, auth, hit.table, &cols, &types, &pk, body).await,
        Op::UpdateRoot => update(&mut conn, auth, &hit, &cols, &types, &pk, None, body, &table_scope).await,
        Op::Update(id) => update(&mut conn, auth, &hit, &cols, &types, &pk, Some(id), body, &table_scope).await,
        Op::Delete(id) => delete(&mut conn, auth, &hit, &cols, &types, &pk, &id, &table_scope).await.map(Some),
    };
    match res {
        Ok(Some(v)) => Some(Ok(Json(ApiEnvelope::ok(v)))),
        Ok(None) => None,
        Err(e) => Some(Err(e)),
    }
}

async fn columns(conn: &mut PgConnection, table: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await
}

async fn pk_of(conn: &mut PgConnection, table: &str, cols: &[String]) -> Result<String, sqlx::Error> {
    let found = sqlx::query_scalar::<_, String>(
        "SELECT a.attname::text FROM pg_index i \
         JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey) \
         WHERE i.indrelid = to_regclass('public.' || quote_ident($1)) AND i.indisprimary LIMIT 1",
    )
    .bind(table)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(p) = found {
        return Ok(p);
    }
    if cols.iter().any(|c| c == "id") {
        return Ok("id".to_string());
    }
    Err(sqlx::Error::RowNotFound)
}

async fn column_meta(
    conn: &mut PgConnection,
    table: &str,
    col: &str,
) -> Result<(String, String), sqlx::Error> {
    let row = sqlx::query(
        "SELECT COALESCE(column_default, '')::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2",
    )
    .bind(table)
    .bind(col)
    .fetch_optional(&mut *conn)
    .await?;
    match row {
        Some(r) => Ok((
            r.try_get::<String, _>(0).unwrap_or_default(),
            r.try_get::<String, _>(1).unwrap_or_default(),
        )),
        None => Ok((String::new(), String::new())),
    }
}

async fn required_columns(
    conn: &mut PgConnection,
    table: &str,
) -> Result<Vec<(String, String)>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 AND is_nullable = 'NO' \
           AND column_default IS NULL AND is_identity = 'NO' AND is_generated = 'NEVER' \
         ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.try_get::<String, _>(0).unwrap_or_default(),
                r.try_get::<String, _>(1).unwrap_or_default(),
            )
        })
        .collect())
}

async fn column_types(
    conn: &mut PgConnection,
    table: &str,
) -> Result<HashMap<String, String>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    let mut map = HashMap::new();
    for r in rows {
        let name: String = r.try_get(0).unwrap_or_default();
        let dt: String = r.try_get(1).unwrap_or_default();
        map.insert(name, dt);
    }
    Ok(map)
}

fn cast_type(dt: &str) -> Option<&'static str> {
    match dt {
        "bigint" => Some("bigint"),
        "integer" => Some("integer"),
        "smallint" => Some("smallint"),
        "numeric" => Some("numeric"),
        "double precision" => Some("double precision"),
        "real" => Some("real"),
        "boolean" => Some("boolean"),
        "json" => Some("json"),
        "jsonb" => Some("jsonb"),
        "uuid" => Some("uuid"),
        "date" => Some("date"),
        "timestamp without time zone" => Some("timestamp"),
        "timestamp with time zone" => Some("timestamptz"),
        "character varying" => Some("varchar"),
        "character" => Some("char"),
        "text" => Some("text"),
        _ => None,
    }
}

fn cast_expr(types: &HashMap<String, String>, col: &str, idx: usize) -> String {
    match types.get(col).and_then(|dt| cast_type(dt)) {
        Some(t) => format!("CAST(${idx} AS {t})"),
        None => format!("${idx}"),
    }
}

fn bind_value(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        other => Some(other.to_string()),
    }
}

fn scalar_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn has_col(cols: &[String], name: &str) -> bool {
    cols.iter().any(|c| c == name)
}

fn row_allowed(scope: &crate::rbac::TableScope, row: &Value) -> bool {
    let owner = scope.owner_col.and_then(|c| crate::rbac::json_id(row, c));
    let dept = scope.dept_col.and_then(|c| crate::rbac::json_id(row, c));
    scope.allows(owner, dept)
}

async fn list(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    query: &str,
    scope: &crate::rbac::TableScope,
) -> Result<Value, ApiError> {
    let qp = parse_query(query);
    let kw = qp
        .get("keyword")
        .or_else(|| qp.get("kw"))
        .or_else(|| qp.get("searchValue"))
        .cloned();
    let page: i64 = qp
        .get("pageNum")
        .or_else(|| qp.get("current"))
        .or_else(|| qp.get("pageNo"))
        .or_else(|| qp.get("page"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(1)
        .max(1);
    let size: i64 = qp
        .get("pageSize")
        .or_else(|| qp.get("size"))
        .or_else(|| qp.get("limit"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(500)
        .clamp(1, 1000);
    let offset = (page - 1) * size;

    let mut binds: Vec<Option<String>> = Vec::new();
    let mut wheres: Vec<String> = Vec::new();
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        let idx = binds.len();
        wheres.push(format!("\"tenant_id\" = {}", cast_expr(types, "tenant_id", idx)));
    }
    if has_col(cols, "del_flag") {
        wheres.push("\"del_flag\" = '0'".to_string());
    }
    if let Some((col, val)) = &hit.filter {
        if has_col(cols, col) {
            binds.push(Some(val.clone()));
            let idx = binds.len();
            wheres.push(format!("\"{col}\" = {}", cast_expr(types, col, idx)));
        }
    }
    if let Some((col, vals)) = &hit.filter_in {
        if has_col(cols, col) {
            let items: Vec<&str> = vals
                .split(',')
                .map(|x| x.trim())
                .filter(|x| !x.is_empty())
                .collect();
            if !items.is_empty() {
                let mut parts = Vec::new();
                for v in items {
                    binds.push(Some(v.to_string()));
                    let idx = binds.len();
                    parts.push(cast_expr(types, col, idx));
                }
                wheres.push(format!("\"{col}\" IN ({})", parts.join(", ")));
            }
        }
    }
    for (k, v) in &qp {
        if v.is_empty()
            || matches!(
                k.as_str(),
                "keyword"
                    | "kw"
                    | "searchValue"
                    | "pageNum"
                    | "pageSize"
                    | "pageNo"
                    | "page"
                    | "current"
                    | "size"
                    | "limit"
                    | "sort"
                    | "order"
                    | "orderBy"
                    | "lang"
                    | "locale"
            )
        {
            continue;
        }
        let snake = camel_to_snake(k);
        if has_col(cols, &snake) {
            binds.push(Some(v.clone()));
            let idx = binds.len();
            wheres.push(format!("\"{snake}\" = {}", cast_expr(types, &snake, idx)));
        }
    }
    if let Some(k) = &kw {
        if !k.is_empty() {
            binds.push(Some(k.clone()));
            wheres.push(format!(
                "row_to_json(x)::text ILIKE '%' || CAST(${} AS text) || '%'",
                binds.len()
            ));
        }
    }
    if let Some(scope_cond) = scope.bind_condition(&mut binds) {
        wheres.push(scope_cond);
    }
    let base_where = if wheres.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", wheres.join(" AND "))
    };
    let count_sql = format!("SELECT COUNT(*)::text FROM \"{}\" x{}", hit.table, base_where);
    let total: i64 = util::scalar(conn, &count_sql, &binds)
        .await?
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let mut lbinds = binds.clone();
    lbinds.push(Some(size.to_string()));
    let lim_idx = lbinds.len();
    lbinds.push(Some(offset.to_string()));
    let off_idx = lbinds.len();
    let sql = format!(
        "SELECT row_to_json(x)::text FROM \"{}\" x{} \
         ORDER BY \"{}\" DESC NULLS LAST \
         LIMIT CAST(${} AS bigint) OFFSET CAST(${} AS bigint)",
        hit.table, base_where, pk, lim_idx, off_idx
    );
    let rows = util::rows(conn, &sql, &lbinds).await?;
    Ok(json!({ "items": rows, "total": total, "pageNum": page, "pageSize": size }))
}

async fn detail(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    pk: &str,
    id: &str,
    scope: &crate::rbac::TableScope,
) -> Result<Value, ApiError> {
    let mut binds = vec![Some(id.to_string())];
    let mut extra = String::new();
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        extra.push_str(&format!(" AND \"tenant_id\" = ${}", binds.len()));
    }
    if has_col(cols, "del_flag") {
        extra.push_str(" AND \"del_flag\" = '0'");
    }
    let sql = format!(
        "SELECT row_to_json(t)::text FROM \
         (SELECT * FROM \"{}\" WHERE \"{}\"::text = $1{}) t",
        hit.table, pk, extra
    );
    let row = util::one(conn, &sql, &binds).await?;
    match row {
        Some(value) if row_allowed(scope, &value) => Ok(value),
        Some(_) => Err(ApiError::from(AppError::Forbidden("forbidden".into()))),
        None => Ok(Value::Null),
    }
}

async fn insert(
    conn: &mut PgConnection,
    auth: &AuthContext,
    table: &str,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    body: &Value,
) -> Result<Option<Value>, ApiError> {
    let obj = match body.as_object() {
        Some(o) => o,
        None => return Ok(None),
    };
    let mut entries: Vec<(String, Option<String>)> = Vec::new();
    for (k, v) in obj {
        if !cols.iter().any(|c| c == k) {
            continue;
        }
        if k == pk && v.is_null() {
            continue;
        }
        entries.push((k.clone(), bind_value(v)));
    }
    let has_entry = |entries: &Vec<(String, Option<String>)>, name: &str| {
        entries.iter().any(|(k, _)| k == name)
    };
    if has_col(cols, "tenant_id")
        && !has_entry(&entries, "tenant_id")
        && !auth.tenant_id.is_empty()
    {
        entries.push(("tenant_id".to_string(), Some(auth.tenant_id.clone())));
    }
    if has_col(cols, "del_flag") && !has_entry(&entries, "del_flag") {
        entries.push(("del_flag".to_string(), Some("0".to_string())));
    }
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for tcol in ["create_time", "update_time"] {
        if has_col(cols, tcol) && !has_entry(&entries, tcol) {
            entries.push((tcol.to_string(), Some(now.clone())));
        }
    }
    if !auth.is_admin {
        entries.retain(|(k, _)| k != "create_by" && k != "create_dept");
    }
    if has_col(cols, "create_by") && !has_entry(&entries, "create_by") && auth.user_id > 0 {
        entries.push(("create_by".to_string(), Some(auth.user_id.to_string())));
    }
    if has_col(cols, "create_dept") && !has_entry(&entries, "create_dept") && auth.user_id > 0 {
        let dept: Option<String> = util::scalar(
            conn,
            "SELECT COALESCE(dept_id, 0)::text FROM sys_user WHERE user_id = CAST($1 AS bigint) AND tenant_id = $2 LIMIT 1",
            &[Some(auth.user_id.to_string()), Some(auth.tenant_id.clone())],
        )
        .await?;
        if let Some(d) = dept.and_then(|v| v.parse::<i64>().ok()).filter(|v| *v > 0) {
            entries.push(("create_dept".to_string(), Some(d.to_string())));
        }
    }
    // 主键：未提供时按类型自动生成
    if !has_entry(&entries, pk) && cols.iter().any(|c| c == pk) {
        let (default, dtype) = column_meta(conn, table, pk).await?;
        if default.trim().is_empty() {
            if dtype.contains("int") {
                let id = util::next_id(conn, table, pk).await?;
                entries.push((pk.to_string(), Some(id.to_string())));
            } else if dtype == "uuid" || dtype.contains("char") || dtype.contains("text") {
                let uuid = util::scalar(conn, "SELECT gen_random_uuid()::text", &[]).await?;
                if let Some(u) = uuid {
                    entries.push((pk.to_string(), Some(u)));
                }
            }
        }
    }
    // 其余 NOT NULL 且无默认值的列补占位，避免因缺少必填字段直接报错
    for (c, dt) in required_columns(conn, table).await? {
        if has_entry(&entries, &c) {
            continue;
        }
        let filler: Option<String> = match dt.as_str() {
            "bigint" | "integer" | "smallint" | "numeric" | "double precision" | "real" => {
                Some("0".to_string())
            }
            "boolean" => Some("false".to_string()),
            "json" | "jsonb" => Some("{}".to_string()),
            "character varying" | "text" | "character" | "char" => Some(String::new()),
            _ if dt.starts_with("timestamp") || dt == "date" => Some(now.clone()),
            _ => None,
        };
        if let Some(f) = filler {
            entries.push((c, Some(f)));
        }
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let collist = entries
        .iter()
        .map(|(c, _)| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let placeholders = entries
        .iter()
        .enumerate()
        .map(|(i, (c, _))| cast_expr(types, c, i + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let binds: Vec<Option<String>> = entries.iter().map(|(_, v)| v.clone()).collect();
    let sql = format!(
        "INSERT INTO \"{table}\" ({collist}) VALUES ({placeholders}) \
         RETURNING row_to_json(\"{table}\")::text"
    );
    let row = util::one(conn, &sql, &binds).await?;
    let id = row
        .as_ref()
        .and_then(|r| r.get(pk).cloned())
        .unwrap_or(Value::Null);
    Ok(Some(json!({ "saved": true, "id": id, "record": row })))
}

async fn update(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    id_opt: Option<String>,
    body: &Value,
    scope: &crate::rbac::TableScope,
) -> Result<Option<Value>, ApiError> {
    let obj = match body.as_object() {
        Some(o) => o,
        None => return Ok(None),
    };
    let id = match id_opt.or_else(|| obj.get(pk).and_then(scalar_text)) {
        Some(i) => i,
        None if pk == "user_id" && auth.user_id > 0 => auth.user_id.to_string(),
        None => return Ok(None),
    };
    let existing = detail(conn, auth, hit, cols, pk, &id, scope).await?;
    if existing.is_null() {
        return Err(ApiError::from(AppError::NotFound("record not found".into())));
    }
    let mut sets: Vec<(String, Option<String>)> = Vec::new();
    for (k, v) in obj {
        if k == pk || !cols.iter().any(|c| c == k) {
            continue;
        }
        if !auth.is_admin && (k == "create_by" || k == "create_dept") {
            continue;
        }
        sets.push((k.clone(), bind_value(v)));
    }
    if has_col(cols, "update_time") && !sets.iter().any(|(k, _)| k == "update_time") {
        sets.push((
            "update_time".to_string(),
            Some(chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()),
        ));
    }
    if sets.is_empty() {
        return Ok(None);
    }
    let mut binds: Vec<Option<String>> = sets.iter().map(|(_, v)| v.clone()).collect();
    let setsql = sets
        .iter()
        .enumerate()
        .map(|(i, (c, _))| format!("\"{c}\" = {}", cast_expr(types, c, i + 1)))
        .collect::<Vec<_>>()
        .join(", ");
    binds.push(Some(id.clone()));
    let id_idx = binds.len();
    let mut where_sql = format!("\"{pk}\"::text = ${id_idx}");
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        let idx = binds.len();
        where_sql.push_str(&format!(
            " AND \"tenant_id\" = {}",
            cast_expr(types, "tenant_id", idx)
        ));
    }
    let sql = format!(
        "UPDATE \"{}\" SET {setsql} WHERE {where_sql} RETURNING row_to_json(\"{}\")::text",
        hit.table, hit.table
    );
    let row = util::one(conn, &sql, &binds).await?;
    match row {
        Some(v) => Ok(Some(json!({ "saved": true, "id": id, "record": v }))),
        None => Err(ApiError(AppError::NotFound("record not found".into()))),
    }
}

async fn delete(
    conn: &mut PgConnection,
    auth: &AuthContext,
    hit: &Hit,
    cols: &[String],
    types: &HashMap<String, String>,
    pk: &str,
    id: &str,
    scope: &crate::rbac::TableScope,
) -> Result<Value, ApiError> {
    let existing = detail(conn, auth, hit, cols, pk, id, scope).await?;
    if existing.is_null() {
        return Err(ApiError::from(AppError::NotFound("record not found".into())));
    }
    let mut binds: Vec<Option<String>> = vec![Some(id.to_string())];
    let mut where_sql = format!("\"{pk}\"::text = $1");
    if has_col(cols, "tenant_id") && !auth.tenant_id.is_empty() {
        binds.push(Some(auth.tenant_id.clone()));
        let idx = binds.len();
        where_sql.push_str(&format!(
            " AND \"tenant_id\" = {}",
            cast_expr(types, "tenant_id", idx)
        ));
    }
    let affected = if has_col(cols, "del_flag") {
        let upd = if has_col(cols, "update_time") {
            ", \"update_time\" = NOW()"
        } else {
            ""
        };
        let sql = format!(
            "UPDATE \"{}\" SET \"del_flag\" = '1'{upd} WHERE {where_sql}",
            hit.table
        );
        util::exec(conn, &sql, &binds).await?
    } else {
        let sql = format!("DELETE FROM \"{}\" WHERE {where_sql}", hit.table);
        util::exec(conn, &sql, &binds).await?
    };
    Ok(json!({ "deleted": affected, "id": id }))
}

fn camel_to_snake(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for (i, ch) in s.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    out
}

async fn aggregate(
    state: &AppState,
    auth: &AuthContext,
    path: &str,
    query: &str,
) -> Option<ApiResult<Value>> {
    let rest = path.strip_prefix("/api/v1/")?;
    if rest == "monitor/online" || rest == "monitor/online/list" {
        return Some(online_list(state, auth, query).await);
    }
    if let Some(role_id) = rest.strip_prefix("system/menu/roleMenuTreeselect/") {
        return Some(role_menu_tree(state, role_id).await);
    }
    if let Some(pkg_id) = rest.strip_prefix("system/menu/tenantPackageMenuTreeselect/") {
        return Some(tenant_package_menu_tree(state, pkg_id).await);
    }
    if let Some(area_id) = rest.strip_prefix("system/area/subtreeIds/") {
        return Some(area_subtree_ids(state, auth, area_id).await);
    }
    if let Some(area_id) = rest.strip_prefix("system/area/list/exclude/") {
        return Some(area_list_exclude(state, auth, area_id).await);
    }
    let res: Option<Result<Value, ApiError>> = match rest {
        "ai/token-usage/summary"
        | "ai/token-usage/cost-summary"
        | "ai/token-usage/cost-summary/cny" => Some(token_summary(state, auth, false).await),
        "ai/token-usage/my-usage" => Some(token_summary(state, auth, true).await),
        "ai/token-usage/trend" => Some(token_trend(state, auth).await),
        "ai/token-usage/model-ranking" => Some(token_ranking(state, auth, true).await),
        "ai/token-usage/user-ranking" => Some(token_ranking(state, auth, false).await),
        "ai/token-usage/governance" => Some(token_governance(state, auth).await),
        "mes/eq/oee/overview" => Some(oee_overview(state, auth).await),
        "mes/eq/oee/trend" => Some(oee_trend(state, auth).await),
        "mes/eq/equipment/summary" => {
            Some(status_summary(state, auth, "eq_equipment", "status").await)
        }
        "mes/eq/repair/summary" | "mes/eq/repair/statistics" => {
            Some(repair_summary(state, auth).await)
        }
        "mes/tg/tooling/summary" => Some(status_summary(state, auth, "tg_tooling", "status").await),
        _ => None,
    };
    match res {
        Some(Ok(v)) => Some(Ok(Json(ApiEnvelope::ok(v)))),
        Some(Err(e)) => Some(Err(e)),
        None => None,
    }
}

async fn token_summary(
    state: &AppState,
    auth: &AuthContext,
    mine: bool,
) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let base = "SELECT row_to_json(t)::text FROM (SELECT COALESCE(SUM(total_tokens),0)::bigint AS \"totalTokens\", \
        COALESCE(SUM(total_input_tokens),0)::bigint AS \"inputTokens\", \
        COALESCE(SUM(total_output_tokens),0)::bigint AS \"outputTokens\", \
        COALESCE(SUM(request_count),0)::bigint AS \"requestCount\", \
        COALESCE(SUM(total_cost),0) AS \"totalCost\", \
        COUNT(DISTINCT model_id)::bigint AS \"modelCount\", \
        COUNT(DISTINCT user_id)::bigint AS \"userCount\" \
        FROM ai_token_usage WHERE tenant_id = $1";
    let (sql, binds) = if mine {
        (
            format!("{base} AND user_id = CAST($2 AS bigint)) t"),
            vec![util::opt(&auth.tenant_id), util::opt(auth.user_id)],
        )
    } else {
        (format!("{base}) t"), vec![util::opt(&auth.tenant_id)])
    };
    let row = util::one(&mut conn, &sql, &binds).await?;
    Ok(row.unwrap_or_else(|| json!({})))
}

async fn token_trend(state: &AppState, auth: &AuthContext) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT usage_date::text AS \"usageDate\", \
               SUM(total_tokens)::bigint AS \"totalTokens\", \
               SUM(total_input_tokens)::bigint AS \"inputTokens\", \
               SUM(total_output_tokens)::bigint AS \"outputTokens\", \
               SUM(request_count)::bigint AS \"requestCount\", \
               SUM(total_cost) AS \"totalCost\" \
        FROM ai_token_usage WHERE tenant_id = $1 \
        GROUP BY usage_date ORDER BY usage_date DESC LIMIT 30) t";
    let rows = util::rows(&mut conn, sql, &[util::opt(&auth.tenant_id)]).await?;
    Ok(json!({ "items": rows }))
}

async fn token_ranking(
    state: &AppState,
    auth: &AuthContext,
    by_model: bool,
) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let sql = if by_model {
        "SELECT row_to_json(t)::text FROM ( \
            SELECT model_id::text AS \"modelId\", COALESCE(model_name, '') AS \"modelName\", \
                   SUM(total_tokens)::bigint AS \"totalTokens\", \
                   SUM(request_count)::bigint AS \"requestCount\", \
                   SUM(total_cost) AS \"totalCost\" \
            FROM ai_token_usage WHERE tenant_id = $1 \
            GROUP BY model_id, model_name ORDER BY SUM(total_tokens) DESC NULLS LAST LIMIT 20) t"
    } else {
        "SELECT row_to_json(t)::text FROM ( \
            SELECT user_id::text AS \"userId\", COALESCE(user_name, '') AS \"userName\", \
                   SUM(total_tokens)::bigint AS \"totalTokens\", \
                   SUM(request_count)::bigint AS \"requestCount\", \
                   SUM(total_cost) AS \"totalCost\" \
            FROM ai_token_usage WHERE tenant_id = $1 \
            GROUP BY user_id, user_name ORDER BY SUM(total_tokens) DESC NULLS LAST LIMIT 20) t"
    };
    let rows = util::rows(&mut conn, sql, &[util::opt(&auth.tenant_id)]).await?;
    Ok(json!({ "items": rows }))
}

async fn token_governance(state: &AppState, auth: &AuthContext) -> Result<Value, ApiError> {
    let summary = token_summary(state, auth, false).await?;
    let mut conn = state.pool.acquire().await?;
    let budgets = util::rows(
        &mut conn,
        "SELECT row_to_json(x)::text FROM ai_budget x WHERE tenant_id = $1 LIMIT 100",
        &[util::opt(&auth.tenant_id)],
    )
    .await
    .unwrap_or_default();
    Ok(json!({ "summary": summary, "budgets": budgets, "budgetCount": budgets.len() }))
}

async fn oee_overview(state: &AppState, auth: &AuthContext) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT COUNT(*)::bigint AS \"recordCount\", \
               COALESCE(ROUND(AVG(oee), 2), 0) AS \"avgOee\", \
               COALESCE(ROUND(AVG(availability), 2), 0) AS \"avgAvailability\", \
               COALESCE(ROUND(AVG(performance_rate), 2), 0) AS \"avgPerformance\", \
               COALESCE(ROUND(AVG(quality_rate), 2), 0) AS \"avgQuality\", \
               COALESCE(SUM(planned_minutes), 0)::bigint AS \"plannedMinutes\", \
               COALESCE(SUM(downtime_minutes), 0)::bigint AS \"downtimeMinutes\", \
               COALESCE(SUM(run_minutes), 0)::bigint AS \"runMinutes\" \
        FROM eq_oee_record WHERE tenant_id = $1) t";
    let row = util::one(&mut conn, sql, &[util::opt(&auth.tenant_id)]).await?;
    Ok(row.unwrap_or_else(|| json!({})))
}

async fn oee_trend(state: &AppState, auth: &AuthContext) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT stat_date::text AS \"statDate\", \
               ROUND(AVG(oee), 2) AS \"avgOee\", \
               SUM(downtime_minutes)::bigint AS \"downtimeMinutes\", \
               SUM(run_minutes)::bigint AS \"runMinutes\", \
               COUNT(*)::bigint AS \"recordCount\" \
        FROM eq_oee_record WHERE tenant_id = $1 \
        GROUP BY stat_date ORDER BY stat_date ASC LIMIT 90) t";
    let rows = util::rows(&mut conn, sql, &[util::opt(&auth.tenant_id)]).await?;
    Ok(json!({ "items": rows }))
}

async fn status_summary(
    state: &AppState,
    auth: &AuthContext,
    table: &'static str,
    col: &'static str,
) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let sql = format!(
        "SELECT row_to_json(t)::text FROM ( \
         SELECT COALESCE(\"{col}\"::text, 'UNKNOWN') AS \"status\", COUNT(*)::bigint AS \"count\" \
         FROM \"{table}\" WHERE tenant_id = $1 GROUP BY \"{col}\" ORDER BY COUNT(*) DESC) t"
    );
    let rows = util::rows(&mut conn, &sql, &[util::opt(&auth.tenant_id)]).await?;
    let total: i64 = rows
        .iter()
        .filter_map(|r| r.get("count").and_then(Value::as_i64))
        .sum();
    Ok(json!({ "items": rows, "total": total }))
}

async fn repair_summary(state: &AppState, auth: &AuthContext) -> Result<Value, ApiError> {
    let mut conn = state.pool.acquire().await?;
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT COALESCE(status::text, 'UNKNOWN') AS \"status\", COUNT(*)::bigint AS \"count\", \
               COALESCE(SUM(repair_cost), 0) AS \"totalCost\", \
               COALESCE(SUM(downtime_hours), 0) AS \"downtimeHours\" \
        FROM eq_repair WHERE tenant_id = $1 GROUP BY status ORDER BY COUNT(*) DESC) t";
    let rows = util::rows(&mut conn, sql, &[util::opt(&auth.tenant_id)]).await?;
    let total: i64 = rows
        .iter()
        .filter_map(|r| r.get("count").and_then(Value::as_i64))
        .sum();
    Ok(json!({ "items": rows, "total": total }))
}

async fn semantic_action(
    state: &AppState,
    auth: &AuthContext,
    method: &str,
    path: &str,
    body: &Value,
) -> Option<ApiResult<Value>> {
    if method == "DELETE" {
        if let Some(rest) = path.strip_prefix("/api/v1/monitor/online/") {
            let token_id = rest.strip_prefix("myself/").unwrap_or(rest);
            if is_id_like(token_id) || (rest.starts_with("myself/") && !token_id.contains('/')) || (!token_id.is_empty() && !token_id.contains('/')) {
                let res = online_kick(state, auth, token_id).await;
                return Some(res);
            }
        }
    }
    // 记忆建议接受：写入 ai_user_memory 并删除建议
    if method == "POST" {
        if let Some(rest) = path.strip_prefix("/api/v1/ai/memory/me/suggestions/") {
            if let Some(id) = rest.strip_suffix("/accept") {
                if !is_id_like(id) {
                    return None;
                }
                let res = accept_memory_suggestion(state, auth, id).await;
                return Some(res);
            }
        }
        if let Some(rest) = path.strip_prefix("/api/v1/ai/quality/trials/") {
            if let Some((id, action)) = rest.split_once('/') {
                if is_id_like(id) && matches!(action, "start" | "resume" | "cancel") {
                    let status = if action == "cancel" { "CANCELLED" } else { "RUNNING" };
                    let res = trial_set_status(state, auth, id, status).await;
                    return Some(res);
                }
            }
        }
        if let Some(rest) = path.strip_prefix("/api/v1/ai/mcp/tool/") {
            if let Some(id) = rest.strip_suffix("/status") {
                if !is_id_like(id) {
                    return None;
                }
                let enabled = body
                    .get("enabled")
                    .and_then(|v| match v {
                        Value::Bool(b) => Some(*b),
                        Value::String(s) => Some(matches!(s.as_str(), "true" | "1" | "ENABLED" | "ACTIVE")),
                        Value::Number(n) => Some(n.as_i64().unwrap_or(0) != 0),
                        _ => None,
                    })
                    .or_else(|| {
                        body.get("status").and_then(|v| v.as_str()).map(|s| {
                            matches!(s, "ENABLED" | "ACTIVE" | "true" | "1")
                        })
                    })?;
                let res = mcp_tool_set_enabled(state, id, enabled).await;
                return Some(res);
            }
        }
    }
    None
}

async fn accept_memory_suggestion(
    state: &AppState,
    auth: &AuthContext,
    id: &str,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let sql = "SELECT row_to_json(t)::text FROM ( \
        SELECT * FROM ai_memory_suggestion \
        WHERE id::text = $1 AND user_id = CAST($2 AS bigint) AND tenant_id = $3 LIMIT 1) t";
    let row = util::one(
        &mut conn,
        sql,
        &[
            Some(id.to_string()),
            Some(auth.user_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    let rec = match row {
        Some(v) => v,
        None => return Err(ApiError(AppError::NotFound("suggestion not found".into()))),
    };
    let key = rec.get("memory_key").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let value = rec.get("memory_value").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let exists = util::scalar(
        &mut conn,
        "SELECT COUNT(*)::text FROM ai_user_memory \
         WHERE tenant_id = $1 AND user_id = CAST($2 AS bigint) AND memory_key = $3",
        &[
            Some(auth.tenant_id.clone()),
            Some(auth.user_id.to_string()),
            Some(key.clone()),
        ],
    )
    .await?
    .and_then(|s| s.parse::<i64>().ok())
    .unwrap_or(0);
    if exists > 0 {
        util::exec(
            &mut conn,
            "UPDATE ai_user_memory SET memory_value = $1 \
             WHERE tenant_id = $2 AND user_id = CAST($3 AS bigint) AND memory_key = $4",
            &[
                Some(value.clone()),
                Some(auth.tenant_id.clone()),
                Some(auth.user_id.to_string()),
                Some(key.clone()),
            ],
        )
        .await?;
    } else {
        util::exec(
            &mut conn,
            "INSERT INTO ai_user_memory (tenant_id, user_id, memory_key, memory_value) \
             VALUES ($1, CAST($2 AS bigint), $3, $4)",
            &[
                Some(auth.tenant_id.clone()),
                Some(auth.user_id.to_string()),
                Some(key.clone()),
                Some(value.clone()),
            ],
        )
        .await?;
    }
    util::exec(
        &mut conn,
        "DELETE FROM ai_memory_suggestion \
         WHERE id::text = $1 AND user_id = CAST($2 AS bigint) AND tenant_id = $3",
        &[
            Some(id.to_string()),
            Some(auth.user_id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    Ok(Json(ApiEnvelope::ok(
        json!({ "accepted": true, "id": id, "memoryKey": key, "memoryValue": value }),
    )))
}

async fn trial_set_status(
    state: &AppState,
    auth: &AuthContext,
    id: &str,
    status: &str,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let sql = "UPDATE ai_quality_trial SET status = $1, updated_at = NOW() \
               WHERE run_id::text = $2 AND tenant_id = $3 \
               RETURNING row_to_json(ai_quality_trial)::text";
    let row = util::one(
        &mut conn,
        sql,
        &[
            Some(status.to_string()),
            Some(id.to_string()),
            Some(auth.tenant_id.clone()),
        ],
    )
    .await?;
    match row {
        Some(v) => Ok(Json(ApiEnvelope::ok(
            json!({ "saved": true, "id": id, "status": status, "record": v }),
        ))),
        None => Err(ApiError(AppError::NotFound("trial not found".into()))),
    }
}

async fn mcp_tool_set_enabled(
    state: &AppState,
    id: &str,
    enabled: bool,
) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let sql = "UPDATE int_mcp_tool SET enabled = CAST($1 AS boolean) \
               WHERE id::text = $2 RETURNING row_to_json(int_mcp_tool)::text";
    let row = util::one(
        &mut conn,
        sql,
        &[Some(enabled.to_string()), Some(id.to_string())],
    )
    .await?;
    match row {
        Some(v) => Ok(Json(ApiEnvelope::ok(
            json!({ "saved": true, "id": id, "enabled": enabled, "record": v }),
        ))),
        None => Err(ApiError(AppError::NotFound("tool not found".into()))),
    }
}

async fn online_list(
    state: &AppState,
    auth: &AuthContext,
    query: &str,
) -> ApiResult<Value> {
    let qp = parse_query(query);
    let kw = qp
        .get("keyword")
        .or_else(|| qp.get("kw"))
        .or_else(|| qp.get("userName"))
        .map(|s| s.to_lowercase());
    let page: i64 = qp
        .get("pageNum")
        .or_else(|| qp.get("current"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(1)
        .max(1);
    let size: i64 = qp
        .get("pageSize")
        .or_else(|| qp.get("size"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(50)
        .clamp(1, 500);
    let mut sessions: Vec<Value> = state
        .cache
        .list_sessions()
        .into_iter()
        .filter(|item| item.tenant_id == auth.tenant_id)
        .filter(|item| match &kw {
            None => true,
            Some(keyword) => {
                item.username.to_lowercase().contains(keyword)
                    || item.ip.to_lowercase().contains(keyword)
                    || item.jti.to_lowercase().contains(keyword)
            }
        })
        .map(|item| {
            json!({
                "session_id": item.jti,
                "user_id": item.user_id,
                "user_name": item.username,
                "tenant_id": item.tenant_id,
                "ipaddr": item.ip,
                "login_time": item.login_time,
                "last_seen": item.last_seen,
                "expire_at": chrono::DateTime::from_timestamp(item.exp, 0)
                    .map(|value| value.to_rfc3339())
                    .unwrap_or_default(),
            })
        })
        .collect();
    let total = sessions.len() as i64;
    let offset = ((page - 1) * size) as usize;
    sessions = sessions
        .into_iter()
        .skip(offset)
        .take(size as usize)
        .collect();
    Ok(Json(ApiEnvelope::ok(json!({
        "items": sessions,
        "total": total,
        "pageNum": page,
        "pageSize": size,
    }))))
}

async fn online_kick(state: &AppState, auth: &AuthContext, token_id: &str) -> ApiResult<Value> {
    let session = state
        .cache
        .list_sessions()
        .into_iter()
        .find(|item| item.jti == token_id);
    let session = match session {
        Some(s) if s.tenant_id == auth.tenant_id => s,
        _ => return Err(ApiError(AppError::NotFound("session not found".into()))),
    };
    state.cache.remove_session(token_id);
    let ttl = (session.exp - chrono::Utc::now().timestamp()).max(1) as u64;
    state.cache.revoke(token_id, ttl);
    Ok(Json(ApiEnvelope::ok(
        json!({ "deleted": 1, "sessionId": token_id }),
    )))
}

async fn role_menu_tree(state: &AppState, role_id: &str) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let ids_rows = util::rows(
        &mut conn,
        "SELECT row_to_json(t)::text FROM (SELECT menu_id FROM sys_role_menu WHERE role_id::text = $1) t",
        &[Some(role_id.to_string())],
    )
    .await?;
    let checked: Vec<Value> = ids_rows
        .iter()
        .filter_map(|r| r.get("menu_id").cloned())
        .collect();
    let ids_csv = checked
        .iter()
        .map(|v| match v {
            Value::Number(n) => n.to_string(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(",");
    let menus = if ids_csv.is_empty() {
        Vec::new()
    } else {
        util::rows(
            &mut conn,
            "SELECT row_to_json(x)::text FROM sys_menu x \
             WHERE menu_id::text = ANY(string_to_array($1, ',')) ORDER BY parent_id, order_num",
            &[Some(ids_csv)],
        )
        .await?
    };
    Ok(Json(ApiEnvelope::ok(
        json!({ "menus": menus, "checkedKeys": checked }),
    )))
}

async fn tenant_package_menu_tree(state: &AppState, pkg_id: &str) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let menu_ids = util::scalar(
        &mut conn,
        "SELECT COALESCE(menu_ids, '')::text FROM sys_tenant_package WHERE package_id::text = $1",
        &[Some(pkg_id.to_string())],
    )
    .await?
    .unwrap_or_default();
    let cleaned: String = menu_ids
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == ',' || *c == ' ')
        .collect();
    let mut checked: Vec<Value> = Vec::new();
    for part in cleaned.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        match p.parse::<i64>() {
            Ok(n) => checked.push(json!(n)),
            Err(_) => checked.push(json!(p)),
        }
    }
    let menus = if cleaned.trim().is_empty() {
        Vec::new()
    } else {
        util::rows(
            &mut conn,
            "SELECT row_to_json(x)::text FROM sys_menu x \
             WHERE menu_id::text = ANY(string_to_array($1, ',')) ORDER BY parent_id, order_num",
            &[Some(cleaned)],
        )
        .await?
    };
    Ok(Json(ApiEnvelope::ok(
        json!({ "menus": menus, "checkedKeys": checked }),
    )))
}

async fn area_subtree_ids(state: &AppState, auth: &AuthContext, area_id: &str) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let sql = "WITH RECURSIVE t(area_id) AS ( \
        SELECT area_id FROM sys_dic_area WHERE tenant_id = $1 AND area_id::text = $2 \
        UNION ALL \
        SELECT c.area_id FROM sys_dic_area c JOIN t ON c.parent_area_id = t.area_id \
        WHERE c.tenant_id = $1) \
        SELECT COALESCE(json_agg(area_id), '[]'::json)::text FROM t";
    let text = util::scalar(
        &mut conn,
        sql,
        &[Some(auth.tenant_id.clone()), Some(area_id.to_string())],
    )
    .await?;
    let arr: Value = text
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!([]));
    Ok(Json(ApiEnvelope::ok(arr)))
}

async fn area_list_exclude(state: &AppState, auth: &AuthContext, area_id: &str) -> ApiResult<Value> {
    let mut conn = state.pool.acquire().await.map_err(ApiError::from)?;
    let sql = "SELECT row_to_json(x)::text FROM sys_dic_area x \
        WHERE x.tenant_id = $1 AND x.del_flag = '0' AND x.area_id NOT IN ( \
            WITH RECURSIVE t(area_id) AS ( \
                SELECT area_id FROM sys_dic_area WHERE tenant_id = $1 AND area_id::text = $2 \
                UNION ALL \
                SELECT c.area_id FROM sys_dic_area c JOIN t ON c.parent_area_id = t.area_id \
                WHERE c.tenant_id = $1) \
            SELECT area_id FROM t) \
        ORDER BY x.pkid DESC LIMIT 1000";
    let rows = util::rows(
        &mut conn,
        sql,
        &[Some(auth.tenant_id.clone()), Some(area_id.to_string())],
    )
    .await?;
    let total = rows.len();
    Ok(Json(ApiEnvelope::ok(json!({ "items": rows, "total": total }))))
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(url_decode(k), url_decode(v));
    }
    map
}

fn url_decode(s: &str) -> String {
    let replaced = s.replace('+', " ");
    let bytes = replaced.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}