//! 财务深化（配置驱动，基于 `bill` 通用单据引擎）：汇率管理（gl_currency_rate）与固定资产卡片（fa_asset）。

use crate::bill_api;

use super::bill::{Action, BillSpec, Effect, Field, Kind};

// ==================== 汇率管理 ====================
static RATE_FIELDS: &[Field] = &[
    Field { col: "currency", kind: Kind::Text, required: true },
    Field { col: "base_currency", kind: Kind::Text, required: false },
    Field { col: "rate_date", kind: Kind::Date, required: true },
    Field { col: "rate", kind: Kind::Num, required: true },
    Field { col: "rate_type", kind: Kind::Text, required: false },
];
pub(crate) static RATE: BillSpec = BillSpec {
    table: "gl_currency_rate",
    pk: "rate_id",
    no_col: "",
    no_letter: "",
    status_col: "",
    initial_status: "",
    editable: &[],
    select: "rate_id, currency, base_currency, rate_date, rate_type, rate, source, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR currency ILIKE '%' || $1 || '%' OR base_currency ILIKE '%' || $1 || '%' OR rate_type ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: RATE_FIELDS,
    lines: None,
    sums: &[],
    actions: &[],
};

// ==================== 固定资产卡片 ====================
static ASSET_FIELDS: &[Field] = &[
    Field { col: "asset_no", kind: Kind::Text, required: true },
    Field { col: "asset_name", kind: Kind::Text, required: true },
    Field { col: "category_id", kind: Kind::Int, required: true },
    Field { col: "original_value", kind: Kind::Num, required: true },
    Field { col: "salvage_value", kind: Kind::Num, required: false },
    Field { col: "useful_life", kind: Kind::Int, required: true },
    Field { col: "depreciation_method", kind: Kind::Text, required: false },
    Field { col: "acquisition_date", kind: Kind::Date, required: false },
    Field { col: "in_use_date", kind: Kind::OptDate, required: false },
    Field { col: "location", kind: Kind::Text, required: false },
    Field { col: "cumulative_depreciation", kind: Kind::Num, required: true },
    Field { col: "net_book_value", kind: Kind::Num, required: true },
];
static ASSET_ACTIONS: &[Action] = &[Action { name: "dispose", from: &["IN_USE"], to: "DISPOSED", effect: Effect::None, stamp_now: &[] }];
pub(crate) static ASSET: BillSpec = BillSpec {
    table: "fa_asset",
    pk: "asset_id",
    no_col: "",
    no_letter: "",
    status_col: "status",
    initial_status: "IN_USE",
    editable: &[],
    select: "asset_id, asset_no, asset_name, category_id, original_value, salvage_value, useful_life, depreciation_method, acquisition_date, in_use_date, location, cumulative_depreciation, net_book_value, status, create_time",
    extra_select: "",
    search: "(CAST($1 AS text) IS NULL OR asset_no ILIKE '%' || $1 || '%' OR asset_name ILIKE '%' || $1 || '%' OR location ILIKE '%' || $1 || '%' OR depreciation_method ILIKE '%' || $1 || '%')",
    lookups: &[],
    fields: ASSET_FIELDS,
    lines: None,
    sums: &[],
    actions: ASSET_ACTIONS,
};

bill_api!(RATE, rate_list, rate_get, rate_create, rate_update, rate_remove, rate_action);
crate::scoped_bill_api!(ASSET, asset_list, asset_get, asset_create, asset_update, asset_remove, asset_action, "fa_asset", "create_by");
