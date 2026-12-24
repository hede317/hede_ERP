pub mod bill;
pub mod bd_master;
pub mod dashboard;
pub mod fin;
pub mod po;
pub mod prd_ext;
pub mod pu;
pub mod sch;
pub mod so;
pub mod bd_engineering;
pub mod bd_report;
pub mod bpmn;
pub mod mes_ext;
pub mod more_ext;
pub mod day7_docs;
pub mod day7_extra;
pub mod finance;
pub mod finance_day8;
pub mod finance_docs;
pub mod finance_extra;
pub mod material;
pub mod options;
pub mod production;
pub mod outbox;
pub mod production_docs;
pub mod production_exec;
pub mod production_planning;
pub mod production_subcontract;
pub mod production_work;
pub mod production_extra;
pub mod system_docs;
pub mod system_extra;
pub mod purchase;
pub mod purchase_docs;
pub mod report_extra;
pub mod requisition;
pub mod sales_docs;
pub mod schedule_mes;
pub mod sales_extra;
pub mod sales_order;
pub mod util;
pub mod warehouse;
pub mod warehouse_day8;
pub mod warehouse_docs;
pub mod warehouse_extra;
pub mod wm_master;
pub mod wm_batch;
pub mod wm_ops;
pub mod wm_pda;
pub mod wm_prod;
pub mod wm_recv;
pub mod wm_stockx;
pub mod wm_miscdocs;
pub mod wm_salesdocs;
pub mod wm_trace;
pub mod wm_certified;
pub mod wm_subcontract;

use axum::routing::{get, post, put};
use axum::Router;

use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/bd/material/list", get(material::list))
        .route(
            "/bd/material/{material_id}",
            get(material::get).delete(material::remove),
        )
        .route("/bd/material", post(material::create).put(material::update))
        // ==================== Day 34 / Batch AD-1：物料追溯 ====================
        .route("/wm/trace/batch/{batchId}", get(crate::admin::trace_batch))
        .route("/wm/trace/identity/{identityId}", get(crate::admin::trace_identity))
        .route("/wm/trace/material/{materialId}", get(crate::admin::trace_material))
        .route("/wm/trace/recall", get(crate::admin::trace_recall))
        .route("/wm/trace/where-used/{identityId}", get(crate::admin::trace_where_used))
        // ==================== Day 33 / Batch H-1：erp/sch 排班考勤 ====================
        .route("/sch/plan/list", get(sch::plan_list))
        .route("/sch/plan/export", post(sch::plan_export))
        .route("/sch/plan/{planId}/close", post(sch::plan_close))
        .route("/sch/plan/{planId}/freeze-future", post(sch::plan_freeze_future))
        .route("/sch/plan/{planId}/matrix", get(sch::plan_matrix_get).put(sch::plan_matrix_put))
        .route("/sch/plan/{planId}/preview", post(sch::plan_preview))
        .route("/sch/plan/{planId}/publish", post(sch::plan_publish))
        .route("/sch/plan/{planId}", get(sch::plan_get).delete(sch::plan_remove))
        .route("/sch/plan", post(sch::plan_create).put(sch::plan_update))
        .route("/sch/worker/list", get(sch::worker_list))
        .route("/sch/worker/export", post(sch::worker_export))
        .route("/sch/worker/assignment/accounts", get(sch::worker_assignment_accounts))
        .route("/sch/worker/assignment/departments", get(sch::worker_assignment_departments))
        .route("/sch/worker/assignment/workshops", get(sch::worker_assignment_workshops))
        .route("/sch/worker/built-user-ids", get(sch::worker_built_user_ids))
        .route("/sch/worker/roster-options", get(sch::worker_roster_options))
        .route("/sch/worker/{workerId}/certificates", post(sch::worker_certificates))
        .route("/sch/worker/{workerId}/qualifications", get(sch::worker_qualifications))
        .route("/sch/worker/{workerId}", get(sch::worker_get).delete(sch::worker_remove))
        .route("/sch/worker", post(sch::worker_create).put(sch::worker_update))
        .route("/sch/attendance/list", get(sch::attendance_list))
        .route("/sch/attendance/export", post(sch::attendance_export))
        .route("/sch/attendance/calendar", get(sch::attendance_calendar))
        .route("/sch/attendance/face-photo/{ossId}", get(sch::attendance_face_photo))
        .route("/sch/attendance/{attendanceId}/face/mark-pass", put(sch::attendance_face_mark_pass))
        .route("/sch/attendance/{attendanceId}/face/mark-proxy", put(sch::attendance_face_mark_proxy))
        .route("/sch/attendance/{attendanceId}", get(sch::attendance_get).delete(sch::attendance_remove))
        .route("/sch/attendance", post(sch::attendance_create).put(sch::attendance_update))
        .route("/sch/employeeSchedule/list", get(sch::emp_schedule_list))
        .route("/sch/employeeSchedule/export", post(sch::emp_schedule_export))
        .route("/sch/employeeSchedule/calendar", get(sch::emp_schedule_calendar))
        .route("/sch/employeeSchedule/generate", post(sch::emp_schedule_generate))
        .route("/sch/employeeSchedule/{scheduleId}", get(sch::emp_schedule_get).delete(sch::emp_schedule_remove))
        .route("/sch/employeeSchedule", post(sch::emp_schedule_create).put(sch::emp_schedule_update))
        .route("/sch/holiday/list", get(sch::holiday_list))
        .route("/sch/holiday/export", post(sch::holiday_export))
        .route("/sch/holiday/batch", post(sch::holiday_batch))
        .route("/sch/holiday/batch-preview", post(sch::holiday_batch_preview))
        .route("/sch/holiday/{holidayId}", get(sch::holiday_get).delete(sch::holiday_remove))
        .route("/sch/holiday", post(sch::holiday_create).put(sch::holiday_update))
        .route("/sch/punchRule/list", get(sch::punch_rule_list))
        .route("/sch/punchRule/export", post(sch::punch_rule_export))
        .route("/sch/punchRule/preview", post(sch::punch_rule_preview))
        .route("/sch/punchRule/{ruleId}", get(sch::punch_rule_get).delete(sch::punch_rule_remove))
        .route("/sch/punchRule", post(sch::punch_rule_create).put(sch::punch_rule_update))
        .route("/sch/team/list", get(sch::team_list))
        .route("/sch/team/export", post(sch::team_export))
        .route("/sch/team/{teamId}/overlap", get(sch::team_overlap))
        .route("/sch/team/{teamId}", get(sch::team_get).delete(sch::team_remove))
        .route("/sch/team", post(sch::team_create).put(sch::team_update))
        .route("/sch/planteam/list", get(sch::plan_team_list))
        .route("/sch/planteam/export", post(sch::plan_team_export))
        .route("/sch/planteam/{recordId}", get(sch::plan_team_get).delete(sch::plan_team_remove))
        .route("/sch/planteam", post(sch::plan_team_create).put(sch::plan_team_update))
        .route("/sch/shift/list", get(sch::shift_list))
        .route("/sch/shift/export", post(sch::shift_export))
        .route("/sch/shift/{shiftId}", get(sch::shift_get).delete(sch::shift_remove))
        .route("/sch/shift", post(sch::shift_create).put(sch::shift_update))
        .route("/sch/teamSchedule/list", get(sch::team_schedule_list))
        .route("/sch/teamSchedule/export", post(sch::team_schedule_export))
        .route("/sch/teamSchedule/{teamScheduleId}", get(sch::team_schedule_get).delete(sch::team_schedule_remove))
        .route("/sch/teamSchedule", post(sch::team_schedule_create).put(sch::team_schedule_update))
        .route("/sch/apply/leave", post(sch::apply_leave))
        .route("/sch/apply/list", get(sch::apply_list))
        .route("/sch/apply/outdoor", post(sch::apply_outdoor))
        .route("/sch/apply/supplement", post(sch::apply_supplement))
        .route("/sch/apply/{type}/{id}/retry", post(sch::apply_retry))
        // ==================== Day 31 / Batch P-6：erp/prd 剩余排程/补料/报表 41 接口 ====================
        .route("/prd/schedule/list", get(prd_ext::schedule_list))
        .route("/prd/schedule/gantt/{planId}", get(prd_ext::schedule_gantt))
        .route("/prd/schedule/task/{planId}", get(prd_ext::schedule_tasks_by_plan))
        .route("/prd/schedule/publish/{planId}", put(prd_ext::schedule_publish))
        .route("/prd/schedule/run", post(prd_ext::schedule_run))
        .route("/prd/schedule/{planIds}", axum::routing::delete(prd_ext::schedule_remove))
        .route("/prd/schedule/v2/capabilities", get(prd_ext::schedule_v2_capabilities_get).put(prd_ext::schedule_v2_capabilities_put))
        .route("/prd/schedule/v2/facts/certificates", get(prd_ext::schedule_v2_facts_certificates))
        .route("/prd/schedule/v2/facts/config", get(prd_ext::schedule_v2_facts_config))
        .route("/prd/schedule/v2/facts/resources", get(prd_ext::schedule_v2_facts_resources))
        .route("/prd/schedule/v2/facts/steps", get(prd_ext::schedule_v2_facts_steps))
        .route("/prd/schedule/v2/list", get(prd_ext::schedule_v2_list))
        .route("/prd/schedule/v2/policies", get(prd_ext::schedule_v2_policies_get).put(prd_ext::schedule_v2_policies_put))
        .route("/prd/schedule/v2/published/tasks", get(prd_ext::schedule_v2_published_tasks))
        .route("/prd/schedule/v2/run", post(prd_ext::schedule_v2_run))
        .route("/prd/schedule/v2/windows", get(prd_ext::schedule_v2_windows_get).put(prd_ext::schedule_v2_windows_put))
        .route("/prd/schedule/v2/{id}/compare", get(prd_ext::schedule_v2_compare))
        .route("/prd/schedule/v2/{id}/gantt", get(prd_ext::schedule_v2_gantt))
        .route("/prd/schedule/v2/{id}/publish", post(prd_ext::schedule_v2_publish))
        .route("/prd/schedule/v2/{id}/validate", post(prd_ext::schedule_v2_validate))
        .route("/prd/schedule/v2/{id}", get(prd_ext::schedule_v2_get))
        .route("/prd/shortage/predict", get(prd_ext::shortage_predict))
        .route("/prd/shortage/predict/refresh", get(prd_ext::shortage_refresh))
        .route("/prd/work/{woId}/material-supplements/candidates", get(prd_ext::material_supplements_candidates))
        .route("/prd/work/{woId}/material-supplements/return-sources", get(prd_ext::material_supplements_return_sources))
        .route("/prd/work/{woId}/material-supplements/warehouses", get(prd_ext::material_supplements_warehouses))
        .route("/prd/work/{woId}/material-supplements/{supplementId}/withdraw", post(prd_ext::material_supplements_withdraw))
        .route("/prd/work/{woId}/material-supplements", get(prd_ext::material_supplements_list).post(prd_ext::material_supplements_create))
        .route("/prd/work/{woId}/supplements/{requestId}/approve", post(prd_ext::work_supplements_approve))
        .route("/prd/work/{woId}/supplements/{requestId}/cancel", post(prd_ext::work_supplements_cancel))
        .route("/prd/work/{woId}/supplements/{requestId}", get(prd_ext::work_supplements_get))
        .route("/prd/work/{woId}/supplements", get(prd_ext::work_supplements_list).post(prd_ext::work_supplements_create))
        .route("/prd/work/tracking-policy/adopt", post(prd_ext::policy_adopt))
        .route("/prd/work/tracking-policy/preview/{woId}", get(prd_ext::policy_preview))
        .route("/prd/report/completionRate", get(prd_ext::production_completion_rate))
        .route("/prd/report/efficiency", get(prd_ext::production_efficiency))
        // ==================== Day 30 / Batch S-1：erp/so 销售全量原版路径 ====================
        .route("/so/orderheader/export", post(so::so_order_export))
        .route("/so/orderheader/fulfill/{soId}", put(so::so_order_fulfill))
        .route("/so/orderheader/resolvePrice", get(so::so_order_resolve_price))
        .route("/so/orderheader/resolvePriceDetails", get(so::so_order_resolve_price_details))
        .route("/so/orderheader/{soId}/proc", get(so::so_order_proc))
        .route("/so/orderheader/{soId}/submit", post(so::so_order_submit))
        .route("/so/customerOrder/list", get(so::so_customer_order_list))
        .route("/so/customerOrder/export", post(so::so_customer_order_export))
        .route("/so/customerOrder/{id}", get(so::so_customer_order_get).delete(so::so_customer_order_remove))
        .route("/so/customerOrder", post(so::so_customer_order_create).put(so::so_customer_order_update))
        .route("/so/quotation/list", get(so::so_quotation_list))
        .route("/so/quotation/export", post(so::so_quotation_export))
        .route("/so/quotation/confirm/{quotationId}", put(so::so_quotation_confirm))
        .route("/so/quotation/convertToOrder/{quotationId}", post(so::so_quotation_convert))
        .route("/so/quotation/{quotationId}", get(so::so_quotation_get).delete(so::so_quotation_remove))
        .route("/so/quotation", post(so::so_quotation_create).put(so::so_quotation_update))
        .route("/so/contract/list", get(so::so_contract_list))
        .route("/so/contract/export", post(so::so_contract_export))
        .route("/so/contract/submit", post(so::so_contract_submit))
        .route("/so/contract/terminate", post(so::so_contract_terminate))
        .route("/so/contract/procInsId/{contractIdStr}", get(so::so_contract_proc))
        .route("/so/contract/{id}", get(so::so_contract_get).delete(so::so_contract_remove))
        .route("/so/contract", post(so::so_contract_create).put(so::so_contract_update))
        .route("/so/price-list/list", get(so::so_price_list_list))
        .route("/so/price-list/export", post(so::so_price_list_export))
        .route("/so/price-list/{id}", get(so::so_price_list_get).delete(so::so_price_list_remove))
        .route("/so/price-list", post(so::so_price_list_create).put(so::so_price_list_update))
        .route("/so/return/list", get(so::so_return_list))
        .route("/so/return/export", post(so::so_return_export))
        .route("/so/return/source-outs", get(so::so_return_source_outs))
        .route("/so/return/source-outs/sn", get(so::so_return_source_sn))
        .route("/so/return/confirm/{returnId}", put(so::so_return_confirm))
        .route("/so/return/execute/{returnId}", put(so::so_return_execute))
        .route("/so/return/{returnId}/proc", get(so::so_return_proc))
        .route("/so/return/{returnId}/submit", post(so::so_return_submit))
        .route("/so/return/{returnId}", get(so::so_return_get).delete(so::so_return_remove))
        .route("/so/return", post(so::so_return_create).put(so::so_return_update))
        .route("/so/invoice/list", get(so::so_invoice_list))
        .route("/so/invoice/export", post(so::so_invoice_export))
        .route("/so/invoice/cancel/{id}", put(so::so_invoice_cancel))
        .route("/so/invoice/verify/{id}", put(so::so_invoice_verify))
        .route("/so/invoice/redFlush/{id}", put(so::so_invoice_red_flush))
        .route("/so/invoice/draft-from-order/{soId}", post(so::so_invoice_draft_from_order))
        .route("/so/invoice/{invoiceId}/proc", get(so::so_invoice_proc))
        .route("/so/invoice/{invoiceId}/submit", post(so::so_invoice_submit))
        .route("/so/invoice/{id}", get(so::so_invoice_get).delete(so::so_invoice_remove))
        .route("/so/invoice", post(so::so_invoice_create).put(so::so_invoice_update))
        .route("/so/report/customerRanking", get(so::so_report_customer_ranking))
        .route("/so/report/execution", get(so::so_report_execution))
        .route("/so/pricing/resolve", get(so::so_pricing_resolve))
        // ==================== Day 29 / Batch F-1：erp/fin 财务全量原版路径 ====================
        // GL 科目
        .route("/fin/gl/account/list", get(fin::gl_account_list))
        .route("/fin/gl/account/leaf", get(fin::gl_account_leaf))
        .route("/fin/gl/account/{accountId}", get(fin::gl_account_get).delete(fin::gl_account_remove))
        .route("/fin/gl/account", post(fin::gl_account_create).put(fin::gl_account_update))
        // GL 凭证
        .route("/fin/gl/voucher/list", get(fin::gl_voucher_list))
        .route("/fin/gl/voucher/export", post(fin::gl_voucher_export))
        .route("/fin/gl/voucher/cancel/{voucherId}", put(fin::gl_voucher_cancel))
        .route("/fin/gl/voucher/post/{voucherId}", put(fin::gl_voucher_post))
        .route("/fin/gl/voucher/unpost/{voucherId}", put(fin::gl_voucher_unpost))
        .route("/fin/gl/voucher/{voucherId}", get(fin::gl_voucher_get).delete(fin::gl_voucher_remove))
        .route("/fin/gl/voucher", post(fin::gl_voucher_create).put(fin::gl_voucher_update))
        // GL 期间
        .route("/fin/gl/period/list", get(fin::gl_period_list))
        .route("/fin/gl/period/close/{periodId}", put(fin::gl_period_close))
        .route("/fin/gl/period/lock/{periodId}", put(fin::gl_period_lock))
        .route("/fin/gl/period/reopen/{periodId}", put(fin::gl_period_reopen))
        .route("/fin/gl/period/generateYear/{fiscalYear}", post(fin::gl_period_generate_year))
        .route("/fin/gl/period/{periodId}", get(fin::gl_period_get))
        // GL 汇率
        .route("/fin/gl/currency/list", get(fin::gl_rate_list))
        .route("/fin/gl/currency/official/preview", post(fin::gl_official_preview))
        .route("/fin/gl/currency/official/apply", post(fin::gl_official_apply))
        .route("/fin/gl/currency/{rateId}", get(fin::gl_rate_get).delete(fin::gl_rate_remove))
        .route("/fin/gl/currency", post(fin::gl_rate_create).put(fin::gl_rate_update))
        // GL 报表
        .route("/fin/gl/report/trialBalance", get(fin::gl_report_trial_balance))
        // 财务报表
        .route("/fin/report/balance", get(fin::fin_report_balance))
        .route("/fin/report/cashFlow", get(fin::fin_report_cash_flow))
        .route("/fin/report/income", get(fin::fin_report_income))
        .route("/fin/report/itemConfig", get(fin::fin_report_item_config_get).post(fin::fin_report_item_config_save))
        .route("/fin/report/itemConfig/{itemIds}", axum::routing::delete(fin::fin_report_item_config_delete))
        // 固定资产分类
        .route("/fin/fa/category/list", get(fin::fa_category_list))
        .route("/fin/fa/category/all", get(fin::fa_category_all))
        .route("/fin/fa/category/{categoryId}", get(fin::fa_category_get).delete(fin::fa_category_remove))
        .route("/fin/fa/category", post(fin::fa_category_create).put(fin::fa_category_update))
        // 固定资产卡片
        .route("/fin/fa/asset/list", get(fin::fa_asset_list))
        .route("/fin/fa/asset/activate/{assetId}", put(fin::fa_asset_activate))
        .route("/fin/fa/asset/adjustValue", put(fin::fa_asset_adjust_value))
        .route("/fin/fa/asset/{assetId}", get(fin::fa_asset_get).delete(fin::fa_asset_remove))
        .route("/fin/fa/asset", post(fin::fa_asset_create).put(fin::fa_asset_update))
        // 折旧 / 处置
        .route("/fin/fa/depreciation/list", get(fin::fa_depreciation_list))
        .route("/fin/fa/depreciation/plan", get(fin::fa_depreciation_plan))
        .route("/fin/fa/depreciation/run", post(fin::fa_depreciation_run))
        .route("/fin/fa/disposal/list", get(fin::fa_disposal_list))
        .route("/fin/fa/disposal", post(fin::fa_disposal_create))
        // 收款
        .route("/fin/arap/receipt/list", get(fin::fin_receipt_list))
        .route("/fin/arap/receipt/export", post(fin::fin_receipt_export))
        .route("/fin/arap/receipt/partner-options", get(fin::fin_receipt_partner_options))
        .route("/fin/arap/receipt/cancel/{receiptId}", put(fin::fin_receipt_cancel))
        .route("/fin/arap/receipt/confirm/{receiptId}", put(fin::fin_receipt_confirm))
        .route("/fin/arap/receipt/{receiptId}", get(fin::fin_receipt_get).delete(fin::fin_receipt_remove))
        .route("/fin/arap/receipt", post(fin::fin_receipt_create).put(fin::fin_receipt_update))
        // 结算
        .route("/fin/arap/settlement/list", get(fin::fin_settlement_list))
        .route("/fin/arap/settlement/openItems", get(fin::fin_settlement_open_items))
        .route("/fin/arap/settlement/red-offset-candidates", get(fin::fin_settlement_red_candidates))
        .route("/fin/arap/settlement/red-offset/{redInvoiceId}", post(fin::fin_settlement_red_offset))
        .route("/fin/arap/settlement/red-offset/{redInvoiceId}/returns", get(fin::fin_settlement_red_returns))
        .route("/fin/arap/settlement/settle", post(fin::fin_settlement_settle))
        .route("/fin/arap/settlement/unsettle/{settlementId}", post(fin::fin_settlement_unsettle))
        // 关账
        .route("/fin/closing/carryPnl", post(fin::fin_closing_carry_pnl))
        .route("/fin/closing/close", post(fin::fin_closing_close))
        .route("/fin/closing/logs", get(fin::fin_closing_logs))
        .route("/fin/closing/revaluate", post(fin::fin_closing_revaluate))
        .route("/fin/closing/steps", get(fin::fin_closing_steps))
        .route("/fin/closing/trialCheck", post(fin::fin_closing_trial_check))
        .route("/fin/closing/yearly", post(fin::fin_closing_yearly))
        // 成本 / ARAP / 支付回调
        .route("/fin/cost/list", get(fin::cost_list))
        .route("/fin/cost/postTx/{txId}", post(fin::cost_post_tx))
        .route("/fin/cost/provision/{periodName}", post(fin::cost_provision))
        .route("/fin/arap/report/openItems", get(fin::arap_open_items))
        .route("/fin/pay/mock/callback", post(fin::pay_mock_callback))
        // ==================== Day 28 / Batch P-5：erp/pu 采购全量原版路径 ====================
        // 采购订单
        .route("/pu/order/list", get(pu::pu_order_list))
        .route("/pu/order/export", post(pu::pu_order_export))
        .route("/pu/order/diff-report", get(pu::pu_order_diff_report))
        .route("/pu/order/direct", post(pu::pu_order_direct))
        .route("/pu/order/generate/{requisitionId}", get(pu::pu_order_generate))
        .route("/pu/order/receive/{orderId}", post(pu::pu_order_receive))
        .route("/pu/order/{orderId}/lines", get(pu::pu_order_lines))
        .route("/pu/order/{orderId}/proc", get(pu::pu_order_proc))
        .route("/pu/order/{orderId}/submit", post(pu::pu_order_submit))
        .route("/pu/order/cancel/{orderId}", put(pu::pu_order_cancel))
        .route("/pu/order/close/{orderId}", put(pu::pu_order_close))
        .route("/pu/order/{orderId}", get(pu::pu_order_get).delete(pu::pu_order_remove))
        .route("/pu/order", post(pu::pu_order_create).put(pu::pu_order_update))
        .route("/pu/orderLine/{lineId}/closeShortReceive", put(pu::pu_order_line_close_short))
        .route("/pu/orderLine/{lineId}/confirmOverReceive", put(pu::pu_order_line_confirm_over))
        // 采购申请
        .route("/pu/requisition/list", get(pu::pu_requisition_list))
        .route("/pu/requisition/export", post(pu::pu_requisition_export))
        .route("/pu/requisition/generate-from-low-stock", post(pu::pu_requisition_generate_low_stock))
        .route("/pu/requisition/cancel/{requisitionId}", put(pu::pu_requisition_cancel))
        .route("/pu/requisition/close/{requisitionId}", put(pu::pu_requisition_close))
        .route("/pu/requisition/convert/{requisitionId}", put(pu::pu_requisition_convert))
        .route("/pu/requisition/{requisitionId}/proc", get(pu::pu_requisition_proc))
        .route("/pu/requisition/{requisitionId}/submit", post(pu::pu_requisition_submit))
        .route("/pu/requisition/{requisitionId}", get(pu::pu_requisition_get).delete(pu::pu_requisition_remove))
        .route("/pu/requisition", post(pu::pu_requisition_create).put(pu::pu_requisition_update))
        // 采购合同
        .route("/pu/contract/list", get(pu::pu_contract_list))
        .route("/pu/contract/export", post(pu::pu_contract_export))
        .route("/pu/contract/approval-templates", get(pu::pu_contract_templates))
        .route("/pu/contract/submit", post(pu::pu_contract_submit))
        .route("/pu/contract/createOrder/{contractId}", post(pu::pu_contract_create_order))
        .route("/pu/contract/procInsId/{contractIdStr}", get(pu::pu_contract_proc))
        .route("/pu/contract/{id}", get(pu::pu_contract_get).delete(pu::pu_contract_remove))
        .route("/pu/contract", post(pu::pu_contract_create).put(pu::pu_contract_update))
        // 采购发票
        .route("/pu/invoice/list", get(pu::pu_invoice_list))
        .route("/pu/invoice/export", post(pu::pu_invoice_export))
        .route("/pu/invoice/generateFromPo/{poId}", post(pu::pu_invoice_generate_from_po))
        .route("/pu/invoice/generateFromReceipts", post(pu::pu_invoice_generate_from_receipts))
        .route("/pu/invoice/receipt-candidates", get(pu::pu_invoice_receipt_candidates))
        .route("/pu/invoice/match/{id}", get(pu::pu_invoice_match))
        .route("/pu/invoice/quantity-reconciliation/{id}", post(pu::pu_invoice_reconciliation))
        .route("/pu/invoice/receipt-source-backfill/{id}", post(pu::pu_invoice_receipt_backfill))
        .route("/pu/invoice/vendor-billing/{vendorId}", get(pu::pu_invoice_vendor_billing))
        .route("/pu/invoice/cancel/{id}", put(pu::pu_invoice_cancel))
        .route("/pu/invoice/certify/{id}", put(pu::pu_invoice_certify))
        .route("/pu/invoice/deduct/{id}", put(pu::pu_invoice_deduct))
        .route("/pu/invoice/receive/{id}", put(pu::pu_invoice_receive))
        .route("/pu/invoice/redFlush/{id}", put(pu::pu_invoice_red_flush))
        .route("/pu/invoice/verify/{id}", put(pu::pu_invoice_verify))
        .route("/pu/invoice/{id}", get(pu::pu_invoice_get).delete(pu::pu_invoice_remove))
        .route("/pu/invoice", post(pu::pu_invoice_create).put(pu::pu_invoice_update))
        // 采购退货
        .route("/pu/return/list", get(pu::pu_return_list))
        .route("/pu/return/export", post(pu::pu_return_export))
        .route("/pu/return/sources", get(pu::pu_return_sources))
        .route("/pu/return/sources/{orderId}", get(pu::pu_return_sources_detail))
        .route("/pu/return/{orderId}/receipts", get(pu::pu_return_receipts))
        .route("/pu/return/{returnId}/proc", get(pu::pu_return_proc))
        .route("/pu/return/{returnId}/submit", post(pu::pu_return_submit))
        .route("/pu/return/confirm/{returnId}", put(pu::pu_return_confirm))
        .route("/pu/return/execute/{returnId}", put(pu::pu_return_execute))
        .route("/pu/return/erp/pu/order/certified/sales", get(pu::pu_return_sales_stub))
        .route("/pu/return/{returnId}", get(pu::pu_return_get).delete(pu::pu_return_remove))
        .route("/pu/return", post(pu::pu_return_create).put(pu::pu_return_update))
        // 供应商评价
        .route("/pu/vendor-evaluation/list", get(pu::pu_evaluation_list))
        .route("/pu/vendor-evaluation/export", post(pu::pu_evaluation_export))
        .route("/pu/vendor-evaluation/calculate-all", post(pu::pu_evaluation_calculate_all))
        .route("/pu/vendor-evaluation/calculate/{vendorId}", post(pu::pu_evaluation_calculate))
        .route("/pu/vendor-evaluation/distribution", get(pu::pu_evaluation_distribution))
        .route("/pu/vendor-evaluation/trend/{vendorId}", get(pu::pu_evaluation_trend))
        .route("/pu/vendor-evaluation/{evaluationId}", get(pu::pu_evaluation_get).delete(pu::pu_evaluation_remove))
        .route("/pu/vendor-evaluation", post(pu::pu_evaluation_create).put(pu::pu_evaluation_update))
        // 采购报表
        .route("/pu/report/deliveryRate", get(pu::pu_report_delivery_rate))
        .route("/pu/report/deliveryRate/export", post(pu::pu_report_delivery_export))
        .route("/pu/report/execution", get(pu::pu_report_execution))
        // 认证采购
        .route("/pu/requisition/certified", post(pu::pu_certified_requisition_create))
        .route("/pu/requisition/certified/context", get(pu::pu_certified_requisition_context))
        .route("/pu/requisition/certified/low-stock", post(pu::pu_certified_requisition_low_stock))
        .route("/pu/requisition/certified/mrp", post(pu::pu_certified_requisition_mrp))
        .route("/pu/requisition/certified/workflow-context", get(pu::pu_certified_requisition_workflow_context))
        .route("/pu/requisition/certified/{id}/approve", post(pu::pu_certified_requisition_approve))
        .route("/pu/requisition/certified/{id}/cancel", post(pu::pu_certified_requisition_cancel))
        .route("/pu/requisition/certified/{id}/close", post(pu::pu_certified_requisition_close))
        .route("/pu/requisition/certified/{id}/convert", post(pu::pu_certified_requisition_convert))
        .route("/pu/order/certified/workflow-context", get(pu::pu_certified_order_workflow_context))
        .route("/pu/order/certified/{id}/workflow-detail", get(pu::pu_certified_order_detail))
        .route("/pu/order/certified/{id}/approve", post(pu::pu_certified_order_approve))
        .route("/pu/order/certified/{id}/cancel", post(pu::pu_certified_order_cancel))
        .route("/pu/order/certified/{id}/close", post(pu::pu_certified_order_close))
        .route("/pu/order/certified/{id}/terms", post(pu::pu_certified_order_terms))
        .route("/pu/order/certified/{id}/terms/reconcile", post(pu::pu_certified_order_terms_reconcile))
        .route("/pu/order/certified/{id}/terms/{quoteId}/confirm", post(pu::pu_certified_order_terms_confirm))
        // 销售采购联动
        .route("/pu/order/certified/sales/allocations/{allocationId}/close", post(pu::pu_sales_allocation_close))
        .route("/pu/order/certified/sales/{id}/allocations", get(pu::pu_sales_order_allocations))
        .route("/pu/requisition/certified/sales/convert", post(pu::pu_sales_requisition_convert))
        .route("/pu/requisition/certified/sales/{id}/allocations", get(pu::pu_sales_requisition_allocations))
        .route("/so/orderheader/{soId}/procurement", get(pu::pu_sales_procurement))
        .route("/so/orderheader/{soId}/procurement/replenish", post(pu::pu_sales_procurement_replenish))
        .route("/pu/order/certified/sales/{id}/approve", post(pu::pu_sales_order_approve))
        .route("/pu/order/certified/sales/{id}/cancel", post(pu::pu_sales_order_cancel))
        .route("/pu/order/certified/sales/{id}/close", post(pu::pu_sales_order_close))
        .route("/pu/order/certified/sales/{id}/context", get(pu::pu_sales_order_context))
        .route("/pu/order/certified/sales/{id}/terms", post(pu::pu_sales_order_terms))
        .route("/pu/order/certified/sales/{id}/terms/confirm", post(pu::pu_sales_order_terms_confirm))
        // ---- Day 27 补充：erp/po 部门请购单 + erp/dashboard 首页统计 ----
        .route("/po/requisition/list", get(po::po_requisition_list))
        .route("/po/requisition/export", post(po::po_requisition_export))
        .route("/po/requisition/{id}", get(po::po_requisition_get).delete(po::po_requisition_remove))
        .route("/po/requisition", post(po::po_requisition_create).put(po::po_requisition_update))
        .route("/dashboard/stats", get(dashboard::stats))
        // ==================== Day 27 / Batch B-10：erp/bd 基础资料 1:1 复刻 ====================
        // 物料补充：导出 / 单位选项 / 编码重生成
        .route("/bd/material/export", post(bd_master::material_export))
        .route("/bd/material/unit-options", get(bd_master::material_unit_options))
        .route("/bd/material/{material_id}/regenerate-code", put(bd_master::material_regenerate_code))
        // 供应商
        .route("/bd/vendor/list", get(bd_master::vendor_list))
        .route("/bd/vendor/export", post(bd_master::vendor_export))
        .route("/bd/vendor/assignment/departments", get(bd_master::vendor_departments))
        .route("/bd/vendor/assignment/people", get(bd_master::vendor_people))
        .route("/bd/vendor/{id}/edit", get(bd_master::vendor_edit))
        .route("/bd/vendor/{id}", get(bd_master::vendor_get).delete(bd_master::vendor_remove))
        .route("/bd/vendor", post(bd_master::vendor_create).put(bd_master::vendor_update))
        // 客户
        .route("/bd/client/list", get(bd_master::client_list))
        .route("/bd/client/export", post(bd_master::client_export))
        .route("/bd/client/assignment/departments", get(bd_master::client_departments))
        .route("/bd/client/assignment/people", get(bd_master::client_people))
        .route("/bd/client/{id}/edit", get(bd_master::client_edit))
        .route("/bd/client/{id}", get(bd_master::client_get).delete(bd_master::client_remove))
        .route("/bd/client", post(bd_master::client_create).put(bd_master::client_update))
        // 物料分类
        .route("/bd/category/list", get(bd_master::category_list))
        .route("/bd/category/export", post(bd_master::category_export))
        .route("/bd/category/allChildrenIds/{ids}", get(bd_master::category_all_children))
        .route("/bd/category/list/exclude/{category_id}", get(bd_master::category_list_exclude))
        .route("/bd/category/{id}/move", put(bd_master::category_move))
        .route("/bd/category/{id}/status", put(bd_master::category_status))
        .route("/bd/category/{id}", get(bd_master::category_get).delete(bd_master::category_remove))
        .route("/bd/category", post(bd_master::category_create).put(bd_master::category_update))
        // 计量单位
        .route("/bd/measure/list", get(bd_master::uom_list))
        .route("/bd/measure/export", post(bd_master::uom_export))
        .route("/bd/measure/all", get(bd_master::uom_all))
        .route("/bd/measure/byPrimary/{primary_id}", get(bd_master::uom_by_primary))
        .route("/bd/measure/categories", get(bd_master::uom_categories))
        .route("/bd/measure/quantity-context", get(bd_master::measure_quantity_context))
        .route("/bd/measure/{id}/confirm-quantity", post(bd_master::uom_confirm_quantity))
        .route("/bd/measure/{id}", get(bd_master::uom_get).delete(bd_master::uom_remove))
        .route("/bd/measure", post(bd_master::uom_create).put(bd_master::uom_update))
        // 车间
        .route("/bd/workshop/list", get(bd_master::workshop_list))
        .route("/bd/workshop/export", post(bd_master::workshop_export))
        .route("/bd/workshop/assignment/departments", get(bd_master::workshop_departments))
        .route("/bd/workshop/assignment/managers", get(bd_master::workshop_managers))
        .route("/bd/workshop/{id}/edit", get(bd_master::workshop_edit))
        .route("/bd/workshop/{id}", get(bd_master::workshop_get).delete(bd_master::workshop_remove))
        .route("/bd/workshop", post(bd_master::workshop_create).put(bd_master::workshop_update))
        // 工位
        .route("/bd/workstation/list", get(bd_master::workstation_list))
        .route("/bd/workstation/export", post(bd_master::workstation_export))
        .route("/bd/workstation/workshop-options", get(bd_master::workstation_workshop_options))
        .route("/bd/workstation/{id}/edit", get(bd_master::workstation_edit))
        .route("/bd/workstation/{id}", get(bd_master::workstation_get).delete(bd_master::workstation_remove))
        .route("/bd/workstation", post(bd_master::workstation_create).put(bd_master::workstation_update))
        // 工序
        .route("/bd/process/list", get(bd_master::process_list))
        .route("/bd/process/export", post(bd_master::process_export))
        .route("/bd/process/{id}", get(bd_master::process_get).delete(bd_master::process_remove))
        .route("/bd/process", post(bd_master::process_create).put(bd_master::process_update))
        // 序列号规则
        .route("/bd/serial-number-rule/list", get(bd_master::serial_rule_list))
        .route("/bd/serial-number-rule/export", post(bd_master::serial_rule_export))
        .route("/bd/serial-number-rule/options", get(bd_master::serial_rule_options))
        .route("/bd/serial-number-rule/preview", post(bd_master::serial_rule_preview))
        .route("/bd/serial-number-rule/{id}/default", put(bd_master::serial_rule_default))
        .route("/bd/serial-number-rule/{id}", get(bd_master::serial_rule_get).delete(bd_master::serial_rule_remove))
        .route("/bd/serial-number-rule", post(bd_master::serial_rule_create).put(bd_master::serial_rule_update))
        // 分类属性
        .route("/bd/category-attr/list", get(bd_master::category_attr_list))
        .route("/bd/category-attr/{id}", get(bd_master::category_attr_get).delete(bd_master::category_attr_remove))
        .route("/bd/category-attr", post(bd_master::category_attr_create).put(bd_master::category_attr_update))
        // 物料供应商
        .route("/bd/materialVendor/list", get(bd_master::material_vendor_list))
        .route("/bd/materialVendor/export", post(bd_master::material_vendor_export))
        .route("/bd/materialVendor/options/materials", get(bd_master::material_vendor_options_materials))
        .route("/bd/materialVendor/options/vendors", get(bd_master::material_vendor_options_vendors))
        .route("/bd/materialVendor/{id}/confirm-terms", post(bd_master::material_vendor_confirm_terms))
        .route("/bd/materialVendor/{id}/terms-unit", get(bd_master::material_vendor_terms_unit))
        .route("/bd/materialVendor/{id}", get(bd_master::material_vendor_get).delete(bd_master::material_vendor_remove))
        .route("/bd/materialVendor", post(bd_master::material_vendor_create).put(bd_master::material_vendor_update))
        // 物料属性值
        .route(
            "/bd/material-attr-value/{material_id}",
            get(bd_master::material_attr_value_list)
                .post(bd_master::material_attr_value_save)
                .delete(bd_master::material_attr_value_remove),
        )
        // 物料供应商价格报表
        .route("/bd/materialVendor/report/priceComparison", get(bd_report::price_comparison))
        .route("/bd/materialVendor/report/priceRanking", get(bd_report::price_ranking))
        .route("/bd/materialVendor/report/priceTrend", get(bd_report::price_trend))
        .route("/bd/materialVendor/report/vendorMaterials", get(bd_report::vendor_materials))
        .route("/bd/materialVendor/report/export", post(bd_report::report_export))
        // BOM 主表
        .route("/bd/bom/list", get(bd_engineering::bom_list))
        .route("/bd/bom/export", post(bd_engineering::bom_export))
        .route("/bd/bom/compare", get(bd_engineering::bom_compare))
        .route("/bd/bom/children/{bom_id}", get(bd_engineering::bom_children))
        .route("/bd/bom/copy/{source_bom_id}", post(bd_engineering::bom_copy))
        .route("/bd/bom/costRollup/{bom_id}", get(bd_engineering::bom_cost_rollup))
        .route("/bd/bom/explode/{bom_id}", get(bd_engineering::bom_explode))
        .route("/bd/bom/indented/{bom_id}", get(bd_engineering::bom_indented))
        .route("/bd/bom/tree/{bom_id}", get(bd_engineering::bom_tree))
        .route("/bd/bom/verify/{bom_id}", get(bd_engineering::bom_verify))
        .route("/bd/bom/whereUsed/{material_id}", get(bd_engineering::bom_where_used))
        .route("/bd/bom/activateVersion/{bom_id}", put(bd_engineering::bom_activate_version))
        .route("/bd/bom/{id}", get(bd_engineering::bom_get).delete(bd_engineering::bom_remove))
        .route("/bd/bom", post(bd_engineering::bom_create).put(bd_engineering::bom_update))
        // BOM 明细
        .route("/bd/bom/detail/list", get(bd_engineering::bom_detail_list))
        .route("/bd/bom/detail/export", post(bd_engineering::bom_detail_export))
        .route("/bd/bom/detail/batch", post(bd_engineering::bom_detail_batch))
        .route("/bd/bom/detail/bom/{bom_id}", get(bd_engineering::bom_detail_by_bom))
        .route("/bd/bom/detail/{id}", get(bd_engineering::bom_detail_get).delete(bd_engineering::bom_detail_remove))
        .route("/bd/bom/detail", post(bd_engineering::bom_detail_create).put(bd_engineering::bom_detail_update))
        // BOM 替代料
        .route("/bd/bom/alternative/list/{detail_id}", get(bd_engineering::bom_alt_list_by_detail))
        .route("/bd/bom/alternative/bom/{bom_id}", get(bd_engineering::bom_alt_by_bom))
        .route("/bd/bom/alternative/available/{detail_id}", get(bd_engineering::bom_alt_available))
        .route("/bd/bom/alternative/batch", post(bd_engineering::bom_alt_batch))
        .route("/bd/bom/alternative/{ids}", axum::routing::delete(bd_engineering::bom_alt_remove))
        // 工艺路线
        .route("/bd/routing/list", get(bd_engineering::routing_list))
        .route("/bd/routing/export", post(bd_engineering::routing_export))
        .route("/bd/routing/checkCodeVersion", get(bd_engineering::routing_check_code_version))
        .route("/bd/routing/stepOptions", get(bd_engineering::routing_step_options))
        .route("/bd/routing/current/{material_id}", get(bd_engineering::routing_current))
        .route("/bd/routing/steps/{routing_id}", get(bd_engineering::routing_steps_by_routing))
        .route("/bd/routing/verify/{routing_id}", get(bd_engineering::routing_verify))
        .route("/bd/routing/activateVersion/{routing_id}", put(bd_engineering::routing_activate_version))
        .route("/bd/routing/{id}", get(bd_engineering::routing_get).delete(bd_engineering::routing_remove))
        .route("/bd/routing", post(bd_engineering::routing_create).put(bd_engineering::routing_update))
        .route("/so/orderheader/list", get(sales_order::list))
        .route(
            "/so/orderheader/listLine/{so_no}",
            get(sales_order::list_lines_by_no),
        )
        .route(
            "/so/orderheader/listLineById/{line_id}",
            get(sales_order::get_line),
        )
        .route(
            "/so/orderheader/confirm/{so_id}",
            put(sales_order::confirm),
        )
        .route("/so/orderheader/{so_id}/submit-approval", post(sales_order::submit_approval))
        .route("/so/orderheader/cancel/{so_id}", put(sales_order::cancel))
        .route("/so/orderheader/close/{so_id}", put(sales_order::close))
        .route("/so/orderheader/{so_id}", get(sales_order::get).delete(so::so_order_delete))
        .route(
            "/so/orderheader",
            post(sales_order::create).put(sales_order::update),
        )
        // ---- 财务闭环（总账） ----
        .route(
            "/fin/accounts",
            get(finance::list_accounts).post(finance::create_account),
        )
        .route(
            "/fin/accounts/{account_id}",
            put(finance::update_account).delete(finance::delete_account),
        )
        .route("/fin/periods", get(finance::list_periods))
        .route(
            "/fin/vouchers",
            get(finance::list_vouchers).post(finance::create_voucher),
        )
        .route(
            "/fin/vouchers/{voucher_id}",
            get(finance::get_voucher)
                .put(finance::update_voucher)
                .delete(finance::delete_voucher),
        )
        .route("/fin/vouchers/{voucher_id}/post", post(finance::post_voucher))
        .route(
            "/fin/vouchers/{voucher_id}/unpost",
            post(finance::unpost_voucher),
        )
        .route("/fin/trial-balance", get(finance::trial_balance))
        .route("/fin/balance-sheet", get(finance::balance_sheet))
        .route("/fin/income-statement", get(finance::income_statement))
        .route(
            "/fin/receipts",
            get(finance::list_receipts).post(finance::create_receipt),
        )
        // ---- 业务单据公共下拉选项 ----
        .route("/common/options", get(options::list))
        // ---- Day 7：工作流 / MES 质量与设备 / 成本核算 / 排程求解 / IoT / AI / IM / 支付 ----
        .route("/wf/flows", get(day7_extra::flow_list).post(day7_extra::flow_create))
        .route("/wf/flows/{id}", put(day7_extra::flow_update).delete(day7_extra::flow_remove))
        .route("/wf/tasks", get(day7_extra::task_list).post(day7_extra::task_create))
        .route("/wf/tasks/{id}", axum::routing::delete(day7_extra::task_remove))
        .route("/wf/tasks/{id}/actions/{action}", post(day7_extra::task_action))
        .route("/cost/summary", get(day7_extra::cost_summary))
        .route("/prd/schedule-plans/{id}/tasks", get(day7_extra::schedule_tasks))
        .route("/qc/iqcs", get(day7_docs::iqc_list).post(day7_docs::iqc_create_auto))
        .route("/qc/iqcs/{id}/judge", post(day7_docs::iqc_judge))
        .route("/qc/iqcs/{id}", get(day7_docs::iqc_get).put(day7_docs::iqc_update).delete(day7_docs::iqc_remove))
        .route("/qc/iqcs/{id}/actions/{action}", post(day7_docs::iqc_action))
        .route("/eq/equipments", get(day7_docs::equipment_list).post(day7_docs::equipment_create))
        .route("/eq/equipments/{id}", get(day7_docs::equipment_get).put(day7_docs::equipment_update).delete(day7_docs::equipment_remove))
        .route("/eq/equipments/{id}/actions/{action}", post(day7_docs::equipment_action))
        .route("/iot/devices", get(day7_docs::iot_list).post(day7_docs::iot_create))
        .route("/iot/devices/{id}", get(day7_docs::iot_get).put(day7_docs::iot_update).delete(day7_docs::iot_remove))
        .route("/iot/devices/{id}/actions/{action}", post(day7_docs::iot_action))
        .route("/ai/knowledge-docs", get(day7_docs::aidoc_list).post(day7_docs::aidoc_create))
        .route("/ai/knowledge-docs/{id}", get(day7_docs::aidoc_get).put(day7_docs::aidoc_update).delete(day7_docs::aidoc_remove))
        .route("/ai/knowledge-docs/{id}/actions/{action}", post(day7_docs::aidoc_action))
        .route("/im/messages", get(day7_docs::im_list).post(day7_docs::im_create))
        .route("/im/messages/{id}", get(day7_docs::im_get).put(day7_docs::im_update).delete(day7_docs::im_remove))
        .route("/im/messages/{id}/actions/{action}", post(day7_docs::im_action))
        .route("/pay/orders", get(day7_docs::pay_list).post(day7_docs::pay_create))
        .route("/pay/orders/summary", get(day7_extra::pay_summary))
        .route("/pay/orders/{id}", get(day7_docs::pay_get).put(day7_docs::pay_update).delete(day7_docs::pay_remove))
        .route("/pay/orders/{id}/actions/{action}", post(day7_docs::pay_action))
        // ---- 报表中心（SQL 数据集报表 CRUD + 运行 + CSV 导出） ----
        .route("/rpt/definitions", get(report_extra::report_list).post(report_extra::report_create))
        .route("/rpt/definitions/{id}", get(report_extra::report_get).put(report_extra::report_update).delete(report_extra::report_remove))
        .route("/rpt/definitions/{id}/run", get(report_extra::report_run))
        .route("/rpt/definitions/{id}/export", get(report_extra::report_export))
        .route("/rpt/definitions/{id}/chart", get(report_extra::report_chart))
        // ---- Day 5：排程计划 / MES 派工 ----
        .route("/prd/schedule-plans", get(schedule_mes::schedule_list).post(schedule_mes::schedule_create))
        .route("/prd/schedule-plans/{id}", get(schedule_mes::schedule_get).put(schedule_mes::schedule_update).delete(schedule_mes::schedule_remove))
        .route("/prd/schedule-plans/{id}/actions/{action}", post(schedule_mes::schedule_action))

        // ==================== Day 11：BPMN / MES 扩展 / IoT / AI / IM / 支付退款 / 园区站点 / 报表模板 / 事件队列 ====================
        .route("/wf/bpmn/definitions", get(bpmn::def_list).post(bpmn::def_create))
        .route("/wf/bpmn/definitions/{id}/actions/{action}", post(bpmn::def_action))
        .route("/wf/bpmn/instances", get(bpmn::instance_list).post(bpmn::instance_start))
        .route("/wf/bpmn/instances/{id}", get(bpmn::instance_get))
        .route("/wf/bpmn/instances/{id}/terminate", post(bpmn::instance_terminate))
        .route("/wf/bpmn/tasks", get(bpmn::task_list))
        .route("/wf/bpmn/tasks/{id}/actions/complete", post(bpmn::task_complete))
        .route("/wf/bpmn/timers", get(bpmn::timer_list))
        .route("/wf/bpmn/timers/run", post(bpmn::timer_run))
        .route("/qc/ipqc", get(mes_ext::ipqc_list).post(mes_ext::ipqc_create_auto))
        .route("/qc/ipqc/{id}/judge", post(mes_ext::ipqc_judge))
        .route("/qc/ipqc/{id}", get(mes_ext::ipqc_get).put(mes_ext::ipqc_update).delete(mes_ext::ipqc_remove))
        .route("/qc/ipqc/{id}/actions/{action}", post(mes_ext::ipqc_action))
        .route("/qc/sampling-plans", get(mes_ext::sampling_list).post(mes_ext::sampling_create))
        .route("/qc/sampling-plans/resolve", get(mes_ext::sampling_resolve))
        .route(
            "/qc/sampling-plans/{id}",
            get(mes_ext::sampling_get).put(mes_ext::sampling_update).delete(mes_ext::sampling_remove),
        )
        .route("/qc/oqc", get(mes_ext::oqc_list).post(mes_ext::oqc_create_auto))
        .route("/qc/oqc/{id}/judge", post(mes_ext::oqc_judge))
        .route("/qc/oqc/{id}", get(mes_ext::oqc_get).put(mes_ext::oqc_update).delete(mes_ext::oqc_remove))
        .route("/qc/oqc/{id}/actions/{action}", post(mes_ext::oqc_action))
        .route("/eq/inspections", get(mes_ext::eqinspection_list).post(mes_ext::eqinspection_create))
        .route("/eq/inspections/auto-generate", post(mes_ext::eqinspection_auto_generate))
        .route("/eq/inspections/{id}", get(mes_ext::eqinspection_get).put(mes_ext::eqinspection_update).delete(mes_ext::eqinspection_remove))
        .route("/eq/inspections/{id}/actions/{action}", post(mes_ext::eqinspection_action))
        .route("/mes/andon", get(mes_ext::andon_list).post(mes_ext::andon_create))
        .route("/mes/andon/{id}", get(mes_ext::andon_get).put(mes_ext::andon_update).delete(mes_ext::andon_remove))
        .route("/mes/andon/{id}/actions/{action}", post(mes_ext::andon_action))
        .route("/mes/analysis/oee", get(mes_ext::mes_oee))
        .route("/mes/analysis/spc", get(mes_ext::mes_spc))
        .route("/mes/analysis/trace", get(mes_ext::mes_trace))
        .route("/cost/standard-variance", get(mes_ext::cost_standard_variance))
        .route("/prd/schedule-plans/{id}/gantt", get(mes_ext::schedule_gantt))
        .route("/prd/schedule-plans/{id}/capacity", get(mes_ext::schedule_capacity))
        .route("/iot/product-models", get(more_ext::iot_model_list).post(more_ext::iot_model_create))
        .route("/iot/product-models/{id}", get(more_ext::iot_model_get).put(more_ext::iot_model_update).delete(more_ext::iot_model_remove))
        .route("/iot/product-models/{id}/actions/{action}", post(more_ext::iot_model_action))
        .route("/iot/alert-rules", get(more_ext::iot_rule_list).post(more_ext::iot_rule_create))
        .route("/iot/alert-rules/{id}", get(more_ext::iot_rule_get).put(more_ext::iot_rule_update).delete(more_ext::iot_rule_remove))
        .route("/iot/alert-rules/{id}/actions/{action}", post(more_ext::iot_rule_action))
        .route("/iot/alert-rules/{id}/evaluate", post(more_ext::iot_rule_evaluate))
        .route("/iot/alert-records", get(more_ext::iot_record_list))
        .route("/iot/telemetry/ingest", post(more_ext::iot_telemetry_ingest))
        .route("/iot/firmwares", get(more_ext::iot_fw_list).post(more_ext::iot_fw_create))
        .route("/iot/firmwares/{id}", get(more_ext::iot_fw_get).put(more_ext::iot_fw_update).delete(more_ext::iot_fw_remove))
        .route("/iot/firmwares/{id}/actions/{action}", post(more_ext::iot_fw_action))
        .route("/iot/video-channels", get(more_ext::iot_video_list).post(more_ext::iot_video_create))
        .route("/iot/video-channels/{id}", get(more_ext::iot_video_get).put(more_ext::iot_video_update).delete(more_ext::iot_video_remove))
        .route("/ai/knowledge-docs/{id}/chunks", get(more_ext::ai_doc_chunks_list).post(more_ext::ai_doc_chunks_create))
        .route("/ai/vector-search", get(more_ext::ai_vector_search))
        .route("/ai/agents", get(more_ext::ai_agent_list).post(more_ext::ai_agent_create))
        .route("/ai/agents/{id}", get(more_ext::ai_agent_get).put(more_ext::ai_agent_update).delete(more_ext::ai_agent_remove))
        .route("/ai/agents/{id}/run", post(more_ext::ai_agent_run))
        .route("/im/chat/groups", get(more_ext::chat_group_list).post(more_ext::chat_group_create))
        .route("/im/chat/groups/{id}/messages", get(more_ext::chat_message_list).post(more_ext::chat_message_send))
        .route("/im/chat/poll", get(more_ext::chat_poll))
        .route("/im/chat/unread", get(more_ext::chat_unread))
        .route("/im/chat/stream", get(more_ext::chat_stream))
        .route("/pay/channels", get(more_ext::pay_channels))
        .route("/pay/reconcile", get(more_ext::pay_reconcile))
        .route("/pay/refunds", get(more_ext::pay_refund_list))
        .route("/pay/orders/{id}/gateway", post(more_ext::pay_gateway_pay))
        .route("/pay/gateway/callback", post(more_ext::pay_gateway_callback))
        .route("/pay/orders/{id}/refunds", post(more_ext::pay_refund_create))
        .route("/rpt/templates", get(more_ext::rpt_tpl_list).post(more_ext::rpt_tpl_create))
        .route("/rpt/templates/{id}", get(more_ext::rpt_tpl_get).put(more_ext::rpt_tpl_update).delete(more_ext::rpt_tpl_remove))
        .route("/rpt/templates/{id}/render", get(more_ext::rpt_template_render))
        .route("/rpt/designer/preview", post(more_ext::rpt_designer_preview))
        .route("/base/campus", get(more_ext::campus_list).post(more_ext::campus_create))
        .route("/base/campus/{id}", axum::routing::delete(more_ext::campus_remove))
        .route("/base/stations", get(more_ext::station_list).post(more_ext::station_create))
        .route("/base/stations/{id}", axum::routing::delete(more_ext::station_remove))
        .route("/events/handlers", get(more_ext::event_handler_list).post(more_ext::event_handler_create))
        .route("/events/handlers/{id}", axum::routing::delete(more_ext::event_handler_remove))
        .route("/events/subscriptions", get(more_ext::event_subscription_list).post(more_ext::event_subscription_create))
        .route("/events/subscriptions/{id}/toggle", post(more_ext::event_subscription_toggle))
        .route("/events/subscriptions/{id}", axum::routing::delete(more_ext::event_subscription_remove))
        .route("/events/deliveries", get(more_ext::event_delivery_list))
        .route("/events/deliveries/stats", get(more_ext::event_delivery_stats))
        .route("/events/deliveries/retry-failed", post(more_ext::event_delivery_retry_failed))
        .route("/events/deliveries/{id}/replay", post(more_ext::event_delivery_replay))
        .route("/events/publish", post(more_ext::event_publish))
        .route("/events/consume", post(more_ext::event_consume))
        .route("/events/dead", get(more_ext::event_dead_list))
        .route("/events/{id}/ack", post(more_ext::event_ack))
        .route("/events/{id}/retry", post(more_ext::event_retry))
        .route("/events/{id}/replay", post(more_ext::event_replay))
        .route("/events/{id}/compensate", post(more_ext::event_message_compensate))
        .route("/events/stats", get(more_ext::event_stats))
        .route("/mes/dispatches", get(schedule_mes::dispatch_list).post(schedule_mes::dispatch_create))
        .route("/mes/dispatches/{id}", get(schedule_mes::dispatch_get).put(schedule_mes::dispatch_update).delete(schedule_mes::dispatch_remove))
        .route("/mes/dispatches/{id}/actions/{action}", post(schedule_mes::dispatch_action))
        // ---- 财务深化：汇率 / 固定资产 / 期间关账 / 账龄 / 现金流量表 ----
        .route("/fin/currency-rates", get(finance_docs::rate_list).post(finance_docs::rate_create))
        .route("/fin/currency-rates/{id}", get(finance_docs::rate_get).put(finance_docs::rate_update).delete(finance_docs::rate_remove))
        .route("/fin/assets", get(finance_docs::asset_list).post(finance_docs::asset_create))
        .route("/fin/assets/{id}", get(finance_docs::asset_get).put(finance_docs::asset_update).delete(finance_docs::asset_remove))
        .route("/fin/assets/{id}/actions/{action}", post(finance_docs::asset_action))
        .route("/fin/period-closes", get(finance_extra::period_list))
        .route("/fin/periods/{period_id}/actions/{action}", post(finance_extra::period_action))
        .route("/fin/aging", get(finance_extra::aging))
        .route("/fin/cash-flow", get(finance_extra::cash_flow))
        // ---- Day 8：自动折旧 / 往来核销明细 ----
        .route("/fin/depreciations", get(finance_day8::depreciation_list))
        .route("/fin/depreciations/run", post(finance_day8::depreciation_run))
        .route("/fin/depreciations/post", post(finance_day8::depreciation_post))
        .route("/fin/cost-carryover", post(finance_day8::cost_carryover))
        .route("/fin/cost-account-rules", get(finance_day8::cost_account_rule_list).post(finance_day8::cost_account_rule_create))
        .route("/fin/cost-account-rules/{id}", axum::routing::delete(finance_day8::cost_account_rule_remove))
        .route("/fin/settlements", get(finance_day8::settlement_list).post(finance_day8::settlement_create))
        .route("/fin/settlements/{id}", axum::routing::delete(finance_day8::settlement_remove))
        // ---- Day 8：仓储预留 / 序列号规则 / 序列号台账 ----
        .route("/wm/reservations", get(warehouse_day8::reservation_list).post(warehouse_day8::reservation_create))
        .route("/wm/reservations/auto-reserve", post(warehouse_day8::reservation_auto_reserve))
        .route("/wm/reservations/expire", post(warehouse_day8::reservation_expire_due))
        .route("/wm/reservations/{id}", get(warehouse_day8::reservation_get).delete(warehouse_day8::reservation_remove))
        .route("/wm/reservations/{id}/reassign", post(warehouse_day8::reservation_reassign))
        .route("/wm/reservations/{id}/actions/{action}", post(warehouse_day8::reservation_action))
        .route("/wm/sn-rules", get(warehouse_day8::snrule_list).post(warehouse_day8::snrule_create))
        .route(
            "/wm/sn-rules/{id}",
            get(warehouse_day8::snrule_get).put(warehouse_day8::snrule_update).delete(warehouse_day8::snrule_remove),
        )
        .route("/wm/sns", get(warehouse_day8::sn_list).post(warehouse_day8::sn_create))
        .route("/wm/sns/generate", post(warehouse_day8::sn_generate))
        .route(
            "/wm/sns/{id}",
            get(warehouse_day8::sn_get).put(warehouse_day8::sn_update).delete(warehouse_day8::sn_remove),
        )
        .route("/wm/sns/{id}/actions/{action}", post(warehouse_day8::sn_action))
        // ---- 生产完整版：计划 / 物料需求 / 报工 / 领料 / 退料 / 委外 / BOM ----
        .route("/prd/plans", get(production_docs::prodplan_list).post(production_docs::prodplan_create))
        .route("/prd/plans/{id}", get(production_docs::prodplan_get).put(production_docs::prodplan_update).delete(production_docs::prodplan_remove))
        .route("/prd/plans/{id}/actions/{action}", post(production_docs::prodplan_action))
        .route("/prd/mrps", get(production_docs::mrp_list).post(production_docs::mrp_create))
        .route("/prd/mrps/explode", post(production_extra::mrp_explode))
        .route("/prd/mrps/{id}", get(production_docs::mrp_get).put(production_docs::mrp_update).delete(production_docs::mrp_remove))
        .route("/prd/mrps/{id}/actions/{action}", post(production_docs::mrp_action))
        .route("/prd/work-reports", get(production_docs::workreport_list).post(production_docs::workreport_create))
        .route("/prd/work-reports/{id}", get(production_docs::workreport_get).put(production_docs::workreport_update).delete(production_docs::workreport_remove))
        .route("/prd/work-reports/{id}/actions/{action}", post(production_docs::workreport_action))
        .route("/prd/subcontracts", get(production_docs::subcontract_list).post(production_docs::subcontract_create))
        .route("/prd/subcontracts/{id}", get(production_docs::subcontract_get).put(production_docs::subcontract_update).delete(production_docs::subcontract_remove))
        .route("/prd/subcontracts/{id}/actions/{action}", post(production_docs::subcontract_action))
        .route("/prd/boms", get(production_docs::bom_list).post(production_docs::bom_create))
        .route("/prd/boms/{id}", get(production_docs::bom_get).put(production_docs::bom_update).delete(production_docs::bom_remove))
        .route("/prd/boms/{id}/activate", post(production_extra::bom_activate))
        .route("/prd/boms/{id}/alternatives", get(production_extra::bom_alternatives).post(production_extra::bom_alternative_create))
        .route("/prd/bom-alternatives/{id}", axum::routing::delete(production_extra::bom_alternative_remove))
        .route("/wm/prd-issues", get(production_docs::prdissue_list).post(production_docs::prdissue_create))
        .route("/wm/prd-issues/{id}", get(production_docs::prdissue_get).put(production_docs::prdissue_update).delete(production_docs::prdissue_remove))
        .route("/wm/prd-issues/{id}/actions/{action}", post(production_docs::prdissue_action))
        .route("/wm/prd-returns", get(production_extra::prdreturn_list).post(production_extra::prdreturn_create))
        .route("/wm/prd-returns/{id}", get(production_extra::prdreturn_get).delete(production_extra::prdreturn_remove))
        .route("/wm/prd-returns/{id}/actions/{action}", post(production_extra::prdreturn_action))
        // ---- 销售完整版：报价单 / 销售合同 / 价格表 / 信用额度 / 销售退货 / 销售发票核销 ----
        .route("/so/quotations", get(sales_docs::quotation_list).post(sales_docs::quotation_create))
        .route("/so/quotations/{id}", get(sales_docs::quotation_get).put(sales_docs::quotation_update).delete(sales_docs::quotation_remove))
        .route("/so/quotations/{id}/actions/{action}", post(sales_docs::quotation_action))
        .route("/so/contracts", get(sales_docs::scontract_list).post(sales_docs::scontract_create))
        .route("/so/contracts/{id}", get(sales_docs::scontract_get).put(sales_docs::scontract_update).delete(sales_docs::scontract_remove))
        .route("/so/contracts/{id}/actions/{action}", post(sales_docs::scontract_action))
        .route("/so/price-lists", get(sales_docs::pricelist_list).post(sales_docs::pricelist_create))
        .route("/so/price-lists/{id}", get(sales_docs::pricelist_get).put(sales_docs::pricelist_update).delete(sales_docs::pricelist_remove))
        .route("/so/price-lists/{id}/actions/{action}", post(sales_docs::pricelist_action))
        .route("/so/credits", get(sales_extra::credit_list).post(sales_extra::credit_create))
        .route("/so/credits/{id}", put(sales_extra::credit_update).delete(sales_extra::credit_remove))
        .route("/so/credits/{id}/actions/{action}", post(sales_extra::credit_action))
        .route("/so/credit-limits", get(sales_extra::credit_limit_list).post(sales_extra::credit_limit_create))
        .route("/so/credit-limits/{id}", put(sales_extra::credit_limit_update).delete(sales_extra::credit_limit_remove))
        .route("/so/credit-summary", get(sales_extra::credit_summary))
        .route("/so/returns", get(sales_docs::sreturn_list).post(sales_docs::sreturn_create))
        .route("/so/returns/{id}", get(sales_docs::sreturn_get).put(sales_docs::sreturn_update).delete(sales_docs::sreturn_remove))
        .route("/so/returns/{id}/actions/{action}", post(sales_docs::sreturn_action))
        .route("/so/invoices", get(sales_docs::sinvoice_list).post(sales_docs::sinvoice_create))
        .route("/so/invoices/{id}", get(sales_docs::sinvoice_get).put(sales_docs::sinvoice_update).delete(sales_docs::sinvoice_remove))
        .route("/so/invoices/{id}/actions/{action}", post(sales_docs::sinvoice_action))
        // ---- 采购合同 / 采购发票 / 采购退货 / 供应商评价（通用单据引擎） ----
        .route(
            "/pu/contracts",
            get(purchase_docs::contract_list).post(purchase_docs::contract_create),
        )
        .route(
            "/pu/contracts/{id}",
            get(purchase_docs::contract_get)
                .put(purchase_docs::contract_update)
                .delete(purchase_docs::contract_remove),
        )
        .route("/pu/contracts/{id}/actions/{action}", post(purchase_docs::contract_action))
        .route(
            "/pu/invoices",
            get(purchase_docs::invoice_list).post(purchase_docs::invoice_create),
        )
        .route(
            "/pu/invoices/{id}",
            get(purchase_docs::invoice_get)
                .put(purchase_docs::invoice_update)
                .delete(purchase_docs::invoice_remove),
        )
        .route("/pu/invoices/{id}/actions/{action}", post(purchase_docs::invoice_action))
        .route(
            "/pu/returns",
            get(purchase_docs::return_list).post(purchase_docs::return_create),
        )
        .route(
            "/pu/returns/{id}",
            get(purchase_docs::return_get)
                .put(purchase_docs::return_update)
                .delete(purchase_docs::return_remove),
        )
        .route("/pu/returns/{id}/actions/{action}", post(purchase_docs::return_action))
        .route(
            "/pu/evaluations",
            get(purchase_docs::evaluation_list).post(purchase_docs::evaluation_create),
        )
        .route(
            "/pu/evaluations/{id}",
            get(purchase_docs::evaluation_get)
                .put(purchase_docs::evaluation_update)
                .delete(purchase_docs::evaluation_remove),
        )
        // ---- 仓储完整版：其他入库 / 其他出库 / 调拨 / 批次（通用单据引擎） ----
        .route("/wm/misc-recpts", get(warehouse_docs::misc_recpt_list).post(warehouse_docs::misc_recpt_create))
        .route(
            "/wm/misc-recpts/{id}",
            get(warehouse_docs::misc_recpt_get).put(warehouse_docs::misc_recpt_update).delete(warehouse_docs::misc_recpt_remove),
        )
        .route("/wm/misc-recpts/{id}/actions/{action}", post(warehouse_docs::misc_recpt_action))
        .route("/wm/misc-issues", get(warehouse_docs::misc_issue_list).post(warehouse_docs::misc_issue_create))
        .route(
            "/wm/misc-issues/{id}",
            get(warehouse_docs::misc_issue_get).put(warehouse_docs::misc_issue_update).delete(warehouse_docs::misc_issue_remove),
        )
        .route("/wm/misc-issues/{id}/actions/{action}", post(warehouse_docs::misc_issue_action))
        .route("/wm/transfers", get(warehouse_docs::transfer_list).post(warehouse_docs::transfer_create))
        .route(
            "/wm/transfers/{id}",
            get(warehouse_docs::transfer_get).put(warehouse_docs::transfer_update).delete(warehouse_docs::transfer_remove),
        )
        .route("/wm/transfers/{id}/actions/{action}", post(warehouse_docs::transfer_action))
        .route("/wm/batches", get(warehouse_docs::batch_list).post(warehouse_docs::batch_create))
        .route("/wm/batches/expiry-alert", get(warehouse_extra::batch_expiry_alert))
        .route(
            "/wm/batches/{id}",
            get(warehouse_docs::batch_get).put(warehouse_docs::batch_update).delete(warehouse_docs::batch_remove),
        )
        // ---- 仓储完整版：盘点 / 库存预警 ----
        .route("/wm/counts", get(warehouse_extra::count_list).post(warehouse_extra::count_create))
        .route(
            "/wm/counts/{id}",
            get(warehouse_extra::count_get).put(warehouse_extra::count_update).delete(warehouse_extra::count_remove),
        )
        .route("/wm/counts/{id}/lines", put(warehouse_extra::count_save_lines))
        .route("/wm/counts/{id}/actions/load", post(warehouse_extra::count_load))
        .route("/wm/counts/{id}/actions/post", post(warehouse_extra::count_post))
        .route("/wm/counts/{id}/actions/cancel", post(warehouse_extra::count_cancel))
        .route("/wm/alerts", get(warehouse_extra::alert_list).post(warehouse_extra::alert_create))
        .route(
            "/wm/alerts/{id}",
            get(warehouse_extra::alert_get).put(warehouse_extra::alert_update).delete(warehouse_extra::alert_remove),
        )
        .route("/wm/alerts/{id}/actions/handle", post(warehouse_extra::alert_handle))
        // ---- 采购申请 ----
        .route(
            "/pu/requisitions",
            get(requisition::list).post(requisition::create),
        )
        .route(
            "/pu/requisitions/{req_id}",
            get(requisition::get).put(requisition::update).delete(requisition::remove),
        )
        .route("/pu/requisitions/{req_id}/submit", post(requisition::submit))
        .route("/pu/requisitions/{req_id}/approve", post(requisition::approve))
        .route("/pu/requisitions/{req_id}/reject", post(requisition::reject))
        .route("/pu/requisitions/{req_id}/cancel", post(requisition::cancel))
        .route("/pu/requisitions/{req_id}/convert", post(requisition::convert))
        // ---- 采购订单 ----
        .route("/pu/orders", get(purchase::list).post(purchase::create))
        .route(
            "/pu/orders/{order_id}",
            get(purchase::get).put(purchase::update).delete(purchase::remove),
        )
        .route("/pu/orders/{order_id}/confirm", post(purchase::confirm))
        .route("/pu/orders/{order_id}/cancel", post(purchase::cancel))
        .route("/pu/orders/{order_id}/close", post(purchase::close))
        .route("/pu/orders/{order_id}/receive", post(purchase::receive))
        // ---- 库存与销售出库 ----
        .route("/wm/stock", get(warehouse::stock_list))
        .route("/wm/stock/replenishment", get(warehouse_extra::stock_replenishment))
        .route("/wm/stock-tx", get(warehouse::stock_tx_list))
        .route(
            "/wm/sales-issues",
            get(warehouse::issues).post(warehouse::issue_create),
        )
        .route(
            "/wm/sales-issues/{issue_id}",
            get(warehouse::issue_get)
                .put(warehouse::issue_update)
                .delete(warehouse::issue_remove),
        )
        .route(
            "/wm/sales-issues/{issue_id}/confirm",
            post(warehouse::issue_confirm),
        )
        .route(
            "/wm/sales-issues/{issue_id}/complete",
            post(warehouse::issue_complete),
        )
        .route(
            "/wm/sales-issues/{issue_id}/cancel",
            post(warehouse::issue_cancel),
        )
        // ---- 生产工单 ----
        .route(
            "/prd/work-orders",
            get(production::list).post(production::create),
        )
        .route(
            "/prd/work-orders/{wo_id}",
            get(production::get).put(production::update).delete(production::remove),
        )
        .route("/prd/work-orders/{wo_id}/release", post(production::release))
        .route("/prd/work-orders/{wo_id}/start", post(production::start))
        .route("/prd/work-orders/{wo_id}/complete", post(production::complete))
        .route("/prd/work-orders/{wo_id}/close", post(production::close))
        .route("/prd/work-orders/{wo_id}/cancel", post(production::cancel))
        // ---- Day 16 / Batch B-1：erp/wm 仓储核心模块（原版 12 Controller / 77 接口对齐） ----
        .route("/wm/warehouse/list", get(wm_master::warehouse_list))
        .route("/wm/warehouse/export", post(wm_master::warehouse_export))
        .route("/wm/warehouse/tree", get(wm_master::warehouse_tree))
        .route("/wm/warehouse/assignment/departments", get(wm_master::warehouse_departments))
        .route("/wm/warehouse/assignment/managers", get(wm_master::warehouse_managers))
        .route("/wm/warehouse", post(wm_master::warehouse_create).put(wm_master::warehouse_update))
        .route("/wm/warehouse/{id}", get(wm_master::warehouse_get).delete(wm_master::warehouse_remove))
        .route("/wm/warehouse/{id}/edit", get(wm_master::warehouse_get))
        .route("/wm/warehouse/{id}/3d", get(wm_master::warehouse_3d))
        .route("/wm/warehouse/{id}/regenerate-code", put(wm_master::warehouse_regenerate_code))
        .route("/wm/storagearea/list", get(wm_master::storage_area_list))
        .route("/wm/storagearea/export", post(wm_master::storage_area_export))
        .route("/wm/storagearea/list-by-warehouse/{id}", get(wm_master::storage_area_by_warehouse))
        .route("/wm/storagearea", post(wm_master::storage_area_create).put(wm_master::storage_area_update))
        .route("/wm/storagearea/{id}", get(wm_master::storage_area_get).delete(wm_master::storage_area_remove))
        .route("/wm/storagelocation/list", get(wm_master::storage_location_list))
        .route("/wm/storagelocation/export", post(wm_master::storage_location_export))
        .route("/wm/storagelocation/batch-generate", post(wm_master::storage_location_batch_generate))
        .route("/wm/storagelocation/list-by-warehouse/{id}", get(wm_master::storage_area_by_warehouse))
        .route("/wm/storagelocation/list-by-area/{id}", get(wm_master::storage_location_by_area))
        .route("/wm/storagelocation", post(wm_master::storage_location_create).put(wm_master::storage_location_update))
        .route("/wm/storagelocation/{id}", get(wm_master::storage_location_get).delete(wm_master::storage_location_remove))
        .route("/wm/arrivalnotice/list", get(wm_master::arrival_notice_list))
        .route("/wm/arrivalnotice/export", post(wm_master::arrival_notice_export))
        .route("/wm/arrivalnotice", post(wm_master::arrival_notice_create).put(wm_master::arrival_notice_update))
        .route("/wm/arrivalnotice/{id}", get(wm_master::arrival_notice_get).delete(wm_master::arrival_notice_remove))
        .route("/wm/arrivalnotice/{id}/submit", post(wm_master::arrival_notice_submit))
        .route("/wm/arrivalnotice/{id}/receive", post(wm_master::arrival_notice_receive))
        .route("/wm/arrivalnotice/{id}/close-remainder", put(wm_master::arrival_notice_close_remainder))
        .route("/wm/arrivalnotice/{id}/proc", get(wm_master::arrival_notice_proc))
        .route("/wm/arrivalnoticeline/list", get(wm_master::arrival_notice_line_list))
        .route("/wm/arrivalnoticeline/export", post(wm_master::arrival_notice_line_export))
        .route("/wm/arrivalnoticeline", post(wm_master::arrival_notice_line_create).put(wm_master::arrival_notice_line_update))
        .route("/wm/arrivalnoticeline/{id}", get(wm_master::arrival_notice_line_get).delete(wm_master::arrival_notice_line_remove))
        .route("/wm/putawayrule/list", get(wm_master::putaway_rule_list))
        .route("/wm/putawayrule/export", post(wm_master::putaway_rule_export))
        .route("/wm/putawayrule", post(wm_master::putaway_rule_create).put(wm_master::putaway_rule_update))
        .route("/wm/putawayrule/{id}", get(wm_master::putaway_rule_get).delete(wm_master::putaway_rule_remove))
        .route("/wm/putaway-rule/recommendation", get(wm_master::putaway_recommend_get).post(wm_master::putaway_recommend_post))
        .route("/wm/pickingrule/list", get(wm_master::picking_rule_list))
        .route("/wm/pickingrule/export", post(wm_master::picking_rule_export))
        .route("/wm/pickingrule", post(wm_master::picking_rule_create).put(wm_master::picking_rule_update))
        .route("/wm/pickingrule/{id}", get(wm_master::picking_rule_get).delete(wm_master::picking_rule_remove))
        .route("/wm/barcode/list", get(wm_master::barcode_list))
        .route("/wm/barcode/export", post(wm_master::barcode_export))
        .route("/wm/barcode", post(wm_master::barcode_create).put(wm_master::barcode_update))
        .route("/wm/barcode/{id}", get(wm_master::barcode_get).delete(wm_master::barcode_remove))
        .route("/wm/code/resolve", post(wm_master::code_resolve))
        .route("/wm/sn/list", get(wm_master::sn_list))
        .route("/wm/sn/export", post(wm_master::sn_export))
        .route("/wm/sn", put(wm_master::sn_update).delete(wm_master::sn_remove))
        .route("/wm/sn/bindStock", put(wm_master::sn_bind_stock))
        .route("/wm/sn/changeStatus", put(wm_master::sn_change_status))
        .route("/wm/sn/unbindStock/{id}", put(wm_master::sn_unbind_stock))
        .route("/wm/sn/{id}", get(wm_master::sn_get).delete(wm_master::sn_remove))
        .route("/wm/sn/{id}/label", get(wm_master::sn_label))
        .route("/wm/report/summary", get(wm_master::inventory_report_summary))
        .route("/wm/report/aging", get(wm_master::inventory_report_aging))
        .route("/wm/report/turnover", get(wm_master::inventory_report_turnover))
        // ---- Day 17 / Batch B-2：erp/wm 仓储第二批（原版 10 Controller / 43 路由） ----
        .route("/wm/stocktaking/list", get(wm_ops::stocktaking_list))
        .route("/wm/stocktaking/export", post(wm_ops::stocktaking_export))
        .route("/wm/stocktaking/generateLines/{id}", put(wm_ops::stocktaking_generate_lines))
        .route("/wm/stocktaking/postAdjustment/{id}", put(wm_ops::stocktaking_post_adjustment))
        .route("/wm/stocktaking/submit/{id}", post(wm_ops::stocktaking_submit))
        .route("/wm/stocktaking/proc/{id}", get(wm_ops::stocktaking_proc))
        .route("/wm/stocktaking", post(wm_ops::stocktaking_create).put(wm_ops::stocktaking_update))
        .route("/wm/stocktaking/{id}", get(wm_ops::stocktaking_get).delete(wm_ops::stocktaking_remove))
        .route("/wm/stocktaking/{id}/recount", put(wm_ops::stocktaking_recount))
        .route("/wm/reconciliation/latest-run", get(wm_ops::reconciliation_latest_run))
        .route("/wm/reconciliation/list", get(wm_ops::reconciliation_list))
        .route("/wm/reconciliation/export", post(wm_ops::reconciliation_export))
        .route("/wm/reconciliation/reconcile", post(wm_ops::reconciliation_reconcile))
        .route("/wm/reconciliation/reconcile/{id}", post(wm_ops::reconciliation_reconcile_material))
        .route("/wm/reconciliation/{id}", get(wm_ops::reconciliation_get).delete(wm_ops::reconciliation_remove))
        .route("/wm/valuation/list", get(wm_ops::valuation_list))
        .route("/wm/valuation/export", post(wm_ops::valuation_export))
        .route("/wm/valuation/{id}", get(wm_ops::valuation_get))
        .route("/wm/stock-alert/list", get(wm_ops::stock_alert_list))
        .route("/wm/stock-alert/export", post(wm_ops::stock_alert_export))
        .route("/wm/stock-alert/check", post(wm_ops::stock_alert_check))
        .route("/wm/stock-alert/handle/{id}", post(wm_ops::stock_alert_handle))
        .route("/wm/stock-alert", put(wm_ops::stock_alert_update))
        .route("/wm/stock-alert/{id}", get(wm_ops::stock_alert_get).delete(wm_ops::stock_alert_remove))
        .route("/wm/return/list", get(wm_ops::material_return_list))
        .route("/wm/return/issue-sources", get(wm_ops::material_return_issue_sources))
        .route("/wm/return/target-locations", get(wm_ops::material_return_target_locations))
        .route("/wm/return", post(wm_ops::material_return_create))
        .route("/wm/return/{id}", get(wm_ops::material_return_get))
        .route("/wm/return-quality/{id}/lines/{line_id}/release", post(wm_ops::material_return_quality_release))
        .route("/wm/handover/list", get(wm_ops::material_handover_list))
        .route("/wm/handover", post(wm_ops::material_handover_create))
        .route("/wm/handover/{id}", get(wm_ops::material_handover_get))
        .route("/wm/code/label/material/{id}", get(wm_ops::code_label_material))
        .route("/wm/code/label/document/{doc_type}/{id}", get(wm_ops::code_label_document))
        .route("/wm/trace/repair/runs", get(wm_ops::trace_repair_runs))
        .route("/wm/trace/repair/runs/{id}", get(wm_ops::trace_repair_run_detail))
        .route("/wm/trace/repair/audit", post(wm_ops::trace_repair_audit))
        // ---- Day 18 / Batch B-3：erp/wm 第三批（物料收货单 13 + 收货行 6 + 上架明细 6） ----
        .route("/wm/receive/list", get(wm_recv::receive_list))
        .route("/wm/receive/export", post(wm_recv::receive_export))
        .route("/wm/receive/execute/{id}", post(wm_recv::receive_execute))
        .route("/wm/receive/shelf/{id}", put(wm_recv::receive_shelf))
        .route("/wm/receive", post(wm_recv::receive_create).put(wm_recv::receive_update))
        .route("/wm/receive/{id}", get(wm_recv::receive_get).delete(wm_recv::receive_remove))
        .route("/wm/receive/{id}/submit", post(wm_recv::receive_submit))
        .route("/wm/receive/{id}/serial-location", put(wm_recv::receive_serial_location))
        .route("/wm/receive/{id}/proc", get(wm_recv::receive_proc))
        .route("/wm/receive/{id}/purchase-writeback", get(wm_recv::receive_writeback_get).put(wm_recv::receive_writeback_retry))
        .route("/wm/receiveline/list", get(wm_recv::receive_line_list))
        .route("/wm/receiveline/export", post(wm_recv::receive_line_export))
        .route("/wm/receiveline", post(wm_recv::receive_line_create).put(wm_recv::receive_line_update))
        .route("/wm/receiveline/{id}", get(wm_recv::receive_line_get).delete(wm_recv::receive_line_remove))
        .route("/wm/detail/list", get(wm_recv::receive_detail_list))
        .route("/wm/detail/export", post(wm_recv::receive_detail_export))
        .route("/wm/detail", post(wm_recv::receive_detail_create).put(wm_recv::receive_detail_update))
        .route("/wm/detail/{id}", get(wm_recv::receive_detail_get).delete(wm_recv::receive_detail_remove))
        // ---- Day 19 / Batch B-4：erp/wm 第四批（批次管理 12 + 生产发料 10 + 生产入库 7 + 普通生产入库 1） ----
        .route("/wm/batch/list", get(wm_batch::batch_list))
        .route("/wm/batch/export", post(wm_batch::batch_export))
        .route("/wm/batch/code/{batchCode}", get(wm_batch::batch_by_code))
        .route("/wm/batch/createBatch", post(wm_batch::batch_create_registered))
        .route("/wm/batch/updateQuantity", put(wm_batch::batch_update_quantity))
        .route("/wm/batch/changeStatus", put(wm_batch::batch_change_status))
        .route("/wm/batch/checkExpiry", post(wm_batch::batch_check_expiry))
        .route("/wm/batch", post(wm_batch::batch_create).put(wm_batch::batch_update))
        .route("/wm/batch/{id}", get(wm_batch::batch_get).delete(wm_batch::batch_remove))
        .route("/wm/batch/{id}/label", get(wm_batch::batch_label))
        .route("/wm/productionissue/list", get(wm_prod::prodissue_list))
        .route("/wm/productionissue/export", post(wm_prod::prodissue_export))
        .route("/wm/productionissue/availableStock", get(wm_prod::prodissue_available_stock))
        .route("/wm/productionissue/availableStockBatch", get(wm_prod::prodissue_available_stock_batch))
        .route("/wm/productionissue/workOrderLines/{woId}", get(wm_prod::prodissue_work_order_lines))
        .route("/wm/productionissue/execute/{issueId}", put(wm_prod::prodissue_execute))
        .route("/wm/productionissue", post(wm_prod::prodissue_create).put(wm_prod::prodissue_update))
        .route("/wm/productionissue/{issueId}", get(wm_prod::prodissue_get).delete(wm_prod::prodissue_remove))
        .route("/wm/productionrecpt/list", get(wm_prod::recpt_list))
        .route("/wm/productionrecpt/export", post(wm_prod::recpt_export))
        .route("/wm/productionrecpt/execute/{recptId}", put(wm_prod::recpt_execute))
        .route("/wm/productionrecpt", post(wm_prod::recpt_create).put(wm_prod::recpt_update))
        .route("/wm/productionrecpt/{recptId}", get(wm_prod::recpt_get).delete(wm_prod::recpt_remove))
        .route("/wm/productionrecpt-ordinary/execute/{recptId}", put(wm_prod::recpt_ordinary_execute))
        // ---- Day 21 / Batch B-6：erp/wm 台账/预留/可供量/孪生/单据原版路径闭环（58 接口） ----
        .route("/wm/stock/list", get(wm_stockx::stock_list))
        .route("/wm/stock/export", post(wm_stockx::stock_export))
        .route("/wm/stock/availability", get(wm_stockx::stock_availability))
        .route("/wm/stock/categoryStocks/{category_ids}", get(wm_stockx::stock_category_stocks))
        .route(
            "/wm/stock/{stock_id}",
            get(wm_stockx::stock_get).delete(wm_stockx::stock_remove),
        )
        .route("/wm/stock", post(wm_stockx::stock_add).put(wm_stockx::stock_update))
        .route("/wm/stocktx/list", get(wm_stockx::stocktx_list))
        .route("/wm/stocktx/export", post(wm_stockx::stocktx_export))
        .route(
            "/wm/stocktx/{tx_id}",
            get(wm_stockx::stocktx_get).delete(wm_stockx::stocktx_remove),
        )
        .route("/wm/stocktx", post(wm_stockx::stocktx_add).put(wm_stockx::stocktx_update))
        .route("/wm/reservation/list", get(wm_stockx::reservation_list))
        .route("/wm/reservation/summary", get(wm_stockx::reservation_summary))
        .route("/wm/reservation/reserve", post(wm_stockx::reservation_reserve))
        .route("/wm/reservation/unreserve", post(wm_stockx::reservation_unreserve))
        .route("/wm/reservation/available/{material_id}", get(wm_stockx::reservation_available))
        .route("/wm/warehouse/{id}/twin", get(wm_stockx::warehouse_twin))
        .route("/wm/warehouse/{id}/twin/items/{kind}/{item_id}", get(wm_stockx::warehouse_twin_item))
        .route("/wm/miscissue/list", get(wm_miscdocs::misc_issue_list))
        .route("/wm/miscissue/export", post(wm_miscdocs::misc_issue_export))
        .route("/wm/miscissue/execute/{issue_id}", put(wm_miscdocs::misc_issue_execute))
        .route(
            "/wm/miscissue/{issue_id}",
            get(wm_miscdocs::misc_issue_get).delete(wm_miscdocs::misc_issue_remove),
        )
        .route("/wm/miscissue", post(wm_miscdocs::misc_issue_create).put(wm_miscdocs::misc_issue_update))
        .route("/wm/miscrecpt/list", get(wm_miscdocs::misc_recpt_list))
        .route("/wm/miscrecpt/export", post(wm_miscdocs::misc_recpt_export))
        .route("/wm/miscrecpt/execute/{recpt_id}", put(wm_miscdocs::misc_recpt_execute))
        .route(
            "/wm/miscrecpt/{recpt_id}",
            get(wm_miscdocs::misc_recpt_get).delete(wm_miscdocs::misc_recpt_remove),
        )
        .route("/wm/miscrecpt", post(wm_miscdocs::misc_recpt_create).put(wm_miscdocs::misc_recpt_update))
        .route("/wm/transfer/list", get(wm_miscdocs::transfer_list))
        .route("/wm/transfer/export", post(wm_miscdocs::transfer_export))
        .route("/wm/transfer/execute/{transfer_id}", put(wm_miscdocs::transfer_execute))
        .route("/wm/transfer/{transfer_id}/takeoff/cancel", put(wm_miscdocs::transfer_cancel_takeoff))
        .route("/wm/transfer/{transfer_id}/submit", post(wm_miscdocs::transfer_submit))
        .route("/wm/transfer/{transfer_id}/proc", get(wm_miscdocs::transfer_proc))
        .route(
            "/wm/transfer/{transfer_id}",
            get(wm_miscdocs::transfer_get).delete(wm_miscdocs::transfer_remove),
        )
        .route("/wm/transfer", post(wm_miscdocs::transfer_create).put(wm_miscdocs::transfer_update))
        .route("/wm/salesIssue/list", get(wm_salesdocs::sales_issue_list))
        .route("/wm/salesIssue/export", post(wm_salesdocs::sales_issue_export))
        .route("/wm/salesIssue/confirm/{issue_id}", put(wm_salesdocs::sales_issue_confirm))
        .route("/wm/salesIssue/complete/{issue_id}", put(wm_salesdocs::sales_issue_complete))
        .route(
            "/wm/salesIssue/{issue_id}/oqc",
            get(wm_salesdocs::sales_issue_oqc_receipts).post(wm_salesdocs::sales_issue_oqc_prepare),
        )
        .route("/wm/salesIssue/{issue_id}/picking", put(wm_salesdocs::sales_issue_picking))
        .route("/wm/salesIssue/{issue_id}/submit", post(wm_salesdocs::sales_issue_submit))
        .route("/wm/salesIssue/{issue_id}/proc", get(wm_salesdocs::sales_issue_proc))
        .route(
            "/wm/salesIssue/{issue_id}",
            get(wm_salesdocs::sales_issue_get).delete(wm_salesdocs::sales_issue_remove),
        )
        .route("/wm/salesIssue", post(wm_salesdocs::sales_issue_create).put(wm_salesdocs::sales_issue_update))
        // ---- Day 22 / Batch B-7：SN 身份 / 序列选择冻结 / 追溯授权 / 收货金额更正（4 Controller / 10 接口） ----
        .route("/wm/sn/reserve", post(wm_trace::sn_reserve))
        .route("/wm/sn/{identity_id}/retire", post(wm_trace::sn_retire))
        .route("/wm/sn/{identity_id}/aliases", post(wm_trace::sn_alias))
        .route("/wm/serial-selections", post(wm_trace::serial_selection_freeze))
        .route("/wm/serial-selections/version", get(wm_trace::serial_selection_version))
        .route(
            "/wm/trace-authorization/production-lot",
            get(wm_trace::trace_production_lots_get).post(wm_trace::trace_production_lot_post),
        )
        .route("/wm/trace-authorization/backflush-reservation", post(wm_trace::trace_backflush_reserve))
        .route("/wm/receipt-amount-correction", post(wm_trace::receipt_amount_correction_create))
        .route("/wm/receipt-amount-correction/{tx_id}", get(wm_trace::receipt_amount_correction_read))
        // ---- Day 23 / Batch B-8：委外发料 / 委外收货（2 Controller / 19 接口） ----
        .route("/wm/sc-issue/list/{subcontract_id}", get(wm_subcontract::sc_issue_list))
        .route("/wm/sc-issue/suggest/{subcontract_id}", get(wm_subcontract::sc_issue_suggest))
        .route("/wm/sc-issue/post/{issue_id}", put(wm_subcontract::sc_issue_post))
        .route(
            "/wm/sc-issue/{issue_id}",
            get(wm_subcontract::sc_issue_get).delete(wm_subcontract::sc_issue_remove),
        )
        .route("/wm/sc-issue", post(wm_subcontract::sc_issue_create))
        .route("/wm/sc-receive/list/{subcontract_id}", get(wm_subcontract::sc_receive_list))
        .route("/wm/sc-receive/locations/{warehouse_id}", get(wm_subcontract::sc_receive_locations))
        .route("/wm/sc-receive/post/{receive_id}", put(wm_subcontract::sc_receive_post))
        .route(
            "/wm/sc-receive/{receive_id}/dispositions",
            get(wm_subcontract::sc_receive_dispositions).post(wm_subcontract::sc_receive_record_disposition),
        )
        .route(
            "/wm/sc-receive/{receive_id}/dispositions/{disposition_id}/receipts",
            post(wm_subcontract::sc_receive_followup),
        )
        .route(
            "/wm/sc-receive/{receive_id}/replacement-serials",
            get(wm_subcontract::sc_receive_replacement_serials),
        )
        .route("/wm/sc-receive/{receive_id}/iqc", post(wm_subcontract::sc_receive_ensure_iqc))
        .route(
            "/wm/sc-receive/{receive_id}/serials",
            get(wm_subcontract::sc_receive_serials_get).put(wm_subcontract::sc_receive_serials_put),
        )
        .route(
            "/wm/sc-receive/{receive_id}",
            get(wm_subcontract::sc_receive_get).delete(wm_subcontract::sc_receive_remove),
        )
        .route("/wm/sc-receive", post(wm_subcontract::sc_receive_create))
}

pub(crate) fn page_params(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 200);
    (page, page_size)
}
