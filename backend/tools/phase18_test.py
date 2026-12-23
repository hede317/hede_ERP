#!/usr/bin/env python3
"""hede_ERP Day 13 完善项验证：
BPMN 并行网关 fork/join 多令牌、字段权限表级作用域、报表原生 XLSX 导出、
批次效期预警、安全库存补货建议、设备保养自动生成、销售确认信用占用冻结与释放。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~022，已导入迁移数据）。
用法：python3 backend/tools/phase18_test.py
"""
import io
import json
import os
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from datetime import date, timedelta

BASE = "http://127.0.0.1:8082"
subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "clean_test_fixtures.py")], stdout=subprocess.DEVNULL, check=False)
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
TODAY = date.today()
TODAY_STR = TODAY.isoformat()
TODAY_ISO = TODAY_STR + "T00:00:00Z"


def call(path, method="GET", body=None, token=None, lang=None, headers=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    if headers:
        h.update(headers)
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw}


def call_raw(path, method="GET", data=None, token=None, lang=None):
    h = {}
    if token:
        h["Authorization"] = "Bearer " + token
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, {k.lower(): v for k, v in dict(r.headers).items()}, r.read()
    except urllib.error.HTTPError as e:
        return e.code, {k.lower(): v for k, v in dict(e.headers).items()}, e.read()


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:300])


def err(r):
    return r.get("error") or r.get("msg") or ""


def near(a, b, eps=0.02):
    try:
        return abs(float(a or 0) - float(b)) < eps
    except Exception:
        return False


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return r["data"]["access_token"]


admin = login("admin")
buyer = login("buyer")
keeper = login("keeper")

print("== ① BPMN 并行网关 fork/join 多令牌 ==")
parallel_graph = {
    "nodes": [
        {"id": "start", "type": "start", "name": "开始"},
        {"id": "fork", "type": "parallelGateway", "name": "并行分支"},
        {"id": "taskA", "type": "userTask", "name": "质检确认", "assigneeRole": "admin"},
        {"id": "taskB", "type": "userTask", "name": "仓库确认", "assigneeRole": "admin"},
        {"id": "join", "type": "parallelGateway", "name": "并行汇聚"},
        {"id": "end", "type": "end", "name": "结束"},
    ],
    "edges": [
        {"source": "start", "target": "fork"},
        {"source": "fork", "target": "taskA"},
        {"source": "fork", "target": "taskB"},
        {"source": "taskA", "target": "join"},
        {"source": "taskB", "target": "join"},
        {"source": "join", "target": "end"},
    ],
}
def_key = "t18_parallel_" + SUF
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": def_key, "name": "T18 并行流程", "bpmnJson": json.dumps(parallel_graph, ensure_ascii=False)}, token=admin)
pdef = r.get("data") or {}
pdef_id = pdef.get("def_id")
check("deploy parallel BPMN definition", st == 200 and pdef_id and pdef.get("startNodeId") == "start", r)
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": def_key, "businessKey": "T18-PAR-" + SUF, "variables": {"amount": 1}}, token=admin)
inst = r.get("data") or {}
inst_id = inst.get("instance_id")
itokens = inst.get("tokens") or []
itasks = inst.get("tasks") or []
check("start parallel flow -> RUNNING with 2 active tokens & 2 pending tasks",
      st == 200 and inst_id and inst.get("status") == "RUNNING" and inst.get("pending_tasks") == 2 and len(itokens) == 2
      and sorted(t.get("node_id") for t in itokens) == ["taskA", "taskB"] and len(itasks) == 2,
      {"status": inst.get("status"), "tokens": itokens, "tasks": len(itasks)})
task_a = next((t for t in itasks if t.get("node_id") == "taskA"), {})
task_b = next((t for t in itasks if t.get("node_id") == "taskB"), {})
check("fork tasks linked to distinct token_id", task_a.get("token_id") and task_b.get("token_id") and task_a.get("token_id") != task_b.get("token_id"), (task_a.get("token_id"), task_b.get("token_id")))
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{task_a.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)
res_a = (r.get("data") or {}).get("instance") or {}
check("complete taskA -> join waiting, instance RUNNING, 1 pending task, tokenA waiting at join & tokenB at taskB",
      st == 200 and res_a.get("status") == "RUNNING" and res_a.get("pending_tasks") == 1
      and len(res_a.get("tokens") or []) == 2
      and sorted(t.get("node_id") for t in (res_a.get("tokens") or [])) == ["join", "taskB"],
      {"status": res_a.get("status"), "tokens": res_a.get("tokens"), "pending": res_a.get("pending_tasks")})
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{task_b.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)
res_b = (r.get("data") or {}).get("instance") or {}
check("complete taskB -> join fires, instance COMPLETED with end_time & no active tokens",
      st == 200 and (r.get("data") or {}).get("status") == "COMPLETED" and res_b.get("status") == "COMPLETED"
      and res_b.get("end_time") and len(res_b.get("tokens") or []) == 0
      and all(t.get("status") == "COMPLETED" for t in (res_b.get("tasks") or [])),
      {"status": res_b.get("status"), "tokens": res_b.get("tokens"), "end": res_b.get("end_time")})
st, r = call(f"/api/v1/erp/wf/bpmn/instances/{inst_id}", token=admin)
check("instance detail persists tokens field (empty after completion)", st == 200 and (r.get("data") or {}).get("tokens") == [], r)

# 驳回边 + 令牌继续流转
reject_graph = {
    "nodes": [
        {"id": "start", "type": "start", "name": "开始"},
        {"id": "review", "type": "userTask", "name": "初审", "assigneeRole": "admin"},
        {"id": "revise", "type": "userTask", "name": "修订", "assigneeRole": "admin"},
        {"id": "end", "type": "end", "name": "结束"},
    ],
    "edges": [
        {"source": "start", "target": "review"},
        {"source": "review", "target": "end", "condition": "decision == APPROVE"},
        {"source": "review", "target": "revise", "condition": "decision == REJECT"},
        {"source": "revise", "target": "end"},
    ],
}
rdef_key = "t18_reject_" + SUF
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": rdef_key, "name": "T18 驳回流转", "bpmnJson": json.dumps(reject_graph, ensure_ascii=False)}, token=admin)
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": rdef_key, "businessKey": "T18-REJ-" + SUF}, token=admin)
rinst = r.get("data") or {}
rtask = (rinst.get("tasks") or [{}])[0]
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{rtask.get('task_id')}/actions/complete", "POST", {"decision": "REJECT", "comment": "退回修改"}, token=admin)
rres = (r.get("data") or {}).get("instance") or {}
revise_task = next((t for t in (rres.get("tasks") or []) if t.get("node_id") == "revise" and t.get("status") == "PENDING"), None)
check("reject edge moves token to revise task (RUNNING)", st == 200 and rres.get("status") == "RUNNING" and revise_task is not None, rres.get("tasks"))
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{revise_task.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)
rres2 = (r.get("data") or {}).get("instance") or {}
check("revise complete -> instance COMPLETED", st == 200 and rres2.get("status") == "COMPLETED", rres2.get("status"))

print("== ② 批次效期预警 ==")
batch_ids = []
def make_batch(batch_code, expiry, qty="10"):
    body = {"batchCode": batch_code, "materialId": 1, "warehouseId": 1, "productionDate": TODAY_STR, "expiryDate": expiry.isoformat(), "quantity": qty, "receivedQty": qty, "remark": "T18-EXP-" + SUF}
    st, r = call("/api/v1/erp/wm/batches", "POST", body, token=keeper)
    row = r.get("data") or {}
    bid = row.get("batch_id") or row.get("batchId")
    if bid:
        batch_ids.append(bid)
    return st, row, r

EXP_PREFIX = "T18EXP" + SUF
st1, b_exp, raw1 = make_batch(EXP_PREFIX + "-OLD", TODAY - timedelta(days=3))
st2, b_crit, raw2 = make_batch(EXP_PREFIX + "-CRIT", TODAY + timedelta(days=3))
st3, b_warn, raw3 = make_batch(EXP_PREFIX + "-WARN", TODAY + timedelta(days=20))
st4, b_far, raw4 = make_batch(EXP_PREFIX + "-FAR", TODAY + timedelta(days=90))
check("keeper creates 4 batches (expired/critical/warning/far)", all(s in (200, 201) for s in (st1, st2, st3, st4)) and len(batch_ids) == 4, (st1, st2, st3, st4, raw1))
st, r = call(f"/api/v1/erp/wm/batches/expiry-alert?days=30&keyword={EXP_PREFIX}", token=keeper)
alert = r.get("data") or {}
aitems = alert.get("items") or []
asum = alert.get("summary") or {}
levels = {x.get("batch_code"): x.get("alert_level") for x in aitems}
days_map = {x.get("batch_code"): x.get("days_to_expiry") for x in aitems}
check("expiry-alert days=30 includes expired+critical+warning, excludes far batch",
      st == 200 and alert.get("total") == 3 and len(aitems) == 3 and (EXP_PREFIX + "-FAR") not in levels,
      {"total": alert.get("total"), "levels": levels})
check("expiry-alert levels & days_to_expiry accurate",
      levels.get(EXP_PREFIX + "-OLD") == "EXPIRED" and levels.get(EXP_PREFIX + "-CRIT") == "CRITICAL" and levels.get(EXP_PREFIX + "-WARN") == "WARNING"
      and days_map.get(EXP_PREFIX + "-OLD") == -3 and days_map.get(EXP_PREFIX + "-CRIT") == 3 and days_map.get(EXP_PREFIX + "-WARN") == 20,
      (levels, days_map))
check("expiry-alert summary counts expired=1 critical=1 warning=1 quantity=30",
      asum.get("expired") == 1 and asum.get("critical") == 1 and asum.get("warning") == 1 and near(asum.get("totalQuantity"), 30),
      asum)
check("expiry-alert sorted by expiry_date asc (OLD first)", aitems and aitems[0].get("batch_code") == EXP_PREFIX + "-OLD", [x.get("batch_code") for x in aitems])
st, r = call(f"/api/v1/erp/wm/batches/expiry-alert?days=7&keyword={EXP_PREFIX}", token=keeper)
short = r.get("data") or {}
check("expiry-alert days=7 keeps only expired+critical", st == 200 and short.get("total") == 2 and len(short.get("items") or []) == 2, short.get("total"))

print("== ③ 安全库存补货建议 ==")
st, r = call("/api/v1/erp/wm/stock/replenishment", token=keeper)
rep = r.get("data") or {}
ritems = rep.get("items") or []
low = next((x for x in ritems if x.get("material_code") == "IF20261010008"), None)
check("replenishment lists IF20261010008 shortage 1 (safety 4, avail 3)",
      st == 200 and rep.get("total") == len(ritems) and len(ritems) >= 1 and low is not None
      and near(low.get("safety_stock"), 4) and near(low.get("available_qty"), 3) and near(low.get("shortage_qty"), 1)
      and low.get("shortage_level") == "LOW_STOCK",
      {"total": rep.get("total"), "low": low})
check("replenishment all items shortage_qty > 0 and summary totalShortage > 0",
      all(float(x.get("shortage_qty") or 0) > 0 for x in ritems) and float((rep.get("summary") or {}).get("totalShortage") or 0) > 0,
      rep.get("summary"))
st, r = call("/api/v1/erp/wm/stock/replenishment?keyword=IF20261010008", token=keeper)
one = r.get("data") or {}
check("replenishment keyword filter returns exactly IF20261010008", st == 200 and one.get("total") == 1 and (one.get("items") or [{}])[0].get("material_code") == "IF20261010008", one.get("total"))
st, r = call("/api/v1/erp/wm/stock/replenishment?keyword=IF20261010001", token=keeper)
none = r.get("data") or {}
check("material with stock above safety (IF20261010001) not suggested", st == 200 and none.get("total") == 0, none.get("total"))
st, r = call("/api/v1/erp/wm/stock/replenishment?keyword=IF20261010008&warehouseId=999999", token=keeper)
wh = r.get("data") or {}
wh_item = (wh.get("items") or [{}])[0]
check("replenishment warehouseId filter -> OUT_OF_STOCK shortage 4",
      st == 200 and wh.get("total") == 1 and near(wh_item.get("available_qty"), 0) and near(wh_item.get("shortage_qty"), 4)
      and wh_item.get("shortage_level") == "OUT_OF_STOCK",
      wh_item)

print("== ④ 设备保养自动生成 ==")
EQ_CODE = "T18-EQ-" + SUF
st, r = call("/api/v1/erp/eq/equipments", "POST", {"equipmentCode": EQ_CODE, "equipmentName": "T18 测试设备", "equipmentType": "CNC", "location": "T18 车间"}, token=admin)
eq_row = r.get("data") or {}
eq_id = eq_row.get("equipment_id") or eq_row.get("equipmentId")
check("create equipment for auto inspection", st in (200, 201) and eq_id, r)
st, r = call("/api/v1/erp/eq/inspections/auto-generate", "POST", {"horizonDays": 7, "cycleDays": 30, "inspectionType": "MAINTENANCE"}, token=admin)
gen = r.get("data") or {}
g_items = gen.get("items") or []
g_mine = next((x for x in g_items if x.get("equipment_code") == EQ_CODE), None)
check("auto-generate creates PLANNED inspection for new equipment (due today)",
      st == 200 and g_mine is not None and g_mine.get("plan_date") == TODAY_STR and g_mine.get("inspection_type") == "MAINTENANCE"
      and str(g_mine.get("inspection_no") or "").startswith("EQI") and g_mine.get("cycle_days") == 30,
      g_mine)
gen_inspection_id = g_mine.get("inspection_id") if g_mine else None
gen_inspection_no = g_mine.get("inspection_no") if g_mine else None
if gen_inspection_id:
    st, r = call(f"/api/v1/erp/eq/inspections/{gen_inspection_id}", token=admin)
    gi = r.get("data") or {}
    check("generated inspection detail PLANNED / plan_date today / no duplicate",
          st == 200 and gi.get("status") == "PLANNED" and gi.get("plan_date") == TODAY_STR and gi.get("inspection_no") == gen_inspection_no,
          gi)
st, r = call("/api/v1/erp/eq/inspections/auto-generate", "POST", {"horizonDays": 7, "cycleDays": 30, "inspectionType": "MAINTENANCE"}, token=admin)
gen2 = r.get("data") or {}
check("auto-generate idempotent: equipment with PLANNED skipped", st == 200 and not any(x.get("equipment_code") == EQ_CODE for x in (gen2.get("items") or [])), gen2)
st, r = call(f"/api/v1/erp/eq/inspections/{gen_inspection_id}/actions/complete", "POST", {}, token=admin)
check("complete generated inspection -> DONE", st == 200 and (r.get("data") or {}).get("status") == "DONE", r)
st, r = call("/api/v1/erp/eq/inspections/auto-generate", "POST", {"horizonDays": 7, "cycleDays": 30}, token=admin)
gen3 = r.get("data") or {}
check("after DONE today, next due today+30 not in horizon 7", st == 200 and not any(x.get("equipment_code") == EQ_CODE for x in (gen3.get("items") or [])), gen3)
st, r = call("/api/v1/erp/eq/inspections/auto-generate", "POST", {"horizonDays": 31, "cycleDays": 30}, token=admin)
gen4 = r.get("data") or {}
g4_mine = next((x for x in (gen4.get("items") or []) if x.get("equipment_code") == EQ_CODE), None)
expect_due = (TODAY + timedelta(days=30)).isoformat()
check("horizon 31 generates next inspection due today+30",
      st == 200 and g4_mine is not None and g4_mine.get("plan_date") == expect_due and g4_mine.get("inspection_id") != gen_inspection_id,
      g4_mine)
if g4_mine:
    call(f"/api/v1/erp/eq/inspections/{g4_mine.get('inspection_id')}", "DELETE", token=admin)
if gen_inspection_id:
    call(f"/api/v1/erp/eq/inspections/{gen_inspection_id}", "DELETE", token=admin)
if eq_id:
    call(f"/api/v1/erp/eq/equipments/{eq_id}", "DELETE", token=admin)

print("== ⑤ 销售确认信用占用冻结/释放 ==")
# 清理 client 1 可能存在的历史额度配置（兼容重复执行）
st_l, r_l = call("/api/v1/erp/so/credit-limits?page=1&pageSize=100", token=admin)
for item in (r_l.get("data") or {}).get("items") or []:
    if item.get("client_id") == 1:
        call(f"/api/v1/erp/so/credit-limits/{item.get('credit_id')}", "DELETE", token=admin)
st, r = call("/api/v1/erp/so/credit-summary?clientId=1", token=admin)
sum0 = r.get("data") or {}
base_used = float(sum0.get("usedAmount") or 0)
base_frozen = float(sum0.get("frozenAmount") or 0)
base_count = int(sum0.get("usageCount") or 0)
check("credit-summary before config: NO_LIMIT, frozen 0", st == 200 and sum0.get("limitConfigured") is False and sum0.get("creditStatus") == "NO_LIMIT" and near(base_frozen, 0), sum0)
limit_initial = int(base_used) + 10
limit_second = int(base_used) + 100
st, r = call("/api/v1/erp/so/credit-limits", "POST", {"clientId": 1, "clientCredit": limit_initial, "clientTime": 30, "clientLevel": "NORMAL"}, token=admin)
limit_row = r.get("data") or {}
limit_id = limit_row.get("credit_id")
check("create credit limit client 1 = %d" % limit_initial, st == 200 and limit_id and limit_row.get("client_credit") == limit_initial
      and limit_row.get("client_code") and limit_row.get("client_name") == "北京北方机械制造有限公司", limit_row)
st, r = call("/api/v1/erp/so/credit-limits", "POST", {"clientId": 1, "clientCredit": 50}, token=admin)
check("duplicate credit limit -> 400", st == 400, st)
st, r = call("/api/v1/erp/so/credit-limits?page=1&pageSize=10&keyword=" + urllib.parse.quote("北京北方"), token=admin)
litems = (r.get("data") or {}).get("items") or []
check("credit-limits list contains created config", st == 200 and any(x.get("credit_id") == limit_id for x in litems), r)

def create_so(no, price, qty="2"):
    body = {
        "soNo": no, "clientId": 1, "clientName": "北京北方机械制造有限公司", "orderDate": TODAY_ISO,
        "currency": "CNY", "exchangeRate": "1", "remark": "T18 信用测试",
        "soSalesOrderLineList": [{"materialId": 1, "materialCode": "IF20260914001", "materialName": "T18物料", "orderedQty": qty, "unitPrice": price, "taxRate": "0"}],
    }
    st, r = call("/api/v1/erp/so/orderheader", "POST", body, token=admin)
    detail = r.get("data") or {}
    return st, detail, r

SO_A = "T18-SO-A-" + SUF
st, so_a, raw_a = create_so(SO_A, "20")
so_a_id = (so_a.get("header") or {}).get("soId")
so_a_total = float((so_a.get("header") or {}).get("totalAmount") or 0)
check("create draft sales order A (client 1)", st in (200, 201) and so_a_id and so_a_total > 30, (st, so_a_total, raw_a))
st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_a_id}", "PUT", {}, token=admin, lang="zh")
check("confirm over-limit order rejected (zh localized)", st == 400 and "信用额度不足" in err(r), (st, err(r)))
st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_a_id}", "PUT", {}, token=admin, lang="en")
check("confirm over-limit order rejected (en localized)", st == 400 and "credit limit" in err(r).lower(), (st, err(r)))
st, r = call(f"/api/v1/erp/so/orderheader/{so_a_id}", token=admin)
check("rejected confirm leaves order DRAFT", st == 200 and ((r.get("data") or {}).get("header") or {}).get("orderStatus") == "DRAFT", (r.get("data") or {}).get("header"))
st, r = call(f"/api/v1/erp/so/credit-limits/{limit_id}", "PUT", {"clientCredit": limit_second}, token=admin)
check("update credit limit to %d" % limit_second, st == 200 and (r.get("data") or {}).get("client_credit") == limit_second, r)
st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_a_id}", "PUT", {}, token=admin)
hdr_a = (r.get("data") or {}).get("header") or {}
check("confirm within limit succeeds -> CONFIRMED / CHECKED_OK", st == 200 and hdr_a.get("orderStatus") == "CONFIRMED" and hdr_a.get("creditStatus") == "CHECKED_OK", (st, hdr_a))
st, r = call("/api/v1/erp/so/credit-summary?clientId=1", token=admin)
sum1 = r.get("data") or {}
expect_frozen = base_frozen + so_a_total
expect_available = limit_second - base_used - expect_frozen
check("summary after confirm: frozen = base + order total, available = limit - used - frozen, usageCount +1",
      st == 200 and near(sum1.get("frozenAmount"), expect_frozen) and near(sum1.get("availableAmount"), expect_available)
      and int(sum1.get("usageCount") or 0) == base_count + 1 and sum1.get("creditStatus") == "OK",
      sum1)
st, r = call("/api/v1/erp/so/credits?page=1&pageSize=100", token=admin)
usage_rows = (r.get("data") or {}).get("items") or []
usage_a = next((x for x in usage_rows if x.get("so_id") == so_a_id), None)
check("so_credit_usage FROZEN record linked to SO", st == 200 and usage_a is not None and usage_a.get("status") == "FROZEN" and near(usage_a.get("amount"), so_a_total), usage_a)

SO_B = "T18-SO-B-" + SUF
st, so_b, raw_b = create_so(SO_B, "35")
so_b_id = (so_b.get("header") or {}).get("soId")
so_b_total = float((so_b.get("header") or {}).get("totalAmount") or 0)
check("create draft sales order B (total > remaining available)", st in (200, 201) and so_b_id and so_b_total > expect_available, (st, so_b_total, expect_available, raw_b))
st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_b_id}", "PUT", {}, token=admin, lang="en")
check("second order exceeds remaining available credit -> 400", st == 400 and "credit limit" in err(r).lower(), (st, err(r)))
call(f"/api/v1/erp/so/orderheader/cancel/{so_b_id}", "PUT", {}, token=admin)
st, r = call(f"/api/v1/erp/so/orderheader/cancel/{so_a_id}", "PUT", {"reason": "T18 取消释放"}, token=admin)
hdr_cancel = (r.get("data") or {}).get("header") or {}
check("cancel order A -> CANCELLED & credit RELEASED", st == 200 and hdr_cancel.get("orderStatus") == "CANCELLED" and hdr_cancel.get("creditStatus") == "RELEASED", hdr_cancel)
st, r = call("/api/v1/erp/so/credit-summary?clientId=1", token=admin)
sum2 = r.get("data") or {}
expect_available2 = limit_second - base_used - base_frozen
check("summary after cancel: frozen back to base, available restored, usageCount restored",
      st == 200 and near(sum2.get("frozenAmount"), base_frozen) and near(sum2.get("availableAmount"), expect_available2)
      and int(sum2.get("usageCount") or 0) == base_count,
      sum2)
st, r = call("/api/v1/erp/so/credits?page=1&pageSize=100", token=admin)
released = next((x for x in ((r.get("data") or {}).get("items") or []) if x.get("so_id") == so_a_id), None)
check("usage record released", st == 200 and released is not None and released.get("status") == "RELEASED" and released.get("release_time"), released)

SO_C = "T18-SO-C-" + SUF
st, so_c, raw_c = create_so(SO_C, "10", qty="1")
so_c_id = (so_c.get("header") or {}).get("soId")
st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_c_id}", "PUT", {}, token=admin)
check("confirm small order C succeeds", st == 200 and ((r.get("data") or {}).get("header") or {}).get("orderStatus") == "CONFIRMED", (st, r))
st, r = call(f"/api/v1/erp/so/orderheader/close/{so_c_id}", "PUT", {"reason": "T18 关闭释放"}, token=admin)
hdr_close = (r.get("data") or {}).get("header") or {}
check("close order C -> CLOSED & credit RELEASED", st == 200 and hdr_close.get("orderStatus") == "CLOSED" and hdr_close.get("creditStatus") == "RELEASED", hdr_close)
st, r = call("/api/v1/erp/so/credit-summary?clientId=1", token=admin)
sum3 = r.get("data") or {}
check("summary after close: frozen back to base", st == 200 and near(sum3.get("frozenAmount"), base_frozen) and int(sum3.get("usageCount") or 0) == base_count, sum3)
if limit_id:
    st, r = call(f"/api/v1/erp/so/credit-limits/{limit_id}", "DELETE", token=admin)
    check("delete credit limit", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, r))
st, r = call("/api/v1/erp/so/credit-summary?clientId=1", token=admin)
sum4 = r.get("data") or {}
check("after delete limit -> NO_LIMIT", st == 200 and sum4.get("limitConfigured") is False and sum4.get("creditStatus") == "NO_LIMIT", sum4)

print("== ⑥ 字段级权限表级作用域 ==")
st, r = call("/api/v1/erp/wm/stock?page=1&pageSize=5", token=keeper)
kstock = (r.get("data") or {}).get("items") or []
check("keeper stock list baseline exposes material_code & stock_quantity", st == 200 and len(kstock) >= 1 and "material_code" in kstock[0] and "stock_quantity" in kstock[0], list(kstock[0].keys())[:12] if kstock else [])
# 规则 1：keeper / wm_batch / material_code HIDDEN -> 只影响批次接口，不影响库存接口
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "keeper", "tableName": "wm_batch", "fieldName": "material_code", "permType": "HIDDEN", "remark": "T18作用域"}, token=admin)
fp_batch = (r.get("data") or {}).get("perm_id")
st1, r1 = call(f"/api/v1/erp/wm/batches?page=1&pageSize=10&keyword={EXP_PREFIX}", token=keeper)
b_items = (r1.get("data") or {}).get("items") or []
st2, r2 = call("/api/v1/erp/wm/stock?page=1&pageSize=5", token=keeper)
s_items = (r2.get("data") or {}).get("items") or []
check("scoped field perm: wm_batch/material_code hides on batches list",
      st == 200 and st1 == 200 and len(b_items) >= 1 and all("material_code" not in x for x in b_items), b_items[:1])
check("scoped field perm: same rule does NOT hide material_code on stock list",
      st2 == 200 and len(s_items) >= 1 and all("material_code" in x for x in s_items), s_items[:1])
call(f"/api/v1/system/field-perms/{fp_batch}", "DELETE", token=admin)
# 规则 2：keeper / wm_material_stock / material_code HIDDEN -> 只影响库存接口，不影响批次接口
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "keeper", "tableName": "wm_material_stock", "fieldName": "material_code", "permType": "HIDDEN", "remark": "T18作用域"}, token=admin)
fp_stock = (r.get("data") or {}).get("perm_id")
st1, r1 = call("/api/v1/erp/wm/stock?page=1&pageSize=5", token=keeper)
s_items2 = (r1.get("data") or {}).get("items") or []
st2, r2 = call(f"/api/v1/erp/wm/batches?page=1&pageSize=10&keyword={EXP_PREFIX}", token=keeper)
b_items2 = (r2.get("data") or {}).get("items") or []
check("scoped field perm: wm_material_stock/material_code hides on stock list",
      st == 200 and st1 == 200 and len(s_items2) >= 1 and all("material_code" not in x for x in s_items2), s_items2[:1])
check("scoped field perm: same rule does NOT hide material_code on batches list",
      st2 == 200 and len(b_items2) >= 1 and all("material_code" in x for x in b_items2), b_items2[:1])
call(f"/api/v1/system/field-perms/{fp_stock}", "DELETE", token=admin)
# 规则 3：buyer / bd_material / standard_cost HIDDEN -> 专用接口 + 通用接口均生效（表级自然匹配）
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "standard_cost", "permType": "HIDDEN", "remark": "T18作用域"}, token=admin)
fp_mat = (r.get("data") or {}).get("perm_id")
st1, r1 = call("/api/v1/erp/bd/material/1", token=buyer)
st2, r2 = call("/api/v1/generic/bd_material/1", token=buyer)
check("scoped field perm: buyer bd_material hides standardCost on dedicated & generic endpoints",
      st == 200 and st1 == 200 and "standardCost" not in (r1.get("data") or {})
      and st2 == 200 and "standard_cost" not in (r2.get("data") or {}),
      (list((r1.get("data") or {}).keys())[:10], list((r2.get("data") or {}).keys())[:10]))
call(f"/api/v1/system/field-perms/{fp_mat}", "DELETE", token=admin)
st, r = call("/api/v1/erp/bd/material/1", token=buyer)
check("after removing scoped rule buyer sees standardCost again", st == 200 and "standardCost" in (r.get("data") or {}), list((r.get("data") or {}).keys())[:12])

print("== ⑦ 报表原生 XLSX 导出 ==")
st, r = call("/api/v1/erp/rpt/definitions", "POST", {"code": "T18_XLSX_" + SUF, "name": "T18 报表", "kind": "SQL",
    "draftJson": "SELECT material_code, material_name, safety_stock FROM bd_material WHERE safety_stock > 0 ORDER BY material_code LIMIT 5"}, token=admin)
rpt = r.get("data") or {}
rpt_id = rpt.get("report_id")
check("create report definition for XLSX export", st == 200 and rpt_id, r)
st, hdrs, raw = call_raw(f"/api/v1/erp/rpt/definitions/{rpt_id}/export", method="GET", token=admin)
check("export returns 200 application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
      st == 200 and "spreadsheetml.sheet" in hdrs.get("content-type", "") and ".xlsx" in hdrs.get("content-disposition", ""),
      (st, hdrs.get("content-type"), hdrs.get("content-disposition")))
check("XLSX starts with ZIP magic PK", raw[:4] == b"PK\x03\x04", raw[:8])
try:
    zf = zipfile.ZipFile(io.BytesIO(raw))
    names = zf.namelist()
    sheet_xml = zf.read("xl/worksheets/sheet1.xml").decode("utf-8")
    workbook_xml = zf.read("xl/workbook.xml").decode("utf-8")
    zip_ok = True
except Exception as exc:
    names, sheet_xml, workbook_xml, zip_ok = [], "", "", False
    print("   zip error:", exc)
check("XLSX is valid ZIP with 5 OOXML parts",
      zip_ok and sorted(names) == sorted(["[Content_Types].xml", "_rels/.rels", "xl/workbook.xml", "xl/_rels/workbook.xml.rels", "xl/worksheets/sheet1.xml"]),
      names)
check("XLSX workbook sheet name = report code; sheet contains headers & data rows",
      zip_ok and ("T18_XLSX_" + SUF) in workbook_xml and "material_code" in sheet_xml and "material_name" in sheet_xml
      and "safety_stock" in sheet_xml and "IF20261010001" in sheet_xml
      and any(tag in sheet_xml for tag in ("<v>5</v>", "<v>5.0</v>", "<v>5.0000</v>")),
      (workbook_xml[:160], sheet_xml[:260]))
st, r = call("/api/v1/erp/rpt/definitions/999999999/export", token=admin)
check("export unknown report -> 404 JSON", st == 404 and err(r), (st, r))
if rpt_id:
    call(f"/api/v1/erp/rpt/definitions/{rpt_id}", "DELETE", token=admin)

print("== ⑧ 词条复核 ==")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
covd = cov.get("data") or {}
check("i18n coverage unchanged: 1048 keys / 6288 entries x 6 zero missing",
      st == 200 and covd.get("keyCount", 0) >= 1048 and covd.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in covd.get("missing", {}).values()),
      (covd.get("keyCount"), covd.get("missing")))
for bid in batch_ids:
    call(f"/api/v1/erp/wm/batches/{bid}", "DELETE", token=keeper)

print()
print("Day 13 phase18 result: PASS %d / FAIL %d" % (P, F))
sys_exit = 0 if F == 0 else 1
raise SystemExit(sys_exit)
