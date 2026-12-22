#!/usr/bin/env python3
"""hede_ERP Day 26 / Batch P-4：erp/prd 生产工单原版路径（PrdWorkOrderController 18 + PrdDirectComponentLinkController 2 = 20 接口）。
覆盖：
- 工单：plan-source / list / export / get / add（虚拟件/补制来源/物料需求来源/销售来源拦截、计划来源绑定与快照回填）/
  edit（生命周期守卫：受保护字段、结构字段、分配目录复核、日期区间）/ with-resources（随单资源快照核对与替换）/
  remove（整批草稿守卫 + 引用目录/流程/消息核验）/ release（来源与路线校验、编号规则冻结、自动领料单、派发快照）/
  mes-receipt（NO_DISPATCH/PENDING/AWAITING_MES/FAILED/RECEIVED）/ mes-dispatch/retry / start（非倒冲领料单门禁）/
  complete（报工实绩核算、计划自动完工、销售回写、过账意图）/ close（结案阻塞、撤回派发、过账未办结）/
  submit / proc / bind-trace-number-rules；
- 直接件补链：prepare-issue（独立备料需求 + 领料单 + 重放）与 direct-component-link（MES 冻结组件 + 已过账批次 + 需求追加/重放/冲突）；
- 权限 403（buyer）/ 租户隔离（t2admin）。

前置：后端 127.0.0.1:8082（迁移 001~034）。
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
PAST = (datetime.now(timezone.utc) + timedelta(hours=8, days=-2)).strftime("%Y-%m-%d")
FUTURE = (datetime.now(timezone.utc) + timedelta(hours=8, days=5)).strftime("%Y-%m-%d")
END_ISO = FUTURE + "T18:00:00+08:00"
SEED = random.randint(30_000_000_000_000, 49_999_999_999_999)
SUF = str(SEED)[-6:]

# 物料
M_ROOT = str(SEED + 1)
M_SUB = str(SEED + 2)
M_RAW1 = str(SEED + 3)
M_RAW2 = str(SEED + 4)
M_PHANTOM = str(SEED + 5)
M_MAN = str(SEED + 6)
M_SERIAL = str(SEED + 7)
M_SERIAL2 = str(SEED + 8)
M_SERIAL3 = str(SEED + 9)
M_RT = str(SEED + 10)
M_RT2 = str(SEED + 11)
M_RT3 = str(SEED + 12)
# BOM / 明细
BOM_ROOT = str(SEED + 21)
BOM_SUB = str(SEED + 22)
BOM_MAN = str(SEED + 23)
BOM_RT = str(SEED + 24)
BOM_RT2 = str(SEED + 25)
D1, D2, D3, D4, D5, D6, D7 = (str(SEED + 31 + i) for i in range(7))
# 路线
ROUTING_ROOT, RSTEP_ROOT = str(SEED + 41), str(SEED + 42)
ROUTING_RT, ROUTING_RT2, RSTEP_RT = str(SEED + 43), str(SEED + 44), str(SEED + 45)
ROUTING_M1, ROUTING_M2, RSTEP_M1, RSTEP_M2 = str(SEED + 46), str(SEED + 47), str(SEED + 48), str(SEED + 49)
# 车间 / 工位 / 班组
WORKSHOP, WORKSHOP2, WORKSTATION, WORKSTATION2, TEAM = (str(SEED + 51 + i) for i in range(5))
# 编号规则
RULE_SN, RULE_BATCH = str(SEED + 61), str(SEED + 62)
# 销售订单
SO, SOL = str(SEED + 71), str(SEED + 72)
# MES / 工单夹具（低段，避免与 API 自增主键冲突）
MES_M, MES_L = str(SEED + 1001), str(SEED + 1002)
WO_BAD, WO_S, WO_S2, WO_S3 = str(SEED + 1010), str(SEED + 1011), str(SEED + 1012), str(SEED + 1013)
WO3, WO4, WO5, WO6, WO7, WO8, WO9 = (str(SEED + 1014 + i) for i in range(7))
PROD_WO = str(SEED + 1021)
MES_LINE, MES_M_LINE1, MES_M_LINE2 = str(SEED + 1022), str(SEED + 1023), str(SEED + 1024)
BATCH_X, RECPT_X, PG_X, TX_X, STOCK_X = (str(SEED + 1031 + i) for i in range(5))
LOC_X = str(SEED + 1036)
STAGE_RECPT = str(SEED + 1037)
REPORT3, REPORT5 = str(SEED + 1041), str(SEED + 1042)
REQ3, REQ3_SUB, RD3_1, RD3_2 = str(SEED + 1051), str(SEED + 1052), str(SEED + 1053), str(SEED + 1054)

ADMIN = ""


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


def q(text):
    try:
        return float(str(text))
    except Exception:
        return None


WO_SUBQ = ("SELECT wo_id FROM prd_work_order WHERE tenant_id='000000' AND (wo_no LIKE 'P35%' OR remark LIKE 'P35%' "
           "OR plan_name LIKE 'P35%' OR material_code LIKE 'P35-%' OR material_id IN (SELECT material_id FROM bd_material WHERE material_code LIKE 'P35-%'))")


def cleanup():
    psql(
        f"DELETE FROM wm_trace_outbox WHERE tenant_id='000000' AND (aggregate_id IN ({WO_SUBQ}) OR aggregate_id IN (SELECT plan_id FROM prd_production_plan WHERE tenant_id='000000' AND (plan_name LIKE 'P35%' OR plan_no LIKE 'P35%')));"
        f"DELETE FROM mq_dead_letter_record WHERE message_id IN (SELECT 'PRD_WO_000000_'||wo_id FROM prd_work_order WHERE wo_id IN ({WO_SUBQ}));"
        "DELETE FROM mq_message_record WHERE message_body LIKE '%P35-%';"
        f"DELETE FROM wf_my_business WHERE tenant_id='000000' AND data_id IN (SELECT wo_id::text FROM prd_work_order WHERE wo_id IN ({WO_SUBQ}));"
        f"DELETE FROM prd_trace_number_snapshot WHERE tenant_id='000000' AND wo_id IN ({WO_SUBQ});"
        f"DELETE FROM wm_production_issue_line WHERE tenant_id='000000' AND issue_id IN (SELECT issue_id FROM wm_production_issue WHERE wo_id IN ({WO_SUBQ}));"
        f"DELETE FROM wm_production_issue WHERE tenant_id='000000' AND wo_id IN ({WO_SUBQ});"
        f"DELETE FROM wm_production_recpt WHERE tenant_id='000000' AND (recpt_code LIKE 'P35%' OR wo_id IN ({WO_SUBQ}));"
        f"DELETE FROM prd_work_report WHERE tenant_id='000000' AND wo_id IN ({WO_SUBQ});"
        f"DELETE FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id IN ({WO_SUBQ});"
        f"DELETE FROM wm_material_stock_tx WHERE tenant_id='000000' AND (tx_id={TX_X} OR source_doc_id IN ({WO_SUBQ}));"
        f"DELETE FROM wm_material_stock WHERE tenant_id='000000' AND (stock_id={STOCK_X} OR material_code LIKE 'P35-%');"
        "DELETE FROM wm_batch WHERE tenant_id='000000' AND batch_code LIKE 'P35-%';"
        "DELETE FROM wm_trace_posting_group WHERE tenant_id='000000' AND command_id LIKE 'P35-%';"
        f"DELETE FROM prd_work_order WHERE wo_id IN ({WO_SUBQ});"
        "DELETE FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id IN (SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND (plan_no LIKE 'P35%' OR requirement_no LIKE 'P35%' OR material_code LIKE 'P35-%' OR remark LIKE 'P35-%'));"
        "DELETE FROM prd_material_requirement WHERE tenant_id='000000' AND (plan_no LIKE 'P35%' OR requirement_no LIKE 'P35%' OR material_code LIKE 'P35-%' OR remark LIKE 'P35-%');"
        "DELETE FROM prd_production_plan WHERE tenant_id='000000' AND (plan_name LIKE 'P35%' OR plan_no LIKE 'P35%');"
        "DELETE FROM bd_bom_detail WHERE tenant_id='000000' AND bom_id IN (SELECT bom_id FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P35BOM-%');"
        "DELETE FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P35BOM-%';"
        "DELETE FROM bd_routing_step WHERE tenant_id='000000' AND routing_id IN (SELECT routing_id FROM bd_routing WHERE tenant_id='000000' AND routing_code LIKE 'P35RT-%');"
        "DELETE FROM bd_routing WHERE tenant_id='000000' AND routing_code LIKE 'P35RT-%';"
        "DELETE FROM so_sales_order_line WHERE tenant_id='000000' AND so_id IN (SELECT so_id FROM so_sales_order_header WHERE tenant_id='000000' AND so_no LIKE 'SO-P35-%');"
        "DELETE FROM so_sales_order_header WHERE tenant_id='000000' AND so_no LIKE 'SO-P35-%';"
        "DELETE FROM bd_workstation WHERE tenant_id='000000' AND workstation_code LIKE 'P35WS-%';"
        "DELETE FROM sch_team WHERE tenant_id='000000' AND team_code LIKE 'P35TM-%';"
        "DELETE FROM bd_workshop WHERE tenant_id='000000' AND workshop_code LIKE 'P35WH-%';"
        "DELETE FROM bd_trace_number_default WHERE tenant_id='000000' AND rule_id IN (SELECT rule_id FROM bd_serial_number_rule WHERE rule_code LIKE 'P35R-%');"
        "DELETE FROM bd_serial_number_rule WHERE tenant_id='000000' AND rule_code LIKE 'P35R-%';"
        f"DELETE FROM pro_work_order_bom_line WHERE tenant_id='000000' AND wo_bom_line_id IN ({MES_LINE},{MES_M_LINE1},{MES_M_LINE2});"
        f"DELETE FROM pro_work_order WHERE tenant_id='000000' AND mes_wo_id IN ({MES_L},{MES_M});"
        "DELETE FROM bd_material WHERE tenant_id='000000' AND material_code LIKE 'P35-%';"
    )


def add_plan(no, name, **kw):
    body = {"planName": name, "totalQuantity": 10, "remark": "P35-" + name, "planNo": no}
    body.update(kw)
    st, r = call("/erp/prd/plan", "POST", body, ADMIN)
    pid = psql(f"SELECT plan_id FROM prd_production_plan WHERE tenant_id='000000' AND plan_no='{no}' AND del_flag='0'")
    return st, r, pid


def main():
    global ADMIN
    admin = login("admin")
    ADMIN = admin
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    cleanup()

    print("== ① 夹具：物料 / BOM / 路线 / 车间工位班组 / 编号规则 / 计划与需求 ==")
    psql(
        "INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, "
        "seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version) VALUES "
        f"({RULE_SN}, '000000', 'P35R-SN-{SUF}', 'P35产品SN规则', 'PRODUCT_SN', 'SN', 'yyyyMMdd', 4, 'NONE', 'NONE', 'ACTIVE', '0', 1),"
        f"({RULE_BATCH}, '000000', 'P35R-B-{SUF}', 'P35批次规则', 'BATCH_NO', 'B', 'yyyyMMdd', 4, 'NONE', 'NONE', 'ACTIVE', '0', 1);"
        "INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, "
        "base_uom_id, status, is_serial_manage, is_batch_manage, sn_rule_id, inspection_required, source_type, is_phantom, del_flag, create_time) VALUES "
        f"({M_ROOT}, '000000', 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 1, 2, 26, 1, 0, 0, NULL, 0, 'PROCESS', 0, '0', now()),"
        f"({M_SUB}, '000000', 'P35-SUB-{SUF}', 'P35半成品', 'P35-S', 1, 2, 26, 1, 0, 0, NULL, 0, 'PROCESS', 0, '0', now()),"
        f"({M_RAW1}, '000000', 'P35-RAW1-{SUF}', 'P35原料1', 'P35-1', 1, 1, 26, 1, 0, 0, NULL, 0, 'PROCUREMENT', 0, '0', now()),"
        f"({M_RAW2}, '000000', 'P35-RAW2-{SUF}', 'P35原料2', 'P35-2', 1, 1, 26, 1, 0, 0, NULL, 0, 'PROCUREMENT', 0, '0', now()),"
        f"({M_PHANTOM}, '000000', 'P35-PHAN-{SUF}', 'P35虚拟件', 'P35-PH', 1, 2, 26, 1, 0, 0, NULL, 0, 'PROCESS', 1, '0', now()),"
        f"({M_MAN}, '000000', 'P35-MAN-{SUF}', 'P35手工件', 'P35-M', 1, 2, 26, 1, 0, 0, NULL, 0, 'PROCESS', 0, '0', now()),"
        f"({M_SERIAL}, '000000', 'P35-SER-{SUF}', 'P35序列件', 'P35-SE', 1, 2, 26, 1, 1, 0, {RULE_SN}, 0, 'PROCESS', 0, '0', now()),"
        f"({M_SERIAL2}, '000000', 'P35-SER2-{SUF}', 'P35无规则序列件', 'P35-S2', 1, 2, 26, 1, 1, 0, NULL, 0, 'PROCESS', 0, '0', now()),"
        f"({M_SERIAL3}, '000000', 'P35-SER3-{SUF}', 'P35默认规则序列件', 'P35-S3', 1, 2, 26, 1, 1, 0, NULL, 0, 'PROCESS', 0, '0', now()),"
        f"({M_RT}, '000000', 'P35-RT-{SUF}', 'P35路线冲突件', 'P35-RT', 1, 2, 26, 1, 0, 0, NULL, 0, 'PROCESS', 0, '0', now()),"
        f"({M_RT2}, '000000', 'P35-RT2-{SUF}', 'P35无路线件', 'P35-R2', 1, 2, 26, 1, 0, 0, NULL, 0, 'PROCESS', 0, '0', now()),"
        f"({M_RT3}, '000000', 'P35-RT3-{SUF}', 'P35多路线件', 'P35-R3', 1, 2, 26, 1, 0, 0, NULL, 0, 'PROCESS', 0, '0', now());"
        "INSERT INTO bd_bom (bom_id, tenant_id, parent_material_id, bom_version, bom_name, source_type, bom_type, routing_id, "
        "is_current, status, effective_date, expiry_date, del_flag, create_time) VALUES "
        f"({BOM_ROOT}, '000000', {M_ROOT}, 'V1', 'P35BOM-ROOT-{SUF}', 'PROCESS', 'MBOM', {ROUTING_ROOT}, 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_SUB}, '000000', {M_SUB}, 'V1', 'P35BOM-SUB-{SUF}', 'PROCESS', 'MBOM', NULL, 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_MAN}, '000000', {M_MAN}, 'V1', 'P35BOM-MAN-{SUF}', 'PROCESS', 'MBOM', NULL, 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_RT}, '000000', {M_RT}, 'V1', 'P35BOM-RT-{SUF}', 'PROCESS', 'MBOM', {ROUTING_RT}, 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_RT2}, '000000', {M_RT2}, 'V1', 'P35BOM-RT2-{SUF}', 'PROCESS', 'MBOM', 999999999, 1, 1, '{PAST}', '{FUTURE}', '0', now());"
        "INSERT INTO bd_bom_detail (detail_id, tenant_id, bom_id, child_material_id, quantity_per_parent, source_type, loss_rate, "
        "operation_step, lead_time, sort_order, status, supply_type, del_flag) VALUES "
        f"({D1}, '000000', {BOM_ROOT}, {M_RAW1}, 2, 'PURCHASE', 0, 10, 12, 1, 1, 'SELF_PROVIDED', '0'),"
        f"({D2}, '000000', {BOM_ROOT}, {M_SUB}, 1, 'PROCESS', 0, 20, 0, 2, 1, 'SELF_PROVIDED', '0'),"
        f"({D3}, '000000', {BOM_SUB}, {M_RAW2}, 3, 'PURCHASE', 0, 10, 0, 1, 1, 'SELF_PROVIDED', '0'),"
        f"({D4}, '000000', {BOM_MAN}, {M_RAW1}, 2, 'PURCHASE', 0, 10, 12, 1, 1, 'SELF_PROVIDED', '0'),"
        f"({D5}, '000000', {BOM_MAN}, {M_SUB}, 1, 'PROCESS', 0, 20, 0, 2, 1, 'SELF_PROVIDED', '0'),"
        f"({D6}, '000000', {BOM_RT}, {M_RAW1}, 1, 'PURCHASE', 0, 10, 0, 1, 1, 'SELF_PROVIDED', '0'),"
        f"({D7}, '000000', {BOM_RT2}, {M_RAW1}, 1, 'PURCHASE', 0, 10, 0, 1, 1, 'SELF_PROVIDED', '0');"
        "INSERT INTO bd_routing (routing_id, tenant_id, routing_code, routing_name, material_id, routing_version, is_current, status, "
        "effective_date, expiry_date, del_flag, create_time) VALUES "
        f"({ROUTING_ROOT}, '000000', 'P35RT-ROOT-{SUF}', 'P35成品路线', {M_ROOT}, 'V1', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({ROUTING_RT}, '000000', 'P35RT-A-{SUF}', 'P35路线A', {M_RT}, 'V1', 1, 0, '{PAST}', '{FUTURE}', '0', now()),"
        f"({ROUTING_RT2}, '000000', 'P35RT-B-{SUF}', 'P35路线B', {M_RT}, 'V1', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({ROUTING_M1}, '000000', 'P35RT-M1-{SUF}', 'P35多路线1', {M_RT3}, 'V1', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({ROUTING_M2}, '000000', 'P35RT-M2-{SUF}', 'P35多路线2', {M_RT3}, 'V1', 1, 1, '{PAST}', '{FUTURE}', '0', now());"
        "INSERT INTO bd_routing_step (step_id, tenant_id, routing_id, sequence_num, process_id, tooling_required, is_outsource, step_name) VALUES "
        f"({RSTEP_ROOT}, '000000', {ROUTING_ROOT}, 1, 1, 0, 0, 'P35装配'),"
        f"({RSTEP_RT}, '000000', {ROUTING_RT2}, 1, 1, 0, 0, 'P35工序'),"
        f"({RSTEP_M1}, '000000', {ROUTING_M1}, 1, 1, 0, 0, 'P35多工序1'),"
        f"({RSTEP_M2}, '000000', {ROUTING_M2}, 1, 1, 0, 0, 'P35多工序2');"
        "INSERT INTO bd_workshop (workshop_id, tenant_id, workshop_code, workshop_name, manager_id, manager_name, dept_id, dept_name, status, del_flag, create_time) VALUES "
        f"({WORKSHOP}, '000000', 'P35WH-1-{SUF}', 'P35车间', 1, 'P35负责人', 103, '生产部', 1, '0', now()),"
        f"({WORKSHOP2}, '000000', 'P35WH-2-{SUF}', 'P35二车间', 1, 'P35负责人', 104, '二部', 1, '0', now());"
        "INSERT INTO bd_workstation (workstation_id, tenant_id, workstation_code, workstation_name, workshop_id, workshop_code, workshop_name, status, del_flag, create_time) VALUES "
        f"({WORKSTATION}, '000000', 'P35WS-1-{SUF}', 'P35工位1', {WORKSHOP}, 'P35WH-1-{SUF}', 'P35车间', 1, '0', now()),"
        f"({WORKSTATION2}, '000000', 'P35WS-2-{SUF}', 'P35工位2', {WORKSHOP}, 'P35WH-1-{SUF}', 'P35车间', 1, '0', now());"
        "INSERT INTO sch_team (team_id, tenant_id, team_code, team_name, workshop_id, workshop_name, status, del_flag, create_time) VALUES "
        f"({TEAM}, '000000', 'P35TM-1-{SUF}', 'P35班组', {WORKSHOP}, 'P35车间', 1, '0', now());"
        "INSERT INTO so_sales_order_header (so_id, tenant_id, so_no, client_id, client_name, order_status, del_flag, create_time) VALUES "
        f"({SO}, '000000', 'SO-P35-{SUF}', 1, 'P35客户', 'CONFIRMED', '0', now());"
        "INSERT INTO so_sales_order_line (line_id, tenant_id, so_id, line_no, material_id, material_code, material_name, ordered_qty, "
        "delivered_qty, reserved_qty, line_status, unit, unit_price, customer_product_code, del_flag, create_time) VALUES "
        f"({SOL}, '000000', {SO}, '1', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 10, 0, 0, 'CONFIRMED', '件', 100, 'CPC-P35-{SUF}', '0', now());"
    )
    check("fixture materials/boms/routing/workshop/team/rule/so inserted",
          psql(f"SELECT COUNT(*) FROM bd_material WHERE tenant_id='000000' AND material_code LIKE 'P35-%'") == "12"
          and psql(f"SELECT COUNT(*) FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P35BOM-%'") == "5"
          and psql(f"SELECT COUNT(*) FROM bd_routing_step WHERE routing_id IN ({ROUTING_ROOT},{ROUTING_RT2},{ROUTING_M1},{ROUTING_M2})") == "4")

    # 计划 P1（主流程）：生成需求后确认并下达，用于工单下达与自动完工
    PLAN1 = f"P35PLAN-1-{SUF}"
    st, r, pid1 = add_plan(PLAN1, "P35主计划", bomId=int(BOM_ROOT), bomVersion="V1", totalQuantity=10, endDate=END_ISO, orderLineId=int(SOL))
    st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pid1}", "POST", {}, admin)
    st_c, r_c = call(f"/erp/prd/plan/confirm/{pid1}", "PUT", {}, admin)
    st_r, r_r = call(f"/erp/prd/plan/release/{pid1}", "PUT", {}, admin)
    req_root = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pid1} AND parent_requirement_id IS NULL AND del_flag='0'")
    req_root_no = psql(f"SELECT requirement_no FROM prd_material_requirement WHERE requirement_id={req_root}")
    req_sub = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pid1} AND parent_requirement_id={req_root} AND del_flag='0'")
    check("plan P1 requirements generated, confirmed & released",
          st == 200 and st_c == 200 and st_r == 200 and req_root.isdigit() and req_sub.isdigit()
          and psql(f"SELECT status FROM prd_production_plan WHERE plan_id={pid1}") == "RELEASED", (st, st_c, st_r, msg(r_r)))

    # 计划 P2（用于来源不一致的下达拒绝）
    PLAN2 = f"P35PLAN-2-{SUF}"
    st, r, pid2 = add_plan(PLAN2, "P35来源校验计划", bomId=int(BOM_ROOT), bomVersion="V1", totalQuantity=10, endDate=END_ISO)
    st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pid2}", "POST", {}, admin)
    req2 = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pid2} AND parent_requirement_id IS NULL AND del_flag='0'")
    check("plan P2 requirement generated", st == 200 and req2.isdigit(), (st, msg(r)))

    # 计划 P3（手工构造根需求缺 M_SUB 明细，用于直领补链首行插入）
    PLAN3 = f"P35PLAN-3-{SUF}"
    st, r, pid3 = add_plan(PLAN3, "P35补链计划", bomId=int(BOM_ROOT), bomVersion="V1", totalQuantity=10, endDate=END_ISO)
    psql(
        "INSERT INTO prd_material_requirement (requirement_id, tenant_id, requirement_no, plan_id, plan_no, bom_id, requirement_date, "
        "total_material_types, total_required_quantity, source_type, status, material_id, material_code, material_name, material_spec, del_flag, create_time) VALUES "
        f"({REQ3}, '000000', 'P35REQ-3-{SUF}', {pid3}, '{PLAN3}', {BOM_ROOT}, now(), 1, 20, 'PROCESS', 'DRAFT', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', '0', now()),"
        f"({REQ3_SUB}, '000000', 'P35REQ-3S-{SUF}', {pid3}, '{PLAN3}', {BOM_SUB}, now(), 1, 30, 'PROCESS', 'DRAFT', {M_SUB}, 'P35-SUB-{SUF}', 'P35半成品', 'P35-S', '0', now());"
        "UPDATE prd_material_requirement SET parent_requirement_id=" + REQ3 + f" WHERE requirement_id={REQ3_SUB};"
        "INSERT INTO prd_material_requirement_detail (detail_id, tenant_id, requirement_id, material_id, material_code, material_name, material_spec, "
        "unit, source_type, bom_quantity, loss_rate, required_quantity, issued_quantity, stock_quantity, shortage_quantity, operation_step, "
        "lead_time, required_date, status, backflush_flag, actual_consumed_qty, del_flag, create_time) VALUES "
        f"({RD3_1}, '000000', {REQ3}, {M_RAW1}, 'P35-RAW1-{SUF}', 'P35原料1', 'P35-1', '26', 'PROCUREMENT', 2, 0, 20, 0, 0, 20, 10, 12, now(), 1, 0, 0, '0', now()),"
        f"({RD3_2}, '000000', {REQ3_SUB}, {M_RAW2}, 'P35-RAW2-{SUF}', 'P35原料2', 'P35-2', '26', 'PROCUREMENT', 3, 0, 30, 0, 0, 30, 10, 0, now(), 1, 0, 0, '0', now());"
    )
    check("plan P3 fixture requirements (root lacks SUB detail)",
          st == 200 and psql(f"SELECT COUNT(*) FROM prd_material_requirement WHERE plan_id={pid3}") == "2"
          and psql(f"SELECT COUNT(*) FROM prd_material_requirement_detail WHERE requirement_id={REQ3}") == "1", (st, msg(r)))

    try:
        print("== ② 权限与租户隔离 ==")
        st, r = call("/erp/prd/work/list", token=buyer)
        check("buyer denied work list 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_MAN)}, buyer)
        check("buyer denied work add 403", st == 403, (st, msg(r)))
        st, r = call(f"/erp/prd/work/release/{WO_S}", "PUT", {}, buyer)
        check("buyer denied work release 403", st == 403, (st, msg(r)))
        st, r = call(f"/erp/prd/work/plan-source/{pid1}", token=buyer)
        check("buyer denied plan-source 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/work/list", token=keeper)
        check("keeper allowed work list", st == 200 and isinstance(r.get("rows"), list), (st, msg(r)))
        st, r = call("/erp/prd/work/list", token=t2admin)
        check("t2admin work list empty (tenant isolation)", st == 200 and (r.get("rows") or []) == [], (st, r.get("total")))

        print("== ③ plan-source 预览 ==")
        st, r = call(f"/erp/prd/work/plan-source/{pid1}", token=admin)
        src = data(r) or {}
        check("plan-source preview returns authoritative source snapshot",
              st == 200 and src.get("source_type") == "MATERIAL_REQUIREMENT"
              and str(src.get("source_id")) == req_root and src.get("source_no") == req_root_no
              and str(src.get("material_id")) == M_ROOT and str(src.get("unit_id")) == "26"
              and str(src.get("bom_id")) == BOM_ROOT and src.get("bom_version") == "V1"
              and q(src.get("planned_qty")) == 10.0 and src.get("plan_name") == "P35主计划", (st, src, msg(r)))
        st, r = call("/erp/prd/work/plan-source/999999999", token=admin)
        check("plan-source unknown plan rejected 409", st == 409, (st, msg(r)))
        st, r, pid_nobom = add_plan(f"P35PLAN-NB-{SUF}", "P35无BOM计划")
        st, r = call(f"/erp/prd/work/plan-source/{pid_nobom}", token=admin)
        check("plan-source without BOM rejected 409", st == 409, (st, msg(r)))
        st, r, pid_ver = add_plan(f"P35PLAN-VER-{SUF}", "P35版本不符计划", bomId=int(BOM_ROOT), bomVersion="V9")
        st, r = call(f"/erp/prd/work/plan-source/{pid_ver}", token=admin)
        check("plan-source bom_version mismatch rejected 409", st == 409, (st, msg(r)))
        st, r, pid_noreq = add_plan(f"P35PLAN-NR-{SUF}", "P35无需求计划", bomId=int(BOM_ROOT), bomVersion="V1")
        st, r = call(f"/erp/prd/work/plan-source/{pid_noreq}", token=admin)
        check("plan-source without requirements rejected 409", st == 409, (st, msg(r)))

        print("== ④ 工单新增（来源绑定 / 虚拟件 / 来源校验） ==")
        base_plan_body = {
            "planId": int(pid1), "sourceType": "MATERIAL_REQUIREMENT", "sourceId": int(req_root),
            "sourceLineId": None, "materialId": int(M_ROOT), "unitId": 26, "bomId": int(BOM_ROOT), "bomVersion": "V1",
            "plannedQty": 10, "planStartDate": TODAY, "planEndDate": END_ISO, "remark": "P35-planA",
        }
        st, r = call("/erp/prd/work", "POST", {**base_plan_body, "sourceId": int(req_sub)}, admin)
        check("work add plan source mismatch rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_PHANTOM), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL"}, admin)
        check("work add phantom material rejected 400", st == 400 and "虚拟件" in msg(r), (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "NCR_SUPPLEMENT"}, admin)
        check("work add supplement source rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"sourceType": "MATERIAL_REQUIREMENT", "materialId": int(M_ROOT), "plannedQty": 1}, admin)
        check("work add MATERIAL_REQUIREMENT without sourceId rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"sourceType": "MATERIAL_REQUIREMENT", "sourceId": 999999999, "materialId": int(M_ROOT), "plannedQty": 1}, admin)
        check("work add MATERIAL_REQUIREMENT invalid source rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"sourceType": "SALES", "planId": int(pid1), "materialId": int(M_ROOT), "plannedQty": 1}, admin)
        check("work add SALES source blocked when plan has requirements", st == 409, (st, msg(r)))

        st, r = call("/erp/prd/work", "POST", base_plan_body, admin)
        woA = data(r) or {}
        woA_id = str(woA.get("wo_id") or "")
        check("work add from plan binds source snapshot & CREATED",
              st == 200 and woA_id.isdigit() and str(woA.get("wo_no") or "").startswith("WO")
              and woA.get("wo_status") == "CREATED" and woA.get("plan_name") == "P35主计划"
              and woA.get("source_type") == "MATERIAL_REQUIREMENT" and str(woA.get("source_id")) == req_root
              and woA.get("source_no") == req_root_no and woA.get("material_code") == f"P35-ROOT-{SUF}"
              and woA.get("unit_name") == "件" and woA.get("bom_version") == "V1"
              and int(woA.get("backflush_flag") or 0) == 0 and woA.get("plan_id") is not None, (st, woA, msg(r)))
        check("woA close_allowed true & manual_complete_allowed false (CREATED)",
              woA.get("close_allowed") is True and woA.get("manual_complete_allowed") is False, woA)

        st, r = call("/erp/prd/work", "POST", {
            "materialId": int(M_MAN), "unitId": 26, "plannedQty": 5, "bomId": int(BOM_MAN), "bomVersion": "V1",
            "sourceType": "MANUAL", "remark": "P35-manual",
        }, admin)
        woM = data(r) or {}
        woM_id = str(woM.get("wo_id") or "")
        check("manual work add CREATED with defaults",
              st == 200 and woM_id.isdigit() and woM.get("plan_id") is None and woM.get("wo_status") == "CREATED"
              and q(woM.get("planned_qty")) == 5.0 and q(woM.get("completed_qty")) == 0.0
              and woM.get("material_code") == f"P35-MAN-{SUF}" and str(woM.get("unit_id")) == "26"
              and woM.get("unit_name") in (None, "", "件"), (st, woM, msg(r)))

        print("== ⑤ 列表 / 详情 / 导出 ==")
        st, r = call(f"/erp/prd/work/list?pageNum=1&pageSize=10&woNo={woA.get('wo_no')}", token=admin)
        rows = r.get("rows") or []
        check("work list filter woNo", st == 200 and r.get("total") == 1 and str(rows[0].get("wo_id")) == woA_id, (st, r.get("total")))
        for label, qs in [
            ("woStatus", "woStatus=CREATED"),
            ("materialId", f"materialId={M_ROOT}"),
            ("materialName", "materialName=%E6%88%90%E5%93%81"),
            ("planName", "planName=P35%E4%B8%BB%E8%AE%A1%E5%88%92"),
            ("sourceType", "sourceType=MATERIAL_REQUIREMENT"),
            ("sourceId", f"sourceId={req_root}"),
            ("sourceNo", f"sourceNo={req_root_no}"),
        ]:
            st, r = call(f"/erp/prd/work/list?{qs}&pageSize=100", token=admin)
            check(f"work list filter {label}",
                  st == 200 and any(str(x.get("wo_id")) == woA_id for x in (r.get("rows") or [])), (st, r.get("total")))
        st, r = call("/erp/prd/work/list?pageNum=1&pageSize=1", token=admin)
        check("work list paging size=1", st == 200 and len(r.get("rows") or []) == 1, (st, r.get("total")))
        st, r = call(f"/erp/prd/work/{woA_id}", token=admin)
        d = data(r) or {}
        check("work get detail", st == 200 and str(d.get("wo_id")) == woA_id and d.get("plan_name") == "P35主计划", (st, d))
        st, r = call("/erp/prd/work/999999999", token=admin)
        check("work get unknown returns null", st == 200 and data(r) is None, (st, data(r)))
        st, r = call(f"/erp/prd/work/{woA_id}", token=t2admin)
        check("t2admin work get other tenant null", st == 200 and data(r) is None, (st, data(r)))
        st, raw = call(f"/erp/prd/work/export?woNo={woA.get('wo_no')}", "POST", {}, admin, raw=True)
        check("work export xlsx stream", st == 200 and raw[:2] == b"PK" and len(raw) > 500, (st, len(raw)))

        print("== ⑥ 编辑（生命周期守卫 / 结构 / 分配目录） ==")
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woA_id), "woStatus": "RELEASED"}, admin)
        check("edit protected field rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woA_id), "plannedQty": 99}, admin)
        check("edit bound work structure rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {
            "woId": int(woA_id), "workshopId": int(WORKSHOP), "workstationId": int(WORKSTATION), "teamId": int(TEAM),
            "responsibleId": 1, "priority": 2, "remark": "P35-edit", "planStartDate": TODAY, "planEndDate": END_ISO,
        }, admin)
        nick = psql("SELECT nick_name FROM sys_user WHERE tenant_id='000000' AND user_id=1")
        check("edit assignment fills catalog names & dept",
              st == 200 and psql(f"SELECT workshop_name||'|'||workstation_name||'|'||team_name||'|'||responsible_name||'|'||priority||'|'||remark FROM prd_work_order WHERE wo_id={woA_id}")
              == f"P35车间|P35工位1|P35班组|{nick}|2|P35-edit", (st, psql(f"SELECT workshop_name||'|'||workstation_name||'|'||team_name||'|'||responsible_name FROM prd_work_order WHERE wo_id={woA_id}"), msg(r)))
        st, r = call(f"/erp/prd/work/list?workshopId={WORKSHOP}", token=admin)
        rows = r.get("rows") or []
        hit = next((x for x in rows if str(x.get("wo_id")) == woA_id), {})
        check("work list filter workshopId + dept info filled", st == 200 and str(hit.get("dept_id")) == "103" and hit.get("dept_name") == "生产部", (st, hit.get("dept_id")))
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woA_id), "workshopId": 999999999}, admin)
        check("edit invalid workshop rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woA_id), "planStartDate": END_ISO, "planEndDate": TODAY}, admin)
        check("edit date range reversed rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {"woId": 999999999, "remark": "x"}, admin)
        check("edit unknown work 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woM_id), "plannedQty": 6, "materialId": int(M_MAN), "unitId": 26, "bomId": int(BOM_MAN)}, admin)
        check("edit manual draft structure ok",
              st == 200 and psql(f"SELECT planned_qty::text FROM prd_work_order WHERE wo_id={woM_id}") == "6.0000", (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woM_id), "materialId": int(M_PHANTOM)}, admin)
        check("edit structure to phantom rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woM_id), "unitId": 1}, admin)
        check("edit structure non-base unit rejected 409", st == 409, (st, msg(r)))

        print("== ⑦ 随单资源保存（with-resources） ==")
        st, r = call("/erp/prd/work/with-resources", "POST", {
            "workOrder": {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 4, "bomId": int(BOM_MAN), "bomVersion": "V1",
                          "sourceType": "MANUAL", "remark": "P35-withres"},
            "originalResources": [],
            "selectedResources": [
                {"resourceType": "WORKSHOP", "resourceId": int(WORKSHOP), "resourceCode": f"P35WH-1-{SUF}", "resourceName": "P35车间"},
                {"resourceType": "WORKSTATION", "resourceId": int(WORKSTATION), "parentId": int(WORKSHOP), "parentType": "WORKSHOP",
                 "resourceCode": f"P35WS-1-{SUF}", "resourceName": "P35工位1"},
                {"resourceType": "TEAM", "resourceId": int(TEAM), "parentId": int(WORKSHOP), "parentType": "WORKSHOP",
                 "resourceCode": f"P35TM-1-{SUF}", "resourceName": "P35班组"},
            ],
        }, admin)
        woR = data(r) or {}
        woR_id = str(woR.get("wo_id") or "")
        check("with-resources create work + 3 assignments",
              st == 200 and woR_id.isdigit()
              and psql(f"SELECT COUNT(*) FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={woR_id} AND del_flag='0'") == "3"
              and psql(f"SELECT string_agg(resource_type||':'||seq, ',' ORDER BY seq) FROM prd_work_order_resource WHERE wo_id={woR_id} AND del_flag='0'") == "WORKSHOP:1,WORKSTATION:2,TEAM:3"
              and psql(f"SELECT MIN(status) FROM prd_work_order_resource WHERE wo_id={woR_id}") == "PENDING", (st, woR_id, msg(r)))
        st, r = call("/erp/prd/work/with-resources", "POST", {
            "workOrder": {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL"},
            "originalResources": [{"id": 1}], "selectedResources": [],
        }, admin)
        check("with-resources create with original snapshot rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work/with-resources", "POST", {
            "workOrder": {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL"},
            "originalResources": [], "selectedResources": [{"resourceType": "EQUIPMENT", "resourceId": 1}],
        }, admin)
        check("with-resources invalid resource type rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/work/with-resources", "POST", {
            "workOrder": {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL"},
            "originalResources": [], "selectedResources": [
                {"resourceType": "WORKSHOP", "resourceId": int(WORKSHOP)},
                {"resourceType": "WORKSHOP", "resourceId": int(WORKSHOP)},
            ],
        }, admin)
        check("with-resources duplicate selection rejected 400", st == 400, (st, msg(r)))

        res_rows = psql(f"SELECT json_agg(x) FROM (SELECT id, tenant_id, wo_id, resource_type, resource_id, resource_code, resource_name, seq, parent_id, parent_type, plan_start_time, plan_end_time, actual_start_time, actual_end_time, status, remark FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={woR_id} AND del_flag='0' ORDER BY id) x")
        res_list = json.loads(res_rows) if res_rows else []
        original = [{
            "id": r0["id"], "tenantId": r0["tenant_id"], "woId": r0["wo_id"], "resourceType": r0["resource_type"],
            "resourceId": r0["resource_id"], "resourceCode": r0["resource_code"], "resourceName": r0["resource_name"],
            "seq": r0["seq"], "parentId": r0["parent_id"], "parentType": r0["parent_type"],
            "planStartTime": r0["plan_start_time"], "planEndTime": r0["plan_end_time"],
            "actualStartTime": r0["actual_start_time"], "actualEndTime": r0["actual_end_time"],
            "status": r0["status"], "remark": r0["remark"],
        } for r0 in res_list]
        keep = [x for x in original if x["resourceType"] in ("WORKSHOP", "TEAM")]
        selected = keep + [{"resourceType": "WORKSTATION", "resourceId": int(WORKSTATION2), "parentId": int(WORKSHOP), "parentType": "WORKSHOP",
                            "resourceCode": f"P35WS-2-{SUF}", "resourceName": "P35工位2"}]
        st, r = call("/erp/prd/work/with-resources", "PUT", {
            "workOrder": {"woId": int(woR_id), "remark": "P35-withres-edit"},
            "originalResources": original, "selectedResources": selected,
        }, admin)
        old_ws_id = next((x["id"] for x in original if x["resourceType"] == "WORKSTATION"), 0)
        check("with-resources edit replaces station (old removed, new seq 4)",
              st == 200
              and psql(f"SELECT del_flag FROM prd_work_order_resource WHERE id={old_ws_id}") == "1"
              and psql(f"SELECT COUNT(*) FROM prd_work_order_resource WHERE wo_id={woR_id} AND del_flag='0'") == "3"
              and psql(f"SELECT resource_type||':'||seq FROM prd_work_order_resource WHERE wo_id={woR_id} AND del_flag='0' AND resource_type='WORKSTATION'") == "WORKSTATION:4"
              and psql(f"SELECT remark FROM prd_work_order WHERE wo_id={woR_id}") == "P35-withres-edit", (st, msg(r)))
        st, r = call("/erp/prd/work/with-resources", "PUT", {
            "workOrder": {"woId": int(woR_id), "remark": "P35-withres-stale"},
            "originalResources": original, "selectedResources": keep,
        }, admin)
        check("with-resources stale snapshot rejected 409", st == 409, (st, msg(r)))
        cur_rows = json.loads(psql(f"SELECT json_agg(x) FROM (SELECT id, tenant_id, wo_id, resource_type, resource_id, resource_code, resource_name, seq, parent_id, parent_type, plan_start_time, plan_end_time, actual_start_time, actual_end_time, status, remark FROM prd_work_order_resource WHERE tenant_id='000000' AND wo_id={woR_id} AND del_flag='0' ORDER BY id) x") or "[]")
        original2 = [{
            "id": r0["id"], "tenantId": r0["tenant_id"], "woId": r0["wo_id"], "resourceType": r0["resource_type"],
            "resourceId": r0["resource_id"], "resourceCode": r0["resource_code"], "resourceName": r0["resource_name"],
            "seq": r0["seq"], "parentId": r0["parent_id"], "parentType": r0["parent_type"],
            "planStartTime": r0["plan_start_time"], "planEndTime": r0["plan_end_time"],
            "actualStartTime": r0["actual_start_time"], "actualEndTime": r0["actual_end_time"],
            "status": r0["status"], "remark": r0["remark"],
        } for r0 in cur_rows]
        ws_cur = next((x for x in original2 if x["resourceType"] == "WORKSHOP"), {})
        st, r = call("/erp/prd/work/with-resources", "PUT", {
            "workOrder": {"woId": int(woR_id), "remark": "P35-withres-mismatch"},
            "originalResources": original2,
            "selectedResources": [{"resourceType": "WORKSHOP", "resourceId": int(WORKSHOP2), "id": ws_cur.get("id")}],
        }, admin)
        check("with-resources id mismatch rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work/with-resources", "PUT", {
            "workOrder": {"woId": 999999999, "remark": "x"}, "originalResources": [], "selectedResources": [],
        }, admin)
        check("with-resources edit unknown work 404", st == 404, (st, msg(r)))

        print("== ⑧ 删除（整批守卫 / 引用 / 流程 / 消息） ==")
        st, r1 = call("/erp/prd/work", "POST", {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL", "remark": "P35-del1"}, admin)
        d1 = str((data(r1) or {}).get("wo_id") or "")
        st, r2 = call("/erp/prd/work", "POST", {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL", "remark": "P35-del2"}, admin)
        d2 = str((data(r2) or {}).get("wo_id") or "")
        st, r = call(f"/erp/prd/work/{d1},{d2}", "DELETE", token=admin)
        check("work remove batch deletes both drafts",
              st == 200 and (data(r) or {}).get("deleted") == 2
              and psql(f"SELECT COUNT(*) FROM prd_work_order WHERE wo_id IN ({d1},{d2}) AND del_flag='1'") == "2", (st, data(r), msg(r)))
        st, r = call(f"/erp/prd/work/{d1}", token=admin)
        check("removed work hidden from get", st == 200 and data(r) is None, (st, data(r)))

        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL", "remark": "P35-delref"}, admin)
        dref = str((data(r) or {}).get("wo_id") or "")
        psql(f"INSERT INTO prd_work_order_resource (id, tenant_id, wo_id, resource_type, resource_id, seq, status, del_flag, create_time) VALUES ({SEED + 2001}, '000000', {dref}, 'WORKSHOP', {WORKSHOP}, 1, 'PENDING', '0', now());")
        st, r = call(f"/erp/prd/work/{dref}", "DELETE", token=admin)
        check("work remove referenced by resource rejected 409", st == 409, (st, msg(r)))
        psql(f"DELETE FROM prd_work_order_resource WHERE id={SEED + 2001}")
        psql(f"INSERT INTO wf_my_business (process_definition_key, process_instance_id, title, data_id, service_impl_name, proposer, act_status, tenant_id, create_by, create_time) VALUES ('prdWorkOrderService', 'P35-WF-{SUF}', 'P35流程', '{dref}', 'prdWorkOrderService', 'admin', 'SUBMITTED', '000000', 1, now());")
        st, r = call(f"/erp/prd/work/{dref}", "DELETE", token=admin)
        check("work remove referenced by workflow rejected 409", st == 409, (st, msg(r)))
        psql(f"DELETE FROM wf_my_business WHERE data_id='{dref}'")
        psql(f"INSERT INTO mq_message_record (id, message_id, exchange, routing_key, message_body, message_type, status, retry_count, max_retry, create_time, update_time) VALUES ({SEED + 2002}, 'P35-MQ-{SUF}', 'erp.topic', 'mes.workorder.release', '{{\"tenantId\": 0, \"woId\": {dref}, \"woNo\": \"P35-MQ\"}}', 'com.nexus.common.mq.message.WorkOrderReleaseMessage', 'SENT', 0, 3, now(), now());")
        st, r = call(f"/erp/prd/work/{dref}", "DELETE", token=admin)
        check("work remove referenced by MQ message rejected 409", st == 409, (st, msg(r)))
        psql(f"DELETE FROM mq_message_record WHERE id={SEED + 2002}")
        st, r = call(f"/erp/prd/work/{dref}", "DELETE", token=admin)
        check("work remove clean draft ok", st == 200 and psql(f"SELECT del_flag FROM prd_work_order WHERE wo_id={dref}") == "1", (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woA_id}", "DELETE", token=admin)
        check("work remove bound source work rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work/999999999", "DELETE", token=admin)
        check("work remove unknown 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/work/abc", "DELETE", token=admin)
        check("work remove invalid ids rejected 400", st == 400, (st, msg(r)))
        print("== ⑨ 下达（release）：来源 / 路线 / 编号规则 / 自动领料 / 派发快照 ==")
        st, r = call(f"/erp/prd/work/release/{woA_id}", "PUT", {}, admin)
        check("release woA -> RELEASED", st == 200 and psql(f"SELECT wo_status FROM prd_work_order WHERE wo_id={woA_id}") == "RELEASED", (st, msg(r)))
        issue_row = psql(f"SELECT issue_id||'|'||status||'|'||issue_type||'|'||total_qty::text FROM wm_production_issue WHERE tenant_id='000000' AND wo_id={woA_id} AND del_flag='0'")
        issue_id_a = issue_row.split("|")[0] if issue_row else "0"
        check("release auto-creates NORMAL production issue with 2 lines total 30",
              issue_row.endswith("|CREATED|NORMAL|30.0000")
              and psql(f"SELECT COUNT(*) FROM wm_production_issue_line WHERE issue_id={issue_id_a} AND del_flag='0'") == "2"
              and psql(f"SELECT string_agg(material_id||'|'||required_qty::text||'|'||current_qty::text||'|'||short_qty::text||'|'||line_status, ',' ORDER BY line_id) FROM wm_production_issue_line WHERE issue_id={issue_id_a} AND del_flag='0'")
              == f"{M_RAW1}|20.0000|20.0000|20.0000|PENDING,{M_SUB}|10.0000|10.0000|10.0000|PENDING", issue_row)
        event_a = f"PRD_WO_000000_{woA_id}"
        check("release enqueues dispatch outbox with sha256 payload",
              psql(f"SELECT status||'|'||event_type||'|'||aggregate_type||'|'||aggregate_id FROM wm_trace_outbox WHERE event_id='{event_a}'") == f"PRD_PENDING|PRD_WORK_ORDER_DISPATCH|PRD_WORK_ORDER|{woA_id}"
              and psql(f"SELECT (encode(sha256(payload::bytea),'hex') = content_hash)::text FROM wm_trace_outbox WHERE event_id='{event_a}'") == "true"
              and psql(f"SELECT (payload::jsonb->>'woId')::text FROM wm_trace_outbox WHERE event_id='{event_a}'") == woA_id,
              psql(f"SELECT status FROM wm_trace_outbox WHERE event_id='{event_a}'"))
        st, r = call(f"/erp/prd/work/release/{woA_id}", "PUT", {}, admin)
        check("release again rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work/release/999999999", "PUT", {}, admin)
        check("release unknown 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/work", "PUT", {"woId": int(woA_id), "remark": "locked"}, admin)
        check("edit released work rejected 409", st == 409, (st, msg(r)))

        st, r = call(f"/erp/prd/work/release/{woM_id}", "PUT", {}, admin)
        check("release manual woM (no routing) ok & no issue created",
              st == 200 and psql(f"SELECT wo_status FROM prd_work_order WHERE wo_id={woM_id}") == "RELEASED"
              and psql(f"SELECT COUNT(*) FROM wm_production_issue WHERE wo_id={woM_id}") == "0", (st, msg(r)))

        psql(
            "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, plan_id, plan_name, source_type, source_id, source_no, material_id, "
            "material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, issued_qty, unit_id, unit_name, "
            "bom_id, bom_version, wo_status, backflush_flag, del_flag, create_time) VALUES "
            f"({WO_BAD}, '000000', 'P35-SQL-BAD-{SUF}', {pid2}, 'P35来源校验计划', 'MATERIAL_REQUIREMENT', {req2}, 'P35-REQ2-{SUF}', {M_RAW1}, "
            f"'P35-RAW1-{SUF}', 'P35原料1', 'P35-1', 10, 0, 0, 0, 26, '件', {BOM_ROOT}, 'V1', 'CREATED', 0, '0', now());"
        )
        st, r = call(f"/erp/prd/work/release/{WO_BAD}", "PUT", {}, admin)
        check("release plan source material mismatch rejected 409",
              st == 409 and psql(f"SELECT wo_status FROM prd_work_order WHERE wo_id={WO_BAD}") == "CREATED", (st, msg(r)))

        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_RT), "unitId": 26, "plannedQty": 1, "bomId": int(BOM_RT), "bomVersion": "V1", "sourceType": "MANUAL", "remark": "P35-rt-conflict"}, admin)
        woRT = str((data(r) or {}).get("wo_id") or "")
        st, r = call(f"/erp/prd/work/release/{woRT}", "PUT", {}, admin)
        check("release BOM routing vs current routing conflict rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_RT2), "unitId": 26, "plannedQty": 1, "bomId": int(BOM_RT2), "bomVersion": "V1", "sourceType": "MANUAL", "remark": "P35-rt-missing"}, admin)
        woRT2 = str((data(r) or {}).get("wo_id") or "")
        st, r = call(f"/erp/prd/work/release/{woRT2}", "PUT", {}, admin)
        check("release BOM routing without current routing rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_RT3), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL", "remark": "P35-rt-multi"}, admin)
        woRT3 = str((data(r) or {}).get("wo_id") or "")
        st, r = call(f"/erp/prd/work/release/{woRT3}", "PUT", {}, admin)
        check("release multiple current routings rejected 409", st == 409, (st, msg(r)))

        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_SERIAL), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL", "remark": "P35-serial"}, admin)
        woSer = str((data(r) or {}).get("wo_id") or "")
        st, r = call(f"/erp/prd/work/release/{woSer}", "PUT", {}, admin)
        check("release freezes product SN rule snapshot",
              st == 200 and psql(f"SELECT rule_id||'|'||prefix FROM prd_trace_number_snapshot WHERE wo_id={woSer} AND rule_type='PRODUCT_SN'") == f"{RULE_SN}|SN", (st, msg(r)))

        print("== ⑩ MES 接收进度与重投 ==")
        st, r = call(f"/erp/prd/work/{woA_id}/mes-receipt", token=admin)
        d = data(r) or {}
        check("mes-receipt after release -> PENDING not retryable",
              st == 200 and d.get("status") == "PENDING" and d.get("retryable") is False and "等待派发" in str(d.get("message")), (st, d))
        st, r = call(f"/erp/prd/work/{woA_id}/mes-dispatch/retry", "PUT", {}, admin)
        check("retry while PENDING rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE wm_trace_outbox SET status='PRD_SENT', attempts=1, next_attempt_at=now() - interval '1 minute' WHERE event_id='{event_a}'")
        st, r = call(f"/erp/prd/work/{woA_id}/mes-receipt", token=admin)
        d = data(r) or {}
        check("mes-receipt PRD_SENT -> AWAITING_MES retryable", st == 200 and d.get("status") == "AWAITING_MES" and d.get("retryable") is True, (st, d))
        psql(f"INSERT INTO mq_dead_letter_record (id, message_id, exchange, routing_key, message_body, error_message, retry_count, status, create_time, message_type) VALUES ({SEED + 2003}, '{event_a}', 'erp.topic', 'mes.workorder.release', '{{}}', 'P35 dead', 1, 'PENDING', now(), 'com.nexus.common.mq.message.WorkOrderReleaseMessage');")
        st, r = call(f"/erp/prd/work/{woA_id}/mes-receipt", token=admin)
        d = data(r) or {}
        check("mes-receipt with dead letter -> FAILED retryable", st == 200 and d.get("status") == "FAILED" and d.get("retryable") is True, (st, d))
        psql(f"DELETE FROM mq_dead_letter_record WHERE id={SEED + 2003}")
        st, r = call(f"/erp/prd/work/{woA_id}/mes-dispatch/retry", "PUT", {}, admin)
        d = data(r) or {}
        check("retry requeues PRD_SENT -> PENDING",
              st == 200 and d.get("status") == "PENDING"
              and psql(f"SELECT status FROM wm_trace_outbox WHERE event_id='{event_a}'") == "PRD_PENDING", (st, d, msg(r)))

        psql(f"INSERT INTO pro_work_order (mes_wo_id, tenant_id, erp_wo_id, wo_no, material_id, planned_qty, bom_id, wo_status, del_flag, create_time) VALUES ({MES_M}, '000000', {woM_id}, 'P35-MES-M-{SUF}', {M_MAN}, 6, {BOM_MAN}, 'RELEASED', '0', now());")
        st, r = call(f"/erp/prd/work/{woM_id}/mes-receipt", token=admin)
        d = data(r) or {}
        check("mes-receipt RECEIVED when MES work order exists",
              st == 200 and d.get("status") == "RECEIVED" and str(d.get("mesWoId")) == MES_M and d.get("woNo") == f"P35-MES-M-{SUF}", (st, d))
        st, r = call(f"/erp/prd/work/{woM_id}/mes-dispatch/retry", "PUT", {}, admin)
        check("retry on RECEIVED returns receipt idempotently", st == 200 and (data(r) or {}).get("status") == "RECEIVED", (st, data(r)))
        st, r = call(f"/erp/prd/work/list?woNo={woM.get('wo_no')}", token=admin)
        rowm = (r.get("rows") or [{}])[0]
        check("work list shows mes_wo_id & handoff block",
              st == 200 and str(rowm.get("mes_wo_id")) == MES_M and rowm.get("close_allowed") is False
              and "MES" in str(rowm.get("lifecycle_action_message") or ""), rowm)

        print("== ⑪ 开工（start） ==")
        st, r = call(f"/erp/prd/work/start/{woA_id}", "PUT", {}, admin)
        check("start woA (has issue) -> IN_PROGRESS with actual_start_date",
              st == 200 and psql(f"SELECT (wo_status='IN_PROGRESS' AND actual_start_date IS NOT NULL)::text FROM prd_work_order WHERE wo_id={woA_id}") == "true", (st, msg(r)))
        st, r = call(f"/erp/prd/work/start/{woA_id}", "PUT", {}, admin)
        check("start again rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work/start/999999999", "PUT", {}, admin)
        check("start unknown 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "bomId": int(BOM_MAN), "bomVersion": "V1", "sourceType": "MANUAL", "remark": "P35-noissue"}, admin)
        woN = str((data(r) or {}).get("wo_id") or "")
        call(f"/erp/prd/work/release/{woN}", "PUT", {}, admin)
        st, r = call(f"/erp/prd/work/start/{woN}", "PUT", {}, admin)
        check("start non-backflush without issue rejected 409", st == 409, (st, msg(r)))

        print("== ⑫ 完工（complete：报工实绩 / 计划自动完工 / 销售回写 / 过账意图） ==")
        st, r = call(f"/erp/prd/work/complete/{woA_id}", "PUT", {}, admin)
        check("complete without reports rejected 409", st == 409, (st, msg(r)))
        psql(f"INSERT INTO prd_work_report (report_id, tenant_id, report_no, report_type, report_status, wo_id, wo_no, material_id, material_code, material_name, reported_qty, good_qty, scrap_qty, del_flag, create_time) VALUES ({SEED + 2011}, '000000', 'P35-RPT-{SUF}', 'NORMAL', 'SUBMITTED', {woA_id}, '{woA.get('wo_no')}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 10, 9, 1, '0', now());")
        st, r = call(f"/erp/prd/work/complete/{woA_id}", "PUT", {}, admin)
        check("complete with pending (SUBMITTED) report rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE prd_work_report SET report_status='APPROVED' WHERE report_id={SEED + 2011}; UPDATE prd_work_order SET completed_qty=10, scrap_qty=1 WHERE wo_id={woA_id};")
        psql(f"UPDATE wm_trace_outbox SET status='PRD_WITHDRAWN', next_attempt_at=NULL WHERE event_id='{event_a}';")
        st, r = call(f"/erp/prd/work/complete/{woA_id}", "PUT", {}, admin)
        check("complete by approved reports -> COMPLETED & plan auto COMPLETED",
              st == 200 and psql(f"SELECT (wo_status='COMPLETED' AND actual_end_date IS NOT NULL)::text FROM prd_work_order WHERE wo_id={woA_id}") == "true"
              and psql(f"SELECT status FROM prd_production_plan WHERE plan_id={pid1}") == "COMPLETED",
              (st, msg(r), psql(f"SELECT status FROM prd_production_plan WHERE plan_id={pid1}")))
        event_c = f"PRD_COMPLETE_000000_{woA_id}"
        check("complete enqueues ordinary completion outbox PRD_COMPLETE_PENDING",
              psql(f"SELECT status||'|'||event_type||'|'||aggregate_type FROM wm_trace_outbox WHERE event_id='{event_c}'") == "PRD_COMPLETE_PENDING|PRD_ORDINARY_COMPLETION|PRD_WORK_ORDER_COMPLETION"
              and psql(f"SELECT (encode(sha256(payload::bytea),'hex') = content_hash)::text FROM wm_trace_outbox WHERE event_id='{event_c}'") == "true",
              psql(f"SELECT status FROM wm_trace_outbox WHERE event_id='{event_c}'"))
        check("complete writes back sales production qty",
              q(psql(f"SELECT production_qty::text FROM so_sales_order_line WHERE line_id={SOL}")) == 9.0,
              psql(f"SELECT production_qty::text FROM so_sales_order_line WHERE line_id={SOL}"))
        st, r = call(f"/erp/prd/work/complete/{woA_id}", "PUT", {}, admin)
        check("complete again idempotent on COMPLETED", st == 200, (st, msg(r)))

        psql(
            "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, issued_qty, unit_id, unit_name, wo_status, backflush_flag, del_flag, create_time) VALUES "
            f"({WO3}, '000000', 'P35-SQL-3-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 5, 4, 0, 0, 26, '件', 'IN_PROGRESS', 0, '0', now()),"
            f"({WO4}, '000000', 'P35-SQL-4-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 5, 3, 0, 0, 26, '件', 'IN_PROGRESS', 0, '0', now()),"
            f"({WO5}, '000000', 'P35-SQL-5-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 5, 5, 0, 0, 26, '件', 'IN_PROGRESS', 0, '0', now()),"
            f"({WO6}, '000000', 'P35-SQL-6-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 5, 0, 0, 0, 26, '件', 'IN_PROGRESS', 0, '0', now()),"
            f"({WO7}, '000000', 'P35-SQL-7-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 5, 0, 0, 0, 26, '件', 'IN_PROGRESS', 0, '0', now()),"
            f"({WO8}, '000000', 'P35-SQL-8-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 5, 0, 0, 0, 26, '件', 'RELEASED', 0, '0', now()),"
            f"({WO9}, '000000', 'P35-SQL-9-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 'P35-R', 5, 0, 0, 0, 26, '件', 'CREATED', 0, '0', now());"
            f"UPDATE prd_work_order SET source_type='NCR_SUPPLEMENT' WHERE wo_id={WO9};"
            f"UPDATE prd_work_order SET actual_start_date=now() WHERE wo_id={WO7};"
            "INSERT INTO prd_work_report (report_id, tenant_id, report_no, report_type, report_status, wo_id, wo_no, material_id, material_code, material_name, reported_qty, good_qty, scrap_qty, del_flag, create_time) VALUES "
            f"({REPORT3}, '000000', 'P35-RPT-3-{SUF}', 'NORMAL', 'APPROVED', {WO3}, 'P35-SQL-3-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 5, 5, 0, '0', now()),"
            f"({REPORT5}, '000000', 'P35-RPT-5-{SUF}', 'NORMAL', 'APPROVED', {WO5}, 'P35-SQL-5-{SUF}', {M_ROOT}, 'P35-ROOT-{SUF}', 'P35成品', 5, 4, 0, '0', now());"
            "INSERT INTO wm_production_recpt (recpt_id, tenant_id, recpt_code, wo_id, wo_no, material_id, quantity, warehouse_id, status, stage_source_id, del_flag, create_time) VALUES "
            f"({STAGE_RECPT}, '000000', 'P35-RC-6-{SUF}', {WO6}, 'P35-SQL-6-{SUF}', {M_ROOT}, 1, 1, 'EXECUTED', {SEED + 2012}, '0', now());"
            f"INSERT INTO wm_trace_outbox (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, payload, content_hash, status, attempts, created_at, updated_at) VALUES ('PRD_WO_000000_{WO8}', '000000', 'ERP_PRD', 'PRD_WORK_ORDER', {WO8}, 1, 'PRD_WORK_ORDER_DISPATCH', 1, '{{}}', 'h', 'PRD_SENT', 1, now(), now());"
        )
        st, r = call(f"/erp/prd/work/complete/{WO3}", "PUT", {}, admin)
        check("complete qty mismatch with approved reports rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/complete/{WO4}", "PUT", {}, admin)
        check("complete with qty but no approved reports rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/complete/{WO5}", "PUT", {}, admin)
        check("complete invalid report qty rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/complete/{WO6}", "PUT", {}, admin)
        check("complete stage-received work rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/complete/{woM_id}", "PUT", {}, admin)
        check("complete dispatched work rejected 409", st == 409, (st, msg(r)))

        print("== ⑬ 关闭（close：过账未办结 / 撤回派发 / 执行实绩阻塞 / 补制） ==")
        st, r = call(f"/erp/prd/work/close/{woA_id}", "PUT", {}, admin)
        check("close completed with pending completion posting rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE wm_trace_outbox SET status='PRD_COMPLETE_APPLIED' WHERE event_id='{event_c}'")
        st, r = call(f"/erp/prd/work/close/{woA_id}", "PUT", {}, admin)
        check("close completed after posting applied -> CLOSED",
              st == 200 and psql(f"SELECT wo_status FROM prd_work_order WHERE wo_id={woA_id}") == "CLOSED", (st, msg(r)))
        st, r = call(f"/erp/prd/work/close/{woA_id}", "PUT", {}, admin)
        check("close again idempotent", st == 200, (st, msg(r)))

        st, r = call(f"/erp/prd/work/close/{woN}", "PUT", {}, admin)
        check("close released work with unclaimed dispatch withdraws & closes",
              st == 200 and psql(f"SELECT wo_status FROM prd_work_order WHERE wo_id={woN}") == "CLOSED"
              and psql(f"SELECT status FROM wm_trace_outbox WHERE event_id='PRD_WO_000000_{woN}'") == "PRD_WITHDRAWN", (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woN}/mes-receipt", token=admin)
        check("mes-receipt after withdraw -> WITHDRAWN", st == 200 and (data(r) or {}).get("status") == "WITHDRAWN", (st, data(r)))

        st, r = call(f"/erp/prd/work/close/{woM_id}", "PUT", {}, admin)
        check("close work accepted by MES rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/close/{WO7}", "PUT", {}, admin)
        check("close in-progress work rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/close/{WO8}", "PUT", {}, admin)
        check("close work with sent dispatch rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/close/{WO9}", "PUT", {}, admin)
        check("close supplement work rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/work/close/999999999", "PUT", {}, admin)
        check("close unknown 404", st == 404, (st, msg(r)))

        print("== ⑭ 审批提交 / 流程实例 ==")
        st, r = call("/erp/prd/work", "POST", {"materialId": int(M_MAN), "unitId": 26, "plannedQty": 1, "sourceType": "MANUAL", "remark": "P35-submit"}, admin)
        woS_id = str((data(r) or {}).get("wo_id") or "")
        st, r = call(f"/erp/prd/work/{woS_id}/submit", "POST", {}, admin)
        check("submit without selectFlowId rejected 400", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woS_id}/submit?selectFlowId=999999999", "POST", {}, admin)
        check("submit invalid flow rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woS_id}/submit?selectFlowId=1", "POST", {}, admin)
        d = data(r) or {}
        proc_id = d.get("proc_ins_id")
        check("submit sets APPROVING & creates workflow record",
              st == 200 and d.get("status") == "APPROVING" and str(proc_id) == f"WO-{woS_id}-1"
              and psql(f"SELECT wo_status FROM prd_work_order WHERE wo_id={woS_id}") == "APPROVING"
              and psql(f"SELECT process_instance_id FROM wf_my_business WHERE tenant_id='000000' AND data_id='{woS_id}' AND service_impl_name='prdWorkOrderService'") == str(proc_id), (st, d, msg(r)))
        st, r = call(f"/erp/prd/work/{woS_id}/submit?selectFlowId=1", "POST", {}, admin)
        check("submit again rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woS_id}/proc", token=admin)
        check("proc returns process instance id", st == 200 and data(r) == proc_id, (st, data(r)))
        st, r = call(f"/erp/prd/work/{woM_id}/proc", token=admin)
        check("proc without workflow returns null", st == 200 and data(r) is None, (st, data(r)))
        st, r = call("/erp/prd/work/999999999/proc", token=admin)
        check("proc unknown work returns null", st == 200 and data(r) is None, (st, data(r)))

        print("== ⑮ 编号规则补绑（bind-trace-number-rules） ==")
        psql(
            "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, issued_qty, unit_id, unit_name, wo_status, backflush_flag, del_flag, create_time) VALUES "
            f"({WO_S}, '000000', 'P35-SQL-S-{SUF}', {M_SERIAL}, 'P35-SER-{SUF}', 'P35序列件', 'P35-SE', 1, 0, 0, 0, 26, '件', 'RELEASED', 0, '0', now()),"
            f"({WO_S2}, '000000', 'P35-SQL-S2-{SUF}', {M_SERIAL2}, 'P35-SER2-{SUF}', 'P35无规则序列件', 'P35-S2', 1, 0, 0, 0, 26, '件', 'RELEASED', 0, '0', now()),"
            f"({WO_S3}, '000000', 'P35-SQL-S3-{SUF}', {M_SERIAL3}, 'P35-SER3-{SUF}', 'P35默认规则序列件', 'P35-S3', 1, 0, 0, 0, 26, '件', 'RELEASED', 0, '0', now());"
        )
        st, r = call(f"/erp/prd/work/{woS_id}/bind-trace-number-rules", "POST", {}, admin)
        check("bind trace rules on non-released work rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{WO_S}/bind-trace-number-rules", "POST", {}, admin)
        check("bind trace rules freezes PRODUCT_SN snapshot",
              st == 200 and psql(f"SELECT rule_type||'|'||rule_id||'|'||prefix||'|'||seq_length||'|'||rule_version FROM prd_trace_number_snapshot WHERE tenant_id='000000' AND wo_id={WO_S} AND material_id={M_SERIAL}") == f"PRODUCT_SN|{RULE_SN}|SN|4|1", (st, msg(r)))
        st, r = call(f"/erp/prd/work/{WO_S}/bind-trace-number-rules", "POST", {}, admin)
        check("bind trace rules again idempotent (single snapshot)",
              st == 200 and psql(f"SELECT COUNT(*) FROM prd_trace_number_snapshot WHERE wo_id={WO_S}") == "1", (st, msg(r)))
        st, r = call(f"/erp/prd/work/{WO_S2}/bind-trace-number-rules", "POST", {}, admin)
        check("bind trace rules without rule rejected 409", st == 409, (st, msg(r)))
        psql("DELETE FROM bd_trace_number_default WHERE tenant_id='000000' AND rule_type='PRODUCT_SN';")
        psql(f"INSERT INTO bd_trace_number_default (tenant_id, rule_type, rule_id) VALUES ('000000', 'PRODUCT_SN', {RULE_SN});")
        st, r = call(f"/erp/prd/work/{WO_S3}/bind-trace-number-rules", "POST", {}, admin)
        check("bind trace rules falls back to tenant default rule",
              st == 200 and psql(f"SELECT rule_id FROM prd_trace_number_snapshot WHERE wo_id={WO_S3} AND rule_type='PRODUCT_SN'") == RULE_SN, (st, msg(r)))
        psql("DELETE FROM bd_trace_number_default WHERE tenant_id='000000' AND rule_type='PRODUCT_SN';")

        print("== ⑯ 独立备料（prepare-issue） ==")
        st, r = call(f"/erp/prd/work/{woM_id}/prepare-issue", "PUT", {}, admin)
        check("prepare-issue without MES frozen components rejected 409", st == 409, (st, msg(r)))
        psql(
            "INSERT INTO pro_work_order_bom_line (wo_bom_line_id, tenant_id, mes_wo_id, bom_id, bom_detail_id, child_material_id, "
            "quantity_per_parent, loss_rate, total_quantity, sequence_num, backflush_flag, del_flag) VALUES "
            f"({MES_M_LINE1}, '000000', {MES_M}, {BOM_MAN}, {D4}, {M_RAW1}, 2, 0, 2, 10, 0, '0'),"
            f"({MES_M_LINE2}, '000000', {MES_M}, {BOM_MAN}, {D5}, {M_SUB}, 1, 0, 1, 20, 0, '0');"
        )
        st, r = call(f"/erp/prd/work/{woM_id}/prepare-issue", "PUT", {}, admin)
        req_no = str(data(r) or "")
        check("prepare-issue creates independent WORK_ORDER demand + issue",
              st == 200 and req_no.startswith("REQ")
              and psql(f"SELECT source_type||'|'||status||'|'||bom_id||'|'||material_id||'|'||total_material_types||'|'||total_required_quantity::text FROM prd_material_requirement WHERE tenant_id='000000' AND issue_wo_id={woM_id} AND del_flag='0'")
              == f"WORK_ORDER|CONFIRMED|{BOM_MAN}|{M_MAN}|2|6.0000"
              and psql(f"SELECT string_agg(material_id||'|'||required_quantity::text, ',' ORDER BY detail_id) FROM prd_material_requirement_detail WHERE requirement_id=(SELECT requirement_id FROM prd_material_requirement WHERE issue_wo_id={woM_id} AND del_flag='0')")
              == f"{M_RAW1}|12.0000,{M_SUB}|6.0000"
              and psql(f"SELECT COUNT(*)||'|'||MIN(total_qty::text) FROM wm_production_issue WHERE wo_id={woM_id} AND del_flag='0'") == "1|18.0000", (st, req_no, msg(r)))
        st, r = call(f"/erp/prd/work/{woM_id}/prepare-issue", "PUT", {}, admin)
        check("prepare-issue replay returns same requirement no & no duplicates",
              st == 200 and data(r) == req_no
              and psql(f"SELECT COUNT(*) FROM prd_material_requirement WHERE issue_wo_id={woM_id} AND del_flag='0'") == "1"
              and psql(f"SELECT COUNT(*) FROM wm_production_issue WHERE wo_id={woM_id} AND del_flag='0'") == "1", (st, data(r), msg(r)))
        st, r = call(f"/erp/prd/work/start/{woM_id}", "PUT", {}, admin)
        check("start woM after prepare-issue -> IN_PROGRESS", st == 200 and psql(f"SELECT wo_status FROM prd_work_order WHERE wo_id={woM_id}") == "IN_PROGRESS", (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woA_id}/prepare-issue", "PUT", {}, admin)
        check("prepare-issue on plan-based work rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woSer}/prepare-issue", "PUT", {}, admin)
        check("prepare-issue on unsupported work rejected 409", st == 409, (st, msg(r)))

        print("== ⑰ 直接组件补链（direct-component-link） ==")
        psql(
            "INSERT INTO prd_work_order (wo_id, tenant_id, wo_no, material_id, material_code, material_name, material_spec, planned_qty, completed_qty, scrap_qty, issued_qty, unit_id, unit_name, bom_id, bom_version, wo_status, backflush_flag, del_flag, create_time) VALUES "
            f"({PROD_WO}, '000000', 'P35-PROD-{SUF}', {M_SUB}, 'P35-SUB-{SUF}', 'P35半成品', 'P35-S', 20, 20, 0, 0, 26, '件', {BOM_SUB}, 'V1', 'COMPLETED', 0, '0', now());"
            "INSERT INTO wm_batch (batch_id, tenant_id, batch_code, material_id, material_code, material_name, material_spec, warehouse_id, warehouse_code, warehouse_name, quantity, received_qty, status, source_doc_type, source_doc_id, del_flag, create_time) VALUES "
            f"({BATCH_X}, '000000', 'P35-B-{SUF}', {M_SUB}, 'P35-SUB-{SUF}', 'P35半成品', 'P35-S', 1, 'WH001', '原料仓库', 20, 20, 'ACTIVE', 'PRD_WORK_ORDER', {PROD_WO}, '0', now());"
            "INSERT INTO wm_production_recpt (recpt_id, tenant_id, recpt_code, wo_id, wo_no, material_id, material_code, material_name, quantity, warehouse_id, location_id, status, batch_id, batch_code, del_flag, create_time) VALUES "
            f"({RECPT_X}, '000000', 'P35-RC-P-{SUF}', {PROD_WO}, 'P35-PROD-{SUF}', {M_SUB}, 'P35-SUB-{SUF}', 'P35半成品', 20, 1, {LOC_X}, 'EXECUTED', {BATCH_X}, 'P35-B-{SUF}', '0', now());"
            "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, location_id, location_code, stock_quantity, reserved_quantity, unit_cost, total_cost, frozen_flag, version, tracking_version, recpt_date, expire_date, del_flag, create_time) VALUES "
            f"({STOCK_X}, '000000', {M_SUB}, 'P35-SUB-{SUF}', 'P35半成品', 'P35-S', '26', '件', {BATCH_X}, 'P35-B-{SUF}', 1, 'WH001', '原料仓库', {LOC_X}, 'P35LOC', 20, 0, 10, 200, 0, 1, 1, '2026-12-01', '2027-06-30', '0', now());"
            "INSERT INTO wm_material_stock_tx (tx_id, tx_type, material_id, warehouse_id, material_stock_id, tracking_version, tenant_id, material_code, material_name, material_spec, base_uom_id, batch_id, batch_code, location_id, source_doc_type, source_doc_id, tx_flag, tx_quantity, before_quantity, after_quantity, posting_group_id, tx_date, del_flag, create_time) VALUES "
            f"({TX_X}, 'PRODUCTION_IN', {M_SUB}, 1, {STOCK_X}, 1, '000000', 'P35-SUB-{SUF}', 'P35半成品', 'P35-S', '26', {BATCH_X}, 'P35-B-{SUF}', {LOC_X}, 'PRD_WORK_ORDER', {PROD_WO}, 1, 20, 0, 20, {PG_X}, now(), '0', now());"
            "INSERT INTO wm_trace_posting_group (posting_group_id, tenant_id, command_id, source_doc_type, source_doc_id, source_doc_line_id, detail_version, tx_type, material_id, quantity, amount, fingerprint, content_hash, source_hash, policy_version, status, created_at, updated_at) VALUES "
            f"({PG_X}, '000000', 'P35-CMD-{SUF}', 'PRD_WORK_ORDER', {PROD_WO}, 0, 1, 'PRODUCTION_IN_BATCH', {M_SUB}, 20, 200, 'P35FP', 'P35CH', 'P35SH', 1, 'POSTED', now(), now());"
        )
        body3 = {"planId": int(pid3), "sourceType": "MATERIAL_REQUIREMENT", "sourceId": int(REQ3), "materialId": int(M_ROOT),
                 "unitId": 26, "bomId": int(BOM_ROOT), "bomVersion": "V1", "plannedQty": 10, "planStartDate": TODAY, "planEndDate": END_ISO, "remark": "P35-link"}
        st, r = call("/erp/prd/work", "POST", body3, admin)
        woL2 = str((data(r) or {}).get("wo_id") or "")
        st, r = call(f"/erp/prd/work/release/{woL2}", "PUT", {}, admin)
        check("plan P3 work released with issue from root detail only",
              st == 200 and psql(f"SELECT COUNT(*) FROM wm_production_issue_line l JOIN wm_production_issue i ON i.issue_id=l.issue_id WHERE i.wo_id={woL2} AND l.del_flag='0'") == "1", (st, msg(r)))
        psql(
            "INSERT INTO pro_work_order (mes_wo_id, tenant_id, erp_wo_id, wo_no, material_id, planned_qty, bom_id, wo_status, del_flag, create_time) VALUES "
            f"({MES_L}, '000000', {woL2}, 'P35-MES-L2-{SUF}', {M_ROOT}, 10, {BOM_ROOT}, 'RELEASED', '0', now());"
            "INSERT INTO pro_work_order_bom_line (wo_bom_line_id, tenant_id, mes_wo_id, bom_id, bom_detail_id, child_material_id, "
            "quantity_per_parent, loss_rate, total_quantity, sequence_num, backflush_flag, del_flag) VALUES "
            f"({MES_LINE}, '000000', {MES_L}, {BOM_ROOT}, {D2}, {M_SUB}, 1, 0, 1, 20, 0, '0');"
        )
        st, r = call(f"/erp/prd/work/{woL2}/direct-component-link?bomDetailId={D2}&batchId={BATCH_X}", "PUT", {}, admin)
        check("direct-component-link on RELEASED work rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woL2}/direct-component-link?bomDetailId={D2}", "PUT", {}, admin)
        check("direct-component-link missing batchId rejected 400", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woL2}/direct-component-link?bomDetailId=999999999&batchId={BATCH_X}", "PUT", {}, admin)
        check("direct-component-link unknown frozen line rejected 409", st == 409, (st, msg(r)))

        st, r = call("/erp/prd/work", "POST", {**body3, "remark": "P35-link2"}, admin)
        woL = str((data(r) or {}).get("wo_id") or "")
        call(f"/erp/prd/work/release/{woL}", "PUT", {}, admin)
        call(f"/erp/prd/work/start/{woL}", "PUT", {}, admin)
        psql(f"UPDATE pro_work_order SET erp_wo_id={woL}, wo_no='P35-MES-L-{SUF}', wo_status='IN_PROGRESS' WHERE mes_wo_id={MES_L};")
        st, r = call(f"/erp/prd/work/{woL}/direct-component-link?bomDetailId={D2}&batchId=999999999", "PUT", {}, admin)
        check("direct-component-link unknown batch rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/work/{woL}/direct-component-link?bomDetailId={D2}&batchId={BATCH_X}", "PUT", {}, admin)
        d = data(r) or {}
        new_detail = str(d.get("requirementDetailId") or "")
        hash1 = str(d.get("policySnapshotHash") or "")
        check("direct-component-link appends direct component detail & updates head",
              st == 200 and new_detail.isdigit() and str(d.get("batchId")) == BATCH_X and q(d.get("quantity")) == 10.0 and len(hash1) == 64
              and psql(f"SELECT source_type||'|'||unit||'|'||required_quantity::text||'|'||stock_quantity::text||'|'||shortage_quantity::text||'|'||operation_step||'|'||backflush_flag||'|'||remark FROM prd_material_requirement_detail WHERE detail_id={new_detail}")
              == "PROCESS|26|10.0000|20.0000|0.0000|20|0|原工单冻结组件直领补链"
              and psql(f"SELECT total_material_types||'|'||total_required_quantity::text FROM prd_material_requirement WHERE requirement_id={REQ3}") == "2|30.0000",
              (st, d, msg(r)))
        st, r = call(f"/erp/prd/work/{woL}/direct-component-link?bomDetailId={D2}&batchId={BATCH_X}", "PUT", {}, admin)
        d2 = data(r) or {}
        check("direct-component-link replay returns same detail & hash",
              st == 200 and str(d2.get("requirementDetailId")) == new_detail and str(d2.get("policySnapshotHash")) == hash1, (st, d2, msg(r)))
        psql(f"UPDATE prd_material_requirement_detail SET required_quantity=5 WHERE detail_id={new_detail};")
        st, r = call(f"/erp/prd/work/{woL}/direct-component-link?bomDetailId={D2}&batchId={BATCH_X}", "PUT", {}, admin)
        check("direct-component-link conflicting existing detail rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE prd_material_requirement_detail SET required_quantity=10 WHERE detail_id={new_detail};")

        print("== ⑱ 多语言 ==")
        st, r = call("/erp/prd/work/list?lang=en", token=admin)
        check("en work list ok", st == 200 and isinstance(r.get("rows"), list), (st, msg(r)))
        st, r = call("/erp/prd/work/release/999999999?lang=en", "PUT", {}, admin)
        check("en error message non-empty", st == 404 and len(msg(r)) > 0, (st, msg(r)))
    except Exception as exc:  # noqa: BLE001
        import traceback
        traceback.print_exc()
        check("phase35 unexpected error", False, str(exc))
    finally:
        cleanup()

    print(f"\nRESULT: PASS={P} FAIL={F}")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
