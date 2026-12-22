#!/usr/bin/env python3
"""hede_ERP Day 31 / Batch P-6：erp/prd 剩余 41 接口（排程 V1/V2、缺料风险、补料/补制、追踪策略、生产报表）。
用法：python3 backend/tools/phase40_test.py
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
            return r.status, (data if raw else json.loads(data.decode() or "{}"))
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


def ok(r):
    return r[0] == 200 and (r[1].get("ok") is True or r[1].get("code") == 200)


def data(r):
    v = r[1].get("data")
    return v if isinstance(v, dict) else {}


def cleanup():
    psql(
        f"DELETE FROM prd_schedule_task WHERE tenant_id='000000' AND plan_id IN (SELECT plan_id FROM prd_schedule_plan WHERE plan_name LIKE '%{SUF}%');"
        f"DELETE FROM prd_schedule_plan WHERE tenant_id='000000' AND plan_name LIKE '%{SUF}%';"
        f"DELETE FROM prd_work_order_material_supplement WHERE tenant_id='000000' AND reason LIKE '%{SUF}%';"
        f"DELETE FROM prd_work_order_supplement WHERE tenant_id='000000' AND reason LIKE '%{SUF}%';"
    )


def main():
    global P, F
    print("== Day 31 / Batch P-6：erp/prd 剩余 41 接口回归 ==")
    cleanup()
    token = login()
    check("admin 登录", bool(token))
    if not token:
        return
    wo_id = psql("SELECT wo_id FROM prd_work_order WHERE tenant_id='000000' ORDER BY wo_id LIMIT 1")
    wo_id = int(wo_id) if wo_id else 1

    # 排程 V1/V2
    check("排程列表", ok(call("/api/v1/erp/prd/schedule/list", token=token)), "")
    check("排程V2列表", ok(call("/api/v1/erp/prd/schedule/v2/list", token=token)), "")
    check("排程能力", ok(call("/api/v1/erp/prd/schedule/v2/capabilities", token=token)), "")
    check("排程能力保存", ok(call("/api/v1/erp/prd/schedule/v2/capabilities", "PUT", {"finiteCapacity": True}, token)), "")
    check("排程策略", ok(call("/api/v1/erp/prd/schedule/v2/policies", token=token)), "")
    check("排程策略保存", ok(call("/api/v1/erp/prd/schedule/v2/policies", "PUT", {"strategy": "GREEDY"}, token)), "")
    check("排程窗口", ok(call("/api/v1/erp/prd/schedule/v2/windows", token=token)), "")
    check("排程窗口保存", ok(call("/api/v1/erp/prd/schedule/v2/windows", "PUT", {"windows": []}, token)), "")
    check("排程配置事实", ok(call("/api/v1/erp/prd/schedule/v2/facts/config", token=token)), "")
    check("排程资源事实", ok(call("/api/v1/erp/prd/schedule/v2/facts/resources", token=token)), "")
    check("排程工序事实", ok(call("/api/v1/erp/prd/schedule/v2/facts/steps", token=token)), "")
    check("排程证书事实", ok(call("/api/v1/erp/prd/schedule/v2/facts/certificates", token=token)), "")
    r = call("/api/v1/erp/prd/schedule/run", "POST", {
        "planName": f"测试排程{SUF}", "startDate": "2026-12-22", "horizonDays": 7, "strategy": "GREEDY",
    }, token)
    check("排程执行", ok(r), r)
    plan_id = data(r).get("plan_id")
    check("排程V2详情", ok(call(f"/api/v1/erp/prd/schedule/v2/{plan_id}", token=token)), "")
    check("排程甘特V1", ok(call(f"/api/v1/erp/prd/schedule/gantt/{plan_id}", token=token)), "")
    check("排程甘特V2", ok(call(f"/api/v1/erp/prd/schedule/v2/{plan_id}/gantt", token=token)), "")
    check("排程任务V1", ok(call(f"/api/v1/erp/prd/schedule/task/{plan_id}", token=token)), "")
    check("排程校验", ok(call(f"/api/v1/erp/prd/schedule/v2/{plan_id}/validate", "POST", {}, token)), "")
    check("排程比较", ok(call(f"/api/v1/erp/prd/schedule/v2/{plan_id}/compare", token=token)), "")
    check("排程发布V1", ok(call(f"/api/v1/erp/prd/schedule/publish/{plan_id}", "PUT", {}, token)), "")
    check("排程发布V2", ok(call(f"/api/v1/erp/prd/schedule/v2/{plan_id}/publish", "POST", {}, token)), "")
    check("已发布任务", ok(call("/api/v1/erp/prd/schedule/v2/published/tasks", token=token)), "")

    # 缺料风险
    check("缺料预测", ok(call("/api/v1/erp/prd/shortage/predict", token=token)), "")
    check("缺料刷新", ok(call("/api/v1/erp/prd/shortage/predict/refresh", token=token)), "")

    # 物料补料
    check("补料列表", ok(call(f"/api/v1/erp/prd/work/{wo_id}/material-supplements", token=token)), "")
    r = call(f"/api/v1/erp/prd/work/{wo_id}/material-supplements", "POST", {
        "warehouseId": 1, "quantity": 2, "reason": f"补料测试{SUF}",
    }, token)
    check("补料新增", ok(r), r)
    supplement_id = data(r).get("supplementId")
    check("补料候选", ok(call(f"/api/v1/erp/prd/work/{wo_id}/material-supplements/candidates", token=token)), "")
    check("补料退料来源", ok(call(f"/api/v1/erp/prd/work/{wo_id}/material-supplements/return-sources", token=token)), "")
    check("补料仓库选项", ok(call(f"/api/v1/erp/prd/work/{wo_id}/material-supplements/warehouses", token=token)), "")
    check("补料撤回", ok(call(f"/api/v1/erp/prd/work/{wo_id}/material-supplements/{supplement_id}/withdraw", "POST", {}, token)), "")

    # 工单补制
    check("补制列表", ok(call(f"/api/v1/erp/prd/work/{wo_id}/supplements", token=token)), "")
    r = call(f"/api/v1/erp/prd/work/{wo_id}/supplements", "POST", {
        "requestedQty": 3, "reason": f"补制测试{SUF}", "requestedBy": "admin",
    }, token)
    check("补制新增", ok(r), r)
    request_id = data(r).get("requestId")
    check("补制详情", ok(call(f"/api/v1/erp/prd/work/{wo_id}/supplements/{request_id}", token=token)), "")
    check("补制审批", ok(call(f"/api/v1/erp/prd/work/{wo_id}/supplements/{request_id}/approve", "POST", {"approvedQty": 3}, token)), "")
    check("补制取消", ok(call(f"/api/v1/erp/prd/work/{wo_id}/supplements/{request_id}/cancel", "POST", {}, token)), "")

    # 追踪策略 / 生产报表
    check("追踪策略预览", ok(call(f"/api/v1/erp/prd/work/tracking-policy/preview/{wo_id}", token=token)), "")
    check("追踪策略采纳", ok(call("/api/v1/erp/prd/work/tracking-policy/adopt", "POST", {"policy": {"traceMode": "STANDARD"}}, token)), "")
    check("生产完工率报表", ok(call("/api/v1/erp/prd/report/completionRate", token=token)), "")
    check("生产效率报表", ok(call("/api/v1/erp/prd/report/efficiency", token=token)), "")

    # 清理
    call(f"/api/v1/erp/prd/schedule/{plan_id}", "DELETE", None, token)
    cleanup()
    print(f"\n结果：PASS {P} / FAIL {F}")


if __name__ == "__main__":
    main()