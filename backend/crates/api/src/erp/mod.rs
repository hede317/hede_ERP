pub mod finance;
pub mod material;
pub mod options;
pub mod production;
pub mod purchase;
pub mod requisition;
pub mod sales_order;
pub mod util;
pub mod warehouse;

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
        .route("/so/orderheader/cancel/{so_id}", put(sales_order::cancel))
        .route("/so/orderheader/close/{so_id}", put(sales_order::close))
        .route("/so/orderheader/{so_id}", get(sales_order::get))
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
}

pub(crate) fn page_params(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 200);
    (page, page_size)
}
