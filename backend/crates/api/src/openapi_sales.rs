//! 销售域 OpenAPI 路径登记（Day 106 / phase107）。
//! 覆盖 /api/v1/erp/so/* 的订单补充、客户订单、报价、合同、价格表、退货、发票、报表与定价，
//! 以及配置驱动单据引擎提供的 /so/quotations、/so/contracts、/so/price-lists、/so/returns、/so/invoices
//! 与客户信用占用/额度接口。

use serde_json::{json, Map, Value};

fn get_op(summary: &str, desc: &str) -> Value {
    json!({
        "summary": summary,
        "description": summary,
        "responses": {"200": {"description": desc}}
    })
}

fn list_op(summary: &str, desc: &str) -> Value {
    json!({
        "summary": summary,
        "description": summary,
        "parameters": [
            {"name": "page", "in": "query", "schema": {"type": "integer", "default": 1}},
            {"name": "pageSize", "in": "query", "schema": {"type": "integer", "default": 10}},
            {"name": "keyword", "in": "query", "schema": {"type": "string"}},
            {"name": "status", "in": "query", "schema": {"type": "string"}}
        ],
        "responses": {"200": {"description": desc}}
    })
}

fn export_op(summary: &str) -> Value {
    json!({
        "summary": summary,
        "description": summary,
        "parameters": [
            {"name": "keyword", "in": "query", "schema": {"type": "string"}}
        ],
        "responses": {"200": {"description": "导出文件流"}}
    })
}

fn write_op(method: &str, summary: &str, created: bool) -> Value {
    let code = if created { "201" } else { "200" };
    let desc = if created { "已创建" } else { "操作结果" };
    let mut op = json!({
        "summary": summary,
        "description": summary,
        "responses": {code: {"description": desc}}
    });
    if method == "post" || method == "put" {
        op["requestBody"] = json!({
            "required": false,
            "content": {"application/json": {"schema": {"type": "object"}}}
        });
    }
    op
}

fn item(ops: Vec<(&str, Value)>) -> Value {
    let mut map = Map::new();
    for (method, op) in ops {
        map.insert(method.to_string(), op);
    }
    Value::Object(map)
}

/// 补充路径参数声明（OpenAPI 要求路径模板中的参数必须在 parameters 中声明）。
fn add_path(paths: &mut Map<String, Value>, path: &str, mut item: Value) {
    let mut params: Vec<Value> = Vec::new();
    for part in path.split('{').skip(1) {
        if let Some(name) = part.split('}').next() {
            let is_action = name == "action";
            params.push(json!({
                "name": name,
                "in": "path",
                "required": true,
                "schema": {"type": if is_action { "string" } else { "integer" }, "format": if is_action { "string" } else { "int64" }}
            }));
        }
    }
    if !params.is_empty() {
        if let Some(obj) = item.as_object_mut() {
            for (_, op) in obj.iter_mut() {
                if let Some(op_obj) = op.as_object_mut() {
                    let entry = op_obj.entry("parameters").or_insert_with(|| json!([]));
                    if let Some(arr) = entry.as_array_mut() {
                        arr.extend(params.clone());
                    }
                }
            }
        }
    }
    paths.insert(path.to_string(), item);
}

pub fn sales_paths() -> Value {
    let mut paths = Map::new();

    // ---- 销售订单补充 ----
    add_path(&mut paths, "/api/v1/erp/so/orderheader/export", item(vec![("post", export_op("导出销售订单"))]));
    add_path(&mut paths, "/api/v1/erp/so/orderheader/fulfill/{soId}", item(vec![("put", write_op("put", "完成销售订单履约", false))]));
    add_path(&mut paths, "/api/v1/erp/so/orderheader/resolvePrice", item(vec![("get", list_op("解析销售价格", "列表"))]));
    add_path(&mut paths, "/api/v1/erp/so/orderheader/resolvePriceDetails", item(vec![("get", list_op("解析销售价格明细", "列表"))]));
    add_path(&mut paths, "/api/v1/erp/so/orderheader/{soId}/proc", item(vec![("get", get_op("销售订单流程实例", "详情"))]));
    add_path(&mut paths, "/api/v1/erp/so/orderheader/{soId}/submit", item(vec![("post", write_op("post", "提交销售订单审批", false))]));

    // ---- 客户订单 ----
    add_path(&mut paths, "/api/v1/erp/so/customerOrder/list", item(vec![("get", list_op("客户订单分页列表", "分页结果"))]));
    add_path(&mut paths, "/api/v1/erp/so/customerOrder/export", item(vec![("post", export_op("导出客户订单"))]));
    add_path(&mut paths, "/api/v1/erp/so/customerOrder/{id}", item(vec![
        ("get", get_op("客户订单详情", "详情")),
        ("delete", write_op("delete", "删除客户订单", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/customerOrder", item(vec![
        ("post", write_op("post", "新增客户订单", true)),
        ("put", write_op("put", "修改客户订单", false)),
    ]));

    // ---- 旧版销售报价 ----
    add_path(&mut paths, "/api/v1/erp/so/quotation/list", item(vec![("get", list_op("销售报价分页列表", "分页结果"))]));
    add_path(&mut paths, "/api/v1/erp/so/quotation/export", item(vec![("post", export_op("导出销售报价"))]));
    add_path(&mut paths, "/api/v1/erp/so/quotation/confirm/{quotationId}", item(vec![("put", write_op("put", "确认销售报价", false))]));
    add_path(&mut paths, "/api/v1/erp/so/quotation/convertToOrder/{quotationId}", item(vec![("post", write_op("post", "销售报价转订单", false))]));
    add_path(&mut paths, "/api/v1/erp/so/quotation/{quotationId}", item(vec![
        ("get", get_op("销售报价详情", "详情")),
        ("delete", write_op("delete", "删除销售报价", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/quotation", item(vec![
        ("post", write_op("post", "新增销售报价", true)),
        ("put", write_op("put", "修改销售报价", false)),
    ]));

    // ---- 旧版销售合同 ----
    add_path(&mut paths, "/api/v1/erp/so/contract/list", item(vec![("get", list_op("销售合同分页列表", "分页结果"))]));
    add_path(&mut paths, "/api/v1/erp/so/contract/export", item(vec![("post", export_op("导出销售合同"))]));
    add_path(&mut paths, "/api/v1/erp/so/contract/submit", item(vec![("post", write_op("post", "提交销售合同审批", false))]));
    add_path(&mut paths, "/api/v1/erp/so/contract/terminate", item(vec![("post", write_op("post", "终止销售合同", false))]));
    add_path(&mut paths, "/api/v1/erp/so/contract/procInsId/{contractIdStr}", item(vec![("get", get_op("销售合同流程实例", "详情"))]));
    add_path(&mut paths, "/api/v1/erp/so/contract/{id}", item(vec![
        ("get", get_op("销售合同详情", "详情")),
        ("delete", write_op("delete", "删除销售合同", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/contract", item(vec![
        ("post", write_op("post", "新增销售合同", true)),
        ("put", write_op("put", "修改销售合同", false)),
    ]));

    // ---- 旧版价格表 ----
    add_path(&mut paths, "/api/v1/erp/so/price-list/list", item(vec![("get", list_op("价格表分页列表", "分页结果"))]));
    add_path(&mut paths, "/api/v1/erp/so/price-list/export", item(vec![("post", export_op("导出价格表"))]));
    add_path(&mut paths, "/api/v1/erp/so/price-list/{id}", item(vec![
        ("get", get_op("价格表详情", "详情")),
        ("delete", write_op("delete", "删除价格表", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/price-list", item(vec![
        ("post", write_op("post", "新增价格表", true)),
        ("put", write_op("put", "修改价格表", false)),
    ]));

    // ---- 旧版销售退货 ----
    add_path(&mut paths, "/api/v1/erp/so/return/list", item(vec![("get", list_op("销售退货分页列表", "分页结果"))]));
    add_path(&mut paths, "/api/v1/erp/so/return/export", item(vec![("post", export_op("导出销售退货"))]));
    add_path(&mut paths, "/api/v1/erp/so/return/source-outs", item(vec![("get", list_op("可选销售出库单", "列表"))]));
    add_path(&mut paths, "/api/v1/erp/so/return/source-outs/sn", item(vec![("get", list_op("按 SN 查询可退销售出库", "列表"))]));
    add_path(&mut paths, "/api/v1/erp/so/return/confirm/{returnId}", item(vec![("put", write_op("put", "确认销售退货", false))]));
    add_path(&mut paths, "/api/v1/erp/so/return/execute/{returnId}", item(vec![("put", write_op("put", "执行销售退货", false))]));
    add_path(&mut paths, "/api/v1/erp/so/return/{returnId}/proc", item(vec![("get", get_op("销售退货流程实例", "详情"))]));
    add_path(&mut paths, "/api/v1/erp/so/return/{returnId}/submit", item(vec![("post", write_op("post", "提交销售退货审批", false))]));
    add_path(&mut paths, "/api/v1/erp/so/return/{returnId}", item(vec![
        ("get", get_op("销售退货详情", "详情")),
        ("delete", write_op("delete", "删除销售退货", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/return", item(vec![
        ("post", write_op("post", "新增销售退货", true)),
        ("put", write_op("put", "修改销售退货", false)),
    ]));

    // ---- 旧版销售发票 ----
    add_path(&mut paths, "/api/v1/erp/so/invoice/list", item(vec![("get", list_op("销售发票分页列表", "分页结果"))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/export", item(vec![("post", export_op("导出销售发票"))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/cancel/{id}", item(vec![("put", write_op("put", "作废销售发票", false))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/verify/{id}", item(vec![("put", write_op("put", "校验销售发票", false))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/redFlush/{id}", item(vec![("put", write_op("put", "销售发票红冲", false))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/draft-from-order/{soId}", item(vec![("post", write_op("post", "按销售订单生成发票草稿", false))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/{invoiceId}/proc", item(vec![("get", get_op("销售发票流程实例", "详情"))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/{invoiceId}/submit", item(vec![("post", write_op("post", "提交销售发票审批", false))]));
    add_path(&mut paths, "/api/v1/erp/so/invoice/{invoiceId}", item(vec![
        ("get", get_op("销售发票详情", "详情")),
        ("delete", write_op("delete", "删除销售发票", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/invoice", item(vec![
        ("post", write_op("post", "新增销售发票", true)),
        ("put", write_op("put", "修改销售发票", false)),
    ]));

    // ---- 销售报表与定价 ----
    add_path(&mut paths, "/api/v1/erp/so/report/customerRanking", item(vec![("get", get_op("销售客户排行报表", "列表"))]));
    add_path(&mut paths, "/api/v1/erp/so/report/execution", item(vec![("get", get_op("销售执行报表", "列表"))]));
    add_path(&mut paths, "/api/v1/erp/so/pricing/resolve", item(vec![("get", get_op("销售定价解析", "列表"))]));

    // ---- 配置驱动单据：报价单 / 合同 / 价格表 ----
    add_path(&mut paths, "/api/v1/erp/so/quotations", item(vec![
        ("get", list_op("销售报价单列表", "分页结果")),
        ("post", write_op("post", "创建销售报价单", true)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/quotations/{id}", item(vec![
        ("get", get_op("销售报价单详情", "详情")),
        ("put", write_op("put", "修改销售报价单", false)),
        ("delete", write_op("delete", "删除销售报价单", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/quotations/{id}/actions/{action}", item(vec![("post", write_op("post", "销售报价单动作", false))]));

    add_path(&mut paths, "/api/v1/erp/so/contracts", item(vec![
        ("get", list_op("销售合同列表", "分页结果")),
        ("post", write_op("post", "创建销售合同", true)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/contracts/{id}", item(vec![
        ("get", get_op("销售合同详情", "详情")),
        ("put", write_op("put", "修改销售合同", false)),
        ("delete", write_op("delete", "删除销售合同", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/contracts/{id}/actions/{action}", item(vec![("post", write_op("post", "销售合同动作", false))]));

    add_path(&mut paths, "/api/v1/erp/so/price-lists", item(vec![
        ("get", list_op("价格表记录列表", "分页结果")),
        ("post", write_op("post", "创建价格表记录", true)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/price-lists/{id}", item(vec![
        ("get", get_op("价格表记录详情", "详情")),
        ("put", write_op("put", "修改价格表记录", false)),
        ("delete", write_op("delete", "删除价格表记录", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/price-lists/{id}/actions/{action}", item(vec![("post", write_op("post", "价格表记录动作", false))]));

    // ---- 客户信用 ----
    add_path(&mut paths, "/api/v1/erp/so/credits", item(vec![
        ("get", list_op("客户信用占用列表", "分页结果")),
        ("post", write_op("post", "创建客户信用占用", true)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/credits/{id}", item(vec![
        ("put", write_op("put", "更新客户信用占用", false)),
        ("delete", write_op("delete", "删除客户信用占用", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/credits/{id}/actions/{action}", item(vec![("post", write_op("post", "客户信用占用动作", false))]));
    add_path(&mut paths, "/api/v1/erp/so/credit-limits", item(vec![
        ("get", list_op("客户信用额度列表", "分页结果")),
        ("post", write_op("post", "创建客户信用额度", true)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/credit-limits/{id}", item(vec![
        ("put", write_op("put", "更新客户信用额度", false)),
        ("delete", write_op("delete", "删除客户信用额度", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/credit-summary", item(vec![("get", get_op("客户信用汇总", "汇总"))]));

    // ---- 配置驱动单据：退货单 / 发票单 ----
    add_path(&mut paths, "/api/v1/erp/so/returns", item(vec![
        ("get", list_op("销售退货单列表", "分页结果")),
        ("post", write_op("post", "创建销售退货单", true)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/returns/{id}", item(vec![
        ("get", get_op("销售退货单详情", "详情")),
        ("put", write_op("put", "更新销售退货单", false)),
        ("delete", write_op("delete", "删除销售退货单", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/returns/{id}/actions/{action}", item(vec![("post", write_op("post", "销售退货单动作", false))]));

    add_path(&mut paths, "/api/v1/erp/so/invoices", item(vec![
        ("get", list_op("销售发票单列表", "分页结果")),
        ("post", write_op("post", "创建销售发票单", true)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/invoices/{id}", item(vec![
        ("get", get_op("销售发票单详情", "详情")),
        ("put", write_op("put", "更新销售发票单", false)),
        ("delete", write_op("delete", "删除销售发票单", false)),
    ]));
    add_path(&mut paths, "/api/v1/erp/so/invoices/{id}/actions/{action}", item(vec![("post", write_op("post", "销售发票单动作", false))]));

    Value::Object(paths)
}

/// 销售域英文摘要（与 `sales_paths` 的 summary 逐条对应）。
pub const SALES_EN_SUMMARIES: &[(&str, &str)] = &[
    ("导出销售订单", "Export sales orders"),
    ("完成销售订单履约", "Fulfill sales order"),
    ("解析销售价格", "Resolve sales price"),
    ("解析销售价格明细", "Resolve sales price details"),
    ("销售订单流程实例", "Sales order process instance"),
    ("提交销售订单审批", "Submit sales order for approval"),
    ("客户订单分页列表", "Customer order paginated list"),
    ("导出客户订单", "Export customer orders"),
    ("客户订单详情", "Customer order detail"),
    ("删除客户订单", "Delete customer order"),
    ("新增客户订单", "Create customer order"),
    ("修改客户订单", "Update customer order"),
    ("销售报价分页列表", "Sales quotation paginated list"),
    ("导出销售报价", "Export sales quotations"),
    ("确认销售报价", "Confirm sales quotation"),
    ("销售报价转订单", "Convert sales quotation to order"),
    ("销售报价详情", "Sales quotation detail"),
    ("删除销售报价", "Delete sales quotation"),
    ("新增销售报价", "Create sales quotation"),
    ("修改销售报价", "Update sales quotation"),
    ("销售合同分页列表", "Sales contract paginated list"),
    ("导出销售合同", "Export sales contracts"),
    ("提交销售合同审批", "Submit sales contract for approval"),
    ("终止销售合同", "Terminate sales contract"),
    ("销售合同流程实例", "Sales contract process instance"),
    ("销售合同详情", "Sales contract detail"),
    ("删除销售合同", "Delete sales contract"),
    ("新增销售合同", "Create sales contract"),
    ("修改销售合同", "Update sales contract"),
    ("价格表分页列表", "Price list paginated list"),
    ("导出价格表", "Export price lists"),
    ("价格表详情", "Price list detail"),
    ("删除价格表", "Delete price list"),
    ("新增价格表", "Create price list"),
    ("修改价格表", "Update price list"),
    ("销售退货分页列表", "Sales return paginated list"),
    ("导出销售退货", "Export sales returns"),
    ("可选销售出库单", "Sales issue candidates for return"),
    ("按 SN 查询可退销售出库", "Sales issue candidates by SN"),
    ("确认销售退货", "Confirm sales return"),
    ("执行销售退货", "Execute sales return"),
    ("销售退货流程实例", "Sales return process instance"),
    ("提交销售退货审批", "Submit sales return for approval"),
    ("销售退货详情", "Sales return detail"),
    ("删除销售退货", "Delete sales return"),
    ("新增销售退货", "Create sales return"),
    ("修改销售退货", "Update sales return"),
    ("销售发票分页列表", "Sales invoice paginated list"),
    ("导出销售发票", "Export sales invoices"),
    ("作废销售发票", "Cancel sales invoice"),
    ("校验销售发票", "Verify sales invoice"),
    ("销售发票红冲", "Red-flush sales invoice"),
    ("按销售订单生成发票草稿", "Draft invoice from sales order"),
    ("销售发票流程实例", "Sales invoice process instance"),
    ("提交销售发票审批", "Submit sales invoice for approval"),
    ("销售发票详情", "Sales invoice detail"),
    ("删除销售发票", "Delete sales invoice"),
    ("新增销售发票", "Create sales invoice"),
    ("修改销售发票", "Update sales invoice"),
    ("销售客户排行报表", "Sales customer ranking report"),
    ("销售执行报表", "Sales execution report"),
    ("销售定价解析", "Resolve sales pricing"),
    ("销售报价单列表", "Sales quotation document list"),
    ("创建销售报价单", "Create sales quotation document"),
    ("销售报价单详情", "Sales quotation document detail"),
    ("修改销售报价单", "Update sales quotation document"),
    ("删除销售报价单", "Delete sales quotation document"),
    ("销售报价单动作", "Sales quotation document action"),
    ("销售合同列表", "Sales contract document list"),
    ("创建销售合同", "Create sales contract document"),
    ("销售合同详情", "Sales contract document detail"),
    ("修改销售合同", "Update sales contract document"),
    ("删除销售合同", "Delete sales contract document"),
    ("销售合同动作", "Sales contract document action"),
    ("价格表记录列表", "Price list record list"),
    ("创建价格表记录", "Create price list record"),
    ("价格表记录详情", "Price list record detail"),
    ("修改价格表记录", "Update price list record"),
    ("删除价格表记录", "Delete price list record"),
    ("价格表记录动作", "Price list record action"),
    ("客户信用占用列表", "Customer credit usage list"),
    ("创建客户信用占用", "Create customer credit usage"),
    ("更新客户信用占用", "Update customer credit usage"),
    ("删除客户信用占用", "Delete customer credit usage"),
    ("客户信用占用动作", "Customer credit usage action"),
    ("客户信用额度列表", "Customer credit limit list"),
    ("创建客户信用额度", "Create customer credit limit"),
    ("更新客户信用额度", "Update customer credit limit"),
    ("删除客户信用额度", "Delete customer credit limit"),
    ("客户信用汇总", "Customer credit summary"),
    ("销售退货单列表", "Sales return document list"),
    ("创建销售退货单", "Create sales return document"),
    ("销售退货单详情", "Sales return document detail"),
    ("更新销售退货单", "Update sales return document"),
    ("删除销售退货单", "Delete sales return document"),
    ("销售退货单动作", "Sales return document action"),
    ("销售发票单列表", "Sales invoice document list"),
    ("创建销售发票单", "Create sales invoice document"),
    ("销售发票单详情", "Sales invoice document detail"),
    ("更新销售发票单", "Update sales invoice document"),
    ("删除销售发票单", "Delete sales invoice document"),
    ("销售发票单动作", "Sales invoice document action"),
];

/// 销售域英文响应描述。
pub const SALES_EN_RESPONSES: &[(&str, &str)] = &[
    ("操作结果", "Operation result"),
    ("导出文件流", "Exported file stream"),
    ("汇总", "Summary"),
];