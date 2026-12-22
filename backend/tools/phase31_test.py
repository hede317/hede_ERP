#!/usr/bin/env python3
"""hede_ERP Day 24 / Batch P-1：erp/prd 委外订单原版路径（PrdSubcontractController 25 接口）。
覆盖：
- CRUD：list / export / get / add / edit（DRAFT 全量、IN_PROGRESS 仅计划结束与备注）/ remove（仅无执行记录草稿或关闭）；
- 流转：release（生成 WO-SC 工单）/ start / issue / complete / receive / close；
- 审批：approval / submit / logs（状态时间线）；
- PCBA 闭环：material-info / bom-lines / generate-snapshot（计划×单耗×(1+损耗)）/ quotes / quote 新增编辑删除 /
  quote/select 选定供应商回写 / docs / doc 保存 / doc 删除；
- 权限 403（buyer）/ 租户隔离（t2admin）。

前置：后端 127.0.0.1:8082（迁移 001~031）。
"""
import json
import random
import subprocess
import urllib.error
import urllib.request
from datetime import datetime, timezone, timedelta

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
TODAY = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y-%m-%d")
FUTURE = (datetime.now(timezone.utc) + timedelta(hours=8, days=30)).strftime("%Y-%m-%d")
PAST = (datetime.now(timezone.utc) + timedelta(hours=8, days=-2)).strftime("%Y-%m-%d")
SEED = random.randint(50_000_000_000_000, 89_999_999_999_999)
VENDOR = str(SEED + 1)
CHILD = str(SEED + 2)
BOM = str(SEED + 3)
D1, D2 = str(SEED + 4), str(SEED + 5)
ROUTING = str(SEED + 6)
STEP1, STEP2 = str(SEED + 7), str(SEED + 8)
OSS = str(SEED + 9)
NO_SUF = str(SEED)[-6:]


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
            try:
                return r.status, json.loads(data.decode())
            except Exception:
                return r.status, {"raw": data[:200].decode(errors="ignore")}
    except urllib.error.HTTPError as e:
        data = e.read().decode()
        try:
            return e.code, json.loads(data)
        except Exception:
            return e.code, {"raw": data[:300]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:340])


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {
        "tenantId": tenant, "username": u, "password": password,
        "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"],
    })
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql],
                          capture_output=True, text=True, timeout=25)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:250])
    return proc.stdout.strip()


def msg(r):
    return str(r.get("message") or r.get("msg") or r.get("error") or r.get("raw") or "")


def data(r):
    return r.get("data")


def cleanup():
    psql(
        "DELETE FROM erp_subcontract_doc WHERE tenant_id='000000' AND (material_id IN (SELECT material_id FROM bd_material WHERE material_code LIKE 'P31-%') OR doc_name LIKE 'P31DOC-%');"
        "DELETE FROM prd_subcontract_quote WHERE tenant_id='000000' AND vendor_id IN (SELECT vendor_id FROM bd_vendor WHERE vendor_code LIKE 'P31V-%');"
        "DELETE FROM prd_work_order WHERE tenant_id='000000' AND wo_no IN (SELECT 'WO-SC-' || subcontract_no FROM prd_subcontract WHERE material_code LIKE 'P31-%' OR remark LIKE 'P31-%');"
        "DELETE FROM wf_my_business WHERE tenant_id='000000' AND data_id IN (SELECT subcontract_id::text FROM prd_subcontract WHERE material_code LIKE 'P31-%');"
        "DELETE FROM prd_subcontract_bom_line WHERE tenant_id='000000' AND subcontract_id IN (SELECT subcontract_id FROM prd_subcontract WHERE material_code LIKE 'P31-%');"
        "DELETE FROM prd_subcontract WHERE tenant_id='000000' AND (material_code LIKE 'P31-%' OR remark LIKE 'P31-%');"
        "DELETE FROM bd_bom_detail WHERE tenant_id='000000' AND bom_id IN (SELECT bom_id FROM bd_bom WHERE bom_name LIKE 'P31BOM-%');"
        "DELETE FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P31BOM-%';"
        "DELETE FROM bd_routing_step WHERE tenant_id='000000' AND routing_id IN (SELECT routing_id FROM bd_routing WHERE routing_code LIKE 'P31RT-%');"
        "DELETE FROM bd_routing WHERE tenant_id='000000' AND routing_code LIKE 'P31RT-%';"
        "DELETE FROM bd_material WHERE tenant_id='000000' AND material_code LIKE 'P31-%';"
        "DELETE FROM bd_vendor WHERE tenant_id='000000' AND vendor_code LIKE 'P31V-%';"
        "DELETE FROM sys_oss WHERE tenant_id='000000' AND file_name LIKE 'P31-%';"
    )


def main():
    admin = login("admin")
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    psql("DELETE FROM wf_my_business WHERE tenant_id='000000' AND data_id::bigint >= 5000000000000 AND data_id::bigint < 9900000000000;")
    cleanup()

    print("== ① 夹具：供应商 / 物料 / 当前 BOM / 委外工序 / OSS ==")
    psql(
        "INSERT INTO bd_vendor (vendor_id, tenant_id, vendor_code, vendor_name, status, del_flag, create_time) VALUES "
        f"({VENDOR}, '000000', 'P31V-{NO_SUF}', 'P31委外供应商', 'ACTIVE', '0', now());"
        "INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, "
        "base_uom_id, status, is_serial_manage, inspection_required, del_flag, create_time) VALUES "
        f"({CHILD}, '000000', 'P31-CHILD-{NO_SUF}', 'P31子件', 'P31-C', 1, 1, 26, 1, 0, 0, '0', now()),"
        f"({SEED + 10}, '000000', 'P31-PARENT-{NO_SUF}', 'P31父件', 'P31-P', 1, 2, 26, 1, 0, 0, '0', now());"
        "INSERT INTO bd_routing (routing_id, tenant_id, routing_code, routing_name, material_id, routing_version, is_current, status, del_flag, create_time) VALUES "
        f"({ROUTING}, '000000', 'P31RT-{NO_SUF}', 'P31委外工艺路线', {SEED + 10}, 'V1', 1, 1, '0', now());"
        "INSERT INTO bd_routing_step (step_id, tenant_id, routing_id, sequence_num, process_id, tooling_required, is_outsource, step_name) VALUES "
        f"({STEP1}, '000000', {ROUTING}, 1, 1, 0, 1, 'SMT委外'), ({STEP2}, '000000', {ROUTING}, 2, 1, 0, 0, '内部组装');"
        "INSERT INTO bd_bom (bom_id, tenant_id, parent_material_id, bom_version, bom_name, source_type, bom_type, routing_id, is_current, del_flag, create_time) VALUES "
        f"({BOM}, '000000', {SEED + 10}, 'V1', 'P31BOM-{NO_SUF}', 'PRD', 'PRODUCT', {ROUTING}, 1, '0', now());"
        "INSERT INTO bd_bom_detail (detail_id, tenant_id, bom_id, child_material_id, quantity_per_parent, source_type, loss_rate, sort_order, supply_type, del_flag) VALUES "
        f"({D1}, '000000', {BOM}, {CHILD}, 2, 'PURCHASE', 10, 1, 'SELF_PROVIDED', '0'),"
        f"({D2}, '000000', {BOM}, {CHILD}, 1, 'PURCHASE', 0, 2, 'CONSIGNED', '0');"
        "INSERT INTO sys_oss (oss_id, tenant_id, file_name, original_name, file_suffix, url, service) VALUES "
        f"({OSS}, '000000', 'P31-GERBER-{NO_SUF}.zip', 'gerber.zip', 'zip', '/upload/p31-{NO_SUF}.zip', 'local');"
    )
    check("fixture rows inserted",
          psql(f"SELECT COUNT(*) FROM bd_bom_detail WHERE bom_id={BOM}") == "2"
          and psql(f"SELECT COUNT(*) FROM bd_routing_step WHERE routing_id={ROUTING} AND is_outsource=1") == "1")

    try:
        print("== ② 权限与租户 ==")
        st, r = call("/erp/prd/subcontract/list", token=buyer)
        check("buyer denied list 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "POST", {"vendorId": int(VENDOR), "materialId": int(SEED + 10), "plannedQty": 1}, buyer)
        check("buyer denied add 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/subcontract/list", token=t2admin)
        check("t2admin list empty (tenant isolation)", st == 200 and (r.get("rows") or []) == [], (st, r.get("total")))

        print("== ③ 新增 / 校验 / 查询 / 导出 / 编辑 ==")
        st, r = call("/erp/prd/subcontract", "POST", {
            "vendorId": int(VENDOR), "materialId": int(SEED + 10), "plannedQty": 5,
            "unitPrice": 3.5, "planStartDate": TODAY, "planEndDate": FUTURE,
            "bomId": int(BOM), "processRequirement": "AOI+FCT", "remark": "P31-order-A"}, admin)
        order = data(r) or {}
        oid = str(order.get("subcontract_id") or "")
        check("add draft order with master snapshot & amount",
              st == 200 and oid.isdigit() and order.get("status") == "DRAFT"
              and order.get("vendor_name") == "P31委外供应商"
              and order.get("material_name") == "P31父件"
              and order.get("base_uom_name") in ("件", "个", "PCS", "套")
              and order.get("total_amount") in ("17.5000", "17.5"), (st, order.get("status"), order.get("total_amount"), msg(r)))
        check("order no generated", str(order.get("subcontract_no") or "").startswith("SUB"), order.get("subcontract_no"))
        st, r = call("/erp/prd/subcontract", "POST", {
            "vendorId": int(VENDOR), "materialId": int(SEED + 10), "plannedQty": 1, "status": "RELEASED"}, admin)
        check("add rejects non-DRAFT status", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "POST", {"vendorId": 999999999, "materialId": int(SEED + 10), "plannedQty": 1}, admin)
        check("add rejects invalid vendor", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "POST", {"vendorId": int(VENDOR), "materialId": 999999999, "plannedQty": 1}, admin)
        check("add rejects invalid material", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "POST", {"vendorId": int(VENDOR), "materialId": int(SEED + 10), "plannedQty": 0}, admin)
        check("add rejects zero quantity", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "POST", {"vendorId": int(VENDOR), "materialId": int(SEED + 10), "plannedQty": 1, "unitPrice": -1}, admin)
        check("add rejects negative price", st == 400, (st, msg(r)))

        st, r = call(f"/erp/prd/subcontract/list?pageNum=1&pageSize=10&status=DRAFT&keyword=P31", token=admin)
        rows = r.get("rows") or []
        check("list filters status/keyword", st == 200 and any(str(x.get("subcontract_id")) == oid for x in rows), (st, r.get("total"), msg(r)))
        st, r = call(f"/erp/prd/subcontract/list?pageNum=1&pageSize=10&subcontractNo={order.get('subcontract_no')}", token=keeper)
        check("list by subcontractNo (keeper)", st == 200 and r.get("total") == 1, (st, r.get("total")))
        st, raw = call("/erp/prd/subcontract/export?status=DRAFT", "POST", {}, admin, raw=True)
        check("export xlsx stream", st == 200 and raw[:2] == b"PK" and len(raw) > 500, (st, len(raw)))
        st, r = call(f"/erp/prd/subcontract/{oid}", token=admin)
        check("get detail", st == 200 and str((data(r) or {}).get("subcontract_id")) == oid, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/{oid}", token=t2admin)
        check("t2admin get other tenant 404", st == 404, st)

        st, r = call("/erp/prd/subcontract", "PUT", {
            "subcontractId": int(oid), "vendorId": int(VENDOR), "materialId": int(SEED + 10),
            "plannedQty": 6, "unitPrice": 4, "planEndDate": FUTURE, "remark": "P31-order-A2"}, admin)
        check("edit draft recalculates amount", st == 200 and psql(f"SELECT planned_qty::text||'|'||total_amount::text FROM prd_subcontract WHERE subcontract_id={oid}") in ("6.0000|24.0000", "6.0000|24.000000"), psql(f"SELECT planned_qty::text||'|'||total_amount::text FROM prd_subcontract WHERE subcontract_id={oid}"))
        st, r = call("/erp/prd/subcontract", "PUT", {"subcontractId": int(oid), "status": "RELEASED"}, admin)
        check("edit rejects status change", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "PUT", {"subcontractId": int(oid), "plannedQty": 0}, admin)
        check("edit rejects zero qty", st == 400, (st, msg(r)))

        print("== ④ 资料带出 / BOM 快照 / 报价 / 工程文件 ==")
        st, r = call(f"/erp/prd/subcontract/material-info/{SEED + 10}", token=admin)
        info = data(r) or {}
        check("material-info returns current BOM & outsource routing steps & material docs",
              st == 200 and str((info.get("bom") or {}).get("bom_id")) == BOM
              and len(info.get("bomLines") or []) == 2
              and len(info.get("routingSteps") or []) == 1
              and str((info.get("routingSteps") or [{}])[0].get("step_id")) == STEP1
              and isinstance(info.get("docs"), list), (st, msg(r), list(info.keys())))
        st, r = call("/erp/prd/subcontract/material-info/999999999", token=admin)
        check("material-info unknown 404", st == 404, st)

        st, r = call(f"/erp/prd/subcontract/generate-snapshot/{oid}", "PUT", {}, admin)
        check("generate-snapshot returns 2 lines", st == 200 and data(r) == 2, (st, data(r), msg(r)))
        st, r = call(f"/erp/prd/subcontract/bom-lines/{oid}", token=admin)
        lines = data(r) or []
        d1 = next((x for x in lines if str(x.get("bom_detail_id")) == D1), {})
        d2 = next((x for x in lines if str(x.get("bom_detail_id")) == D2), {})
        check("bom-lines demand = planned 6 * 2 * 1.1 = 13.2 and 6",
              len(lines) == 2 and d1.get("demand_qty") == "13.2000" and d2.get("demand_qty") == "6.0000"
              and d1.get("supply_type") == "SELF_PROVIDED" and d2.get("supply_type") == "CONSIGNED"
              and d1.get("material_name") == "P31子件", (d1, d2))
        st, r = call(f"/erp/prd/subcontract/generate-snapshot/{oid}", "PUT", {}, admin)
        check("generate-snapshot rebuild keeps 2 active lines",
              st == 200 and psql(f"SELECT COUNT(*) FROM prd_subcontract_bom_line WHERE subcontract_id={oid} AND del_flag='0'") == "2", st)
        # bom snapshot only DRAFT
        st, r = call("/erp/prd/subcontract", "POST", {
            "vendorId": int(VENDOR), "materialId": int(SEED + 10), "plannedQty": 1, "remark": "P31-order-B"}, admin)
        bid = str((data(r) or {}).get("subcontract_id") or "")
        st, r = call(f"/erp/prd/subcontract/generate-snapshot/{bid}", "PUT", {}, admin)
        check("generate-snapshot without BOM rejected", st == 400, (st, msg(r)))

        st, r = call("/erp/prd/subcontract/quote", "POST", {
            "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": 3.2,
            "leadTimeDays": 7, "toolingFee": 50, "validUntil": FUTURE, "remark": "P31-q1"}, admin)
        q1 = str(data(r) or "")
        check("quote save new PENDING", st == 200 and q1.isdigit(), (st, data(r), msg(r)))
        st, r = call("/erp/prd/subcontract/quote", "POST", {
            "subcontractId": int(oid), "vendorName": "P31委外供应商", "unitPrice": 3.8, "validUntil": FUTURE}, admin)
        q2 = str(data(r) or "")
        check("quote save by vendor name resolves master", st == 200 and q2.isdigit(), (st, data(r), msg(r)))
        st, r = call("/erp/prd/subcontract/quote", "POST", {
            "subcontractId": int(oid), "vendorName": "不存在的供应商", "unitPrice": 3.8, "validUntil": FUTURE}, admin)
        check("quote rejects unknown vendor", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract/quote", "POST", {
            "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": -1}, admin)
        check("quote rejects negative price", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract/quote", "POST", {
            "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": 2, "quoteStatus": "SELECTED"}, admin)
        check("quote new rejects non-PENDING status", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/quote", "POST", {
            "quoteId": int(q1), "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": 3.5, "validUntil": FUTURE}, admin)
        check("quote edit PENDING price", st == 200 and psql(f"SELECT unit_price::text FROM prd_subcontract_quote WHERE quote_id={q1}") == "3.5000", (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/quote", "POST", {
            "quoteId": 999999999, "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": 1}, admin)
        check("quote edit unknown rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/quotes/{oid}", token=admin)
        qs = data(r) or []
        check("quotes list 2 rows PENDING", st == 200 and len(qs) == 2 and all(x.get("quote_status") == "PENDING" for x in qs), (st, qs))
        st, r = call(f"/erp/prd/subcontract/quote/select/{q1}", "PUT", {}, admin)
        check("select quote updates order vendor/price/total",
              st == 200 and psql(f"SELECT quote_status FROM prd_subcontract_quote WHERE quote_id={q1}") == "SELECTED"
              and psql(f"SELECT quote_status FROM prd_subcontract_quote WHERE quote_id={q2}") == "NOT_SELECTED"
              and psql(f"SELECT unit_price::text||'|'||total_amount::text FROM prd_subcontract WHERE subcontract_id={oid}") in ("3.5000|21.0000", "3.5000|21.000000"),
              psql(f"SELECT unit_price::text||'|'||total_amount::text FROM prd_subcontract WHERE subcontract_id={oid}"))
        st, r = call(f"/erp/prd/subcontract/quote/select/{q1}", "PUT", {}, admin)
        check("select quote idempotent", st == 200, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/quote", "POST", {
            "quoteId": int(q1), "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": 9}, admin)
        check("edit selected quote rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/quote/{q1}", "DELETE", token=admin)
        check("delete selected quote rejected", st == 409, (st, msg(r)))
        # 失效报价与删除未选报价
        st, r = call("/erp/prd/subcontract/quote", "POST", {
            "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": 2.5, "validUntil": PAST}, admin)
        q3 = str(data(r) or "")
        st, r = call(f"/erp/prd/subcontract/quote/select/{q3}", "PUT", {}, admin)
        check("select expired quote rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/quote/{q3}", "DELETE", token=admin)
        check("delete pending quote ok", st == 200 and psql(f"SELECT del_flag FROM prd_subcontract_quote WHERE quote_id={q3}") == "1", (st, msg(r)))

        st, r = call("/erp/prd/subcontract/doc", "POST", {"subcontractId": int(oid), "docType": "GERBER"}, admin)
        check("doc missing fileOssId rejected", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract/doc", "POST", {"fileOssId": int(OSS)}, admin)
        check("doc missing materialId rejected", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract/doc", "POST", {"materialId": int(SEED + 10), "fileOssId": 999999999}, admin)
        check("doc unknown oss rejected", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract/doc", "POST", {
            "materialId": int(SEED + 10), "docType": "GERBER", "docName": "P31DOC-GERBER",
            "fileOssId": int(OSS), "docVersion": "V1"}, admin)
        doc1 = str(data(r) or "")
        check("doc save material-level", st == 200 and doc1.isdigit(), (st, msg(r)))
        st, r = call("/erp/prd/subcontract/doc", "POST", {
            "materialId": int(SEED + 10), "subcontractId": int(oid), "docType": "PICK_PLACE",
            "docName": "P31DOC-ORDER", "fileOssId": int(OSS), "docVersion": "V2"}, admin)
        doc2 = str(data(r) or "")
        check("doc save order-level", st == 200 and doc2.isdigit(), (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/docs?materialId={SEED + 10}&subcontractId=0", token=admin)
        check("docs material-level only", st == 200 and len(data(r) or []) == 1 and str((data(r) or [{}])[0].get("doc_id")) == doc1, (st, data(r)))
        st, r = call(f"/erp/prd/subcontract/docs?subcontractId={oid}", token=admin)
        check("docs order-level only", st == 200 and len(data(r) or []) == 1 and str((data(r) or [{}])[0].get("doc_id")) == doc2, (st, data(r)))
        st, r = call("/erp/prd/subcontract/doc", "POST", {
            "docId": int(doc2), "materialId": int(SEED + 10), "subcontractId": int(oid),
            "docType": "PICK_PLACE", "docName": "P31DOC-ORDER-EDITED", "fileOssId": int(OSS), "docVersion": "V3"}, admin)
        check("doc update", st == 200 and psql(f"SELECT doc_version FROM erp_subcontract_doc WHERE doc_id={doc2}") == "V3", (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/doc/{doc1}", "DELETE", token=admin)
        check("doc delete", st == 200 and psql(f"SELECT del_flag FROM erp_subcontract_doc WHERE doc_id={doc1}") == "1", (st, msg(r)))

        print("== ⑤ 审批 / 提交 / 时间线 ==")
        st, r = call(f"/erp/prd/subcontract/{oid}/approval", token=admin)
        check("approval empty before submit", st == 200 and data(r) == "", (st, data(r)))
        st, r = call(f"/erp/prd/subcontract/logs/{oid}", token=admin)
        logs = data(r) or []
        check("logs timeline create + plan dates",
              st == 200 and any(x.get("operation") == "创建委外订单" for x in logs)
              and any(x.get("operation") == "计划开始" and x.get("time") == TODAY for x in logs)
              and any(x.get("operation") == "计划结束" for x in logs), (st, logs))
        st, r = call(f"/erp/prd/subcontract/submit/{oid}", "POST", {}, admin)
        check("submit without flow when multiple templates rejected 400/409", st in (400, 409), (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/submit/{oid}?selectFlowId=999999", "POST", {}, admin)
        check("submit invalid flow rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/submit/{oid}?selectFlowId=1", "POST", {}, admin)
        check("submit sets SUBMITTED and creates workflow record",
              st == 200 and psql(f"SELECT status FROM prd_subcontract WHERE subcontract_id={oid}") == "SUBMITTED"
              and psql(f"SELECT process_instance_id FROM wf_my_business WHERE tenant_id='000000' AND data_id='{oid}'") != "", (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/{oid}/approval", token=admin)
        check("approval returns proc instance", st == 200 and str(data(r) or "").startswith("SC-"), (st, data(r)))
        st, r = call(f"/erp/prd/subcontract/quote", "POST", {
            "subcontractId": int(oid), "vendorId": int(VENDOR), "unitPrice": 1}, admin)
        check("submitted order still quotable", st == 200, (st, msg(r)))

        print("== ⑥ 下达 / 开工 / 编辑限制 / 关闭 / 删除 ==")
        st, r = call("/erp/prd/subcontract", "POST", {
            "vendorId": int(VENDOR), "materialId": int(SEED + 10), "plannedQty": 2,
            "unitPrice": 5, "planStartDate": TODAY, "planEndDate": FUTURE, "remark": "P31-flow"}, admin)
        fid = str((data(r) or {}).get("subcontract_id") or "")
        st, r = call(f"/erp/prd/subcontract/release/{fid}", "PUT", {}, admin)
        wo_no = psql(f"SELECT wo_no FROM prd_subcontract WHERE subcontract_id={fid}")
        check("release creates WO-SC work order & links",
              st == 200 and wo_no.startswith("WO-SC-SUB")
              and psql(f"SELECT wo_status||'|'||source_type FROM prd_work_order WHERE tenant_id='000000' AND wo_no='{wo_no}'") == "RELEASED|SUBCONTRACT", (st, wo_no, msg(r)))
        st, r = call(f"/erp/prd/subcontract/release/{fid}", "PUT", {}, admin)
        check("release again rejected (status RELEASED)", st in (400, 409), (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/start/{fid}", "PUT", {}, admin)
        check("start -> IN_PROGRESS with actual_start & wo start",
              st == 200 and psql(f"SELECT status FROM prd_subcontract WHERE subcontract_id={fid}") == "IN_PROGRESS"
              and psql(f"SELECT (actual_start_date IS NOT NULL AND actual_end_date IS NULL)::text FROM prd_work_order WHERE tenant_id='000000' AND wo_no='{wo_no}'") == "true", (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "PUT", {
            "subcontractId": int(fid), "vendorId": int(VENDOR), "materialId": int(SEED + 10),
            "plannedQty": 9, "remark": "P31-flow"}, admin)
        check("in-progress edit rejects qty change", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/subcontract", "PUT", {
            "subcontractId": int(fid), "plannedQty": 2, "remark": "P31-flow-edit"}, admin)
        check("in-progress edit allows remark", st == 200 and psql(f"SELECT remark FROM prd_subcontract WHERE subcontract_id={fid}") == "P31-flow-edit", (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/complete/{fid}", "PUT", {}, admin)
        check("complete with linked WO & no receipts rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/close/{fid}", "PUT", {}, admin)
        check("close from IN_PROGRESS -> CLOSED", st == 200 and psql(f"SELECT status FROM prd_subcontract WHERE subcontract_id={fid}") == "CLOSED", (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/close/{fid}", "PUT", {}, admin)
        check("close idempotent", st == 200, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/{fid}", "DELETE", token=admin)
        check("delete closed order with linked WO rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/{bid}", "DELETE", token=admin)
        check("delete draft order ok & hidden from get", st == 200 and call(f"/erp/prd/subcontract/{bid}", token=admin)[0] == 404, (st, msg(r)))

        # 无工单、免检物料的直接完工与 receive 幂等
        psql(
            "INSERT INTO prd_subcontract (subcontract_id, tenant_id, subcontract_no, vendor_id, vendor_code, vendor_name, material_id, "
            "material_code, material_name, material_spec, base_uom_name, planned_qty, actual_qty, unit_price, total_amount, status, "
            "sn_generated_qty, remark, del_flag, create_time) VALUES "
            f"({SEED + 11}, '000000', 'P31-MAN-{NO_SUF}', {VENDOR}, 'P31V-{NO_SUF}', 'P31委外供应商', {SEED + 10}, 'P31-PARENT-{NO_SUF}', "
            f"'P31父件', 'P31-P', '件', 3, 3, 2, 6, 'IN_PROGRESS', 0, 'P31-manual', '0', now());"
        )
        st, r = call(f"/erp/prd/subcontract/complete/{SEED + 11}", "PUT", {}, admin)
        check("complete without WO & inspection not required", st == 200 and psql(f"SELECT status FROM prd_subcontract WHERE subcontract_id={SEED + 11}") == "COMPLETED", (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/receive/{SEED + 11}", "PUT", {}, admin)
        check("receive alias idempotent on COMPLETED", st == 200, (st, msg(r)))
        st, r = call(f"/erp/prd/subcontract/issue/{SEED + 11}", "PUT", {}, admin)
        check("issue alias rejects completed order", st == 400, (st, msg(r)))

        print("== ⑦ 多语言错误 ==")
        st, r = call(f"/erp/prd/subcontract/list?lang=en", token=admin)
        check("en list ok", st == 200 and isinstance(r.get("rows"), list), (st, msg(r)))
    finally:
        cleanup()

    print(f"\nRESULT: PASS={P} FAIL={F}")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
