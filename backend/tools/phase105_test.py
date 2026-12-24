#!/usr/bin/env python3
"""hede_ERP Day 104 验证：BPMN 定时事件补全（phase105）
- 中间定时捕获事件：timerSeconds / timerDuration(PT..) / timerDate 绝对时间 / timerCycle 循环捕获；
- 边界定时事件节点：boundaryEvent + attachedToRef + 定时配置，到期取消原任务沿边界节点流转；
  原任务正常完成/驳回时对应边界定时器 CANCELLED；
- 定时启动事件：start 节点带定时配置（一次性 / 循环 R2/PT1S），/timers/run 与后台 worker 自动创建实例；
  定义挂起时保留定时器不触发，激活后继续；
- 定时器台账 GET /wf/bpmn/timers 过滤（kind/status/instanceId）与 overdue；实例详情含 timers。

用法：python3 backend/tools/phase105_test.py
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
SUF = "p105_" + str(int(time.time()) % 100000)
KEYS = []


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
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            raw = resp.read().decode("utf-8", "replace")
            try:
                return resp.status, json.loads(raw)
            except Exception:
                return resp.status, {"raw": raw[:200]}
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


def login(username="admin", password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call("/auth/login?lang=zh-CN", "POST", {
        "tenantId": "000000", "username": username, "password": password,
        "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase105-test",
    })
    return ((resp or {}).get("data") or {}).get("access_token")


def deploy(token, key, nodes, edges):
    KEYS.append(key)
    st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {
        "defKey": key, "name": key, "bpmnJson": json.dumps({"nodes": nodes, "edges": edges}, ensure_ascii=False),
    }, token)
    return st, (r.get("data") or {})


def start_instance(token, key, variables=None):
    st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": key, "businessKey": key + "-BK", "variables": variables or {}}, token)
    return st, (r.get("data") or {}), r


def detail(token, inst_id):
    _, r = call(f"/api/v1/erp/wf/bpmn/instances/{inst_id}", token=token)
    return r.get("data") or {}


def run_timers(token):
    st, r = call("/api/v1/erp/wf/bpmn/timers/run", "POST", {}, token)
    return st, (r.get("data") or {}), r


def complete(token, task_id, decision="APPROVE"):
    st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{task_id}/actions/complete", "POST", {"decision": decision, "comment": "p105"}, token)
    return st, r


def task_at(inst, node_id, status=None):
    for t in inst.get("tasks") or []:
        if t.get("node_id") == node_id and (status is None or t.get("status") == status):
            return t
    return None


def find_fired(res, kind=None, timer_id=None, node_id=None):
    out = []
    for f in res.get("fired") or []:
        if kind and f.get("kind") != kind:
            continue
        if timer_id is not None and f.get("timerId") != timer_id:
            continue
        if node_id and f.get("nodeId") != node_id:
            continue
        out.append(f)
    return out


admin = login()
check("admin login", bool(admin))

try:
    # ------------------------------------------------------------------
    # ① 中间定时捕获事件：timerSeconds
    # ------------------------------------------------------------------
    print("== ① intermediateCatchEvent timerSeconds ==")
    k1 = SUF + "_catch_sec"
    st, _ = deploy(admin, k1,
        [{"id": "start", "type": "start"}, {"id": "wait", "type": "intermediateCatchEvent", "timerSeconds": 1},
         {"id": "after", "type": "userTask", "name": "定时后审批", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "wait"}, {"source": "wait", "target": "after"}, {"source": "after", "target": "end"}])
    st, inst, raw = start_instance(admin, k1)
    inst_id = inst.get("instance_id")
    timers = inst.get("timers") or []
    t0 = timers[0] if timers else {}
    check("catch timer instance WAITING at wait node with pending CATCH timer",
          st == 200 and inst.get("status") == "RUNNING" and inst.get("current_node_id") == "wait"
          and len(timers) == 1 and t0.get("kind") == "CATCH" and t0.get("node_id") == "wait" and t0.get("status") == "PENDING"
          and t0.get("repeat_remaining") is None and bool(t0.get("due_time")) and task_at(inst, "after") is None,
          {"inst": inst, "raw": raw})
    timer_id = t0.get("timer_id")
    st, res_before, _ = run_timers(admin)
    check("timers/run before due does not fire catch timer", st == 200 and not find_fired(res_before, "CATCH", timer_id=timer_id), res_before)
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(timer_id or 0)}")
    st, res, raw = run_timers(admin)
    fires = find_fired(res, "CATCH", timer_id=timer_id)
    d = detail(admin, inst_id)
    after_task = task_at(d, "after", "PENDING")
    check("catch timer fires after due, advances to userTask after",
          st == 200 and len(fires) == 1 and fires[0].get("nextNodeId") == "after" and after_task is not None
          and (d.get("timers") or []) == [] and d.get("status") == "RUNNING",
          {"fires": fires, "detail": d, "raw": raw})
    row = psql(f"SELECT status||'|'||COALESCE(fire_time::text,'') FROM wf_bpmn_timer WHERE timer_id={int(timer_id or 0)}")
    check("fired CATCH timer row marked FIRED with fire_time", row.startswith("FIRED|") and len(row) > 7, row)
    st, rr = complete(admin, (after_task or {}).get("task_id"))
    d2 = detail(admin, inst_id)
    check("complete after-task closes instance", st == 200 and d2.get("status") == "COMPLETED", {"st": st, "d": d2, "rr": rr})

    # ------------------------------------------------------------------
    # ② timerDuration ISO + timerDate 绝对时间
    # ------------------------------------------------------------------
    print("== ② timerDuration ISO-8601 / timerDate ==")
    k2 = SUF + "_catch_iso"
    st, _ = deploy(admin, k2,
        [{"id": "start", "type": "start"}, {"id": "wait", "type": "intermediateCatchEvent", "timerDuration": "PT1S"},
         {"id": "after", "type": "userTask", "name": "ISO 后审批", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "wait"}, {"source": "wait", "target": "after"}, {"source": "after", "target": "end"}])
    st, inst, raw = start_instance(admin, k2)
    tm = (inst.get("timers") or [{}])[0]
    check("timerDuration PT1S parses interval_seconds=1", st == 200 and tm.get("interval_seconds") == 1 and tm.get("kind") == "CATCH", {"tm": tm, "raw": raw})
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(tm.get('timer_id') or 0)}")
    st, res, _ = run_timers(admin)
    fires = find_fired(res, "CATCH", timer_id=tm.get("timer_id"))
    d = detail(admin, inst.get("instance_id"))
    check("ISO duration timer fires and reaches after task", len(fires) == 1 and task_at(d, "after", "PENDING") is not None, {"fires": fires, "d": d})

    k2d = SUF + "_catch_date"
    st, _ = deploy(admin, k2d,
        [{"id": "start", "type": "start"}, {"id": "wait", "type": "timerCatchEvent", "timerDate": "2020-01-01T00:00:00Z"},
         {"id": "after", "type": "userTask", "name": "绝对时间后审批", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "wait"}, {"source": "wait", "target": "after"}, {"source": "after", "target": "end"}])
    st, inst, raw = start_instance(admin, k2d)
    tm = (inst.get("timers") or [{}])[0]
    check("timerDate absolute date stored as due_time (past => overdue)", st == 200 and tm.get("kind") == "CATCH" and str(tm.get("due_time", "")).startswith("2020-01-01"), {"tm": tm, "raw": raw})
    st, res, _ = run_timers(admin)
    fires = find_fired(res, "CATCH", timer_id=tm.get("timer_id"))
    d = detail(admin, inst.get("instance_id"))
    check("past-date timer fires immediately and creates after task", len(fires) == 1 and task_at(d, "after", "PENDING") is not None, {"fires": fires, "d": d})

    # ------------------------------------------------------------------
    # ③ 循环捕获 timerCycle R2/PT1S
    # ------------------------------------------------------------------
    print("== ③ timerCycle R2/PT1S 循环捕获 ==")
    k3 = SUF + "_catch_cycle"
    st, _ = deploy(admin, k3,
        [{"id": "start", "type": "start"}, {"id": "wait", "type": "intermediateCatchEvent", "timerCycle": "R2/PT1S"},
         {"id": "after", "type": "userTask", "name": "循环后审批", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "wait"}, {"source": "wait", "target": "after"}, {"source": "after", "target": "end"}])
    st, inst, raw = start_instance(admin, k3)
    tm = (inst.get("timers") or [{}])[0]
    check("cycle timer armed with repeat_remaining=2 interval=1",
          st == 200 and tm.get("repeat_remaining") == 2 and tm.get("interval_seconds") == 1 and tm.get("kind") == "CATCH", {"tm": tm, "raw": raw})
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(tm.get('timer_id') or 0)}")
    st, res1, _ = run_timers(admin)
    f1 = find_fired(res1, "CATCH", timer_id=tm.get("timer_id"))
    d = detail(admin, inst.get("instance_id"))
    tm2 = (d.get("timers") or [{}])[0]
    check("first cycle fire re-arms (remaining=1, still WAITING no task)",
          len(f1) == 1 and f1[0].get("rearmed") is True and tm2.get("repeat_remaining") == 1 and tm2.get("status") == "PENDING"
          and task_at(d, "after") is None and d.get("status") == "RUNNING", {"f1": f1, "tm2": tm2, "d": d})
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(tm.get('timer_id') or 0)}")
    st, res2, _ = run_timers(admin)
    f2 = find_fired(res2, "CATCH", timer_id=tm.get("timer_id"))
    d = detail(admin, inst.get("instance_id"))
    check("second (final) cycle fire advances to after task and timer no longer pending",
          len(f2) == 1 and f2[0].get("rearmed") is not True and task_at(d, "after", "PENDING") is not None and (d.get("timers") or []) == [],
          {"f2": f2, "d": d})
    st, res3, _ = run_timers(admin)
    check("fired cycle does not fire a third time", not find_fired(res3, "CATCH", timer_id=tm.get("timer_id")), res3)

    # ------------------------------------------------------------------
    # ④ 边界定时事件节点 boundaryEvent
    # ------------------------------------------------------------------
    print("== ④ boundaryEvent 边界定时事件节点 ==")
    k4 = SUF + "_boundary"
    st, _ = deploy(admin, k4,
        [{"id": "start", "type": "start"},
         {"id": "approve", "type": "userTask", "name": "人工审批", "assigneeRole": "admin"},
         {"id": "b_timer", "type": "boundaryEvent", "attachedToRef": "approve", "timerDuration": "PT1S"},
         {"id": "escalate", "type": "userTask", "name": "超时升级", "assigneeRole": "admin"},
         {"id": "end", "type": "end"}],
        [{"source": "start", "target": "approve"}, {"source": "approve", "target": "end"},
         {"source": "b_timer", "target": "escalate"}, {"source": "escalate", "target": "end"}])
    st, inst, raw = start_instance(admin, k4)
    inst_id = inst.get("instance_id")
    tm = (inst.get("timers") or [{}])[0]
    check("boundary timer armed on approve task (kind BOUNDARY, attached_node_id=approve)",
          st == 200 and tm.get("kind") == "BOUNDARY" and tm.get("node_id") == "b_timer" and tm.get("attached_node_id") == "approve"
          and tm.get("interval_seconds") == 1 and task_at(inst, "approve", "PENDING") is not None, {"tm": tm, "inst": inst, "raw": raw})
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(tm.get('timer_id') or 0)}")
    st, res, _ = run_timers(admin)
    fires = find_fired(res, "BOUNDARY", timer_id=tm.get("timer_id"))
    d = detail(admin, inst_id)
    old_task = task_at(d, "approve")
    esc_task = task_at(d, "escalate", "PENDING")
    check("boundary timer fires: approve task CANCELLED/TIMEOUT, escalate task created",
          len(fires) == 1 and fires[0].get("attachedNodeId") == "approve" and old_task and old_task.get("status") == "CANCELLED"
          and old_task.get("decision") == "TIMEOUT" and esc_task is not None and d.get("status") == "RUNNING",
          {"fires": fires, "d": d})
    tm_db = psql(f"SELECT status FROM wf_bpmn_timer WHERE timer_id={int(tm.get('timer_id') or 0)}")
    check("fired boundary timer row marked FIRED", tm_db == "FIRED", tm_db)
    st, _ = complete(admin, (esc_task or {}).get("task_id"))
    check("completing escalate task completes instance", detail(admin, inst_id).get("status") == "COMPLETED", detail(admin, inst_id))

    # 正常完成 -> 边界定时器取消，不再触发
    st, inst2, raw = start_instance(admin, k4)
    inst2_id = inst2.get("instance_id")
    tm2 = (inst2.get("timers") or [{}])[0]
    appr_task = task_at(inst2, "approve", "PENDING")
    st, rr = complete(admin, (appr_task or {}).get("task_id"))
    d2 = detail(admin, inst2_id)
    tm2_db = psql(f"SELECT status FROM wf_bpmn_timer WHERE timer_id={int(tm2.get('timer_id') or 0)}")
    check("approve before due completes instance and cancels boundary timer",
          st == 200 and d2.get("status") == "COMPLETED" and tm2_db == "CANCELLED" and (d2.get("timers") or []) == [],
          {"d2": d2, "tm2_db": tm2_db, "rr": rr})
    st, res, _ = run_timers(admin)
    check("cancelled boundary timer does not fire", not find_fired(res, "BOUNDARY", timer_id=tm2.get("timer_id")), res)

    # 驳回 -> 边界定时器取消，实例终止
    st, inst3, raw = start_instance(admin, k4)
    tm3 = (inst3.get("timers") or [{}])[0]
    appr3 = task_at(inst3, "approve", "PENDING")
    st, rr = complete(admin, (appr3 or {}).get("task_id"), "REJECT")
    d3 = detail(admin, inst3.get("instance_id"))
    tm3_db = psql(f"SELECT status FROM wf_bpmn_timer WHERE timer_id={int(tm3.get('timer_id') or 0)}")
    check("reject terminates instance and cancels boundary timer",
          st == 200 and d3.get("status") == "TERMINATED" and tm3_db == "CANCELLED", {"d3": d3, "tm3_db": tm3_db, "rr": rr})

    # 终止实例 -> 边界定时器取消
    st, inst4, raw = start_instance(admin, k4)
    tm4 = (inst4.get("timers") or [{}])[0]
    st, _ = call(f"/api/v1/erp/wf/bpmn/instances/{inst4.get('instance_id')}/terminate", "POST", {}, admin)
    tm4_db = psql(f"SELECT status FROM wf_bpmn_timer WHERE timer_id={int(tm4.get('timer_id') or 0)}")
    check("terminate instance cancels pending boundary timer", tm4_db == "CANCELLED", tm4_db)

    # ------------------------------------------------------------------
    # ⑤ 定时启动事件（一次性 / 循环 / 挂起激活）
    # ------------------------------------------------------------------
    print("== ⑤ timer start event ==")
    k5 = SUF + "_start_once"
    st, dep5 = deploy(admin, k5,
        [{"id": "start", "type": "start", "timerDuration": "PT1S", "variables": {"source": "cron"}},
         {"id": "auto", "type": "userTask", "name": "定时生成任务", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "auto"}, {"source": "auto", "target": "end"}])
    def5 = dep5.get("def_id")
    time.sleep(0.2)
    st, tl = call(f"/api/v1/erp/wf/bpmn/timers?kind=START&status=PENDING&pageSize=200", token=admin)
    my = [t for t in ((tl.get("data") or {}).get("items") or []) if t.get("def_id") == def5]
    check("deploy with timer start creates pending START timer (repeat_remaining null)",
          st == 200 and len(my) == 1 and my[0].get("node_id") == "start" and my[0].get("kind") == "START" and my[0].get("repeat_remaining") is None,
          {"my": my, "tl": tl})
    start_tm = my[0].get("timer_id") if my else None
    # 挂起后到期不触发
    st, _ = call(f"/api/v1/erp/wf/bpmn/definitions/{def5}/actions/suspend", "POST", {}, admin)
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(start_tm or 0)}")
    st, res_susp, _ = run_timers(admin)
    cnt_susp = int(psql(f"SELECT count(*) FROM wf_bpmn_instance WHERE def_id={int(def5 or 0)}") or "0")
    tm_susp = psql(f"SELECT status FROM wf_bpmn_timer WHERE timer_id={int(start_tm or 0)}")
    check("suspended definition keeps START timer pending and creates no instance", cnt_susp == 0 and tm_susp == "PENDING" and not [f for f in (res_susp.get("fired") or []) if f.get("timerId") == start_tm], {"res": res_susp, "cnt": cnt_susp, "tm": tm_susp})
    # 激活后触发
    st, _ = call(f"/api/v1/erp/wf/bpmn/definitions/{def5}/actions/activate", "POST", {}, admin)
    st, res, _ = run_timers(admin)
    fires = [f for f in (res.get("fired") or []) if f.get("timerId") == start_tm]
    fired_inst = fires[0].get("instanceId") if fires else None
    d = detail(admin, fired_inst) if fired_inst else {}
    tm_status = psql(f"SELECT status FROM wf_bpmn_timer WHERE timer_id={int(start_tm or 0)}")
    check("activate + due START timer creates instance with node variables and auto task",
          len(fires) == 1 and fires[0].get("kind") == "START" and fires[0].get("defKey") == k5 and tm_status == "FIRED"
          and d.get("status") == "RUNNING" and task_at(d, "auto", "PENDING") is not None and '"source": "cron"' in str(d.get("variables")).replace("'", '"'),
          {"fires": fires, "d": d, "tm_status": tm_status})
    st, res2, _ = run_timers(admin)
    cnt_after = int(psql(f"SELECT count(*) FROM wf_bpmn_instance WHERE def_id={int(def5 or 0)}") or "0")
    check("one-shot START timer does not create a second instance", cnt_after == 1 and not [f for f in (res2.get("fired") or []) if f.get("timerId") == start_tm], {"cnt": cnt_after, "res2": res2})

    # 循环定时启动 R2/PT1S
    k5c = SUF + "_start_cycle"
    st, dep5c = deploy(admin, k5c,
        [{"id": "start", "type": "start", "timerCycle": "R2/PT1S"},
         {"id": "auto", "type": "userTask", "name": "循环生成任务", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "auto"}, {"source": "auto", "target": "end"}])
    def5c = dep5c.get("def_id")
    _, tl = call(f"/api/v1/erp/wf/bpmn/timers?kind=START&status=PENDING&pageSize=200", token=admin)
    my = [t for t in ((tl.get("data") or {}).get("items") or []) if t.get("def_id") == def5c]
    tm5c = my[0].get("timer_id") if my else None
    check("cycle START timer armed repeat_remaining=2 interval=1",
          len(my) == 1 and my[0].get("repeat_remaining") == 2 and my[0].get("interval_seconds") == 1, my)
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(tm5c or 0)}")
    st, res1, _ = run_timers(admin)
    f1 = [f for f in (res1.get("fired") or []) if f.get("timerId") == tm5c]
    st1 = psql(f"SELECT status||'|'||COALESCE(repeat_remaining::text,'') FROM wf_bpmn_timer WHERE timer_id={int(tm5c or 0)}")
    cnt1 = int(psql(f"SELECT count(*) FROM wf_bpmn_instance WHERE def_id={int(def5c or 0)}") or "0")
    check("cycle START fires #1 creates instance and re-arms remaining=1",
          len(f1) == 1 and f1[0].get("rearmed") is True and st1 == "PENDING|1" and cnt1 == 1, {"f1": f1, "st": st1, "cnt": cnt1})
    psql(f"UPDATE wf_bpmn_timer SET due_time = now() - interval '1 second' WHERE timer_id={int(tm5c or 0)}")
    st, res2, _ = run_timers(admin)
    f2 = [f for f in (res2.get("fired") or []) if f.get("timerId") == tm5c]
    st2 = psql(f"SELECT status FROM wf_bpmn_timer WHERE timer_id={int(tm5c or 0)}")
    cnt2 = int(psql(f"SELECT count(*) FROM wf_bpmn_instance WHERE def_id={int(def5c or 0)}") or "0")
    check("cycle START fires #2 creates second instance then FIRED",
          len(f2) == 1 and f2[0].get("rearmed") is not True and st2 == "FIRED" and cnt2 == 2, {"f2": f2, "st": st2, "cnt": cnt2})
    st, res3, _ = run_timers(admin)
    cnt3 = int(psql(f"SELECT count(*) FROM wf_bpmn_instance WHERE def_id={int(def5c or 0)}") or "0")
    check("exhausted cycle START does not create third instance", cnt3 == 2, cnt3)

    # ------------------------------------------------------------------
    # ⑥ 定时器台账查询 GET /wf/bpmn/timers
    # ------------------------------------------------------------------
    print("== ⑥ timers 台账查询 ==")
    st, tl = call(f"/api/v1/erp/wf/bpmn/timers?instanceId={inst_id}&pageSize=50", token=admin)
    items = (tl.get("data") or {}).get("items") or []
    check("timer list filters by instanceId (contains fired boundary timer)",
          st == 200 and any(x.get("timer_id") == tm.get("timer_id") and x.get("status") == "FIRED" and x.get("fire_time") for x in items), items)
    k6 = SUF + "_start_pending"
    st, dep6 = deploy(admin, k6,
        [{"id": "start", "type": "start", "timerDuration": "PT1H"},
         {"id": "auto", "type": "userTask", "name": "远期定时任务", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "auto"}, {"source": "auto", "target": "end"}])
    st, tl = call("/api/v1/erp/wf/bpmn/timers?status=PENDING&kind=START&pageSize=200", token=admin)
    items = (tl.get("data") or {}).get("items") or []
    check("timer list filters status=PENDING & kind=START",
          st == 200 and any(x.get("def_id") == dep6.get("def_id") and x.get("status") == "PENDING" and x.get("kind") == "START" for x in items)
          and all(x.get("status") == "PENDING" and x.get("kind") == "START" for x in items), items[:3])
    check("timer list returns pagination metadata", st == 200 and (tl.get("data") or {}).get("page") == 1 and (tl.get("data") or {}).get("page_size") == 200, tl.get("data"))

    # ------------------------------------------------------------------
    # ⑦ 后台 worker 自动触发中间定时捕获（不手动 timers/run）
    # ------------------------------------------------------------------
    print("== ⑦ background worker fires catch timer ==")
    k7 = SUF + "_catch_worker"
    st, _ = deploy(admin, k7,
        [{"id": "start", "type": "start"}, {"id": "wait", "type": "intermediateCatchEvent", "timerSeconds": 1},
         {"id": "after", "type": "userTask", "name": "worker 后审批", "assigneeRole": "admin"}, {"id": "end", "type": "end"}],
        [{"source": "start", "target": "wait"}, {"source": "wait", "target": "after"}, {"source": "after", "target": "end"}])
    st, inst, raw = start_instance(admin, k7)
    inst_id7 = inst.get("instance_id")
    time.sleep(6.8)
    d7 = detail(admin, inst_id7)
    check("background worker auto-fires catch timer without manual timers/run",
          task_at(d7, "after", "PENDING") is not None and (d7.get("timers") or []) == [], d7)

finally:
    if KEYS:
        like = "'" + SUF + "%'"
        psql(f"DELETE FROM wf_bpmn_timer WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE def_id IN (SELECT def_id FROM wf_bpmn_definition WHERE def_key LIKE {like})) OR def_id IN (SELECT def_id FROM wf_bpmn_definition WHERE def_key LIKE {like});"
             f"DELETE FROM wf_bpmn_task WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE def_id IN (SELECT def_id FROM wf_bpmn_definition WHERE def_key LIKE {like}));"
             f"DELETE FROM wf_bpmn_token WHERE instance_id IN (SELECT instance_id FROM wf_bpmn_instance WHERE def_id IN (SELECT def_id FROM wf_bpmn_definition WHERE def_key LIKE {like}));"
             f"DELETE FROM wf_bpmn_instance WHERE def_id IN (SELECT def_id FROM wf_bpmn_definition WHERE def_key LIKE {like});"
             f"DELETE FROM wf_bpmn_definition WHERE def_key LIKE {like};")
        leftover = psql(f"SELECT count(*) FROM wf_bpmn_definition WHERE def_key LIKE {like}")
        print(f"  cleanup leftover definitions: {leftover}")

print(f"Day 104 phase105 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
