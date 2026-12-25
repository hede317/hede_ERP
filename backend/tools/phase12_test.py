#!/usr/bin/env python3
"""hede_ERP Day 7 接口验证：工作流中心（流程定义 + 审批任务）/ MES 质量检验 IQC / 设备台账 / IoT 设备 / AI 知识库文档 /
站内消息 / 支付订单 / 成本核算（库存加权成本 + 生产领料成本）/ 排程求解（一键生成排程任务）。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~017，已导入迁移数据）。
用法：python3 backend/tools/phase12_test.py
"""
import json
import os
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
subprocess.run(["python3", os.path.join(os.path.dirname(os.path.abspath(__file__)), "clean_test_fixtures.py")], stdout=subprocess.DEVNULL, check=False)
P = 0
F = 0


def call(path, method="GET", body=None, token=None, lang=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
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


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:240])


def login(u):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": "000000", "username": u, "password": "admin123", "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return r["data"]["access_token"]


def err(r):
    return r.get("error") or r.get("msg") or ""


def near(a, b, eps=1e-4):
    return abs(float(a or 0) - float(b)) < eps


admin = login("admin")
finance = login("finance")
keeper = login("keeper")
buyer = login("buyer")

# ============ ① 工作流中心（流程定义 + 审批任务） ============
print("== 工作流中心：流程定义 + 审批任务 ==")
st, r = call("/api/v1/erp/wf/flows", "POST", {"modelId": "T12_PU_ORDER", "nodeKey": "APPROVE_1", "nodeName": "采购审批一级", "formKey": "purchase", "appType": "ERP"}, token=admin)
flow = r.get("data") or {}
flow_id = flow.get("id")
check("flow create 200 (model/node echoed)", st == 200 and flow.get("model_id") == "T12_PU_ORDER" and flow.get("node_key") == "APPROVE_1", r)
st, r = call("/api/v1/erp/wf/flows?page=1&pageSize=50&keyword=T12_PU_ORDER", token=admin)
check("flow list contains created flow", st == 200 and any(x.get("id") == flow_id for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/wf/flows/{flow_id}", "PUT", {"nodeName": "采购审批一级(改)"}, token=admin)
check("flow update 200 (partial keeps model/key)", st == 200 and (r.get("data") or {}).get("node_name") == "采购审批一级(改)" and (r.get("data") or {}).get("model_id") == "T12_PU_ORDER", r)
st, r = call("/api/v1/erp/wf/flows", "POST", {"modelId": "T12_FIN", "nodeKey": "N1"}, token=admin)
fin_flow_id = (r.get("data") or {}).get("id")
st, r = call("/api/v1/erp/wf/flows", "POST", {"modelId": "X"}, token=admin, lang="zh")
check("flow create missing nodeKey -> 400 required localized", st == 400 and "必填" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/wf/flows", token=finance)
check("finance can read flows (wf:task:list prefix)", st == 200, st)
st, r = call("/api/v1/erp/wf/flows", token=keeper)
check("keeper read flows 403", st == 403, st)
st, r = call("/api/v1/erp/wf/flows", "POST", {"modelId": "T12_KEEP", "nodeKey": "N1"}, token=keeper)
check("keeper create flow 403", st == 403, st)
st, r = call(f"/api/v1/erp/wf/flows/{fin_flow_id}", "DELETE", token=admin)
check("flow delete 200", st == 200, r)

st, r = call("/api/v1/erp/wf/tasks", "POST", {"title": "T12采购订单审批", "processDefinitionKey": "T12_PU_ORDER", "proposer": "admin", "dataId": "PO-T12-001"}, token=admin)
task = r.get("data") or {}
t1 = task.get("id")
check("task create 200 -> PENDING", st == 200 and task.get("act_status") == "PENDING" and task.get("title") == "T12采购订单审批", r)
st, r = call("/api/v1/erp/wf/tasks?page=1&pageSize=50&status=PENDING&keyword=T12", token=admin)
check("task list filter status=PENDING contains task", st == 200 and any(x.get("id") == t1 for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/wf/tasks/{t1}/actions/approve", "POST", token=admin)
check("task approve -> APPROVED", st == 200 and (r.get("data") or {}).get("act_status") == "APPROVED", r)
st, r = call(f"/api/v1/erp/wf/tasks/{t1}/actions/approve", "POST", token=admin, lang="zh")
check("task approve again -> 400 invalid_status localized", st == 400 and ("状态" in err(r) or "允许" in err(r)), (st, err(r)))
st, r = call(f"/api/v1/erp/wf/tasks/{t1}/actions/unknown", "POST", token=admin)
check("task unknown action -> 400", st == 400, st)
st, r = call("/api/v1/erp/wf/tasks", "POST", {"title": "T12驳回测试", "processDefinitionKey": "T12_PU_ORDER", "proposer": "admin"}, token=finance)
t2 = (r.get("data") or {}).get("id")
check("finance create task 200 (wf:task:add)", st == 200, r)
st, r = call(f"/api/v1/erp/wf/tasks/{t2}/actions/reject", "POST", token=finance)
check("finance reject task -> REJECTED", st == 200 and (r.get("data") or {}).get("act_status") == "REJECTED", r)
st, r = call(f"/api/v1/erp/wf/tasks/{t2}/actions/approve", "POST", token=finance)
check("rejected task cannot be approved -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/wf/tasks/{t1}", "DELETE", token=admin)
st2, _ = call(f"/api/v1/erp/wf/tasks/{t1}", "DELETE", token=admin)
check("task delete 200 then delete again 404", st == 200 and st2 == 404, (st, st2))
call(f"/api/v1/erp/wf/tasks/{t2}", "DELETE", token=admin)
call(f"/api/v1/erp/wf/flows/{flow_id}", "DELETE", token=admin)

# ============ ② MES 质量检验（IQC） ============
print("== MES 质量检验：来料检验 IQC ==")
iqc_body = {"materialId": "1", "vendorId": "1", "quantity": "10", "sampleQty": "2", "defectQty": "0", "inspectResult": "PASS", "inspectorName": "张工", "inspectTime": "2026-12-19", "remark": "T12来料检验"}
st, r = call("/api/v1/erp/qc/iqcs", "POST", iqc_body, token=keeper)
d = r.get("data") or {}
q1 = d.get("iqc_id")
check("iqc create 200 (no IQC no., PENDING)", st == 200 and str(d.get("iqc_no", "")).startswith("IQC") and d.get("status") == "PENDING", r)
check("iqc lookup fills material_code/material_name/vendor_name", bool(d.get("material_code")) and bool(d.get("material_name")) and bool(d.get("vendor_name")), d)
st, r = call(f"/api/v1/erp/qc/iqcs/{q1}/actions/pass", "POST", token=keeper)
check("iqc pass -> PASS", st == 200 and (r.get("data") or {}).get("status") == "PASS", r)
st, r = call(f"/api/v1/erp/qc/iqcs/{q1}/actions/fail", "POST", token=keeper)
check("iqc fail after PASS -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/qc/iqcs/{q1}", "PUT", iqc_body, token=keeper)
check("iqc update after PASS -> 400 locked", st == 400, (st, err(r)))
st, r = call("/api/v1/erp/qc/iqcs", "POST", {**iqc_body, "defectQty": "3", "inspectResult": "FAIL", "remark": "T12不合格"}, token=keeper)
q2 = (r.get("data") or {}).get("iqc_id")
st, r = call(f"/api/v1/erp/qc/iqcs/{q2}/actions/fail", "POST", token=keeper)
check("iqc fail -> FAIL", st == 200 and (r.get("data") or {}).get("status") == "FAIL", r)
st, r = call("/api/v1/erp/qc/iqcs?page=1&pageSize=50&keyword=T12", token=keeper)
check("iqc list keyword filter contains both", st == 200 and {q1, q2} <= {x.get("iqc_id") for x in (r.get("data") or {}).get("items", [])}, r)
st, r = call("/api/v1/erp/qc/iqcs?page=1&pageSize=50&status=FAIL", token=keeper)
check("iqc list status=FAIL contains q2 only", st == 200 and any(x.get("iqc_id") == q2 for x in (r.get("data") or {}).get("items", [])) and all(x.get("iqc_id") != q1 for x in (r.get("data") or {}).get("items", [])), r)
st, r = call("/api/v1/erp/qc/iqcs", "POST", {**iqc_body, "materialId": "999999999"}, token=keeper)
check("iqc invalid material lookup -> 400", st == 400, (st, err(r)))
st, r = call("/api/v1/erp/qc/iqcs", token=finance)
check("finance read qc 403", st == 403, st)
st, r = call("/api/v1/erp/qc/iqcs", "POST", iqc_body, token=buyer)
check("buyer create qc 403", st == 403, st)
st, r = call(f"/api/v1/erp/qc/iqcs/{q1}", "DELETE", token=keeper)
check("iqc (PASS) delete -> 400 locked", st == 400, (st, err(r)))
st, r = call("/api/v1/erp/qc/iqcs", "POST", {**iqc_body, "remark": "T12待删除"}, token=keeper)
q3 = (r.get("data") or {}).get("iqc_id")
st, r = call(f"/api/v1/erp/qc/iqcs/{q3}", "DELETE", token=keeper)
st2, _ = call(f"/api/v1/erp/qc/iqcs/{q3}", "GET", token=keeper)
check("iqc (PENDING) delete 200 then get 404", st == 200 and st2 == 404, (st, st2))

# ============ ③ 设备台账 ============
print("== 设备台账 eq_equipment ==")
eq_body = {"equipmentCode": "T12-EQ-001", "equipmentName": "数控车床", "equipmentType": "CNC", "model": "CK6140", "manufacturer": "沈阳机床", "location": "A车间", "workcenterCode": "WC-01", "purchaseDate": "2025-03-01", "warrantyDate": "2028-03-01"}
st, r = call("/api/v1/erp/eq/equipments", "POST", eq_body, token=keeper)
d = r.get("data") or {}
e1 = d.get("equipment_id")
check("equipment create 200 -> status ACTIVE", st == 200 and d.get("status") == "ACTIVE" and d.get("equipment_code") == "T12-EQ-001", r)
st, r = call("/api/v1/erp/eq/equipments?page=1&pageSize=50&keyword=T12-EQ-001", token=keeper)
check("equipment list keyword finds it", st == 200 and any(x.get("equipment_id") == e1 for x in (r.get("data") or {}).get("items", [])), r)
st, r = call("/api/v1/erp/eq/equipments", "POST", {k: v for k, v in eq_body.items() if k != "equipmentName"}, token=keeper, lang="zh")
check("equipment create missing name -> 400 required", st == 400 and "必填" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/eq/equipments", token=finance)
check("finance read equipment 403", st == 403, st)
st, r = call(f"/api/v1/erp/eq/equipments/{e1}", "DELETE", token=keeper)
st2, _ = call(f"/api/v1/erp/eq/equipments/{e1}", "GET", token=keeper)
check("equipment delete 200 then get 404", st == 200 and st2 == 404, (st, st2))

# ============ ④ IoT 设备 ============
print("== IoT 设备 iot_device ==")
st, r = call("/api/v1/erp/iot/devices", "POST", {"deviceCode": "T12-IOT-001", "deviceName": "温湿度传感器", "productId": "1", "productName": "传感器", "protocolType": "MQTT", "connectionStatus": "ONLINE", "ipAddress": "10.0.0.5", "firmwareVersion": "1.0.1", "location": "A车间", "remark": "T12"}, token=admin)
d = r.get("data") or {}
i1 = d.get("device_id")
check("iot device create 200", st == 200 and d.get("device_code") == "T12-IOT-001" and d.get("connection_status") == "ONLINE", r)
st, r = call(f"/api/v1/erp/iot/devices/{i1}", "PUT", {"deviceCode": "T12-IOT-001", "deviceName": "温湿度传感器(改)", "productId": "1", "productName": "传感器", "protocolType": "MQTT", "connectionStatus": "OFFLINE", "ipAddress": "10.0.0.5", "firmwareVersion": "1.0.1", "location": "A车间", "remark": "T12"}, token=admin)
check("iot device update 200", st == 200 and (r.get("data") or {}).get("device_name") == "温湿度传感器(改)" and (r.get("data") or {}).get("connection_status") == "OFFLINE", r)
st, r = call("/api/v1/erp/iot/devices", token=finance)
check("finance read iot 403", st == 403, st)
st, r = call(f"/api/v1/erp/iot/devices/{i1}", "DELETE", token=admin)
st2, _ = call(f"/api/v1/erp/iot/devices/{i1}", "GET", token=admin)
check("iot device delete 200 then get 404", st == 200 and st2 == 404, (st, st2))

# ============ ⑤ AI 知识库文档 ============
print("== AI 知识库文档 ai_knowledge_document ==")
st, r = call("/api/v1/erp/ai/knowledge-docs", "POST", {"knowledgeId": "1", "fileName": "T12设备手册.pdf", "filePath": "/docs/manual.pdf", "fileSize": "1024", "chunkCount": "12", "errorMessage": ""}, token=admin)
d = r.get("data") or {}
a1 = d.get("id")
check("ai doc create 200 (pk id, fields echoed)", st == 200 and a1 is not None and d.get("file_name") == "T12设备手册.pdf" and int(d.get("chunk_count") or 0) == 12, r)
st, r = call("/api/v1/erp/ai/knowledge-docs?page=1&pageSize=50&keyword=" + urllib.parse.quote("T12设备手册"), token=admin)
check("ai doc list keyword finds it", st == 200 and any(x.get("id") == a1 for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/ai/knowledge-docs/{a1}", "PUT", {"knowledgeId": "1", "fileName": "T12设备手册v2.pdf", "chunkCount": "20"}, token=admin)
check("ai doc update 200", st == 200 and (r.get("data") or {}).get("file_name") == "T12设备手册v2.pdf", r)
st, r = call(f"/api/v1/erp/ai/knowledge-docs/{a1}", "DELETE", token=admin)
st2, _ = call(f"/api/v1/erp/ai/knowledge-docs/{a1}", "GET", token=admin)
check("ai doc delete 200 then get 404", st == 200 and st2 == 404, (st, st2))

# ============ ⑥ 站内消息 ============
print("== 站内消息 im_message ==")
st, r = call("/api/v1/erp/im/messages", "POST", {"fromUserId": "1", "toUserId": "2", "content": "T12你好，审批已通过", "msgType": "TEXT", "isRead": "N"}, token=admin)
d = r.get("data") or {}
m1 = d.get("message_id")
check("im message create 200", st == 200 and m1 is not None and d.get("content") == "T12你好，审批已通过", r)
st, r = call(f"/api/v1/erp/im/messages/{m1}", "PUT", {"fromUserId": "1", "toUserId": "2", "content": "T12已读", "msgType": "TEXT", "isRead": "Y"}, token=admin)
check("im message update 200 (is_read Y)", st == 200 and (r.get("data") or {}).get("is_read") == "Y", r)
st, r = call("/api/v1/erp/im/messages?page=1&pageSize=50&keyword=T12", token=admin)
check("im message list keyword finds it", st == 200 and any(x.get("message_id") == m1 for x in (r.get("data") or {}).get("items", [])), r)
st, r = call("/api/v1/erp/im/messages", token=finance)
check("finance read messages 403", st == 403, st)
st, r = call(f"/api/v1/erp/im/messages/{m1}", "DELETE", token=admin)
st2, _ = call(f"/api/v1/erp/im/messages/{m1}", "GET", token=admin)
check("im message delete 200 then get 404", st == 200 and st2 == 404, (st, st2))

# ============ ⑦ 支付订单（模拟支付网关） ============
print("== 支付订单 pay_order ==")
pay_body = {"bizType": "ORDER", "bizId": "1", "clientId": "1", "totalAmount": "199.5", "actualAmount": "199.5", "orderContent": "T12模拟支付", "payType": "MOCK"}
st, r = call("/api/v1/erp/pay/orders", "POST", pay_body, token=finance)
d = r.get("data") or {}
p1 = d.get("order_id")
check("pay order create 200 (PAY no. auto, UNPAID)", st == 200 and str(d.get("order_number", "")).startswith("PAY") and d.get("order_status") == "UNPAID", r)
st, r = call(f"/api/v1/erp/pay/orders/{p1}/actions/pay", "POST", token=finance)
d = r.get("data") or {}
check("pay order pay -> PAID with pay_time stamped", st == 200 and d.get("order_status") == "PAID" and bool(d.get("pay_time")), r)
st, r = call(f"/api/v1/erp/pay/orders/{p1}/actions/cancel", "POST", token=finance)
check("pay order cancel after PAID -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/pay/orders/{p1}", "PUT", pay_body, token=finance)
check("pay order update after PAID -> 400 locked", st == 400, (st, err(r)))
st, r = call("/api/v1/erp/pay/orders", "POST", pay_body, token=finance)
p2 = (r.get("data") or {}).get("order_id")
st, r = call(f"/api/v1/erp/pay/orders/{p2}/actions/cancel", "POST", token=finance)
check("pay order cancel -> CANCELLED", st == 200 and (r.get("data") or {}).get("order_status") == "CANCELLED", r)
st, r = call(f"/api/v1/erp/pay/orders/{p2}/actions/pay", "POST", token=finance)
check("pay cancelled order -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/pay/orders/{p2}", "DELETE", token=finance)
check("pay order (CANCELLED) delete -> 400 locked", st == 400, (st, err(r)))
st, r = call("/api/v1/erp/pay/orders", "POST", pay_body, token=finance)
p3 = (r.get("data") or {}).get("order_id")
st, r = call(f"/api/v1/erp/pay/orders/{p3}", "DELETE", token=finance)
st2, _ = call(f"/api/v1/erp/pay/orders/{p3}", "GET", token=finance)
check("pay order (UNPAID) delete 200 then get 404", st == 200 and st2 == 404, (st, st2))
st, r = call("/api/v1/erp/pay/orders", token=keeper)
check("keeper read pay orders 403", st == 403, st)

# ============ ⑧ 成本核算 ============
print("== 成本核算 cost_summary ==")
st, r = call("/api/v1/erp/cost/summary", token=admin)
d = r.get("data") or {}
items = d.get("items") or []
check("cost summary 200 with stock items", st == 200 and len(items) > 0 and all(x.get("avg_cost") is not None for x in items), (st, len(items)))
check("cost summary totals positive & consistent (sum amount == totalAmount)",
      float(d.get("totalQuantity") or 0) > 0 and float(d.get("totalAmount") or 0) > 0 and near(sum(float(x.get("amount") or 0) for x in items), d.get("totalAmount"), 0.01), (d.get("totalQuantity"), d.get("totalAmount")))
check("cost summary productionIssueCost is numeric", d.get("productionIssueCost") is not None and float(d.get("productionIssueCost") or 0) >= 0, d.get("productionIssueCost"))
st, r = call("/api/v1/erp/cost/summary", token=finance)
check("finance can read cost summary 200", st == 200, st)
st, r = call("/api/v1/erp/cost/summary", token=keeper)
check("keeper read cost summary 403", st == 403, st)
st, r = call("/api/v1/erp/cost/summary", token=buyer)
check("buyer read cost summary 403", st == 403, st)

# ============ ⑨ 排程求解 ============
print("== 排程求解 solve_schedule ==")
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", {"planName": "T12排程计划", "workshopName": "一号车间", "startDate": "2026-12-22", "horizonDays": "30", "strategy": "GREEDY", "remark": "T12"}, token=admin)
d = r.get("data") or {}
pl1 = d.get("plan_id")
check("schedule plan create 200 -> DRAFT", st == 200 and d.get("status") == "DRAFT" and str(d.get("plan_no", "")).startswith("SP"), r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pl1}/actions/solve", "POST", token=admin)
d = r.get("data") or {}
check("schedule plan solve -> CONFIRMED with stats", st == 200 and d.get("status") == "CONFIRMED" and int(d.get("task_count") or 0) > 0 and int(d.get("wo_count") or 0) == int(d.get("task_count") or 0) and float(d.get("total_hours") or 0) > 0 and bool(d.get("makespan_date")), r)
n_tasks = int(d.get("task_count") or 0)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pl1}/tasks", token=admin)
tasks = (r.get("data") or {}).get("items") or []
check("schedule tasks list length == task_count", st == 200 and len(tasks) == n_tasks and n_tasks > 0, (st, len(tasks), n_tasks))
check("schedule tasks seq 1..n & workshop resource & process hours", [t.get("seq_num") for t in tasks] == list(range(1, n_tasks + 1)) and all(t.get("resource_name") == "一号车间" and float(t.get("process_hours") or 0) > 0 for t in tasks), tasks[:1])
check("schedule first task starts at plan start_date 08:00", bool(tasks) and str(tasks[0].get("start_time", "")).startswith("2026-12-22T08:00:00") and str(tasks[0].get("end_time", "")) > str(tasks[0].get("start_time", "")), tasks[0] if tasks else "")
check("schedule tasks are serial (next start >= prev end)", all(str(tasks[i].get("start_time")) >= str(tasks[i - 1].get("end_time")) for i in range(1, len(tasks))), "")
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pl1}/actions/solve", "POST", token=admin)
check("schedule plan solve twice -> 400 (CONFIRMED)", st == 400, st)
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", {"planName": "T12排程计划-班组", "workshopName": "二号车间", "startDate": "2026-12-23", "horizonDays": "15", "strategy": "GREEDY"}, token=keeper)
pl2 = (r.get("data") or {}).get("plan_id")
check("keeper create schedule plan 200", st == 200 and pl2 is not None, r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pl2}/actions/solve", "POST", token=keeper)
check("keeper solve schedule plan (button prd:schedule:solve) -> CONFIRMED", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED" and int((r.get("data") or {}).get("task_count") or 0) > 0, r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pl2}/tasks", token=keeper)
kt = (r.get("data") or {}).get("items") or []
check("keeper plan tasks resource_name = 二号车间 & start 2026-12-23", len(kt) > 0 and kt[0].get("resource_name") == "二号车间" and str(kt[0].get("start_time", "")).startswith("2026-12-23T08:00:00"), kt[:1])
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pl2}/tasks", token=buyer)
check("buyer read schedule tasks 403", st == 403, st)

# ============ ⑩ 菜单、权限与六语言 ============
print("== 菜单、权限与六语言 ==")
st, rf = call("/getRouters", token=finance, lang="zh")
ftxt = json.dumps(rf.get("data"), ensure_ascii=False)
check("finance routers include 工作流中心 / 成本核算 / 支付订单", all(x in ftxt for x in ["工作流中心", "成本核算", "支付订单"]), ftxt[:120])
check("finance routers exclude 质量检验 / 设备台账 / IoT / AI 知识库 / 站内消息", all(x not in ftxt for x in ["质量检验", "设备台账", "物联网设备", "AI 知识库", "站内消息"]), "")
st, rk = call("/getRouters", token=keeper, lang="zh")
ktxt = json.dumps(rk.get("data"), ensure_ascii=False)
check("keeper routers include 质量检验 / 设备台账 / 排程计划", all(x in ktxt for x in ["质量检验", "设备台账", "排程计划"]), ktxt[:120])
check("keeper routers exclude 工作流中心 / 成本核算 / 支付订单", all(x not in ktxt for x in ["工作流中心", "成本核算", "支付订单"]), "")
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
atxt = json.dumps(data, ensure_ascii=False)
check("admin routers localized en (Workflow Center / Quality Inspection / Cost Accounting / Payment Orders / Equipment)", all(x in atxt for x in ["Workflow Center", "Quality Inspection", "Cost Accounting", "Payment Orders", "Equipment"]), atxt[:160])
st, rzh = call("/getRouters", token=admin, lang="zh")
check("admin routers zh include 工作流中心 / 质量检验 / 设备台账 / 成本核算 / 支付订单 / 物联网设备 / AI 知识库 / 站内消息", all(x in json.dumps(rzh.get("data"), ensure_ascii=False) for x in ["工作流中心", "质量检验", "设备台账", "成本核算", "支付订单", "物联网设备", "AI 知识库", "站内消息"]), "")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column>=293", ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293, {k: v.get("keys") for k, v in ns.items()})
st, se = call("/api/v1/i18n/entries?namespace=status&locale=zh-CN")
ent = ((se.get("data") or {}).get("entries") or {})
check("status entries include task/iqc/pay labels (zh)", all(k in ent for k in ["task.PENDING", "task.APPROVED", "task.REJECTED", "iqc.PENDING", "iqc.PASS", "iqc.FAIL", "pay.UNPAID", "pay.PAID", "pay.CANCELLED"]), sorted(ent.keys())[-6:])
st, me = call("/api/v1/i18n/entries?namespace=menu&locale=en-US")
ment = ((me.get("data") or {}).get("entries") or {})
check("menu entries en include Day7 pages & buttons (416/745/752/753/775/804)", ment.get("416") == "Workflow Center" and ment.get("745") == "Cost Accounting" and ment.get("752") == "Quality Inspection" and ment.get("753") == "Equipment" and ment.get("775") == "New Flow" and ment.get("804") == "Solve Schedule", {k: ment.get(k) for k in ["416", "745", "752", "753", "775", "804"]})

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
