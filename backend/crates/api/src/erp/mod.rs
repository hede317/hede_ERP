pub mod finance;
pub mod material;
pub mod sales_order;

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
}

pub(crate) fn page_params(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 200);
    (page, page_size)
}
