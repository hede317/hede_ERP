#!/usr/bin/env python3
"""hede_ERP Day 96 深化验证：
BPMN 审批通过（DRAFT -> APPROVED）自动触发销售订单预留联动：
1) 审批完成 APPROVE 后：订单变 APPROVED 且 wm_stock_reservation 出现 ACTIVE 预留、reserved_quantity 增加；
2) 审批通过后再次 confirm 幂等（不重复预留）；
3) 库存不足时审批仍成功（APPROVED），但无部分预留、库存不变（savepoint 回滚）；
4) 审批终止 REJECTED 不预留。

前置：后端 127.0.0.1:8082（迁移 001~079）。
用法：python3 backend/tools/phase97_test.py
"""
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
TODAY = time.strftime("%Y-%m-%d") + "T00:00:00Z"
MID = 992960000000000 + int(SUF)
WID = 992961000000000 + int(SUF)
SID = 992962000000000 + int(SUF)


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def call(path, method="GET", body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers=headers,
        method=method,
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, json.loads(resp.read().decode())
    except urllib.error.HTTPError as err:
        raw = err.read().decode()
        try:
            return err.code, json.loads(raw)
        except Exception:
            return err.code, {"error": raw}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:500])


def login(username, password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call(
        "/auth/login?lang=zh-CN",
        "POST",
        {"tenantId": "000000", "username": username, "password": password,
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase97-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def resv():
    return float(psql(f"SELECT reserved_quantity::text FROM wm_material_stock WHERE stock_id={SID}") or 0)


admin = login("admin")
check("admin login", bool(admin))
so_ids = []
inst_ids = []
appr_def_id = None
appr_key = "t97_appr_" + SUF

try:
    psql(
        f"INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, del_flag) "
        f"VALUES ({MID}, '000000', 'P97-MAT-{SUF}', 'P97 测试物料', 'SPEC', 51, '3', '0');"
        f"INSERT INTO wm_warehouse (warehouse_id, warehouse_code, warehouse_name, tenant_id, status, del_flag) "
        f"VALUES ({WID}, 'P97WH{SUF}', 'P97 测试仓', '000000', '0', '0');"
        f"INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, warehouse_id, warehouse_code, warehouse_name, "
        f"stock_quantity, reserved_quantity, frozen_flag, version, tracking_version, del_flag) "
        f"VALUES ({SID}, '000000', {MID}, 'P97-MAT-{SUF}', 'P97 测试物料', {WID}, 'P97WH{SUF}', 'P97 测试仓', 10, 0, 0, 1, 1, '0');"
    )
    check("fixture material/warehouse/stock qty 10 ready",
          psql(f"SELECT count(*) FROM wm_material_stock WHERE stock_id={SID} AND stock_quantity=10 AND reserved_quantity=0") == "1")

    graph = {
        "nodes": [
            {"id": "start", "type": "start", "name": "开始"},
            {"id": "approve", "type": "userTask", "name": "订单审批", "assigneeRole": "admin"},
            {"id": "end", "type": "end", "name": "结束"},
        ],
        "edges": [{"source": "start", "target": "approve"}, {"source": "approve", "target": "end"}],
    }
    st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST",
                 {"defKey": appr_key, "name": "T97 订单审批", "bpmnJson": json.dumps(graph, ensure_ascii=False)}, token=admin)
    appr_def_id = (r.get("data") or {}).get("def_id")
    check("deploy approval definition", st == 200 and appr_def_id, r)

    def create_so(no, qty):
        body = {"soNo": no, "clientId": 2, "clientName": "上海精工自动化设备有限公司", "orderDate": TODAY,
                "currency": "CNY", "exchangeRate": "1", "remark": "Phase97 审批预留",
                "soSalesOrderLineList": [{"materialId": MID, "materialCode": f"P97-MAT-{SUF}", "materialName": "P97 测试物料",
                                          "materialSpec": "SPEC", "orderedQty": str(qty), "unit": "PCS", "unitPrice": "1", "taxRate": "0"}]}
        st, r = call("/api/v1/erp/so/orderheader", "POST", body, token=admin)
        hdr = (r.get("data") or {}).get("header") or {}
        if hdr.get("soId"):
            so_ids.append(int(hdr["soId"]))
        return st, hdr, r

    def submit_and_get_task(so_id):
        st, r = call(f"/api/v1/erp/so/orderheader/{so_id}/submit-approval", "POST", {"defKey": appr_key}, token=admin)
        inst = r.get("data") or {}
        if inst.get("instance_id"):
            inst_ids.append(int(inst["instance_id"]))
        task = (inst.get("tasks") or [{}])[0]
        return st, inst, task

    def complete(task_id):
        return call(f"/api/v1/erp/wf/bpmn/tasks/{task_id}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)

    def so_status(so_id):
        _, r = call(f"/api/v1/erp/so/orderheader/{so_id}", token=admin)
        return ((r.get("data") or {}).get("header") or {}).get("orderStatus")

    def rsv_count(so_no):
        return psql(f"SELECT count(*) FROM wm_stock_reservation WHERE tenant_id='000000' AND source_doc_no='{so_no}' AND status='ACTIVE' AND del_flag='0'")

    print("== ① 审批通过 -> 自动预留 ==")
    SO1 = f"P97-SO-A-{SUF}"
    st, hdr, raw = create_so(SO1, 3)
    so1 = hdr.get("soId")
    st, inst, task = submit_and_get_task(so1)
    check("submit-approval -> RUNNING instance with pending task", st == 200 and inst.get("status") == "RUNNING" and task.get("task_id"), inst)
    check("no reservation before approval completes", rsv_count(SO1) == "0" and resv() == 0.0, (rsv_count(SO1), resv()))
    st, r = complete(task.get("task_id"))
    check("approve task -> instance COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
    check("order status APPROVED after approval", so_status(so1) == "APPROVED", so_status(so1))
    info = psql(
        f"SELECT quantity::text || '|' || COALESCE(remark,'') FROM wm_stock_reservation "
        f"WHERE tenant_id='000000' AND source_doc_no='{SO1}' AND status='ACTIVE' AND del_flag='0'"
    )
    check("approval auto-created ACTIVE reservation qty 3", info.startswith("3") and "AUTO-CONFIRM" in info, info)
    check("stock reserved_quantity incremented to 3", resv() == 3.0, resv())

    print("== ② 审批通过后 confirm 幂等（不重复预留） ==")
    st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so1}", "PUT", {}, token=admin)
    check("confirm after approved auto-reserve succeeds -> CONFIRMED", st == 200 and ((r.get("data") or {}).get("header") or {}).get("orderStatus") == "CONFIRMED", (st, r))
    check("still exactly 1 ACTIVE reservation and reserved stays 3", rsv_count(SO1) == "1" and resv() == 3.0, (rsv_count(SO1), resv()))

    print("== ③ 库存不足：审批仍通过但不产生部分预留 ==")
    SO2 = f"P97-SO-B-{SUF}"
    st, hdr, raw = create_so(SO2, 20)
    so2 = hdr.get("soId")
    st, inst, task = submit_and_get_task(so2)
    st, r = complete(task.get("task_id"))
    check("approval completes even when stock insufficient", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
    check("order still APPROVED", so_status(so2) == "APPROVED", so_status(so2))
    check("no reservation created & stock reserved unchanged (3)", rsv_count(SO2) == "0" and resv() == 3.0, (rsv_count(SO2), resv()))
    st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so2}", "PUT", {}, token=admin)
    check("manual confirm of APPROVED order without stock still rejected", st == 400 and bool(r.get("error") or r.get("msg")), (st, r))

    print("== ④ 审批终止 REJECTED 不预留 ==")
    SO3 = f"P97-SO-C-{SUF}"
    st, hdr, raw = create_so(SO3, 2)
    so3 = hdr.get("soId")
    st, inst, task = submit_and_get_task(so3)
    st, r = call(f"/api/v1/erp/wf/bpmn/instances/{inst.get('instance_id')}/terminate", "POST", {}, token=admin)
    check("terminate -> order REJECTED & no reservation", st == 200 and so_status(so3) == "REJECTED" and rsv_count(SO3) == "0" and resv() == 3.0,
          (st, so_status(so3), rsv_count(SO3), resv()))

    print("== ⑤ 取消已确认订单释放 ==")
    st, r = call(f"/api/v1/erp/so/orderheader/cancel/{so1}", "PUT", {}, token=admin)
    check("cancel SO1 releases reservation -> stock reserved 0", st == 200 and resv() == 0.0, (st, resv()))
finally:
    if so_ids:
        id_csv = ",".join(str(x) for x in so_ids)
        bk_csv = ",".join(f"'SO:{x}'" for x in so_ids)
        psql(
            f"DELETE FROM wm_stock_reservation WHERE tenant_id='000000' AND (source_doc_no LIKE 'P97-SO-{SUF}%' OR material_id={MID});"
            f"DELETE FROM so_credit_usage WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_sales_order_line WHERE so_id IN ({id_csv});"
            f"DELETE FROM so_sales_order_header WHERE so_id IN ({id_csv});"
            f"DELETE FROM wf_bpmn_task WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE business_key IN ({bk_csv}));"
            f"DELETE FROM wf_bpmn_token WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE business_key IN ({bk_csv}));"
            f"DELETE FROM wf_bpmn_instance WHERE business_key IN ({bk_csv});"
        )
    if appr_def_id:
        psql(f"DELETE FROM wf_bpmn_definition WHERE def_id={int(appr_def_id)};")
    psql(
        f"DELETE FROM wm_material_stock WHERE stock_id={SID};"
        f"DELETE FROM wm_warehouse WHERE warehouse_id={WID};"
        f"DELETE FROM bd_material WHERE material_id={MID};"
    )

left = psql(
    f"SELECT (SELECT count(*) FROM bd_material WHERE material_id={MID}) + "
    f"(SELECT count(*) FROM wm_warehouse WHERE warehouse_id={WID}) + "
    f"(SELECT count(*) FROM wm_material_stock WHERE stock_id={SID}) + "
    f"(SELECT count(*) FROM wm_stock_reservation WHERE material_id={MID}) + "
    f"(SELECT count(*) FROM wf_bpmn_definition WHERE def_key='{appr_key}')"
)
check("phase97 fixture cleanup", left == "0", left)

print(f"\nDay 96 phase97 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)