#!/usr/bin/env python3
"""hede_ERP Day 11 接口验证（剩余模块逐项补齐）：
BPMN 引擎（多节点/条件分支/会签/挂起/终止）、MES 扩展（IPQC/OQC/设备点检/安灯/OEE/SPC/追溯）、
标准成本差异、APS 甘特与能力日历、IoT（物模型/告警规则/评估/固件/视频）、AI 分段/向量检索/Agent、
IM 群聊与长轮询实时推送、支付渠道/网关/部分退款/对账、园区站点、报表模板/设计器预览、
事件队列、部署安全自检、字段级权限全局中间件、MRP 替代料自动参与、报工/领料驱动工单状态。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~021，已导入迁移数据）。
用法：python3 backend/tools/phase16_test.py
"""
import json
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
TODAY = time.strftime("%Y-%m-%d", time.gmtime())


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
        print("  FAIL ", name, str(detail)[:260])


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
finance = login("finance")
keeper = login("keeper")
buyer = login("buyer")
t2admin = login("t2admin", tenant="100001")

# ==================== ① 词条/菜单 ====================
print("== 词条与菜单 ==")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: >=1048 keys / >=6288 entries x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and d.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("entriesTotal"), d.get("missing")))
check("i18n coverage: menu>=417 / status 171 / table>=114 / column>=293",
      ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293,
      {k: v.get("keys") for k, v in ns.items()})
st, se = call("/api/v1/i18n/entries?namespace=status&locale=en-US")
sent = ((se.get("data") or {}).get("entries") or {})
check("status entries include oqc.* / andon.* / inspection.* en", sent.get("oqc.PENDING") == "Pending" and sent.get("andon.OPEN") == "Open" and sent.get("inspection.DONE") == "Done", {k: sent.get(k) for k in ["oqc.PENDING", "andon.OPEN", "inspection.DONE"]})
st, ra = call("/getRouters", token=admin, lang="zh")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
zt = json.dumps(data, ensure_ascii=False)
check("admin routers 47 groups / 748 pages with Day 11 pages", st == 200 and len(data) == 47 and leaf == 748 and all(x in zt for x in ["流程引擎", "即时通讯", "园区与站点", "过程检验", "出货检验", "设备点检", "安灯管理", "MES 分析"]), (len(data), leaf))

# ==================== ② BPMN 引擎 ====================
print("== BPMN 流程引擎 ==")
graph = {
    "nodes": [
        {"id": "start", "type": "start", "name": "开始"},
        {"id": "gw", "type": "exclusiveGateway", "name": "金额判断"},
        {"id": "approve", "type": "userTask", "name": "经理审批", "assigneeRole": "admin"},
        {"id": "countersign", "type": "userTask", "name": "财务仓管会签", "countersign": True, "assigneeRoles": ["finance", "admin"]},
        {"id": "end", "type": "end", "name": "结束"},
    ],
    "edges": [
        {"source": "start", "target": "gw"},
        {"source": "gw", "target": "approve", "condition": "amount >= 1000"},
        {"source": "gw", "target": "countersign", "condition": "amount < 1000"},
        {"source": "approve", "target": "countersign"},
        {"source": "countersign", "target": "end"},
    ],
}
def_key = "t16_flow_" + SUF
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": def_key, "name": "T16 采购审批流", "bpmnJson": json.dumps(graph, ensure_ascii=False)}, token=admin)
defn = r.get("data") or {}
def_id = defn.get("def_id")
check("deploy BPMN definition v1 with start node", st == 200 and def_id and defn.get("version") == 1 and defn.get("startNodeId") == "start" and (defn.get("bpmn") or {}).get("nodes"), r)
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": def_key, "name": "T16 采购审批流 V2", "bpmnJson": json.dumps(graph)}, token=admin)
check("redeploy same key -> version 2", st == 200 and (r.get("data") or {}).get("version") == 2, r)
st, r = call("/api/v1/erp/wf/bpmn/definitions", "POST", {"defKey": "bad_" + SUF, "name": "Bad", "bpmnJson": json.dumps({"nodes": [{"id": "a", "type": "userTask"}], "edges": []})}, token=admin)
check("deploy without start node -> 400", st == 400, st)
st, r = call("/api/v1/erp/wf/bpmn/definitions", token=buyer)
check("buyer list BPMN definitions -> 403", st == 403, st)
st, r = call(f"/api/v1/erp/wf/bpmn/definitions/{def_id}/actions/suspend", "POST", {}, token=admin)
check("suspend definition -> SUSPENDED", st == 200 and (r.get("data") or {}).get("status") == "SUSPENDED", r)

# Case A: amount 1500 -> approve -> countersign (2 tasks) -> complete -> end
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defId": str(def_id), "businessKey": "T16-A-" + SUF, "variables": {"amount": 1500}}, token=admin)
check("suspended definition cannot start -> 404", st == 404, st)
call(f"/api/v1/erp/wf/bpmn/definitions/{def_id}/actions/activate", "POST", {}, token=admin)
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defKey": def_key, "businessKey": "T16-A-" + SUF, "variables": {"amount": 1500}}, token=admin)
inst_a = r.get("data") or {}
ia = inst_a.get("instance_id")
tasks_a = inst_a.get("tasks") or []
check("start amount=1500 -> condition branch to approve task (1 pending)", st == 200 and ia and inst_a.get("status") == "RUNNING" and inst_a.get("current_node_id") == "approve" and len(tasks_a) == 1 and tasks_a[0].get("task_name") == "经理审批", inst_a)
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{tasks_a[0]['task_id']}/actions/complete", "POST", {"decision": "APPROVE", "comment": "同意"}, token=admin)
res = (r.get("data") or {}).get("instance") or {}
cs_tasks = [x for x in (res.get("tasks") or []) if x.get("node_id") == "countersign"]
check("approve -> countersign creates 2 pending tasks", st == 200 and len(cs_tasks) == 2 and len([x for x in cs_tasks if x.get("status") == "PENDING"]) == 2, res.get("tasks"))
first_cs = [x for x in cs_tasks if x.get("status") == "PENDING"][0]
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{first_cs['task_id']}/actions/complete", "POST", {"decision": "APPROVE"}, token=finance)
check("complete first countersign -> waiting with 1 pending", st == 200 and (r.get("data") or {}).get("status") == "WAITING" and (r.get("data") or {}).get("countersignPending") == 1, r)
second_cs = [x for x in cs_tasks if x.get("status") == "PENDING" and x.get("task_id") != first_cs.get("task_id")][0]
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{second_cs['task_id']}/actions/complete", "POST", {"decision": "APPROVE"}, token=admin)
res2 = (r.get("data") or {}).get("instance") or {}
check("complete second countersign -> instance COMPLETED", st == 200 and res2.get("status") == "COMPLETED" and res2.get("end_time"), res2)

# Case B: amount 500 -> countersign -> reject terminates and cancels pending tasks
st, r = call("/api/v1/erp/wf/bpmn/instances", "POST", {"defId": str(def_id), "businessKey": "T16-B-" + SUF, "variables": {"amount": 500}}, token=admin)
inst_b = r.get("data") or {}
ib = inst_b.get("instance_id")
b_tasks = [x for x in (inst_b.get("tasks") or []) if x.get("status") == "PENDING"]
check("start amount=500 -> condition branch to countersign (2 tasks)", st == 200 and inst_b.get("current_node_id") == "countersign" and len(b_tasks) == 2, inst_b)
st, r = call(f"/api/v1/erp/wf/bpmn/tasks/{b_tasks[0]['task_id']}/actions/complete", "POST", {"decision": "REJECT"}, token=finance)
resb = (r.get("data") or {}).get("instance") or {}
check("reject with no reject edge -> instance TERMINATED & pending tasks cancelled", st == 200 and resb.get("status") == "TERMINATED" and all(x.get("status") != "PENDING" for x in (resb.get("tasks") or [])), resb.get("status"))
st, r = call("/api/v1/erp/wf/bpmn/instances?page=1&pageSize=10&keyword=T16-", token=admin)
check("instance list filter keyword T16", st == 200 and any(x.get("instance_id") == ia for x in (r.get("data") or {}).get("items", [])), r)
st, r = call("/api/v1/erp/wf/bpmn/tasks?page=1&pageSize=20&status=PENDING", token=admin)
check("task list pending after flows -> 0 pending for T16 instances", st == 200 and all(x.get("business_key", "").find("T16-") < 0 for x in (r.get("data") or {}).get("items", [])), r)

# ==================== ③ MES 扩展 ====================
print("== MES 扩展（IPQC / OQC / 点检 / 安灯 / OEE / SPC / 追溯） ==")
st, r = call("/api/v1/erp/qc/ipqc", "POST", {"mesWoId": "1", "woNo": "T16-WO", "materialId": "1", "processName": "OP10", "inspectionQty": "100", "sampleQty": "10", "defectQty": "1", "inspectorName": "T16检验员"}, token=keeper)
ipqc = r.get("data") or {}
check("IPQC create -> PENDING with IPQC no", st == 200 and str(ipqc.get("ipqc_no", "")).startswith("IPQC") and ipqc.get("status") == "PENDING", r)
st, r = call(f"/api/v1/erp/qc/ipqc/{ipqc.get('ipqc_id')}/actions/pass", "POST", {}, token=keeper)
check("IPQC pass -> PASS", st == 200 and (r.get("data") or {}).get("status") == "PASS", r)
st, r = call("/api/v1/erp/qc/ipqc", "POST", {"mesWoId": "1", "materialId": "1", "inspectionQty": "100", "sampleQty": "50", "defectQty": "10", "inspectorName": "T16检验员"}, token=keeper)
ipqc2 = r.get("data") or {}
st, r = call(f"/api/v1/erp/qc/ipqc/{ipqc2.get('ipqc_id')}/actions/fail", "POST", {}, token=keeper)
check("IPQC fail -> FAIL", st == 200 and (r.get("data") or {}).get("status") == "FAIL", r)

st, r = call("/api/v1/erp/qc/oqc", "POST", {"materialId": "1", "quantity": "20", "sampleQty": "5", "inspectorName": "T16出货检"}, token=keeper)
oqc = r.get("data") or {}
check("OQC create -> PENDING with OQC no", st == 200 and str(oqc.get("oqc_no", "")).startswith("OQC") and oqc.get("status") == "PENDING", r)
st, r = call(f"/api/v1/erp/qc/oqc/{oqc.get('oqc_id')}/actions/pass", "POST", {}, token=keeper)
check("OQC pass -> PASS", st == 200 and (r.get("data") or {}).get("status") == "PASS", r)

st, r = call("/api/v1/erp/eq/inspections", "POST", {"equipmentCode": "EQ-T16", "equipmentName": "T16冲床", "inspectionType": "CHECK", "planDate": TODAY, "inspectorName": "张工"}, token=keeper)
insp = r.get("data") or {}
check("equipment inspection create -> PLANNED with EQI no", st == 200 and str(insp.get("inspection_no", "")).startswith("EQI") and insp.get("status") == "PLANNED", r)
st, r = call(f"/api/v1/erp/eq/inspections/{insp.get('inspection_id')}/actions/complete", "POST", {}, token=keeper)
check("equipment inspection complete -> DONE", st == 200 and (r.get("data") or {}).get("status") == "DONE", r)

st, r = call("/api/v1/erp/mes/andon", "POST", {"workshopName": "T16车间", "equipmentName": "T16冲床", "andonType": "EQUIPMENT", "priority": "HIGH", "description": "T16停机异常", "reportedBy": "李工"}, token=keeper)
andon = r.get("data") or {}
check("andon create -> OPEN with AND no", st == 200 and str(andon.get("andon_no", "")).startswith("AND") and andon.get("status") == "OPEN", r)
st, r = call(f"/api/v1/erp/mes/andon/{andon.get('andon_id')}/actions/close", "POST", {}, token=keeper)
check("andon close -> CLOSED with end_time", st == 200 and (r.get("data") or {}).get("status") == "CLOSED" and (r.get("data") or {}).get("end_time"), r)

st, r = call("/api/v1/erp/mes/analysis/oee", token=keeper)
oee = r.get("data") or {}
ov = oee.get("overall") or {}
check("OEE 200 with overall rates in [0,1] & workshop rows", st == 200 and len(oee.get("items") or []) >= 1 and all(0 <= float(ov.get(k) or 0) <= 1 for k in ["availability", "performance", "quality", "oee"]) and float(ov.get("oee") or 0) > 0, ov)
st, r = call("/api/v1/erp/mes/analysis/spc?limit=20", token=keeper)
spc = r.get("data") or {}
check("SPC 200 computed from IPQC samples (mean/sigma/cp/cpk/points)", st == 200 and spc.get("sampleCount", 0) >= 2 and float(spc.get("mean") or 0) > 0 and len(spc.get("points") or []) >= 2 and "cpk" in spc, {k: spc.get(k) for k in ["sampleCount", "mean", "sigma", "cp", "cpk"]})
st, r = call("/api/v1/erp/mes/analysis/trace?materialCode=1", token=keeper)
tr = r.get("data") or {}
check("trace by materialCode returns stock transactions", st == 200 and len(tr.get("stockTx") or []) >= 1, len(tr.get("stockTx") or []))
st, r = call("/api/v1/erp/mes/analysis/trace?snCode=NONEXIST-" + SUF, token=keeper)
check("trace unknown serial returns empty serials", st == 200 and len((r.get("data") or {}).get("serials") or []) == 0, r)

# ==================== ④ 标准成本差异 ====================
print("== 标准成本差异 ==")
inv = {"supplierInvoiceNo": "T16-INV-" + SUF, "invoiceType": "VAT", "vendorId": "1", "invoiceDate": TODAY, "currency": "CNY",
       "lines": [{"materialId": "1", "quantity": "2", "unitPrice": "50", "taxRate": "13"}]}
st, r = call("/api/v1/erp/pu/invoices", "POST", inv, token=buyer)
check("create purchase invoice for variance (unit price 50)", st == 200, r)
st, r = call("/api/v1/erp/cost/standard-variance", token=admin)
var_data = r.get("data") or {}
items = var_data.get("items") or []
m1 = next((x for x in items if str(x.get("material_id")) == "1"), None)
exp_var = float(m1.get("actual_cost") or 0) - float(m1.get("standard_cost") or 0) if m1 else 0
exp_rate = (exp_var / float(m1.get("standard_cost") or 1) * 100) if m1 else 0
check("variance endpoint computes actual - standard & variance rate for material 1", st == 200 and m1 is not None and float(m1.get("standard_cost") or 0) > 0 and float(m1.get("purchase_lines") or 0) >= 1 and near(m1.get("variance_unit"), exp_var) and near(m1.get("variance_rate"), exp_rate), m1)
check("variance summary fields", "materialCount" in (var_data.get("summary") or {}) and "unfavorableCount" in (var_data.get("summary") or {}), var_data.get("summary"))

# ==================== ⑤ APS 甘特 / 能力日历 ====================
print("== APS 甘特 / 能力日历 ==")
st, r = call("/api/v1/erp/prd/schedule-plans", "POST", {"planName": "T16排程计划-" + SUF, "workshopName": "冲压车间", "startDate": TODAY, "horizonDays": "7", "strategy": "ORDER_DATE", "woCount": "0", "taskCount": "0", "totalHours": "0"}, token=keeper)
plan = r.get("data") or {}
pid = plan.get("plan_id")
check("create schedule plan 200", st == 200 and pid is not None, r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pid}/actions/solve", "POST", {}, token=keeper)
check("solve schedule plan 200", st == 200, r)
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pid}/gantt", token=keeper)
g = r.get("data") or {}
check("gantt 200 with plan/tasks/lanes arrays", st == 200 and (g.get("plan") or {}).get("plan_id") == pid and isinstance(g.get("tasks"), list) and isinstance(g.get("lanes"), list), list(g.keys()))
st, r = call(f"/api/v1/erp/prd/schedule-plans/{pid}/capacity?days=7", token=keeper)
cap = r.get("data") or {}
check("capacity calendar 200 with 7 days items & capacity/load/utilization", st == 200 and len(cap.get("items") or []) == 7 and all("capacity_hours" in x and "load_hours" in x and "utilization" in x for x in cap.get("items") or []), cap.get("items", [])[:1])
st, r = call("/api/v1/erp/prd/schedule-plans/999999999/gantt", token=keeper)
check("gantt unknown plan -> 404", st == 404, st)

# ==================== ⑥ IoT 平台 ====================
print("== IoT 平台 ==")
st, r = call("/api/v1/erp/iot/product-models", "POST", {"productKey": "T16-DEV-" + SUF, "modelName": "T16 温湿度传感器", "modelVersion": "1.0", "propertiesJson": "[{\"key\":\"temperature\"}]"}, token=admin)
model = r.get("data") or {}
check("IoT product model create 200", st == 200 and model.get("model_id"), r)
st, r = call("/api/v1/erp/iot/alert-rules", "POST", {"ruleName": "T16高温告警", "productKey": "T16-DEV-" + SUF, "metric": "temperature", "operator": ">", "threshold": "80", "level": "CRITICAL", "notifyChannel": "IN_APP", "enabled": "1"}, token=admin)
rule = r.get("data") or {}
rid_iot = rule.get("rule_id")
check("IoT alert rule create 200", st == 200 and rid_iot, r)
st, r = call(f"/api/v1/erp/iot/alert-rules/{rid_iot}/evaluate", "POST", {"metricValue": "85"}, token=admin)
check("IoT rule evaluate 85 > 80 -> triggered & record stored", st == 200 and (r.get("data") or {}).get("triggered") is True and ((r.get("data") or {}).get("record") or {}).get("level") == "CRITICAL", r)
st, r = call(f"/api/v1/erp/iot/alert-rules/{rid_iot}/evaluate", "POST", {"metricValue": "50"}, token=admin)
check("IoT rule evaluate 50 -> not triggered", st == 200 and (r.get("data") or {}).get("triggered") is False, r)
st, r = call("/api/v1/erp/iot/alert-records?page=1&pageSize=20&keyword=" + urllib.parse.quote("T16高温"), token=admin)
check("IoT alert records list contains triggered record", st == 200 and (r.get("data") or {}).get("total", 0) >= 1, r)
st, r = call("/api/v1/erp/iot/firmwares", "POST", {"firmwareName": "T16固件", "version": "1.0.0", "productKey": "T16-DEV-" + SUF, "fileUrl": "minio://fw/t16.bin"}, token=admin)
fw = r.get("data") or {}
check("IoT firmware create -> DRAFT", st == 200 and fw.get("status") == "DRAFT", r)
st, r = call(f"/api/v1/erp/iot/firmwares/{fw.get('firmware_id')}/actions/release", "POST", {}, token=admin)
check("IoT firmware release -> RELEASED", st == 200 and (r.get("data") or {}).get("status") == "RELEASED", r)
st, r = call("/api/v1/erp/iot/video-channels", "POST", {"channelName": "T16视频通道", "deviceCode": "CAM-T16", "streamUrl": "rtsp://127.0.0.1/t16", "protocol": "RTSP"}, token=admin)
video = r.get("data") or {}
check("IoT video channel create -> OFFLINE", st == 200 and video.get("status") == "OFFLINE", r)
st, r = call("/api/v1/erp/iot/product-models?page=1&pageSize=20&keyword=T16-DEV-" + SUF, token=admin)
check("IoT product models list keyword filter", st == 200 and (r.get("data") or {}).get("total") == 1, r)

# ==================== ⑦ AI 分段 / 向量检索 / Agent ====================
print("== AI 平台 ==")
doc_id = int(time.time()) % 900000 + 100000
marker = "UNIQUET16" + SUF
content = (marker + "设备巡检规范要求每班次检查冲压机润滑与温度，发现异常立即上报安灯并记录停机时长。") * 4
st, r = call(f"/api/v1/erp/ai/knowledge-docs/{doc_id}/chunks", "POST", {"content": content}, token=admin)
ch = r.get("data") or {}
check("AI document chunking creates >=2 chunks", st == 200 and ch.get("chunkCount", 0) >= 2 and len(ch.get("items") or []) >= 2, ch.get("chunkCount"))
st, r = call(f"/api/v1/erp/ai/knowledge-docs/{doc_id}/chunks", token=admin)
check("AI chunk list returns chunks ordered", st == 200 and len((r.get("data") or {}).get("items") or []) >= 2, r)
st, r = call("/api/v1/erp/ai/vector-search?q=" + urllib.parse.quote(marker + "冲压机润滑温度安灯"), token=admin)
vec = r.get("data") or {}
vit = vec.get("items") or []
check("AI vector search returns ranked chunks with top doc match & score>0", st == 200 and len(vit) >= 1 and str(vit[0].get("doc_id")) == str(doc_id) and float(vit[0].get("score") or 0) > 0, vit[:1])
st, r = call("/api/v1/erp/ai/agents", "POST", {"agentName": "T16助手-" + SUF, "model": "qwen-max", "systemPrompt": "你是ERP运维助手", "toolsJson": "[\"stock_query\"]"}, token=admin)
agent = r.get("data") or {}
check("AI agent create 200", st == 200 and agent.get("agent_id"), r)
st, r = call(f"/api/v1/erp/ai/agents/{agent.get('agent_id')}/run", "POST", {"input": "查询库存"}, token=admin)
run = r.get("data") or {}
check("AI agent run returns output containing agent name & input", st == 200 and "查询库存" in str(run.get("output", "")) and "T16助手" in str(run.get("output", "")), run)
call(f"/api/v1/erp/ai/agents/{agent.get('agent_id')}", "DELETE", token=admin)

# ==================== ⑧ IM 群聊 + 长轮询实时推送 ====================
print("== IM 群聊 / 长轮询推送 ==")
st, r = call("/api/v1/erp/im/chat/groups", "POST", {"groupName": "T16群聊-" + SUF, "memberIds": ["2"]}, token=admin)
group = r.get("data") or {}
gid = group.get("group_id")
check("chat group create 200 with member count 2", st == 200 and gid and int(group.get("member_count") or 0) == 2, r)
st, r = call("/api/v1/erp/im/chat/groups", token=admin)
check("chat group list contains group", st == 200 and any(x.get("group_id") == gid for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/im/chat/groups/{gid}/messages", "POST", {"content": "T16 hello chat", "msgType": "TEXT"}, token=admin)
msg = r.get("data") or {}
check("chat message send 200 with sender_name", st == 200 and msg.get("message_id") and msg.get("content") == "T16 hello chat" and msg.get("sender_name") == "admin", r)
st, r = call(f"/api/v1/erp/im/chat/groups/{gid}/messages?limit=50", token=admin)
msgs = (r.get("data") or {}).get("items") or []
last_id = msgs[-1].get("message_id") if msgs else 0
check("chat message list returns sent message", st == 200 and len(msgs) >= 1 and msgs[-1].get("content") == "T16 hello chat", msgs[-1:])
st, r = call("/api/v1/erp/im/chat/unread?afterId=" + str(last_id), token=admin)
check("chat unread 0 after lastId", st == 200 and (r.get("data") or {}).get("unread") == 0, r)

def push_later():
    time.sleep(0.6)
    call(f"/api/v1/erp/im/chat/groups/{gid}/messages", "POST", {"content": "T16 push message"}, token=admin)

threading.Thread(target=push_later, daemon=True).start()
t0 = time.time()
st, r = call(f"/api/v1/erp/im/chat/poll?groupId={gid}&afterId={last_id}&timeoutSecs=4", token=admin)
elapsed = time.time() - t0
poll_items = (r.get("data") or {}).get("items") or []
check("long-poll receives pushed message in real time (<3s)", st == 200 and len(poll_items) >= 1 and poll_items[-1].get("content") == "T16 push message" and elapsed < 3.5, (elapsed, poll_items))

# ==================== ⑨ 支付渠道 / 网关 / 退款 / 对账 ====================
print("== 支付渠道 / 网关 / 退款 / 对账 ==")
st, r = call("/api/v1/erp/pay/channels", token=finance)
channels = [x.get("code") for x in ((r.get("data") or {}).get("items") or [])]
check("pay channels list includes MOCK/ALIPAY/WECHAT/UNIONPAY/BANK", st == 200 and all(c in channels for c in ["MOCK", "ALIPAY", "WECHAT", "UNIONPAY", "BANK"]), channels)
st, r = call("/api/v1/erp/pay/orders", "POST", {"bizType": "ORDER", "totalAmount": "100", "actualAmount": "100", "orderContent": "T16支付-" + SUF, "payType": "MOCK"}, token=finance)
pay = r.get("data") or {}
pay_id = pay.get("order_id")
check("create pay order 100 UNPAID", st == 200 and pay.get("order_status") == "UNPAID" and pay_id, r)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/gateway", "POST", {"channel": "ALIPAY"}, token=finance)
gw = r.get("data") or {}
check("gateway pay ALIPAY -> PAID with gatewayNo GWALIPAY", st == 200 and gw.get("status") == "PAID" and str(gw.get("gatewayNo", "")).startswith("GWALIPAY"), r)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/gateway", "POST", {"channel": "BOGUS"}, token=finance)
check("gateway invalid channel -> 400", st == 400, st)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/refunds", "POST", {"amount": "30", "reason": "部分退款", "channel": "ALIPAY"}, token=finance)
ref = r.get("data") or {}
refund_id = (ref.get("refund") or {}).get("refund_id")
check("partial refund 30 -> success, order stays PAID, refundedTotal 30", st == 200 and ref.get("orderStatus") == "PAID" and near(ref.get("refundedTotal"), 30) and (ref.get("refund") or {}).get("refund_no"), r)
st, r = call("/api/v1/erp/pay/refunds?page=1&pageSize=20&keyword=" + urllib.parse.quote("部分退款"), token=finance)
check("refund list contains refund record", st == 200 and any(x.get("refund_id") == refund_id for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/refunds", "POST", {"amount": "80", "reason": "超退", "channel": "ALIPAY"}, token=finance, lang="en")
check("refund exceeding refundable -> 400 localized pay.refund_exceeds", st == 400 and "exceeds" in err(r).lower(), (st, err(r)))
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/refunds", "POST", {"amount": "70", "reason": "全额", "channel": "ALIPAY"}, token=finance)
check("refund remaining 70 -> order REFUNDED & refundedTotal 100", st == 200 and (r.get("data") or {}).get("orderStatus") == "REFUNDED" and near((r.get("data") or {}).get("refundedTotal"), 100), r)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/refunds", "POST", {"amount": "1", "reason": "重复"}, token=finance)
check("refund on REFUNDED order -> 400", st == 400, st)
st, r = call("/api/v1/erp/pay/reconcile", token=finance)
rec = r.get("data") or {}
ch_rows = {x.get("channel"): x for x in (rec.get("channels") or [])}
check("pay reconcile aggregates ALIPAY channel & refund total >= 100", st == 200 and int((ch_rows.get("ALIPAY") or {}).get("order_count") or 0) >= 1 and float((rec.get("refunds") or {}).get("refund_amount") or 0) >= 100, rec)
st, r = call(f"/api/v1/erp/pay/orders/{pay_id}/refunds", "POST", {"amount": "1"}, token=keeper)
check("keeper create refund -> 403", st == 403, st)

# ==================== ⑩ 园区与站点 ====================
print("== 园区与站点 ==")
cp_code = "T16CP-" + SUF
st, r = call("/api/v1/erp/base/campus", "POST", {"campusCode": cp_code, "campusName": "T16园区", "address": "郴州", "managerName": "何工"}, token=admin)
campus = r.get("data") or {}
cid = campus.get("campus_id")
check("campus create 200", st == 200 and cid, r)
st, r = call("/api/v1/erp/base/campus", "POST", {"campusCode": cp_code, "campusName": "重复"}, token=admin)
check("campus duplicate code -> 400", st == 400, st)
st, r = call("/api/v1/erp/base/stations", "POST", {"campusId": str(cid), "stationCode": "T16ST-" + SUF, "stationName": "T16一号站", "stationType": "WORKSTATION", "location": "A区"}, token=admin)
station = r.get("data") or {}
sid = station.get("station_id")
check("station create 200", st == 200 and sid, r)
st, r = call("/api/v1/erp/base/stations?keyword=T16ST-" + SUF, token=admin)
sitems = (r.get("data") or {}).get("items") or []
check("station list joins campus_name & filters", st == 200 and len(sitems) == 1 and sitems[0].get("campus_name") == "T16园区", sitems)
st, r = call(f"/api/v1/erp/base/stations/{sid}", "DELETE", token=admin)
st2, r2 = call(f"/api/v1/erp/base/campus/{cid}", "DELETE", token=admin)
check("station & campus delete 200", st == 200 and st2 == 200, (st, st2))
st, r = call(f"/api/v1/erp/base/campus/{cid}", "DELETE", token=admin)
check("delete campus again -> 404", st == 404, st)

# ==================== ⑪ 报表模板 / 设计器 ====================
print("== 报表模板 / 设计器 ==")
st, r = call("/api/v1/erp/rpt/definitions", "POST", {"code": "T16-RPT-" + SUF, "name": "T16发票报表", "kind": "SQL", "draftJson": "SELECT invoice_no, client_name, total_amount FROM so_invoice WHERE status <> 'CANCELLED' ORDER BY invoice_id LIMIT 3"}, token=admin)
report_id = (r.get("data") or {}).get("report_id")
cfg = json.dumps({"title": "T16打印标题", "columns": [{"field": "invoice_no", "label": "发票号"}, {"field": "client_name", "label": "客户"}], "chartType": "bar"}, ensure_ascii=False)
st, r = call("/api/v1/erp/rpt/templates", "POST", {"templateName": "T16打印模板", "reportId": str(report_id), "scene": "PRINT", "configJson": cfg}, token=admin)
tpl = r.get("data") or {}
tpl_id = tpl.get("template_id")
check("report template create 200", st == 200 and tpl_id, r)
st, r = call(f"/api/v1/erp/rpt/templates/{tpl_id}/render", token=admin)
render = r.get("data") or {}
html = render.get("html") or ""
check("template render returns printable HTML with title/table/chart", st == 200 and "T16打印标题" in html and "<table>" in html and "class=\"bar\"" in html and "发票号" in html and render.get("rowCount", 0) >= 1, html[:140])
st, r = call("/api/v1/erp/rpt/designer/preview", "POST", {"reportId": str(report_id), "title": "T16设计预览", "columns": ["invoice_no", "client_name"], "chartType": "bar"}, token=admin)
prev = r.get("data") or {}
check("designer preview returns HTML with title & rows", st == 200 and "T16设计预览" in str(prev.get("html", "")) and prev.get("rowCount", 0) >= 1 and "<table>" in str(prev.get("html", "")), str(prev.get("html", ""))[:120])
st, r = call(f"/api/v1/erp/rpt/templates/{tpl_id}", "DELETE", token=admin)
check("report template delete 200", st == 200, r)
call(f"/api/v1/erp/rpt/definitions/{report_id}", "DELETE", token=admin)

# ==================== ⑫ 事件队列（RocketMQ 轻量替代） ====================
print("== 事件队列 ==")
topic = "T16-TOPIC-" + SUF
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": topic, "tag": "created", "payload": {"k": "v", "n": 1}, "consumerGroup": "cg1"}, token=admin)
ev = r.get("data") or {}
check("event publish -> PENDING", st == 200 and ev.get("message_id") and ev.get("status") == "PENDING", r)
st, r = call("/api/v1/erp/events/consume", "POST", {"topic": topic, "limit": 5}, token=admin)
cons = r.get("data") or {}
check("event consume returns 1 message", st == 200 and cons.get("consumed") == 1 and len(cons.get("items") or []) == 1, r)
st, r = call("/api/v1/erp/events/consume", "POST", {"topic": topic, "limit": 5}, token=admin)
check("event consume again -> 0 (ack after consume)", st == 200 and (r.get("data") or {}).get("consumed") == 0, r)
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": topic, "payload": "retry-me", "maxRetry": "1"}, token=admin)
eid = (r.get("data") or {}).get("message_id")
st1, r1 = call(f"/api/v1/erp/events/{eid}/retry", "POST", {}, token=admin)
st2, r2 = call(f"/api/v1/erp/events/{eid}/retry", "POST", {}, token=admin)
check("event retry beyond max -> DEAD (retryCount 2)", st1 == 200 and st2 == 200 and (r1.get("data") or {}).get("status") == "PENDING" and (r2.get("data") or {}).get("status") == "DEAD" and (r2.get("data") or {}).get("retryCount") == 2, (r1, r2))
st, r = call(f"/api/v1/erp/events/{eid}/ack", "POST", {}, token=admin)
check("event ack -> acked 1", st == 200 and (r.get("data") or {}).get("acked") == 1, r)
st, r = call(f"/api/v1/erp/events/stats?lang=zh", token=admin)
check("event stats lists topic statuses", st == 200 and any(x.get("topic") == topic for x in (r.get("data") or {}).get("items", [])) and (r.get("data") or {}).get("total", 0) >= 2, r)

# ==================== ⑬ 安全自检 / OSS 存储模式 ====================
print("== 部署安全自检 / OSS 存储 ==")
st, r = call("/api/v1/system/security/posture", token=admin)
posture = r.get("data") or {}
keys = [x.get("key") for x in (posture.get("checks") or [])]
check("security posture 200 with 6 checks & score", st == 200 and len(keys) == 6 and all(k in keys for k in ["captchaDebug", "jwtSecret", "corsOrigins", "webhookPrivate", "redis", "demoAccounts"]) and isinstance(posture.get("score"), int), posture)
# 本地回归后端以开发模式启动（验证码调试/默认密钥/内存缓存），仅校验结构与 6 项检查齐全。
check("security posture reports dev-mode 6 checks", posture.get("production") is False and len(posture.get("checks") or []) == 6, posture.get("checks"))
st, r = call("/api/v1/system/security/posture", token=buyer)
check("buyer security posture -> 403", st == 403, st)
st, r = call("/api/v1/system/oss-files/storage", token=admin)
check("OSS storage info reports local mode by default", st == 200 and (r.get("data") or {}).get("storage") == "local", r)

# ==================== ⑭ 字段级权限全局中间件（专用接口） ====================
print("== 字段级权限全局中间件 ==")
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "keeper", "tableName": "wm_material_stock", "fieldName": "stock_quantity", "permType": "HIDDEN", "remark": "T16全局"}, token=admin)
fp_stock = (r.get("data") or {}).get("perm_id")
st, r = call("/api/v1/erp/wm/stock?page=1&pageSize=5", token=keeper)
kitems = (r.get("data") or {}).get("items") or []
st2, r2 = call("/api/v1/erp/wm/stock?page=1&pageSize=5", token=admin)
aitems = (r2.get("data") or {}).get("items") or []
check("global field perm: keeper stock list hides stock_quantity; admin still sees it", st == 200 and st2 == 200 and len(kitems) >= 1 and all("stock_quantity" not in x for x in kitems) and "stock_quantity" in aitems[0], (list(kitems[0].keys())[:10] if kitems else [], list(aitems[0].keys())[:10] if aitems else []))
call(f"/api/v1/system/field-perms/{fp_stock}", "DELETE", token=admin)
# 全局中间件作用于通用单据引擎响应（pu_contract total_amount）
st, r = call("/api/v1/erp/pu/contracts", "POST", {"vendorId": "1", "contractName": "T16合同-" + SUF, "contractType": "FRAMEWORK", "signDate": TODAY, "currency": "CNY", "lines": [{"materialId": "1", "quantity": "1", "unitPrice": "100"}]}, token=admin)
cid_contract = (r.get("data") or {}).get("contract_id")
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "pu_contract", "fieldName": "total_amount", "permType": "HIDDEN", "remark": "T16全局"}, token=admin)
fp_contract = (r.get("data") or {}).get("perm_id")
st, r = call("/api/v1/erp/pu/contracts?page=1&pageSize=10&keyword=" + urllib.parse.quote("T16合同"), token=buyer)
bitems = (r.get("data") or {}).get("items") or []
st2, r2 = call("/api/v1/erp/pu/contracts?page=1&pageSize=10&keyword=" + urllib.parse.quote("T16合同"), token=admin)
aitems = (r2.get("data") or {}).get("items") or []
check("global field perm on bill engine: buyer list hides total_amount; admin sees it", st == 200 and len(bitems) >= 1 and all("total_amount" not in x and "totalAmount" not in x for x in bitems) and len(aitems) >= 1 and "total_amount" in aitems[0], (bitems[:1], aitems[:1]))
call(f"/api/v1/system/field-perms/{fp_contract}", "DELETE", token=admin)
if cid_contract:
    call(f"/api/v1/erp/pu/contracts/{cid_contract}", "DELETE", token=admin)

# ==================== ⑮ MRP 替代料自动参与 ====================
print("== MRP 替代料自动参与 ==")
P_ID, C_ID, ALT_ID = "238", "239", "1"
st, r = call("/api/v1/erp/prd/boms", "POST", {"bomName": "T16-BOM-ALT-" + SUF, "parentMaterialId": P_ID, "bomVersion": "T16ALT-" + SUF, "bomType": "MBOM", "sourceType": "SELF",
                                             "lines": [{"childMaterialId": C_ID, "quantityPerParent": "10", "lossRate": "0", "sourceType": "SELF"}]}, token=admin)
bom = r.get("data") or {}
bom_id = bom.get("bom_id")
detail_id = ((bom.get("lines") or [{}])[0]).get("detail_id")
st, r = call(f"/api/v1/erp/prd/boms/{bom_id}/alternatives", "POST", {"detailId": detail_id, "altMaterialId": ALT_ID, "altQuantity": "10", "priority": "1", "substitutionType": "FULL", "remark": "T16替代"}, token=admin)
alt = r.get("data") or {}
check("create BOM with alternative material 1 for child 239", st == 200 and bom_id and detail_id and alt.get("alternative_id"), r)
call(f"/api/v1/erp/prd/boms/{bom_id}/activate", "POST", {}, token=admin)
st, r = call("/api/v1/erp/prd/mrps/explode", "POST", {"materialId": P_ID, "quantity": "1", "requirementDate": TODAY, "plannerName": "T16计划员"}, token=keeper)
mr = r.get("data") or {}
mlines = mr.get("lines") or []
line = mlines[0] if mlines else {}
alt_avail = float(line.get("alt_available_quantity") or 0)
check("MRP explode applies alternative: shortage reduced by alt stock & alt fields filled", st == 200 and len(mlines) == 1 and alt_avail > 0 and alt_avail <= 10 and near(line.get("shortage_quantity"), 10 - alt_avail) and line.get("alt_material_code") == "IF20260914001" and "替代料" in str(line.get("remark", "")), line)
if mr.get("requirement_id"):
    call(f"/api/v1/erp/prd/mrps/{mr.get('requirement_id')}", "DELETE", token=keeper)
call(f"/api/v1/erp/prd/bom-alternatives/{alt.get('alternative_id')}", "DELETE", token=admin)
call(f"/api/v1/erp/prd/boms/{bom_id}", "DELETE", token=admin)

# ==================== ⑯ 报工/领料驱动工单状态流转 ====================
print("== 工单状态流转（报工/领料触发器） ==")
# 夹具自给：历史运行会消耗种子 RELEASED 工单，不足 2 条时本测试自行创建并下达（保证可重复全量回归）
st, r = call("/api/v1/erp/prd/work-orders?page=1&pageSize=100&status=RELEASED", token=keeper)
wos = [x for x in ((r.get("data") or {}).get("items") or []) if x.get("wo_status") == "RELEASED" and float(x.get("planned_qty") or 0) > 0]
for i in range(max(0, 2 - len(wos))):
    _, cr = call("/api/v1/erp/prd/work-orders", "POST", {"materialId": "1", "plannedQty": "5", "planStartDate": TODAY, "planEndDate": TODAY, "workshopName": "T16车间", "remark": "T16触发器夹具-" + SUF}, token=admin)
    new_wo = cr.get("data") or {}
    if new_wo.get("wo_id"):
        call(f"/api/v1/erp/prd/work-orders/{new_wo['wo_id']}/release", "POST", token=admin)
st, r = call("/api/v1/erp/prd/work-orders?page=1&pageSize=100&status=RELEASED", token=keeper)
wos = [x for x in ((r.get("data") or {}).get("items") or []) if x.get("wo_status") == "RELEASED" and float(x.get("planned_qty") or 0) > 0]
check("find released work orders for trigger test", st == 200 and len(wos) >= 2, len(wos))
if len(wos) >= 2:
    wo = wos[0]
    rem = float(wo.get("planned_qty") or 0) - float(wo.get("completed_qty") or 0)
    st, r = call("/api/v1/erp/prd/work-reports", "POST", {"woNo": wo.get("wo_no"), "woName": wo.get("wo_name") or "T16工单", "processName": "装配", "workerName": "T16工人", "reportDate": TODAY, "reportedQty": str(rem), "goodQty": str(rem), "scrapQty": "0"}, token=keeper)
    wrid = (r.get("data") or {}).get("report_id")
    st, r = call(f"/api/v1/erp/prd/work-reports/{wrid}/actions/audit", "POST", {}, token=keeper)
    check("work report audit -> AUDITED", st == 200 and (r.get("data") or {}).get("report_status") == "AUDITED", r)
    st, r = call("/api/v1/erp/prd/work-orders?page=1&pageSize=20&keyword=" + urllib.parse.quote(str(wo.get("wo_no"))), token=keeper)
    witems = (r.get("data") or {}).get("items") or []
    wo_after = next((x for x in witems if x.get("wo_no") == wo.get("wo_no")), {})
    check("report audit drives work order RELEASED -> COMPLETED when completed_qty >= planned_qty", st == 200 and wo_after.get("wo_status") == "COMPLETED" and float(wo_after.get("completed_qty") or 0) >= float(wo.get("planned_qty") or 0), wo_after.get("wo_status"))
    wo2 = wos[1]
    st, r = call("/api/v1/erp/wm/prd-issues", "POST", {"woNo": wo2.get("wo_no"), "warehouseId": "1", "issuerName": "T16领料员", "issueDate": TODAY, "lines": [{"materialId": "1", "quantity": "1"}]}, token=keeper)
    pi_id = (r.get("data") or {}).get("issue_id")
    st, r = call(f"/api/v1/erp/wm/prd-issues/{pi_id}/actions/confirm", "POST", {}, token=keeper)
    check("production issue confirm 200", st == 200 and (r.get("data") or {}).get("status") == "CONFIRMED", r)
    st, r = call("/api/v1/erp/prd/work-orders?page=1&pageSize=20&keyword=" + urllib.parse.quote(str(wo2.get("wo_no"))), token=keeper)
    wo2_after = next((x for x in ((r.get("data") or {}).get("items") or []) if x.get("wo_no") == wo2.get("wo_no")), {})
    check("production issue confirm drives work order RELEASED -> IN_PROGRESS", st == 200 and wo2_after.get("wo_status") == "IN_PROGRESS" and float(wo2_after.get("issued_qty") or 0) >= float(wo2.get("issued_qty") or 0) + 1, wo2_after.get("wo_status"))

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
