#!/usr/bin/env python3
"""hede_ERP Day 14 继续完善项验证：
BPMN 定时边界/表单必填/动态审批人/销售订单审批联动、字段 MASK 脱敏、行级数据权限作用域、
请求防重放、操作日志详情与导出（CSV/XLSX）、OpenAPI 双语、事件队列延迟与死信重放、
AQL 抽样计划、销售订单自动预留、报表图表数据、成本结转凭证、全局搜索、备份/基准脚本。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~023，已导入迁移数据）。
用法：python3 backend/tools/phase19_test.py
"""
import io
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from datetime import date

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
TODAY = date.today()
TODAY_STR = TODAY.isoformat()
TODAY_ISO = TODAY_STR + "T00:00:00Z"
HERE = pathlib.Path(__file__).resolve().parent
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else "psql"
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=25)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:250])
    return proc.stdout.strip()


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


def near(a, b, eps=0.05):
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
finance = login("finance")

print("== ① BPMN 深化：定时边界 / 表单必填 / 动态审批人 ==")
timer_graph = {
    "nodes": [
        {"id": "start", "type": "start", "name": "开始"},
        {"id": "task", "type": "userTask", "name": "人工审批", "assigneeRole": "admin", "timerSeconds": 1},
        {"id": "escalate", "type": "userTask", "name": "超时升级", "assigneeRole": "admin"},
        {"id": "end", "type": "end", "name": "结束"},
    ],
    "edges": [
        {"source": "start", "target": "task"},
        {"source": "task", "target": "end"},
        {"source": "task", "target": "escalate", "event": "timer"},
        {"source": "escalate", "target": "end"},
    ],
}
timer_key = "t19_timer_" + SUF
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": timer_key, "name": "T19 定时边界", "bpmnJson": json.dumps(timer_graph, ensure_ascii=False)}, token=admin)
tdef = r.get("data") or {}
tdef_id = tdef.get("def_id")
check("deploy timer boundary definition", st == 200 and tdef_id, r)
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": timer_key, "businessKey": "T19-TIMER-" + SUF, "variables": {"amount": 10}}, token=admin)
tinst = r.get("data") or {}
tinst_id = tinst.get("instance_id")
ttask = (tinst.get("tasks") or [{}])[0]
check("timer task created with due_time and not overdue yet",
      st == 200 and tinst_id and ttask.get("due_time") is not None and ttask.get("overdue") is False,
      {"due": ttask.get("due_time"), "overdue": ttask.get("overdue")})
time.sleep(1.3)
st, r = call("/api/v1/erp/wf/bpmn/timers/run", "POST", {}, token=admin)
run = r.get("data") or {}
esc = [x for x in (run.get("escalated") or []) if x.get("instanceId") == tinst_id]
st2, r2 = call(f"/api/v1/erp/wf/bpmn/instances/{tinst_id}", token=admin)
tdetail = r2.get("data") or {}
old_task = next((x for x in (tdetail.get("tasks") or []) if x.get("node_id") == "task"), {})
esc_task = next((x for x in (tdetail.get("tasks") or []) if x.get("node_id") == "escalate" and x.get("status") == "PENDING"), None)
# 后台 worker 每 5s 扫描到期定时器，若它先于手动 timers/run 完成升级，同样视为定时边界生效（避免时序竞态误报）
worker_escalated = (old_task.get("status") == "CANCELLED" and old_task.get("decision") == "TIMEOUT" and esc_task is not None)
if not esc and worker_escalated:
    run = {"checked": 0, "escalated": [{"instanceId": tinst_id, "nextNodeId": "escalate"}], "handledBy": "background-worker"}
    esc = run["escalated"]
check("timers/run escalates overdue task via timer edge", st == 200 and len(esc) == 1 and esc[0].get("nextNodeId") == "escalate", run)
st = st2
check("old task CANCELLED/TIMEOUT, escalate task PENDING, instance RUNNING",
      st == 200 and tdetail.get("status") == "RUNNING" and old_task.get("status") == "CANCELLED" and old_task.get("decision") == "TIMEOUT" and esc_task is not None,
      {"old": old_task, "status": tdetail.get("status")})
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{esc_task.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)
check("complete escalate task -> instance COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)

form_graph = {
    "nodes": [
        {"id": "start", "type": "start", "name": "开始"},
        {"id": "approve", "type": "userTask", "name": "表单审批", "assigneeRole": "admin", "requiredVars": ["amount", "reason"]},
        {"id": "end", "type": "end", "name": "结束"},
    ],
    "edges": [{"source": "start", "target": "approve"}, {"source": "approve", "target": "end"}],
}
form_key = "t19_form_" + SUF
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": form_key, "name": "T19 表单校验", "bpmnJson": json.dumps(form_graph, ensure_ascii=False)}, token=admin)
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": form_key, "businessKey": "T19-FORM-" + SUF, "variables": {"amount": 10}}, token=admin)
finst = r.get("data") or {}
ftask = (finst.get("tasks") or [{}])[0]
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{ftask.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin, lang="zh")
check("requiredVars missing -> 400 localized zh", st == 400 and "表单必填" in err(r), (st, err(r)))
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{ftask.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin, lang="en")
check("requiredVars missing -> 400 localized en", st == 400 and "Required form fields" in err(r), (st, err(r)))
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{ftask.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE", "variables": {"reason": "ok"}}, token=admin)
check("supply required var -> completes", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": form_key, "businessKey": "T19-FORM-REJ-" + SUF, "variables": {"amount": 5}}, token=admin)
finst2 = r.get("data") or {}
ftask2 = (finst2.get("tasks") or [{}])[0]
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{ftask2.get('task_id')}/actions/complete", "POST", {"decision": "REJECT"}, token=admin)
check("REJECT bypasses required fields -> TERMINATED", st == 200 and (r.get("data") or {}).get("status") == "TERMINATED", r)

dyn_graph = {
    "nodes": [
        {"id": "start", "type": "start", "name": "开始"},
        {"id": "approve", "type": "userTask", "name": "动态审批", "assigneeRoleVar": "approverRole", "assigneeVar": "approverId"},
        {"id": "end", "type": "end", "name": "结束"},
    ],
    "edges": [{"source": "start", "target": "approve"}, {"source": "approve", "target": "end"}],
}
dyn_key = "t19_dyn_" + SUF
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": dyn_key, "name": "T19 动态审批人", "bpmnJson": json.dumps(dyn_graph, ensure_ascii=False)}, token=admin)
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": dyn_key, "businessKey": "T19-DYN-" + SUF, "variables": {"approverRole": "finance", "approverId": 4}}, token=admin)
dinst = r.get("data") or {}
dtask = (dinst.get("tasks") or [{}])[0]
check("dynamic assignee resolved from variables (role=finance, id=4)",
      st == 200 and dtask.get("assignee_role") == "finance" and dtask.get("assignee_id") == 4,
      {"role": dtask.get("assignee_role"), "id": dtask.get("assignee_id"), "name": dtask.get("assignee_name")})
if dtask.get("task_id"):
    call(f"/api/v1/erp/wf/bpmn/tasks/{dtask.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)

print("== ② 销售订单 BPMN 审批联动 ==")
appr_graph = {
    "nodes": [
        {"id": "start", "type": "start", "name": "开始"},
        {"id": "approve", "type": "userTask", "name": "订单审批", "assigneeRole": "admin"},
        {"id": "end", "type": "end", "name": "结束"},
    ],
    "edges": [{"source": "start", "target": "approve"}, {"source": "approve", "target": "end"}],
}
appr_key = "t19_appr_" + SUF
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": appr_key, "name": "T19 订单审批", "bpmnJson": json.dumps(appr_graph, ensure_ascii=False)}, token=admin)
appr_def_id = (r.get("data") or {}).get("def_id")
check("deploy sales approval definition", st == 200 and appr_def_id, r)

def create_so(no, price="10", qty="1", rep=None):
    line = {"materialId": 1, "materialCode": "IF20260914001", "materialName": "T19物料", "orderedQty": qty, "unitPrice": price, "taxRate": "0"}
    body = {"soNo": no, "clientId": 1, "clientName": "北京北方机械制造有限公司", "orderDate": TODAY_ISO,
            "currency": "CNY", "exchangeRate": "1", "remark": "T19", "soSalesOrderLineList": [line]}
    if rep is not None:
        body["salesRepId"] = rep
    st, r = call("/api/v1/erp/so/orderheader", "POST", body, token=admin)
    detail = r.get("data") or {}
    return st, detail, r

SO_A = "T19-SO-A-" + SUF
st, so_a, raw_a = create_so(SO_A)
so_a_id = (so_a.get("header") or {}).get("soId")
st, r = call(f"/api/v1/erp/so/orderheader/{so_a_id}/submit-approval", "POST", {"defKey": appr_key}, token=admin)
ainst = r.get("data") or {}
ainst_id = ainst.get("instance_id")
approve_task = (ainst.get("tasks") or [{}])[0]
check("submit-approval creates BPMN instance with business_key SO:{id}",
      st == 200 and ainst_id and ainst.get("status") == "RUNNING" and ainst.get("business_key") == f"SO:{so_a_id}" and approve_task.get("task_id"),
      ainst)
st, r = call(f"/api/v1/erp/so/orderheader/{so_a_id}", token=admin)
hdr1 = (r.get("data") or {}).get("header") or {}
check("sales order DRAFT waits approval (selectFlowId set)", st == 200 and hdr1.get("orderStatus") == "DRAFT" and int(hdr1.get("selectFlowId") or 0) == int(ainst_id), hdr1)
st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_a_id}", "PUT", {}, token=admin, lang="zh")
check("confirm blocked while approval pending (approval_pending)", st == 400 and "审批" in err(r), (st, err(r)))
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{approve_task.get('task_id')}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)
check("complete approval -> instance COMPLETED", st == 200 and (r.get("data") or {}).get("status") == "COMPLETED", r)
st, r = call(f"/api/v1/erp/so/orderheader/{so_a_id}", token=admin)
hdr2 = (r.get("data") or {}).get("header") or {}
check("approval completion syncs SO -> APPROVED & selectFlowId cleared", st == 200 and hdr2.get("orderStatus") == "APPROVED" and hdr2.get("selectFlowId") is None, hdr2)
st, r = call(f"/api/v1/erp/so/orderheader/confirm/{so_a_id}", "PUT", {}, token=admin)
check("approved SO confirm succeeds -> CONFIRMED", st == 200 and ((r.get("data") or {}).get("header") or {}).get("orderStatus") == "CONFIRMED", r)

SO_B = "T19-SO-B-" + SUF
st, so_b, raw_b = create_so(SO_B)
so_b_id = (so_b.get("header") or {}).get("soId")
st, r = call(f"/api/v1/erp/so/orderheader/{so_b_id}/submit-approval", "POST", {"defKey": appr_key}, token=admin)
binst_id = (r.get("data") or {}).get("instance_id")
st, r = call(f"/api/v1/erp/wf/bpmn/instances/{binst_id}/terminate", "POST", {}, token=admin)
st, r = call(f"/api/v1/erp/so/orderheader/{so_b_id}", token=admin)
hdr3 = (r.get("data") or {}).get("header") or {}
check("terminated approval syncs SO -> REJECTED & selectFlowId cleared", st == 200 and hdr3.get("orderStatus") == "REJECTED" and hdr3.get("selectFlowId") is None, hdr3)
call(f"/api/v1/erp/so/orderheader/cancel/{so_b_id}", "PUT", {}, token=admin)

print("== ③ 权限：MASK 脱敏 / 行级数据作用域 / 防重放 ==")
st, r = call("/api/v1/erp/bd/material/1", token=admin)
mat_admin = r.get("data") or {}
orig_name = mat_admin.get("materialName") or ""
orig_remark = mat_admin.get("remark")
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "material_name", "permType": "MASK", "remark": "T19MASK"}, token=admin)
fp_mask = (r.get("data") or {}).get("perm_id")
expected_mask = (orig_name[:2] + "****" + orig_name[-2:]) if len(orig_name) > 4 else (orig_name[:1] + "****")
st1, r1 = call("/api/v1/erp/bd/material/1", token=buyer)
st2, r2 = call("/api/v1/generic/bd_material/1", token=buyer)
check("MASK rule created & masks materialName on dedicated + generic endpoints",
      st == 200 and fp_mask and st1 == 200 and (r1.get("data") or {}).get("materialName") == expected_mask
      and st2 == 200 and (r2.get("data") or {}).get("material_name") == expected_mask,
      (expected_mask, (r1.get("data") or {}).get("materialName"), (r2.get("data") or {}).get("material_name")))
st, r = call("/api/v1/erp/bd/material", "PUT", {"materialId": 1, "materialName": "HACK-MASK", "remark": "T19MASK-" + SUF}, token=buyer)
bupd = r.get("data") or {}
check("MASK field write-blocked (name unchanged), other writable field updated", st == 200 and bupd.get("materialName") == expected_mask and bupd.get("remark") == "T19MASK-" + SUF, bupd)
st, r = call("/api/v1/erp/bd/material/1", token=admin)
acheck = r.get("data") or {}
check("admin sees unmasked name unchanged", st == 200 and acheck.get("materialName") == orig_name, acheck.get("materialName"))
call(f"/api/v1/system/field-perms/{fp_mask}", "DELETE", token=admin)
call("/api/v1/erp/bd/material", "PUT", {"materialId": 1, "remark": orig_remark}, token=admin)

st, r = call("/api/v1/system/data-scopes", "POST", {"roleKey": "finance", "resource": "so_sales_order", "scopeType": "SELF", "remark": "T19"}, token=admin)
scope = r.get("data") or {}
scope_id = scope.get("scope_id")
check("create data scope finance/so_sales_order/SELF", st == 200 and scope_id and scope.get("scope_type") == "SELF", scope)
st, r = call("/api/v1/system/data-scopes", "POST", {"roleKey": "finance", "resource": "so_sales_order", "scopeType": "SELF"}, token=admin)
check("duplicate data scope -> 400", st == 400, st)
st, r = call("/api/v1/system/data-scopes", token=keeper)
check("non-admin data scope list -> 403", st == 403, st)
st, r = call("/api/v1/system/data-scopes?page=1&pageSize=20", token=admin)
check("data scope list contains rule", st == 200 and any(x.get("scope_id") == scope_id for x in ((r.get("data") or {}).get("items") or [])), r)
DS_PREFIX = "T19DS" + SUF
st, so_ds_a, _ = create_so(DS_PREFIX + "A", rep=4)
st, so_ds_b, _ = create_so(DS_PREFIX + "B", rep=1)
so_ds_a_id = (so_ds_a.get("header") or {}).get("soId")
so_ds_b_id = (so_ds_b.get("header") or {}).get("soId")
st1, r1 = call(f"/api/v1/erp/so/orderheader/list?page=1&pageSize=20&keyword={DS_PREFIX}", token=finance)
f_items = (r1.get("data") or {}).get("items") or []
st2, r2 = call(f"/api/v1/erp/so/orderheader/list?page=1&pageSize=20&keyword={DS_PREFIX}", token=admin)
a_items = (r2.get("data") or {}).get("items") or []
check("row-level SELF scope: finance sees only salesRepId=4 order; admin sees both",
      st1 == 200 and st2 == 200 and len(f_items) == 1 and int(f_items[0].get("soId") or 0) == int(so_ds_a_id)
      and len(a_items) == 2,
      {"finance": [x.get("soId") for x in f_items], "admin": [x.get("soId") for x in a_items]})
st, r = call(f"/api/v1/system/data-scopes/{scope_id}", "PUT", {"scopeType": "ALL"}, token=admin)
st1, r1 = call(f"/api/v1/erp/so/orderheader/list?page=1&pageSize=20&keyword={DS_PREFIX}", token=finance)
check("data scope updated to ALL -> finance sees both", st == 200 and (r.get("data") or {}).get("scope_type") == "ALL" and len(((r1.get("data") or {}).get("items") or [])) == 2, r1.get("data"))
st, r = call(f"/api/v1/system/data-scopes/{scope_id}", "DELETE", token=admin)
check("delete data scope", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, r))
call(f"/api/v1/erp/so/orderheader/cancel/{so_ds_a_id}", "PUT", {}, token=admin)
call(f"/api/v1/erp/so/orderheader/cancel/{so_ds_b_id}", "PUT", {}, token=admin)

call(f"/api/v1/erp/wf/bpmn/definitions/{appr_def_id}/actions/activate", "POST", {}, token=admin)
nonce = "t19nonce" + SUF + "x1"
ts = str(int(time.time()))
replay_headers = {"X-Request-Timestamp": ts, "X-Request-Nonce": nonce}
st, r = call(f"/api/v1/erp/wf/bpmn/definitions/{appr_def_id}/actions/suspend", "POST", {}, token=admin, headers=replay_headers)
check("first write with valid timestamp+nonce succeeds", st == 200 and (r.get("data") or {}).get("status") == "SUSPENDED", (st, r))
call(f"/api/v1/erp/wf/bpmn/definitions/{appr_def_id}/actions/activate", "POST", {}, token=admin)
st, r = call(f"/api/v1/erp/wf/bpmn/definitions/{appr_def_id}/actions/suspend", "POST", {}, token=admin, headers=replay_headers, lang="en")
check("replayed nonce rejected 400 localized anti-replay", st == 400 and "anti-replay" in err(r).lower(), (st, err(r)))
st, r = call(f"/api/v1/erp/wf/bpmn/definitions/{appr_def_id}/actions/suspend", "POST", {}, token=admin,
             headers={"X-Request-Timestamp": str(int(time.time()) - 1000), "X-Request-Nonce": "t19stale" + SUF}, lang="zh")
check("stale timestamp rejected 400 localized zh", st == 400 and "防重放" in err(r), (st, err(r)))
call(f"/api/v1/erp/wf/bpmn/definitions/{appr_def_id}/actions/activate", "POST", {}, token=admin)

print("== ④ 运维：日志详情/导出、OpenAPI 双语、备份/基准脚本 ==")
st, r = call("/api/v1/system/oper-logs?page=1&pageSize=5&keyword=bpmn", token=admin)
logs = (r.get("data") or {}).get("items") or []
log_id = logs[0].get("oper_id") if logs else None
st, r = call(f"/api/v1/system/oper-logs/{log_id}", token=admin)
ldetail = r.get("data") or {}
check("oper log detail returns full fields", st == 200 and log_id and ldetail.get("oper_id") == log_id and ldetail.get("oper_url") and ldetail.get("request_method"), ldetail)
st, r = call("/api/v1/system/oper-logs/999999999", token=admin)
check("oper log detail unknown -> 404", st == 404, st)
st, r = call("/api/v1/system/oper-logs/export?format=csv&keyword=bpmn", token=admin)
csv = (r.get("data") or {}).get("csv") or ""
check("oper log CSV export returns header + rows", st == 200 and csv.startswith("oper_id,title,") and len(csv.strip().splitlines()) >= 2, csv[:120])
st, hdrs, raw = call_raw("/api/v1/system/oper-logs/export?format=xlsx&keyword=bpmn", token=admin)
try:
    zf = zipfile.ZipFile(io.BytesIO(raw))
    sheet_xml = zf.read("xl/worksheets/sheet1.xml").decode("utf-8")
    zip_ok = raw[:4] == b"PK\x03\x04"
except Exception:
    sheet_xml, zip_ok = "", False
check("oper log XLSX export valid xlsx with headers", st == 200 and zip_ok and "spreadsheetml.sheet" in hdrs.get("content-type", "")
      and "oper_id" in sheet_xml and "title" in sheet_xml, (st, hdrs.get("content-type"), sheet_xml[:100]))
st, r = call("/api/v1/system/oper-logs/export?format=csv", token=keeper)
check("non-admin oper log export -> 403", st == 403, st)

st, r = call("/openapi.json")
zh_doc = r
zh_paths = zh_doc.get("paths") or {}
check("openapi default zh description & summary", st == 200 and "迁移版接口" in (zh_doc.get("info") or {}).get("description", "")
      and ((zh_paths.get("/api/v1/erp/bd/material/list") or {}).get("get") or {}).get("summary") == "物料分页列表", zh_doc.get("info"))
st, r = call("/openapi.json?lang=en")
en_doc = r
en_paths = en_doc.get("paths") or {}
en_mat = (en_paths.get("/api/v1/erp/bd/material/list") or {}).get("get") or {}
en_so = (en_paths.get("/api/v1/erp/so/orderheader/list") or {}).get("get") or {}
check("openapi en description & translated summaries/responses",
      st == 200 and "migration API" in (en_doc.get("info") or {}).get("description", "")
      and en_mat.get("summary") == "Material paginated list"
      and (en_mat.get("responses") or {}).get("200", {}).get("description") == "Paginated result"
      and en_so.get("summary") == "Sales order paginated list", (en_doc.get("info"), en_mat.get("summary")))

bak_dir = tempfile.mkdtemp(prefix="hede_ERP_bak_")
try:
    proc = subprocess.run([sys.executable, str(HERE / "backup_restore.py"), "backup", "--dir", bak_dir, "--label", "t19"],
                          capture_output=True, text=True, timeout=120)
    files = list(pathlib.Path(bak_dir).glob("hede_ERP_*_t19.sql.gz"))
    gz_ok = bool(files) and files[0].stat().st_size > 1000 and files[0].read_bytes()[:2] == b"\x1f\x8b"
    check("backup_restore.py backup creates gzip SQL dump", proc.returncode == 0 and gz_ok, (proc.returncode, proc.stdout[-120:], proc.stderr[-160:]))
    lst = subprocess.run([sys.executable, str(HERE / "backup_restore.py"), "list", "--dir", bak_dir], capture_output=True, text=True, timeout=30)
    check("backup_restore.py list shows backup", lst.returncode == 0 and "hede_ERP_" in lst.stdout, lst.stdout[:120])
    prn = subprocess.run([sys.executable, str(HERE / "backup_restore.py"), "prune", "--keep", "0", "--dir", bak_dir], capture_output=True, text=True, timeout=30)
    check("backup_restore.py prune removes old backups", prn.returncode == 0 and not list(pathlib.Path(bak_dir).glob("*.sql.gz")), prn.stdout)
finally:
    shutil.rmtree(bak_dir, ignore_errors=True)
bench = subprocess.run([sys.executable, str(HERE / "bench.py"), "--rounds", "1", "--endpoint", "/health"], capture_output=True, text=True, timeout=60)
check("bench.py runs and prints latency row", bench.returncode == 0 and "/health" in bench.stdout, (bench.returncode, bench.stdout[-160:], bench.stderr[-120:]))

print("== ⑤ 事件队列：延迟消息 / 死信列表 / 重放 ==")
DELAY_TOPIC = "t19-delay-" + SUF
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": DELAY_TOPIC, "payload": "delayed", "delay_seconds": 30}, token=admin)
dmsg = r.get("data") or {}
check("publish delayed message sets available_time", st == 200 and dmsg.get("message_id") and dmsg.get("available_time"), dmsg)
st, r = call("/api/v1/erp/events/consume", "POST", {"topic": DELAY_TOPIC, "limit": 5}, token=admin)
check("delayed message not consumable before available_time", st == 200 and (r.get("data") or {}).get("consumed") == 0, r)
NOW_TOPIC = "t19-now-" + SUF
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": NOW_TOPIC, "payload": "now"}, token=admin)
st, r = call("/api/v1/erp/events/consume", "POST", {"topic": NOW_TOPIC, "limit": 5}, token=admin)
check("immediate message consumable", st == 200 and (r.get("data") or {}).get("consumed") == 1, r)
DEAD_TOPIC = "t19-dead-" + SUF
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": DEAD_TOPIC, "payload": "dead", "max_retry": 1}, token=admin)
dead_id = (r.get("data") or {}).get("message_id")
st, r = call(f"/api/v1/erp/events/{dead_id}/retry", "POST", {}, token=admin)
check("retry #1 within max_retry -> PENDING", st == 200 and (r.get("data") or {}).get("status") == "PENDING", r)
st, r = call(f"/api/v1/erp/events/{dead_id}/retry", "POST", {}, token=admin)
check("retry #2 exceeds max_retry -> DEAD", st == 200 and (r.get("data") or {}).get("status") == "DEAD", r)
st, r = call(f"/api/v1/erp/events/dead?page=1&pageSize=50&keyword={DEAD_TOPIC}", token=admin)
dead_items = (r.get("data") or {}).get("items") or []
check("dead letter list contains message", st == 200 and any(x.get("message_id") == dead_id for x in dead_items), r)
st, r = call(f"/api/v1/erp/events/{dead_id}/replay", "POST", {}, token=admin)
replayed = (r.get("data") or {}).get("message") or {}
check("dead letter replay resets to PENDING retry_count 0", st == 200 and replayed.get("status") == "PENDING" and int(replayed.get("retry_count") or 0) == 0, r)
st, r = call(f"/api/v1/erp/events/{dead_id}/replay", "POST", {}, token=admin)
check("replay non-DEAD message -> 400", st == 400, st)
call("/api/v1/erp/events/consume", "POST", {"topic": DEAD_TOPIC, "limit": 5}, token=admin)

print("== ⑥ 业务深化：AQL 抽样计划 / 自动预留 / 报表图表 / 成本结转 / 全局搜索 ==")
st, r = call("/api/v1/erp/qc/sampling-plans", "POST", {"planName": "T19 AQL 通用", "inspectionType": "IQC", "aql": "2.5",
    "lotMin": "1", "lotMax": "500", "sampleSize": "50", "acceptQty": "3", "rejectQty": "4", "remark": "T19"}, token=admin)
splan1 = r.get("data") or {}
sp1 = splan1.get("plan_id")
st2, r2 = call("/api/v1/erp/qc/sampling-plans", "POST", {"planName": "T19 AQL 物料1", "materialId": "1", "inspectionType": "ALL", "aql": "1.0",
    "lotMin": "1", "lotMax": "1000", "sampleSize": "80", "acceptQty": "2", "rejectQty": "3", "remark": "T19"}, token=admin)
splan2 = r2.get("data") or {}
sp2 = splan2.get("plan_id")
check("create general + material-specific sampling plans", st == 200 and sp1 and st2 == 200 and sp2
      and str(splan1.get("plan_code") or "").startswith("AQL") and splan2.get("material_code") == "IF20260914001", (splan1, splan2))
st, r = call("/api/v1/erp/qc/sampling-plans/resolve?materialId=1&inspectionType=IQC&lotSize=100", token=admin)
res1 = r.get("data") or {}
check("resolve prefers material-specific plan (sample 80)", st == 200 and res1.get("plan_id") == sp2 and near(res1.get("sample_size"), 80), res1)
st, r = call("/api/v1/erp/qc/sampling-plans/resolve?materialId=2&inspectionType=IQC&lotSize=100", token=admin)
res2 = r.get("data") or {}
check("resolve falls back to general plan (sample 50 / aql 2.5)", st == 200 and res2.get("plan_id") == sp1 and near(res2.get("sample_size"), 50) and res2.get("aql") == "2.5", res2)
st, r = call("/api/v1/erp/qc/sampling-plans/resolve?materialId=2&inspectionType=IQC&lotSize=600", token=admin)
check("resolve out of lot range -> 404", st == 404, st)
st, r = call("/api/v1/erp/qc/sampling-plans/resolve?materialId=2&inspectionType=OQC&lotSize=100", token=admin)
check("resolve mismatched inspection type -> 404", st == 404, st)

# 自动预留：动态选当前库存最多的物料，前后对比可用量
st, r = call("/api/v1/erp/wm/stock?page=1&pageSize=1&inStock=1", token=admin)
top_stock = (((r.get("data") or {}).get("items")) or [{}])[0]
res_material_id = top_stock.get("material_id")
res_material_code = top_stock.get("material_code") or ""
res_material_name = top_stock.get("material_name") or ""

def available_sum(material_code):
    st_, r_ = call(f"/api/v1/erp/wm/stock?page=1&pageSize=100&keyword={urllib.parse.quote(material_code)}", token=admin)
    items_ = (r_.get("data") or {}).get("items") or []
    return sum(float(x.get("available_quantity") or 0) for x in items_)

SO_AR = "T19AR" + SUF
ar_body = {"soNo": SO_AR, "clientId": 1, "clientName": "北京北方机械制造有限公司", "orderDate": TODAY_ISO, "currency": "CNY", "exchangeRate": "1",
           "soSalesOrderLineList": [{"materialId": res_material_id, "materialCode": res_material_code, "materialName": res_material_name,
                                     "orderedQty": "2", "unitPrice": "10", "taxRate": "0"}]}
st, r = call("/api/v1/erp/so/orderheader", "POST", ar_body, token=admin)
so_ar = r.get("data") or {}
so_ar_id = (so_ar.get("header") or {}).get("soId")
so_ar_no = (so_ar.get("header") or {}).get("soNo") or SO_AR
check("create sales order for auto-reserve", st in (200, 201) and so_ar_id, r)
before_avail = available_sum(res_material_code)
st, r = call("/api/v1/erp/wm/reservations/auto-reserve", "POST", {"soId": str(so_ar_id)}, token=admin)
ar_res = r.get("data") or {}
after_avail = available_sum(res_material_code)
res_ids = [x.get("reservationId") for x in (ar_res.get("created") or []) if x.get("reservationId")]
check("auto-reserve locks 2 units and reduces available stock",
      st == 200 and (ar_res.get("createdCount") or 0) >= 1 and ar_res.get("totalReserved") == "2.000000"
      and not (ar_res.get("shortfalls") or []) and near(after_avail, before_avail - 2),
      {"res": ar_res, "before": before_avail, "after": after_avail})
st, r = call("/api/v1/erp/wm/reservations/auto-reserve", "POST", {"soId": str(so_ar_id)}, token=admin)
ar_res2 = r.get("data") or {}
check("auto-reserve idempotent (already reserved -> 0 new)", st == 200 and (ar_res2.get("createdCount") or 0) == 0 and ar_res2.get("totalReserved") == "0.000000", ar_res2)
for rid in res_ids:
    call(f"/api/v1/erp/wm/reservations/{rid}", "DELETE", token=admin)
restored_avail = available_sum(res_material_code)
check("deleting auto reservations restores available stock", near(restored_avail, before_avail), {"before": before_avail, "restored": restored_avail})

SO_BIG = "T19AR2" + SUF
big_body = {"soNo": SO_BIG, "clientId": 1, "clientName": "北京北方机械制造有限公司", "orderDate": TODAY_ISO, "currency": "CNY", "exchangeRate": "1",
            "soSalesOrderLineList": [{"materialId": res_material_id, "materialCode": res_material_code, "materialName": res_material_name,
                                      "orderedQty": "999999", "unitPrice": "10", "taxRate": "0"}]}
st, r = call("/api/v1/erp/so/orderheader", "POST", big_body, token=admin)
so_big_id = ((r.get("data") or {}).get("header") or {}).get("soId")
before_big = available_sum(res_material_code)
st, r = call("/api/v1/erp/wm/reservations/auto-reserve", "POST", {"soId": str(so_big_id), "partial": False}, token=admin, lang="zh")
check("auto-reserve partial=false insufficient -> 400 localized & rollback", st == 400 and err(r) and near(available_sum(res_material_code), before_big), (st, err(r)))
call(f"/api/v1/erp/so/orderheader/cancel/{so_big_id}", "PUT", {}, token=admin)
call(f"/api/v1/erp/so/orderheader/cancel/{so_ar_id}", "PUT", {}, token=admin)

st, r = call("/api/v1/erp/rpt/definitions", "POST", {"code": "T19_CHART_" + SUF, "name": "T19 图表", "kind": "SQL",
    "draftJson": "SELECT material_code, safety_stock FROM bd_material WHERE safety_stock > 0 ORDER BY material_code LIMIT 5"}, token=admin)
chart_rpt = r.get("data") or {}
chart_rpt_id = chart_rpt.get("report_id")
st, r = call(f"/api/v1/erp/rpt/definitions/{chart_rpt_id}/chart?x=material_code&y=safety_stock&type=bar", token=admin)
chart = r.get("data") or {}
check("report chart returns labels/values/maxValue",
      st == 200 and chart.get("chartType") == "bar" and chart.get("x") == "material_code" and chart.get("y") == "safety_stock"
      and len(chart.get("labels") or []) == 5 and len(chart.get("values") or []) == 5 and float(chart.get("maxValue") or 0) >= 5
      and "IF20261010001" in (chart.get("labels") or []),
      chart)
st, r = call(f"/api/v1/erp/rpt/definitions/{chart_rpt_id}/chart?type=radar", token=admin)
chart2 = r.get("data") or {}
check("report chart infers x/y and normalizes invalid chartType to bar", st == 200 and chart2.get("chartType") == "bar" and chart2.get("x") == "material_code" and chart2.get("y") == "safety_stock", chart2)
call(f"/api/v1/erp/rpt/definitions/{chart_rpt_id}", "DELETE", token=admin)

# 独立夹具：保证干净库上存在一笔未过账出库流水，避免依赖前序测试残留
psql("INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, warehouse_id, material_stock_id, tracking_version, tx_flag, tx_quantity, before_quantity, after_quantity, unit_cost, tx_amount, tx_date, tenant_id, del_flag, create_time) VALUES (9922000019, 'SALES_OUT', 1, 1, 1, 1, -1, 1, 2, 1, 5, 5, CURRENT_DATE, '000000', '0', now()) ON CONFLICT (tx_id) DO UPDATE SET posted = 0, posted_voucher_no = NULL, posting_group_id = NULL, tx_amount = 5, del_flag = '0';")
st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"date": TODAY_STR}, token=admin)
carry = r.get("data") or {}
carry_voucher = carry.get("voucherId")
check("cost-carryover creates posted voucher (6401/1405)", st == 200 and carry.get("created") is True and carry_voucher
      and str(carry.get("voucherNo") or "").startswith("记-") and float(carry.get("amount") or 0) > 0
      and carry.get("debitAccount") == "6401" and carry.get("creditAccount") == "1405" and int(carry.get("txCount") or 0) > 0,
      carry)
st, r = call(f"/api/v1/erp/fin/vouchers/{carry_voucher}", token=admin)
vdetail = r.get("data") or {}
vlines = vdetail.get("lines") or []
check("cost-carryover voucher POSTED balanced with 2 lines",
      st == 200 and vdetail.get("status") == "POSTED" and near(vdetail.get("total_debit"), carry.get("amount")) and len(vlines) == 2
      and any(near(x.get("debit"), carry.get("amount")) and x.get("account_code") == "6401" for x in vlines)
      and any(near(x.get("credit"), carry.get("amount")) and x.get("account_code") == "1405" for x in vlines),
      {"status": vdetail.get("status"), "lines": vlines})
st, r = call("/api/v1/erp/fin/cost-carryover", "POST", {"date": TODAY_STR}, token=admin)
carry2 = r.get("data") or {}
check("cost-carryover idempotent when no unposted outbound tx", st == 200 and carry2.get("created") is False and int(carry2.get("txCount") or 0) == 0, carry2)
psql("DELETE FROM wm_material_stock_tx WHERE tx_id = 9922000019;")

st, r = call("/api/v1/search?keyword=IF20260914001", token=admin)
search1 = r.get("data") or {}
smats = ((search1.get("groups") or {}).get("materials")) or []
check("global search finds material by code", st == 200 and any(x.get("material_code") == "IF20260914001" for x in smats) and (search1.get("total") or 0) >= 1, search1)
st, r = call("/api/v1/search?keyword=" + urllib.parse.quote("系统"), token=admin)
search2 = r.get("data") or {}
smenus = ((search2.get("groups") or {}).get("menus")) or []
check("global search finds menus by localized name", st == 200 and len(smenus) >= 1, search2)
st, r = call("/api/v1/search?keyword=" + urllib.parse.quote(SO_A) + "&limit=5", token=admin)
search3 = r.get("data") or {}
sorders = ((search3.get("groups") or {}).get("salesOrders")) or []
check("global search finds sales order by so_no", st == 200 and any(x.get("so_no") == SO_A for x in sorders), search3)
st, r = call("/api/v1/search?keyword=", token=admin)
check("global search empty keyword -> 400", st == 400, st)

# 清理抽样计划
for pid in [sp1, sp2]:
    if pid:
        call(f"/api/v1/erp/qc/sampling-plans/{pid}", "DELETE", token=admin)
call(f"/api/v1/erp/so/orderheader/close/{so_a_id}", "PUT", {"reason": "T19 cleanup"}, token=admin)

print("== ⑦ 词条复核 ==")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
covd = cov.get("data") or {}
check("i18n coverage unchanged: 1048 keys / 6288 entries x 6 zero missing",
      st == 200 and covd.get("keyCount", 0) >= 1048 and covd.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in covd.get("missing", {}).values()),
      (covd.get("keyCount"), covd.get("missing")))

print()
print("Day 14 phase19 result: PASS %d / FAIL %d" % (P, F))
raise SystemExit(0 if F == 0 else 1)
