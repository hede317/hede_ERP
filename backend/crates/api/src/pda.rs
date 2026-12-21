//! Day 18 / Batch B-3：PDA 端路由（挂载于 `/api/v1/app/pda`，对应原版 `/app/pda/...`）：
//! AppPdaReceiveController、AppPdaStocktakingController（复用盘点计划核心）、
//! AppPdaBasedataController、AppPdaTodoController 与 WmStockTakingRecountController 的 PDA 复盘入口。

use axum::routing::{get, post, put};
use axum::Router;

use crate::erp::{wm_ops, wm_recv};
use crate::routes::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        // AppPdaReceiveController（5）
        .route("/wm/receive/todo", get(wm_recv::pda_receive_todo))
        .route("/wm/receive/{id}", get(wm_recv::receive_get))
        .route("/wm/receive/{id}/line/confirm", post(wm_recv::pda_receive_line_confirm))
        .route("/wm/receive/{id}/shelf", put(wm_recv::receive_shelf))
        .route("/wm/receive/{id}/finish", post(wm_recv::receive_execute))
        // AppPdaStocktakingController（6）+ WmStockTakingRecountController PDA 复盘
        .route("/wm/stocktaking/todo", get(wm_recv::pda_stocktaking_todo))
        .route("/wm/stocktaking/create", post(wm_ops::stocktaking_create))
        .route("/wm/stocktaking/{id}", get(wm_ops::stocktaking_get))
        .route("/wm/stocktaking/{id}/generateLines", put(wm_ops::stocktaking_generate_lines))
        .route("/wm/stocktaking/{id}/line/count", post(wm_recv::pda_stocktaking_line_count))
        .route("/wm/stocktaking/{id}/post", post(wm_ops::stocktaking_post_adjustment))
        .route("/wm/stocktaking/{id}/recount", post(wm_ops::stocktaking_recount))
        // AppPdaBasedataController（1）
        .route("/basedata/sync", get(wm_recv::pda_basedata_sync))
        // AppPdaTodoController（1）
        .route("/todo/summary", get(wm_recv::pda_todo_summary))
}
