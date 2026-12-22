#!/usr/bin/env python3
"""hede_ERP Day 24 / Batch P-2：erp/prd 生产执行原版路径（4 Controller / 33 接口）。
覆盖：
- PrdWorkReportController 6：list/export/get/add(强制 SUBMITTED)/edit(APPROVED 审核回写工单产量与报废、超报守卫、已审核锁定)/remove；
- PrdWorkOrderResourceController 9：list/export/get/add/edit/remove/wo/{woId}/wo/{woId}/type/{type}/batch/{woId}（全量替换 + 快照校验）；
- PrdCapacityCalendarController 8：list/export/get/add/edit/remove/generate（排班生成 + 扣休息工时）/available；
- PrdReworkOrderController 10：list/export/get/add/edit/remove/start/complete(回写来源工单报废)/issue(FEFO 扣库存+流水)/receive(入库+自动完工)；
- 权限 403（buyer）/租户隔离。

前置：后端 127.0.0.1:8082（迁移 001~032）。
"""
import json
import random
import subprocess
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timezone, timedelta

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
TODAY = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y-%m-%d")
D2 = (datetime.now(timezone.utc) + timedelta(hours=8, days=1)).strftime("%Y-%m-%d")
D3 = (datetime.now(timezone.utc) + timedelta(hours=8, days=2)).strftime("%Y-%m-%d")
SEED = random.randint(30_000_000_000_000, 49_999_999_999_999)
SUF = str(SEED)[-6:]
M1, M2 = str(SEED + 1), str(SEED + 2)
WO1, WO2 = str(SEED + 3), str(SEED + 4)
STOCK1 = str(SEED + 5)
PLAN = str(SEED + 6)
SHIFT = str(SEED + 7)
WS1, WS2 = str(SEED + 8), str(SEED + 9)
SHOP = str(SEED + 10)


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
        "DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND source_doc_type IN ('PRD_REWORK_ORDER','PRD_REWORK_ORDER_RECEIVE') AND material_code LIKE 'P33-%';"
        "DELETE FROM wm_material_stock WHERE tenant_id='000000' AND material_code LIKE 'P33-%';"
        "DELETE FROM prd_rework_order WHERE tenant_id='000000' AND material_code LIKE 'P33-%';"
        "DELETE FROM prd_work_report WHERE tenant_id='000000' AND material_code LIKE 'P33-%';"
        "DELETE FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id IN (SELECT wo_id FROM prd_work_order WHERE material_code LIKE 'P33-%');"
        "DELETE FROM prd_work_order WHERE tenant_id='000000' AND material_code LIKE 'P33-%';"
        "DELETE FROM prd_schedule_capacity_booking WHERE tenant_id='000000' AND calendar_id IN (SELECT calendar_id FROM prd_capacity_calendar WHERE object_id IN (" + WS1 + "," + WS2 + "," + str(SEED + 21) + "));"
        "DELETE FROM prd_capacity_calendar WHERE tenant_id='000000' AND object_id IN (" + WS1 + "," + WS2 + "," + str(SEED + 21) + ");"
        "DELETE FROM sch_shift WHERE tenant_id='000000' AND plan_id=" + PLAN + ";"
        "DELETE FROM sch_plan WHERE tenant_id='000000' AND plan_id=" + PLAN + ";"
        "DELETE FROM bd_workstation WHERE tenant_id='000000' AND workstation_id IN (" + WS1 + "," + WS2 + ");"
        "DELETE FROM bd_workshop WHERE tenant_id='000000' AND workshop_id=" + SHOP + ";"
        "DELETE FROM bd_material WHERE tenant_id='000000' AND material_code LIKE 'P33-%';"
    )


def main():
    admin = login("admin")
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    cleanup()

    print("== ① 夹具：物料 / 工单 / 库存 / 排班 / 工作中心 ==")
    loc = psql(
        "SELECT l.location_id||'|'||l.location_code||'|'||COALESCE(l.location_name,'')||'|'||l.area_id||'|'||"
        "COALESCE(a.area_code,'')||'|'||COALESCE(a.area_name,'')||'|'||w.warehouse_id||'|'||w.warehouse_code||'|'||w.warehouse_name "
        "FROM wm_storage_location l JOIN wm_storage_area a ON a.tenant_id=l.tenant_id AND a.area_id=l.area_id "
        "JOIN wm_warehouse w ON w.tenant_id=l.tenant_id AND w.warehouse_id=l.warehouse_id "
        "WHERE l.tenant_id='000000' AND l.del_flag='0' AND COALESCE(l.enable_flag,1)=1 AND COALESCE(l.frozen_flag,0)=0 "
        "ORDER BY l.location_id LIMIT 1")
    LOC_ID, LOC_CODE, LOC_NAME, AREA_ID, AREA_CODE, AREA_NAME, WH_ID, WH_CODE, WH_NAME = loc.split("|")
    psql(
        "INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, "
        "base_uom_id, status, is_serial_manage, inspection_required, del_flag, create_time) VALUES "
        f"({M1}, '000000', 'P33-M1-{SUF}', 'P33返工件1', 'P33-1', 1, 2, 26, 1, 0, 0, '0', now()),"
        f"({M2}, '000000', 'P33-M2-{SUF}', 'P33返工件2', 'P33-2', 1, 2, 26, 1, 0, 0, '0', now());"
        "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, "
        "completed_qty, scrap_qty, unit_name, wo_status, source_type, del_flag, create_time) VALUES "
        f"({WO1}, '000000', 'WO-P33-A-{SUF}', {M1}, 'P33-M1-{SUF}', 'P33返工件1', 'P33-1', 5, 0, 0, '件', 'IN_PROGRESS', 'MANUAL', '0', now()),"
        f"({WO2}, '000000', 'WO-P33-B-{SUF}', {M1}, 'P33-M1-{SUF}', 'P33返工件1', 'P33-1', 2, 0, 0, '件', 'IN_PROGRESS', 'MANUAL', '0', now());"
        "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, "
        "warehouse_id, warehouse_code, warehouse_name, area_id, area_code, area_name, location_id, location_code, location_name, "
        "stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, del_flag, create_time) VALUES "
        f"({STOCK1}, '000000', {M1}, 'P33-M1-{SUF}', 'P33返工件1', 'P33-1', '26', '件', {WH_ID}, '{WH_CODE}', '{WH_NAME}', "
        f"{AREA_ID}, '{AREA_CODE}', '{AREA_NAME}', {LOC_ID}, '{LOC_CODE}', '{LOC_NAME}', 10, 0, 2, 20, 0, 1, 1, '2026-12-01', '0', now());"
        "INSERT INTO sch_plan (plan_id, tenant_id, plan_code, plan_name, start_date, end_date, status, del_flag, create_time) VALUES "
        f"({PLAN}, '000000', 'P33PL-{SUF}', 'P33排班计划', '{TODAY}', '{D3}', 'ACTIVE', '0', now());"
        "INSERT INTO sch_shift (shift_id, tenant_id, shift_code, shift_name, plan_id, start_time, end_time, is_cross_day, "
        "rest_start_time, rest_end_time, del_flag) VALUES "
        f"({SHIFT}, '000000', 'P33SH-{SUF}', '白班', {PLAN}, '08:00:00', '17:00:00', 0, '12:00:00', '13:00:00', '0');"
        "INSERT INTO bd_workshop (workshop_id, tenant_id, workshop_code, workshop_name, manager_id, manager_name, status, del_flag, create_time) VALUES "
        f"({SHOP}, '000000', 'P33WSHOP-{SUF}', 'P33车间', 1, 'P33管理员', 1, '0', now());"
        "INSERT INTO bd_workstation (workstation_id, tenant_id, workstation_code, workstation_name, workshop_id, status, del_flag, create_time) VALUES "
        f"({WS1}, '000000', 'P33WS1-{SUF}', 'P33工位1', {SHOP}, 1, '0', now()),"
        f"({WS2}, '000000', 'P33WS2-{SUF}', 'P33工位2', {SHOP}, 1, '0', now());"
    )
    check("fixture rows inserted",
          psql(f"SELECT COUNT(*) FROM prd_work_order WHERE wo_id IN ({WO1},{WO2})") == "2"
          and bool(LOC_ID) and bool(WH_ID))

    try:
        print("== ② 权限 / 租户 ==")
        st, r = call("/erp/prd/report/list", token=buyer)
        check("buyer denied report list 403", st == 403, st)
        st, r = call("/erp/prd/report/list", token=keeper)
        check("keeper allowed report list", st == 200 and isinstance(r.get("rows"), list), (st, msg(r)))
        st, r = call("/erp/prd/rework/list", token=t2admin)
        check("t2admin list empty (tenant isolation)", st == 200 and (r.get("rows") or []) == [], (st, r.get("total")))

        print("== ③ 生产报工（6 接口） ==")
        st, r = call("/erp/prd/report", "POST", {
            "woId": int(WO1), "woNo": f"WO-P33-A-{SUF}", "woName": "P33工单A",
            "materialId": int(M1), "materialCode": f"P33-M1-{SUF}", "materialName": "P33返工件1",
            "reportType": "NORMAL", "reportStatus": "APPROVED", "reportedQty": 2, "goodQty": 2,
            "scrapQty": 0, "workerName": "P33工人", "laborHours": 1.5, "reportDate": TODAY,
            "remark": "P33-report"}, admin)
        check("report add forces SUBMITTED", st == 200, (st, msg(r)))
        rid = psql(f"SELECT report_id FROM prd_work_report WHERE tenant_id='000000' AND material_code='P33-M1-{SUF}' ORDER BY report_id DESC LIMIT 1")
        rep = psql(f"SELECT report_status||'|'||report_no FROM prd_work_report WHERE report_id={rid}")
        check("report status SUBMITTED & auto report_no", rep.startswith("SUBMITTED|WR"), rep)
        st, r = call(f"/erp/prd/report/list?woNo=WO-P33-A-{SUF}&pageNum=1&pageSize=10", token=admin)
        rows = r.get("rows") or []
        check("report list filters woNo", st == 200 and any(str(x.get("report_id")) == rid for x in rows), (st, r.get("total")))
        st, r = call(f"/erp/prd/report/{rid}", token=admin)
        check("report get detail", st == 200 and str((data(r) or {}).get("report_id")) == rid, (st, msg(r)))
        st, raw = call("/erp/prd/report/export", "POST", {}, admin, raw=True)
        check("report export xlsx stream", st == 200 and raw[:2] == b"PK" and len(raw) > 500, (st, len(raw)))

        st, r = call("/erp/prd/report", "PUT", {"reportId": int(rid), "reportedQty": 4, "remark": "P33-report-edit"}, admin)
        check("report edit before approval", st == 200 and psql(f"SELECT (reported_qty = 4)::text||'|'||remark FROM prd_work_report WHERE report_id={rid}") == "true|P33-report-edit", (st, msg(r)))
        st, r = call("/erp/prd/report", "PUT", {"reportId": int(rid), "reportStatus": "APPROVED"}, admin)
        check("report approve writes work order completed qty",
              st == 200 and psql(f"SELECT (completed_qty = 4)::text FROM prd_work_order WHERE wo_id={WO1}") == "true"
              and psql(f"SELECT report_status FROM prd_work_report WHERE report_id={rid}") == "APPROVED", (st, msg(r)))
        st, r = call("/erp/prd/report", "PUT", {"reportId": int(rid), "reportedQty": 9, "reportStatus": "APPROVED"}, admin)
        check("report re-approve idempotent (no double add)",
              st == 200 and psql(f"SELECT (completed_qty = 4)::text FROM prd_work_order WHERE wo_id={WO1}") == "true", (st, msg(r)))
        st, r = call("/erp/prd/report", "PUT", {"reportId": int(rid), "remark": "should-fail"}, admin)
        check("approved report edit rejected", st == 409, (st, msg(r)))

        st, r = call("/erp/prd/report", "POST", {
            "woId": int(WO2), "materialCode": f"P33-M1-{SUF}", "reportedQty": 3, "remark": "P33-over"}, admin)
        rid2 = psql(f"SELECT report_id FROM prd_work_report WHERE tenant_id='000000' AND remark='P33-over' ORDER BY report_id DESC LIMIT 1")
        st, r = call("/erp/prd/report", "PUT", {"reportId": int(rid2), "reportStatus": "APPROVED"}, admin)
        check("report approve over planned qty rejected", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/report", "PUT", {"reportId": int(rid2), "reportedQty": -1}, admin)
        check("report edit before approval accepts only non-approved", st == 200, (st, msg(r)))
        st, r = call(f"/erp/prd/report/{rid2}", "DELETE", token=admin)
        check("report delete soft delete", st == 200 and call(f"/erp/prd/report/{rid2}", token=admin)[0] == 404, (st, msg(r)))

        print("== ④ 工单资源分配（9 接口） ==")
        st, r = call(f"/erp/prd/workOrderResource/wo/{WO1}", token=admin)
        check("resource by wo initially empty", st == 200 and data(r) == [], (st, data(r)))
        st, r = call("/erp/prd/workOrderResource", "POST", {
            "woId": int(WO1), "resourceType": "WORKSHOP", "resourceId": int(SHOP),
            "resourceCode": f"P33WSHOP-{SUF}", "resourceName": "P33车间", "remark": "P33-res"}, admin)
        res_id = str((data(r) or {}).get("id") or "")
        check("resource add", st == 200 and res_id.isdigit(), (st, msg(r)))
        st, r = call("/erp/prd/workOrderResource", "POST", {"woId": 999999999, "resourceType": "WORKSHOP"}, admin)
        check("resource add unknown wo rejected", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/workOrderResource", "POST", {"woId": int(WO1)}, admin)
        check("resource add missing type rejected", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/workOrderResource/{res_id}", token=admin)
        check("resource get", st == 200 and str((data(r) or {}).get("wo_id")) == WO1, (st, msg(r)))
        st, r = call("/erp/prd/workOrderResource", "PUT", {"id": int(res_id), "remark": "P33-res-edit"}, admin)
        check("resource edit remark", st == 200 and psql(f"SELECT remark FROM prd_work_order_resource WHERE id={res_id}") == "P33-res-edit", (st, msg(r)))
        st, r = call("/erp/prd/workOrderResource", "PUT", {"id": int(res_id), "woId": int(WO2)}, admin)
        check("resource edit wo mismatch rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/workOrderResource/list?woId={WO1}&resourceType=WORKSHOP", token=admin)
        check("resource list filter", st == 200 and r.get("total") == 1, (st, r.get("total")))
        st, r = call(f"/erp/prd/workOrderResource/wo/{WO1}/type/WORKSHOP", token=admin)
        check("resource by wo & type", st == 200 and len(data(r) or []) == 1, (st, data(r)))
        st, r = call("/erp/prd/workOrderResource/batch/" + WO1, "POST", [
            {"resourceType": "WORKSTATION", "resourceId": int(WS1), "resourceCode": f"P33WS1-{SUF}", "resourceName": "P33工位1"},
            {"resourceType": "WORKSTATION", "resourceId": int(WS2), "resourceCode": f"P33WS2-{SUF}", "resourceName": "P33工位2"},
        ], admin)
        check("resource batch replace -> seq 1/2 PENDING, old soft-deleted",
              st == 200
              and psql(f"SELECT COUNT(*) FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={WO1} AND del_flag='0'") == "2"
              and psql(f"SELECT string_agg(seq::text, ',' ORDER BY seq)||'|'||string_agg(status, ',' ORDER BY seq) FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={WO1} AND del_flag='0'") == "1,2|PENDING,PENDING", (st, msg(r)))
        st, r = call("/erp/prd/workOrderResource/batch/" + WO1, "POST", [], admin)
        check("resource batch empty list is no-op", st == 200 and psql(f"SELECT COUNT(*) FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={WO1} AND del_flag='0'") == "2", (st, msg(r)))
        st, r = call("/erp/prd/workOrderResource/batch/" + WO1, "POST", [{"id": int(res_id), "woId": int(WO1), "resourceType": "WORKSHOP", "resourceId": int(SHOP)}], admin)
        check("resource batch stale snapshot rejected", st == 409, (st, msg(r)))
        new_ids = psql(f"SELECT string_agg(id::text, ',') FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={WO1} AND del_flag='0'")
        st, r = call(f"/erp/prd/workOrderResource/{new_ids}", "DELETE", token=admin)
        check("resource remove", st == 200 and psql(f"SELECT COUNT(*) FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={WO1} AND del_flag='0'") == "0", (st, msg(r)))
        st, raw = call("/erp/prd/workOrderResource/export", "POST", {}, admin, raw=True)
        check("resource export xlsx stream", st == 200 and raw[:2] == b"PK", (st, len(raw)))

        print("== ⑤ 产能日历（8 接口） ==")
        st, r = call("/erp/prd/capacityCalendar/generate", "POST", {
            "planId": int(PLAN), "startDate": TODAY, "endDate": D2, "objectType": "WORKSTATION",
            "objectId": int(WS1), "objectCode": "", "objectName": ""}, admin)
        check("capacity generate 2 days x 1 shift (8h after 1h rest)",
              st == 200 and (data(r) or {}).get("generated") == 2
              and psql(f"SELECT COUNT(*) FROM prd_capacity_calendar WHERE tenant_id='000000' AND object_id={WS1} AND del_flag='0'") == "2"
              and psql(f"SELECT (MIN(available_hours) = 8 AND MAX(available_hours) = 8)::text FROM prd_capacity_calendar WHERE tenant_id='000000' AND object_id={WS1} AND del_flag='0'") == "true", (st, data(r), msg(r)))
        st, r = call("/erp/prd/capacityCalendar/generate", "POST", {
            "planId": int(PLAN), "startDate": TODAY, "endDate": D2, "objectType": "WORKSTATION",
            "objectId": int(WS1), "objectCode": "", "objectName": ""}, admin)
        check("capacity generate duplicate ignored", st == 200 and (data(r) or {}).get("generated") == 0, (st, data(r)))
        st, r = call(f"/erp/prd/capacityCalendar/list?objectId={WS1}&startDate={TODAY}&endDate={D2}", token=admin)
        rows = r.get("rows") or []
        check("capacity list + describe workstation master & shift (fallback name filter)",
              st == 200 and r.get("total") == 2 and all(x.get("object_name") == "P33工位1" and x.get("object_code") == f"P33WS1-{SUF}" and x.get("shift_name") == "白班" for x in rows)
              and rows[0].get("effective_hours") in ("8.00", "8.0000"), (st, r.get("total"), rows[:1]))
        st, r = call("/erp/prd/capacityCalendar/list?objectName=" + urllib.parse.quote("P33工位1"), token=admin)
        check("capacity list filters by master name when snapshot blank", st == 200 and r.get("total") == 2, (st, r.get("total")))
        st, r = call(f"/erp/prd/capacityCalendar/list?startDate={D2}&endDate={TODAY}", token=admin)
        check("capacity list invalid date range rejected", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/capacityCalendar/available?objectType=WORKSTATION&objectId={WS1}&startDate={TODAY}&endDate={D2}", token=admin)
        check("capacity available returns active rows with remaining>0", st == 200 and len(data(r) or []) == 2, (st, data(r)))
        cal1 = str((data(r) or [{}])[0].get("calendar_id")) if data(r) else ""
        st, r = call(f"/erp/prd/capacityCalendar/{cal1}", token=admin)
        check("capacity get", st == 200 and str((data(r) or {}).get("calendar_id")) == cal1, (st, msg(r)))
        st, r = call("/erp/prd/capacityCalendar", "POST", {
            "calendarDate": D3, "objectType": "WORKSTATION", "objectId": int(WS2), "objectCode": "", "objectName": "",
            "shiftId": int(SHIFT), "availableHours": 10, "efficiency": 80, "remark": "P33-cal"}, admin)
        check("capacity add computes effective 10*80%=8", st == 200
              and psql(f"SELECT (effective_hours = 8 AND remaining_hours = 8)::text FROM prd_capacity_calendar WHERE tenant_id='000000' AND object_id={WS2} AND del_flag='0'") == "true",
              (st, msg(r), psql(f"SELECT effective_hours::text||'|'||remaining_hours::text FROM prd_capacity_calendar WHERE tenant_id='000000' AND object_id={WS2} AND del_flag='0'")))
        st, r = call("/erp/prd/capacityCalendar", "POST", {
            "calendarDate": D3, "objectType": "WORKSTATION", "objectId": int(WS2), "shiftId": int(SHIFT),
            "availableHours": 5, "efficiency": 100}, admin)
        check("capacity add duplicate rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/capacityCalendar", "POST", {
            "calendarDate": D3, "objectType": "WORKSTATION", "objectId": int(WS2), "availableHours": 5, "efficiency": 100}, admin)
        check("capacity add active without shift rejected", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/capacityCalendar", "POST", {
            "calendarDate": D3, "objectType": "LINE", "objectId": int(SEED + 21), "status": "INACTIVE"}, admin)
        check("capacity add inactive without shift allowed", st == 200, (st, msg(r)))
        cal2 = psql(f"SELECT calendar_id FROM prd_capacity_calendar WHERE tenant_id='000000' AND object_id={WS2} AND del_flag='0' ORDER BY calendar_id DESC LIMIT 1")
        st, r = call("/erp/prd/capacityCalendar", "PUT", {
            "calendarId": int(cal2), "availableHours": 12, "efficiency": 50}, admin)
        check("capacity edit recomputes effective 12*50%=6",
              st == 200 and psql(f"SELECT (effective_hours = 6)::text FROM prd_capacity_calendar WHERE calendar_id={cal2}") == "true", (st, msg(r)))
        psql(f"INSERT INTO prd_schedule_capacity_booking (booking_id, tenant_id, plan_id, task_id, calendar_id, load_date, booked_hours) VALUES ({SEED + 20}, '000000', {PLAN}, 1, {int(cal2)}, '{D3}', 1);")
        st, r = call("/erp/prd/capacityCalendar", "PUT", {"calendarId": int(cal2), "availableHours": 9}, admin)
        check("capacity edit with booking evidence rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/capacityCalendar/{cal2}", "DELETE", token=admin)
        check("capacity remove with booking evidence rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/capacityCalendar/{cal1}", "DELETE", token=admin)
        check("capacity remove clean calendar", st == 200 and psql(f"SELECT COUNT(*) FROM prd_capacity_calendar WHERE calendar_id={cal1} AND del_flag='0'") == "0", (st, msg(r)))
        st, raw = call("/erp/prd/capacityCalendar/export", "POST", {}, admin, raw=True)
        check("capacity export xlsx stream", st == 200 and raw[:2] == b"PK", (st, len(raw)))

        print("== ⑥ 返工订单（10 接口） ==")
        st, r = call("/erp/prd/rework", "POST", {
            "sourceWoId": int(WO1), "reworkQty": 3, "reworkReason": "外观不良", "actualQty": 2, "scrapQty": 1,
            "remark": "P33-reworkA"}, admin)
        rw = data(r) or {}
        wid = str(rw.get("rework_id") or "")
        check("rework add fills source WO & DRAFT & rework_no",
              st == 200 and wid.isdigit() and rw.get("status") == "DRAFT" and rw.get("material_code") == f"P33-M1-{SUF}"
              and rw.get("source_wo_no") == f"WO-P33-A-{SUF}" and str(rw.get("rework_no") or "").startswith("RW"), (st, rw, msg(r)))
        st, r = call("/erp/prd/rework", "POST", {"sourceWoId": int(WO1), "reworkQty": 1, "status": "IN_PROGRESS"}, admin)
        check("rework add non-DRAFT rejected", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/rework", "POST", {"sourceWoId": int(WO1), "reworkQty": 0}, admin)
        check("rework add zero qty rejected", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/rework", "POST", {"sourceWoId": int(WO1), "reworkQty": 2, "actualQty": 2, "scrapQty": 1}, admin)
        check("rework add actual+scrap>qty rejected", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/rework", "POST", {"sourceWoId": 999999999, "reworkQty": 1}, admin)
        check("rework add unknown source WO rejected", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/rework", "PUT", {"reworkId": int(wid), "reworkQty": 3, "actualQty": 2, "scrapQty": 1, "remark": "P33-reworkA-edit"}, admin)
        check("rework edit draft remark", st == 200 and psql(f"SELECT remark FROM prd_rework_order WHERE rework_id={wid}") == "P33-reworkA-edit", (st, msg(r)))
        st, r = call(f"/erp/prd/rework/{wid}", token=admin)
        check("rework get", st == 200 and str((data(r) or {}).get("rework_id")) == wid, (st, msg(r)))
        st, r = call(f"/erp/prd/rework/list?reworkNo=RW&materialCode=P33-M1-{SUF}&keyword=x", token=admin)
        check("rework list by materialCode", st == 200 and any(str(x.get("rework_id")) == wid for x in (r.get("rows") or [])), (st, r.get("total")))
        st, raw = call("/erp/prd/rework/export", "POST", {}, admin, raw=True)
        check("rework export xlsx stream", st == 200 and raw[:2] == b"PK", (st, len(raw)))

        st, r = call(f"/erp/prd/rework/complete/{wid}", "PUT", {}, admin)
        check("rework complete before start rejected", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/rework/start/{wid}", "PUT", {}, admin)
        check("rework start -> IN_PROGRESS", st == 200 and psql(f"SELECT status FROM prd_rework_order WHERE rework_id={wid}") == "IN_PROGRESS", (st, msg(r)))
        st, r = call("/erp/prd/rework", "PUT", {"reworkId": int(wid), "remark": "locked"}, admin)
        check("rework edit after start rejected", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/rework/issue/{wid}", "PUT", {}, admin)
        check("rework issue deducts stock 10->7 & writes REWORK_ISSUE tx",
              st == 200 and psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE stock_id={STOCK1}") == "7.0000"
              and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tenant_id='000000' AND tx_type='REWORK_ISSUE' AND source_doc_type='PRD_REWORK_ORDER' AND source_doc_id={wid}") == "1", (st, msg(r)))
        st, r = call(f"/erp/prd/rework/issue/{wid}", "PUT", {}, admin)
        check("rework issue idempotent (stock stays 7)",
              st == 200 and psql(f"SELECT (stock_quantity = 7)::text FROM wm_material_stock WHERE stock_id={STOCK1}") == "true"
              and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tx_type='REWORK_ISSUE' AND source_doc_id={wid}") == "1", (st, msg(r)))
        st, r = call(f"/erp/prd/rework/receive/{wid}", "PUT", {}, admin)
        check("rework receive partial adds stock 7->9, stays IN_PROGRESS",
              st == 200 and psql(f"SELECT (stock_quantity = 9)::text FROM wm_material_stock WHERE stock_id={STOCK1}") == "true"
              and psql(f"SELECT status FROM prd_rework_order WHERE rework_id={wid}") == "IN_PROGRESS"
              and psql(f"SELECT COUNT(*) FROM wm_material_stock_tx WHERE tx_type='REWORK_RECEIVE' AND source_doc_type='PRD_REWORK_ORDER_RECEIVE' AND source_doc_id={wid}") == "1", (st, msg(r)))
        st, r = call(f"/erp/prd/rework/receive/{wid}", "PUT", {}, admin)
        check("rework receive idempotent (stock stays 9)",
              st == 200 and psql(f"SELECT (stock_quantity = 9)::text FROM wm_material_stock WHERE stock_id={STOCK1}") == "true", (st, msg(r)))
        st, r = call(f"/erp/prd/rework/complete/{wid}", "PUT", {}, admin)
        check("rework complete -> COMPLETED & source WO scrap_qty += 1",
              st == 200 and psql(f"SELECT status FROM prd_rework_order WHERE rework_id={wid}") == "COMPLETED"
              and psql(f"SELECT scrap_qty::text FROM prd_work_order WHERE wo_id={WO1}") == "1.0000", (st, msg(r)))
        st, r = call(f"/erp/prd/rework/issue/{wid}", "PUT", {}, admin)
        check("rework issue after completed rejected", st == 400, (st, msg(r)))

        # 无库存返工单：入库自动建库存行并自动完工
        psql(
            "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, "
            "completed_qty, scrap_qty, unit_name, wo_status, source_type, del_flag, create_time) VALUES "
            f"({SEED + 11}, '000000', 'WO-P33-C-{SUF}', {M2}, 'P33-M2-{SUF}', 'P33返工件2', 'P33-2', 2, 0, 0, '件', 'IN_PROGRESS', 'MANUAL', '0', now());"
        )
        st, r = call("/erp/prd/rework", "POST", {"sourceWoId": int(SEED + 11), "reworkQty": 2, "actualQty": 2, "remark": "P33-reworkB"}, admin)
        wid2 = str((data(r) or {}).get("rework_id") or "")
        call(f"/erp/prd/rework/start/{wid2}", "PUT", {}, admin)
        st, r = call(f"/erp/prd/rework/receive/{wid2}", "PUT", {}, admin)
        check("rework receive creates stock row when none & auto completes",
              st == 200
              and psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE tenant_id='000000' AND material_id={M2} AND del_flag='0'") == "1"
              and psql(f"SELECT (stock_quantity = 2)::text FROM wm_material_stock WHERE tenant_id='000000' AND material_id={M2} AND del_flag='0'") == "true"
              and psql(f"SELECT status FROM prd_rework_order WHERE rework_id={wid2}") == "COMPLETED", (st, msg(r), psql(f"SELECT stock_quantity::text FROM wm_material_stock WHERE material_id={M2}")))

        # 草稿删除
        st, r = call("/erp/prd/rework", "POST", {"sourceWoId": int(WO1), "reworkQty": 1, "remark": "P33-del"}, admin)
        wid3 = str((data(r) or {}).get("rework_id") or "")
        st, r = call(f"/erp/prd/rework/{wid3}", "DELETE", token=admin)
        check("rework delete soft delete", st == 200 and call(f"/erp/prd/rework/{wid3}", token=admin)[0] == 404, (st, msg(r)))
    finally:
        cleanup()

    print(f"\nRESULT: PASS={P} FAIL={F}")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
