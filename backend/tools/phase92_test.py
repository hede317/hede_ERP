#!/usr/bin/env python3
"""hede_ERP Day 91 深化验证：
1) 报表运行时真实执行：rpt_run/rpt_run_result 落库、分页/契约/钻取/透视接口、CSV/HTML/XLSX 导出文件；
2) BPMN 定时边界后台 worker：无手动调用 timers/run，到期任务自动升级；
3) 行级数据作用域 DEPT / CUSTOM / SELF 对销售订单列表真实过滤。

前置：后端 127.0.0.1:8082（迁移 001~076）。
用法：python3 backend/tools/phase92_test.py
"""
import base64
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
        {
            "tenantId": "000000",
            "username": username,
            "password": password,
            "code": data["debugCode"],
            "uuid": data["uuid"],
            "clientId": "phase92-test",
        },
    )
    return ((resp or {}).get("data") or {}).get("access_token")


admin = login("admin")
check("admin login", bool(admin))

print("== ① 报表运行时真实执行与导出 ==")
st, defs = call("/api/v1/report/definitions", token=admin)
items = (defs.get("data") or {}).get("items") or []
target = next((d for d in items if str(d.get("draft_json") or "").strip().lower().startswith("select")), None)
if target is None and st == 200:
    # 真实软删除语义下旧夹具可能已归档：自建一条可执行 SQL 定义供运行时验证
    _, seed = call("/api/v1/report/definitions", "POST", {"code": "PHASE92_RUNNER", "name": "Phase92 运行时验证", "draftJson": "SELECT 1 AS phase, 'ok' AS state"}, token=admin)
    target = seed.get("data") if isinstance(seed, dict) else None
    if target:
        items = [target]
check("report definitions has runnable SQL definition", st == 200 and target is not None, defs)
rid = target.get("report_id") if target else None
st, run_resp = call("/api/v1/report/runtime/runs", "POST", {"reportId": rid, "parameters": {"phase": "92"}}, token=admin)
run = run_resp.get("data") or {}
check(
    "runtime run executes SQL and returns rows",
    st == 200 and run.get("state") == "SUCCEEDED" and run.get("runId") and isinstance(run.get("columns"), list) and run.get("rowCount") == len(run.get("rows") or []),
    run_resp,
)
run_id = run.get("runId")
if run_id:
    check("rpt_run persisted with actor/state/row_count", psql(
        f"SELECT state || ':' || row_count FROM rpt_run WHERE run_id={int(run_id)} AND tenant_id='000000'"
    ) == f"SUCCEEDED:{run.get('rowCount')}")
    check("rpt_run_result persisted", psql(
        f"SELECT CASE WHEN length(rows_json) > 1 THEN 'ok' ELSE 'empty' END FROM rpt_run_result WHERE run_id={int(run_id)}"
    ) == "ok")
    st, got = call(f"/api/v1/report/runtime/runs/{run_id}", token=admin)
    gd = got.get("data") or {}
    check("GET run returns persisted rows", st == 200 and gd.get("state") == "SUCCEEDED" and gd.get("rowCount") == run.get("rowCount"), got)
    st, page = call(f"/api/v1/report/runtime/runs/{run_id}/page?page=1&pageSize=2", token=admin)
    pd = page.get("data") or {}
    check("GET run/page returns paginated slice", st == 200 and pd.get("total") == run.get("rowCount") and len(pd.get("items") or []) <= 2, page)
    st, contract = call(f"/api/v1/report/runtime/runs/{run_id}/contract", token=admin)
    cd = contract.get("data") or {}
    check("GET run/contract lists columns", st == 200 and len(cd.get("columns") or []) == len(run.get("columns") or []), contract)
    st, layout = call(f"/api/v1/report/runtime/runs/{run_id}/layout", token=admin)
    check("GET run/layout returns table layout", st == 200 and (layout.get("data") or {}).get("layout") == "table", layout)
    st, drill = call(f"/api/v1/report/runtime/runs/{run_id}/drill?limit=2", token=admin)
    dd = drill.get("data") or {}
    check("GET run/drill returns rows", st == 200 and dd.get("rowCount") == run.get("rowCount") and len(dd.get("rows") or []) <= 2, drill)
    st, pivot = call(f"/api/v1/report/runtime/runs/{run_id}/pivot", token=admin)
    check("GET run/pivot returns rows", st == 200 and (pivot.get("data") or {}).get("rowCount") == run.get("rowCount"), pivot)
    for fmt, signature in (("csv", b"\xef\xbb\xbf"), ("html", b"<!doctype"), ("xlsx", b"PK")):
        st, exp = call(f"/api/v1/report/runtime/runs/{run_id}/exports", "POST", {"format": fmt}, token=admin)
        ed = exp.get("data") or {}
        check(
            f"export {fmt} creates persisted job",
            st == 200 and ed.get("state") == "SUCCEEDED" and ed.get("jobId") and ed.get("fileSize", 0) > 0,
            exp,
        )
        job_id = ed.get("jobId")
        if job_id:
            check(f"rpt_export_job {fmt} persisted", psql(
                f"SELECT state || ':' || format FROM rpt_export_job WHERE job_id={int(job_id)}"
            ) == f"SUCCEEDED:{fmt}")
            st, file_resp = call(f"/api/v1/report/runtime/exports/{job_id}/file", token=admin)
            fd = file_resp.get("data") or {}
            raw = base64.b64decode(fd.get("contentBase64") or "")
            check(
                f"export {fmt} file content downloadable",
                st == 200 and raw.startswith(signature) and len(raw) == ed.get("fileSize"),
                {"status": st, "head": raw[:8], "size": len(raw)},
            )
    st, exp_list = call("/api/v1/report/runtime/exports", token=admin)
    check("runtime exports list contains jobs", st == 200 and len((exp_list.get("data") or {}).get("items") or []) >= 3, exp_list)

print("== ② BPMN 定时边界后台 worker ==")
timer_key = "p92_timer_worker_" + SUF
graph = {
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
st, dep = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": timer_key, "name": "Phase92 Timer Worker", "bpmnJson": json.dumps(graph, ensure_ascii=False)}, token=admin)
check("deploy timer definition", st == 200, dep)
st, inst_resp = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": timer_key, "businessKey": "P92-TIMER-" + SUF}, token=admin)
inst = inst_resp.get("data") or {}
inst_id = inst.get("instance_id")
check("timer instance created", st == 200 and inst_id and (inst.get("tasks") or [{}])[0].get("due_time"), inst_resp)
time.sleep(6.5)
st, detail = call(f"/api/v1/erp/wf/bpmn/instances/{inst_id}", token=admin)
tasks = (detail.get("data") or {}).get("tasks") or []
old_task = next((t for t in tasks if t.get("node_id") == "task"), {})
esc_task = next((t for t in tasks if t.get("node_id") == "escalate" and t.get("status") == "PENDING"), None)
check(
    "background worker auto-escalates overdue task without manual timers/run",
    st == 200 and old_task.get("status") == "CANCELLED" and old_task.get("decision") == "TIMEOUT" and esc_task is not None,
    [(t.get("node_id"), t.get("status"), t.get("decision")) for t in tasks],
)

print("== ③ 行级数据作用域 DEPT / CUSTOM / SELF ==")
dept_existed = psql("SELECT 1 FROM sys_dept WHERE dept_id=103") == "1"
role_menu_existed = psql("SELECT 1 FROM sys_role_menu WHERE role_id=2 AND menu_id=212") == "1"
scope_id = None
try:
    psql(
        "INSERT INTO sys_dept (dept_id, tenant_id, parent_id, ancestors, dept_name, order_num, status, del_flag, dept_code) "
        "VALUES (103, '000000', 0, '0', 'Phase92Dept', 0, '0', '0', 'P92DEPT') ON CONFLICT (dept_id) DO NOTHING;"
        "INSERT INTO sys_role_menu (role_id, menu_id) VALUES (2, 212) ON CONFLICT DO NOTHING;"
        "DELETE FROM sys_data_scope WHERE tenant_id='000000' AND role_key='buyer' AND resource='so_sales_order';"
        "INSERT INTO sys_data_scope (scope_id, tenant_id, role_key, resource, scope_type, remark, create_by, create_time, update_time) "
        "VALUES (99201, '000000', 'buyer', 'so_sales_order', 'DEPT', 'phase92', 1, now(), now());"
    )
    scope_id = 99201
    buyer = login("buyer")
    check("buyer login with temporary so permission", bool(buyer))
    expected_dept = int(psql(
        "SELECT count(*) FROM so_sales_order_header WHERE tenant_id='000000' AND del_flag='0' "
        "AND (sales_rep_id = ANY(ARRAY(SELECT user_id FROM sys_user WHERE tenant_id='000000' AND dept_id = 103)) OR dept_id = 103)"
    ) or "0")
    st, r = call("/api/v1/erp/so/orderheader/list?page=1&pageSize=200", token=buyer)
    check("DEPT scope filters orders by user's dept subtree", st == 200 and (r.get("data") or {}).get("total") == expected_dept, {"resp": r, "expected": expected_dept})
    psql("UPDATE sys_data_scope SET scope_type='CUSTOM' WHERE scope_id=99201; INSERT INTO sys_role_dept (role_id, dept_id) VALUES (2, 103) ON CONFLICT DO NOTHING;")
    st, r = call("/api/v1/erp/so/orderheader/list?page=1&pageSize=200", token=buyer)
    check("CUSTOM scope filters orders by sys_role_dept", st == 200 and (r.get("data") or {}).get("total") == expected_dept, {"resp": r, "expected": expected_dept})
    psql("UPDATE sys_data_scope SET scope_type='SELF' WHERE scope_id=99201;")
    expected_self = int(psql("SELECT count(*) FROM so_sales_order_header WHERE tenant_id='000000' AND del_flag='0' AND sales_rep_id = 2") or "0")
    st, r = call("/api/v1/erp/so/orderheader/list?page=1&pageSize=200", token=buyer)
    check("SELF scope filters orders by sales_rep_id", st == 200 and (r.get("data") or {}).get("total") == expected_self, {"resp": r, "expected": expected_self})
finally:
    psql(
        "DELETE FROM sys_data_scope WHERE scope_id=99201;"
        "DELETE FROM sys_role_dept WHERE role_id=2 AND dept_id=103;"
        + ("" if role_menu_existed else "DELETE FROM sys_role_menu WHERE role_id=2 AND menu_id=212;")
        + ("" if dept_existed else "DELETE FROM sys_dept WHERE dept_id=103 AND dept_code='P92DEPT';")
    )
check("data scope test cleanup", psql("SELECT count(*) FROM sys_data_scope WHERE scope_id=99201") == "0")

print(f"\nDay 91 phase92 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)