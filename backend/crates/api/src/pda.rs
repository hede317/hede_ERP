//! Day 18 / Batch B-3：PDA 端路由（挂载于 `/api/v1/app/pda`，对应原版 `/app/pda/...`）：
//! AppPdaReceiveController、AppPdaStocktakingController（复用盘点计划核心）、
//! AppPdaBasedataController、AppPdaTodoController 与 WmStockTakingRecountController 的 PDA 复盘入口。

use axum::routing::{get, post, put};
use axum::Router;

use crate::erp::{wm_ops, wm_pda, wm_recv};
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
        // Day 20 / Batch B-5：PDA 仓储执行（生产发料 4 / 生产退料 4 / 上料交接 4 / 库存移库 6）
        .route("/wm/issue/todo", get(wm_pda::pda_issue_todo))
        .route("/wm/issue/{issueId}", get(wm_pda::pda_issue_detail))
        .route("/wm/issue/{issueId}/line/pick", post(wm_pda::pda_issue_pick))
        .route("/wm/issue/{issueId}/finish", post(wm_pda::pda_issue_finish))
        .route("/wm/return/todo", get(wm_pda::pda_return_todo))
        .route("/wm/return/{returnId}", get(wm_pda::pda_return_detail))
        .route("/wm/return/{returnId}/line/confirm", post(wm_pda::pda_return_confirm))
        .route("/wm/return/{returnId}/finish", post(wm_pda::pda_return_finish))
        .route("/wm/handover/todo", get(wm_pda::pda_handover_todo))
        .route("/wm/handover/{handoverId}", get(wm_pda::pda_handover_detail))
        .route("/wm/handover/{handoverId}/line/confirm", post(wm_pda::pda_handover_confirm))
        .route("/wm/handover/{handoverId}/sign", post(wm_pda::pda_handover_sign))
        .route("/wm/transfer/todo", get(wm_pda::pda_transfer_todo))
        .route("/wm/transfer/{transferId}", get(wm_pda::pda_transfer_detail))
        .route("/wm/transfer/{transferId}/line/takeoff", post(wm_pda::pda_transfer_takeoff))
        .route("/wm/transfer/{transferId}/shelf", put(wm_pda::pda_transfer_shelf))
        .route("/wm/transfer/{transferId}/takeoff/cancel", put(wm_pda::pda_transfer_cancel_takeoff))
        .route("/wm/transfer/{transferId}/execute", post(wm_pda::pda_transfer_execute))
        // AppPdaSalesIssueController（5）：PDA 销售出库（待办/详情/拣货库位/扫码核对/完成）
        .route("/wm/sales-issue/todo", get(wm_pda::pda_sales_issue_todo))
        .route("/wm/sales-issue/{issueId}", get(wm_pda::pda_sales_issue_detail))
        .route("/wm/sales-issue/{issueId}/lines/{lineId}/location", put(wm_pda::pda_sales_issue_prepare_location))
        .route("/wm/sales-issue/{issueId}/scan", post(wm_pda::pda_sales_issue_scan))
        .route("/wm/sales-issue/{issueId}/complete", post(wm_pda::pda_sales_issue_complete))
}
