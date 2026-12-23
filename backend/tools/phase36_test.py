#!/usr/bin/env python3
"""hede_ERP Day 27 / Batch B-10：erp/bd 基础资料 1:1 复刻（18 Controller / 143 接口）。
覆盖：供应商/客户/物料分类/计量单位/车间/工位/工序/序列号规则/分类属性/物料供应商/物料属性值
     标准 CRUD + 导出 + 选项接口；BOM 主表/明细/替代料；工艺路线；物料供应商价格报表。
用法：python3 backend/tools/phase36_test.py
"""
import json
import subprocess
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)


def call(path, method="GET", body=None, token=None, raw=False):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=h,
        method=method,
    )
    try:
        with urllib.request.urlopen(req) as r:
            data = r.read()
            if raw:
                return r.status, data
            return r.status, json.loads(data.decode() or "{}")
    except urllib.error.HTTPError as e:
        text = e.read().decode()
        try:
            return e.code, json.loads(text)
        except Exception:
            return e.code, {"raw": text[:400]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:340])


def login():
    _, c = call("/auth/code")
    d = c.get("data") or {}
    _, r = call("/auth/login", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": d.get("debugCode"), "uuid": d.get("uuid"),
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def cleanup():
    codes = f"'{SUF}'"
    psql(
        f"DELETE FROM bd_bom_alternative WHERE tenant_id='000000' AND (alt_material_code LIKE 'IF%' AND bom_id IN (SELECT bom_id FROM bd_bom WHERE bom_name LIKE '%{SUF}%'));"
        f"DELETE FROM bd_bom_detail WHERE tenant_id='000000' AND bom_id IN (SELECT bom_id FROM bd_bom WHERE bom_name LIKE '%{SUF}%');"
        f"DELETE FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE '%{SUF}%';"
        f"DELETE FROM bd_routing_step WHERE tenant_id='000000' AND routing_id IN (SELECT routing_id FROM bd_routing WHERE routing_code LIKE '%{SUF}%');"
        f"DELETE FROM bd_routing WHERE tenant_id='000000' AND routing_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_material_attribute_value WHERE tenant_id='000000' AND material_id=1;"
        f"DELETE FROM bd_category_attribute WHERE tenant_id='000000' AND attr_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_trace_number_default WHERE tenant_id='000000' AND rule_id IN (SELECT rule_id FROM bd_serial_number_rule WHERE rule_code LIKE '%{SUF}%');"
        f"DELETE FROM bd_serial_number_rule WHERE tenant_id='000000' AND rule_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_material_vendor WHERE tenant_id='000000' AND material_id=1;"
        f"DELETE FROM bd_process WHERE tenant_id='000000' AND process_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_workstation WHERE tenant_id='000000' AND workstation_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_workshop WHERE tenant_id='000000' AND workshop_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_unit_of_measure WHERE tenant_id='000000' AND uom_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_material_category WHERE tenant_id='000000' AND category_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_client WHERE tenant_id='000000' AND client_code LIKE '%{SUF}%';"
        f"DELETE FROM bd_vendor WHERE tenant_id='000000' AND vendor_code LIKE '%{SUF}%';"
    )


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    value = r[1].get("data")
    return value if isinstance(value, dict) else {}


def items(r):
    value = r[1].get("data")
    if isinstance(value, dict):
        return value.get("items") or []
    return value if isinstance(value, list) else []


def main():
    global P, F
    print("== Day 27 / Batch B-10：erp/bd 基础资料 142 接口回归 ==")
    cleanup()
    token = login()
    check("admin 登录", bool(token))
    if not token:
        return

    # 供应商
    r = call("/api/v1/erp/bd/vendor", "POST", {
        "vendorCode": f"TV{SUF}", "vendorName": "测试供应商", "contactPerson": "张三",
        "phone": "13800000000", "status": "0",
    }, token)
    check("供应商新增", ok(r), r)
    vendor_id = data(r).get("vendor_id")
    check("供应商详情", ok(call(f"/api/v1/erp/bd/vendor/{vendor_id}", token=token)), "")
    check("供应商列表", ok(call("/api/v1/erp/bd/vendor/list?page=1&pageSize=5", token=token)), "")
    check("供应商编辑回显", ok(call(f"/api/v1/erp/bd/vendor/{vendor_id}/edit", token=token)), "")
    check("供应商部门选项", ok(call("/api/v1/erp/bd/vendor/assignment/departments", token=token)), "")
    check("供应商负责人选项", ok(call("/api/v1/erp/bd/vendor/assignment/people", token=token)), "")
    r = call("/api/v1/erp/bd/vendor", "PUT", {
        "vendorId": vendor_id, "vendorCode": f"TV{SUF}", "vendorName": "测试供应商改", "status": "0",
    }, token)
    check("供应商修改", ok(r), r)
    r = call("/api/v1/erp/bd/vendor/export", "POST", {}, token, raw=True)
    check("供应商导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # 客户
    r = call("/api/v1/erp/bd/client", "POST", {
        "clientCode": f"TC{SUF}", "clientName": "测试客户", "tel": "0571-88888888",
    }, token)
    check("客户新增", ok(r), r)
    client_id = data(r).get("client_id")
    check("客户列表", ok(call("/api/v1/erp/bd/client/list?page=1&pageSize=5", token=token)), "")
    check("客户编辑回显", ok(call(f"/api/v1/erp/bd/client/{client_id}/edit", token=token)), "")
    r = call("/api/v1/erp/bd/client/export", "POST", {}, token, raw=True)
    check("客户导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # 物料分类
    r = call("/api/v1/erp/bd/category", "POST", {
        "parentId": 0, "categoryCode": f"TCT{SUF}", "categoryName": "测试分类",
        "sortOrder": 99, "status": 0,
    }, token)
    check("分类新增", ok(r), r)
    category_id = data(r).get("category_id")
    check("分类列表", ok(call("/api/v1/erp/bd/category/list?page=1&pageSize=5", token=token)), "")
    check("分类全部子级", ok(call(f"/api/v1/erp/bd/category/allChildrenIds/{category_id}", token=token)), "")
    check("分类排除子树", ok(call(f"/api/v1/erp/bd/category/list/exclude/{category_id}", token=token)), "")
    r = call(f"/api/v1/erp/bd/category/{category_id}/move", "PUT", {"parentId": 0}, token)
    check("分类移动", ok(r), r)
    r = call(f"/api/v1/erp/bd/category/{category_id}/status", "PUT", {"status": 1}, token)
    check("分类启停", ok(r), r)
    r = call("/api/v1/erp/bd/category/export", "POST", {}, token, raw=True)
    check("分类导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # 计量单位
    r = call("/api/v1/erp/bd/measure", "POST", {
        "uomCode": f"TU{SUF}", "uomName": "测试单位", "uomSymbol": "tu",
        "category": "数量", "isBase": 1, "conversionRate": 1, "quantityScale": 6, "status": 0,
    }, token)
    check("计量单位新增", ok(r), r)
    uom_id = data(r).get("uom_id")
    check("计量单位全部", ok(call("/api/v1/erp/bd/measure/all", token=token)), "")
    check("计量单位分类", ok(call("/api/v1/erp/bd/measure/categories", token=token)), "")
    check("计量单位按主单位", ok(call(f"/api/v1/erp/bd/measure/byPrimary/{uom_id}", token=token)), "")
    r = call(f"/api/v1/erp/bd/measure/{uom_id}/confirm-quantity", "POST", {"quantityScale": 4}, token)
    check("计量单位精度确认", ok(r), r)
    check("数量上下文", ok(call("/api/v1/erp/bd/measure/quantity-context", token=token)), "")
    r = call("/api/v1/erp/bd/measure/export", "POST", {}, token, raw=True)
    check("计量单位导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # 车间 / 工位 / 工序
    r = call("/api/v1/erp/bd/workshop", "POST", {
        "workshopCode": f"TW{SUF}", "workshopName": "测试车间", "managerId": 1,
        "managerName": "admin", "deptId": 1, "deptName": "总部", "status": 0,
    }, token)
    check("车间新增", ok(r), r)
    workshop_id = data(r).get("workshop_id")
    check("车间列表", ok(call("/api/v1/erp/bd/workshop/list?page=1&pageSize=5", token=token)), "")
    check("车间部门选项", ok(call("/api/v1/erp/bd/workshop/assignment/departments", token=token)), "")
    check("车间负责人选项", ok(call("/api/v1/erp/bd/workshop/assignment/managers", token=token)), "")
    check("车间编辑回显", ok(call(f"/api/v1/erp/bd/workshop/{workshop_id}/edit", token=token)), "")

    r = call("/api/v1/erp/bd/workstation", "POST", {
        "workstationCode": f"TWS{SUF}", "workstationName": "测试工位",
        "workshopId": workshop_id, "workshopCode": f"TW{SUF}", "workshopName": "测试车间", "status": 0,
    }, token)
    check("工位新增", ok(r), r)
    workstation_id = data(r).get("workstation_id")
    check("工位列表", ok(call("/api/v1/erp/bd/workstation/list?page=1&pageSize=5", token=token)), "")
    check("工位车间选项", ok(call("/api/v1/erp/bd/workstation/workshop-options", token=token)), "")
    check("工位编辑回显", ok(call(f"/api/v1/erp/bd/workstation/{workstation_id}/edit", token=token)), "")

    r = call("/api/v1/erp/bd/process", "POST", {
        "processCode": f"TP{SUF}", "processName": "测试工序", "processCategory": "装配",
        "workstationId": workstation_id, "standardHours": 1.5, "laborCount": 1, "status": 0,
    }, token)
    check("工序新增", ok(r), r)
    process_id = data(r).get("process_id")
    check("工序列表", ok(call("/api/v1/erp/bd/process/list?page=1&pageSize=5", token=token)), "")
    r = call("/api/v1/erp/bd/process/export", "POST", {}, token, raw=True)
    check("工序导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # 序列号规则
    r = call("/api/v1/erp/bd/serial-number-rule", "POST", {
        "ruleCode": f"TSR{SUF}", "ruleName": "测试规则", "ruleType": "MATERIAL",
        "prefix": "SR", "dateFormat": "yyyyMMdd", "seqLength": 4, "seqCycle": "YEAR",
        "ruleVersion": 1, "status": "ACTIVE",
    }, token)
    check("序列号规则新增", ok(r), r)
    rule_id = data(r).get("rule_id")
    check("序列号规则选项", ok(call("/api/v1/erp/bd/serial-number-rule/options", token=token)), "")
    r = call("/api/v1/erp/bd/serial-number-rule/preview", "POST", {"ruleId": rule_id}, token)
    check("序列号规则预览", ok(r) and bool(data(r).get("preview")), r)
    check("序列号规则默认", ok(call(f"/api/v1/erp/bd/serial-number-rule/{rule_id}/default", "PUT", {}, token)), "")
    check("序列号规则默认记录写入 bd_trace_number_default",
          psql(f"SELECT rule_id FROM bd_trace_number_default WHERE tenant_id='000000' AND rule_type='MATERIAL'") == str(rule_id),
          psql("SELECT rule_id FROM bd_trace_number_default WHERE tenant_id='000000'"))

    # 分类属性 + 物料属性值
    r = call("/api/v1/erp/bd/category-attr", "POST", {
        "categoryId": category_id, "attrCode": f"TA{SUF}", "attrName": "测试属性",
        "dataType": "TEXT", "requiredFlag": 0, "sortOrder": 1,
    }, token)
    check("分类属性新增", ok(r), r)
    attr_id = data(r).get("attr_id")
    check("分类属性列表", ok(call("/api/v1/erp/bd/category-attr/list?page=1&pageSize=5", token=token)), "")
    r = call("/api/v1/erp/bd/material-attr-value/1", "POST", {
        "values": [{"attrId": attr_id, "dataType": "TEXT", "textValue": "hello"}]
    }, token)
    check("物料属性值保存", ok(r), r)
    check("物料属性值列表", ok(call("/api/v1/erp/bd/material-attr-value/1", token=token)), "")

    # 物料供应商
    r = call("/api/v1/erp/bd/materialVendor", "POST", {
        "materialId": 1, "vendorId": vendor_id, "price": 12.5, "currency": "CNY",
        "isDefault": 1, "priority": 1, "status": 0,
    }, token)
    check("物料供应商新增", ok(r), r)
    relation_id = data(r).get("relation_id")
    check("物料供应商列表", ok(call("/api/v1/erp/bd/materialVendor/list?page=1&pageSize=5", token=token)), "")
    check("物料供应商物料选项", ok(call("/api/v1/erp/bd/materialVendor/options/materials", token=token)), "")
    check("物料供应商供应商选项", ok(call("/api/v1/erp/bd/materialVendor/options/vendors", token=token)), "")
    r = call(f"/api/v1/erp/bd/materialVendor/{relation_id}/confirm-terms", "POST", {"termsVersion": 1}, token)
    check("物料供应商条款确认", ok(r), r)
    check("物料供应商条款单位", ok(call(f"/api/v1/erp/bd/materialVendor/{relation_id}/terms-unit", token=token)), "")
    r = call("/api/v1/erp/bd/materialVendor/export", "POST", {}, token, raw=True)
    check("物料供应商导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # BOM
    r = call("/api/v1/erp/bd/bom", "POST", {
        "parentMaterialId": 1, "bomVersion": f"VT{SUF}", "bomName": f"测试BOM{SUF}",
        "bomType": "PRODUCTION", "sourceType": "MAKE", "isCurrent": 1, "status": 0,
        "lines": [
            {"childMaterialId": 2, "quantityPerParent": 2, "lossRate": 0.01, "sortOrder": 1},
            {"childMaterialId": 3, "quantityPerParent": 1, "sortOrder": 2},
        ],
    }, token)
    check("BOM新增", ok(r), r)
    bom_id = data(r).get("bom_id")
    lines = data(r).get("lines") or []
    detail_id = lines[0].get("detail_id") if lines else None
    check("BOM列表", ok(call("/api/v1/erp/bd/bom/list?page=1&pageSize=5", token=token)), "")
    check("BOM详情", ok(call(f"/api/v1/erp/bd/bom/{bom_id}", token=token)), "")
    check("BOM子件", ok(call(f"/api/v1/erp/bd/bom/children/{bom_id}", token=token)), "")
    check("BOM展开", ok(call(f"/api/v1/erp/bd/bom/explode/{bom_id}", token=token)), "")
    check("BOM成本卷算", ok(call(f"/api/v1/erp/bd/bom/costRollup/{bom_id}", token=token)), "")
    check("BOM校验", ok(call(f"/api/v1/erp/bd/bom/verify/{bom_id}", token=token)), "")
    check("BOM反查", ok(call("/api/v1/erp/bd/bom/whereUsed/2", token=token)), "")
    check("BOM树", ok(call(f"/api/v1/erp/bd/bom/tree/{bom_id}", token=token)), "")
    check("BOM缩进", ok(call(f"/api/v1/erp/bd/bom/indented/{bom_id}", token=token)), "")
    r = call("/api/v1/erp/bd/bom/export", "POST", {}, token, raw=True)
    check("BOM导出", r[0] == 200 and r[1][:2] == b"PK", r)
    r = call(f"/api/v1/erp/bd/bom/copy/{bom_id}", "POST", {"bomVersion": f"VC{SUF}"}, token)
    check("BOM复制", ok(r), r)
    copy_id = data(r).get("bomId")
    check("BOM版本激活", ok(call(f"/api/v1/erp/bd/bom/activateVersion/{copy_id}", "PUT", {}, token)), "")
    r = call("/api/v1/erp/bd/bom/compare?bomId1=%s&bomId2=%s" % (bom_id, copy_id), token=token)
    check("BOM版本比较", ok(r) and "sameCount" in data(r), r)

    # BOM 明细
    check("BOM明细列表", ok(call("/api/v1/erp/bd/bom/detail/list?page=1&pageSize=5", token=token)), "")
    check("BOM明细分页按BOM", ok(call(f"/api/v1/erp/bd/bom/detail/bom/{bom_id}", token=token)), "")
    r = call("/api/v1/erp/bd/bom/detail/batch", "POST", {
        "bomId": bom_id,
        "lines": [{"childMaterialId": 4, "quantityPerParent": 3, "sortOrder": 1}],
    }, token)
    check("BOM明细批量保存", ok(r), r)
    r = call("/api/v1/erp/bd/bom/detail/export", "POST", {}, token, raw=True)
    check("BOM明细导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # BOM 替代料
    r = call("/api/v1/erp/bd/bom/alternative/batch", "POST", {
        "detailId": detail_id, "bomId": bom_id,
        "items": [{"altMaterialId": 5, "altQuantity": 1, "priority": 1, "substitutionType": "SUBSTITUTE"}],
    }, token)
    check("BOM替代料批量保存", ok(r), r)
    check("BOM替代料按明细", ok(call(f"/api/v1/erp/bd/bom/alternative/list/{detail_id}", token=token)), "")
    check("BOM替代料按BOM", ok(call(f"/api/v1/erp/bd/bom/alternative/bom/{bom_id}", token=token)), "")
    check("BOM替代料可用", ok(call(f"/api/v1/erp/bd/bom/alternative/available/{detail_id}", token=token)), "")

    # 工艺路线
    r = call("/api/v1/erp/bd/routing", "POST", {
        "routingCode": f"RT{SUF}", "routingName": f"测试路线{SUF}", "materialId": 1,
        "routingVersion": "V1", "isCurrent": 1, "status": 0,
        "steps": [
            {"sequenceNum": 1, "processId": process_id, "stepName": "下料", "standardHours": 1.5, "laborCount": 1},
            {"sequenceNum": 2, "processId": process_id, "stepName": "装配", "standardHours": 2},
        ],
    }, token)
    check("工艺路线新增", ok(r), r)
    routing_id = data(r).get("routing_id")
    check("工艺路线列表", ok(call("/api/v1/erp/bd/routing/list?page=1&pageSize=5", token=token)), "")
    check("工艺路线详情", ok(call(f"/api/v1/erp/bd/routing/{routing_id}", token=token)), "")
    check("工艺路线工序", ok(call(f"/api/v1/erp/bd/routing/steps/{routing_id}", token=token)), "")
    check("工艺路线校验", ok(call(f"/api/v1/erp/bd/routing/verify/{routing_id}", token=token)), "")
    check("工艺路线当前版本", ok(call("/api/v1/erp/bd/routing/current/1", token=token)), "")
    r = call(f"/api/v1/erp/bd/routing/checkCodeVersion?routingCode=RT{SUF}&routingVersion=V1", token=token)
    check("工艺路线编码版本检查", ok(r) and data(r).get("exists") is True, r)
    check("工艺路线工序选项", ok(call("/api/v1/erp/bd/routing/stepOptions", token=token)), "")
    check("工艺路线版本激活", ok(call(f"/api/v1/erp/bd/routing/activateVersion/{routing_id}", "PUT", {}, token)), "")
    r = call("/api/v1/erp/bd/routing/export", "POST", {}, token, raw=True)
    check("工艺路线导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # 报表
    for report in ("priceComparison", "priceRanking", "priceTrend", "vendorMaterials"):
        r = call(f"/api/v1/erp/bd/materialVendor/report/{report}?materialId=1", token=token)
        check("价格报表 " + report, ok(r), r)
    r = call("/api/v1/erp/bd/materialVendor/report/export?reportType=priceComparison", "POST", {}, token, raw=True)
    check("价格报表导出", r[0] == 200 and r[1][:2] == b"PK", r)

    # PO 部门请购单（Day 27 补充）
    r = call("/api/v1/erp/po/requisition", "POST", {
        "deptId": 1, "deptName": "总部", "applicantName": "admin",
        "requiredDate": "2026-12-31", "status": "DRAFT",
        "lines": [{"materialId": 1, "requiredQuantity": 10, "status": "OPEN"}],
    }, token)
    check("PO请购单新增", ok(r), r)
    po_id = data(r).get("requisition_id")
    check("PO请购单列表", ok(call("/api/v1/erp/po/requisition/list?page=1&pageSize=5", token=token)), "")
    check("PO请购单详情", ok(call(f"/api/v1/erp/po/requisition/{po_id}", token=token)), "")
    r = call("/api/v1/erp/po/requisition/export", "POST", {}, token, raw=True)
    check("PO请购单导出", r[0] == 200 and r[1][:2] == b"PK", r)
    check("首页统计", ok(call("/api/v1/erp/dashboard/stats", token=token)), "")
    call(f"/api/v1/erp/po/requisition/{po_id}", "DELETE", None, token)
    psql(f"DELETE FROM po_requisition_detail WHERE tenant_id='000000' AND requisition_id={po_id}; DELETE FROM po_requisition WHERE tenant_id='000000' AND requisition_id={po_id};")

    # 清理（软删除 + 物理清理）
    call(f"/api/v1/erp/bd/bom/{bom_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/bom/{copy_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/routing/{routing_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/vendor/{vendor_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/client/{client_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/category/{category_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/measure/{uom_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/workstation/{workstation_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/workshop/{workshop_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/process/{process_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/serial-number-rule/{rule_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/category-attr/{attr_id}", "DELETE", None, token)
    call(f"/api/v1/erp/bd/materialVendor/{relation_id}", "DELETE", None, token)
    cleanup()
    print(f"\n结果：PASS {P} / FAIL {F}")


if __name__ == "__main__":
    main()