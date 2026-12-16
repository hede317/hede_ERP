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
}

pub(crate) fn page_params(page: Option<i64>, page_size: Option<i64>) -> (i64, i64) {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 200);
    (page, page_size)
}
