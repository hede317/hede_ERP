#!/usr/bin/env python3
"""hede_ERP Day 25 / Batch P-3：erp/prd 生产计划与物料需求原版路径（2 Controller / 21 接口）。
覆盖：
- PrdProductionPlanController 12：list / export / get / add（仅草稿、计划名必填、自动单号）/ edit（引用锁定字段、
  非草稿拒绝）/ remove（引用/非草稿拒绝、批量、非法 ID）/ updateVersion（版本递增）/ confirm / release /
  calculateBom（根 BOM 校验、生效期与状态过滤）/ generateMaterialRequirementsWithDetails（多层 BOM 展开、损耗率向上取整、
  虚拟件跳层、合并同料、净需求=合格可供量-安全库存、幂等与根需求核验、循环引用）/
  generateWorkOrders（根需求校验、精度/单位/物料/版本校验、幂等与部分已有工单提示）；
- PrdMaterialRequirementController 9：list / export / get（含明细）/ add（根物料绑定、明细主键禁止、计划状态）/
  edit（结构锁、引用锁、明细差量保存）/ remove / listDetailsByPlanNo / treeByPlanNo / importBomDetails；
- 权限 403（buyer）/ 租户隔离（t2admin）。

前置：后端 127.0.0.1:8082（迁移 001~033）。
"""
import json
import random
import re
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
M_PSUB = str(SEED + 6)
M_RAW4 = str(SEED + 7)
M_ALT = str(SEED + 8)
M_CYC_A = str(SEED + 9)
M_CYC_B = str(SEED + 10)
M_UNIT = str(SEED + 11)
M_EMPTY = str(SEED + 12)
# BOM
BOM_ROOT = str(SEED + 21)
BOM_SUB = str(SEED + 22)
BOM_PHANTOM = str(SEED + 23)
BOM_PSUB = str(SEED + 24)
BOM_EMPTY = str(SEED + 25)
BOM_INACTIVE = str(SEED + 26)
BOM_EXPIRED = str(SEED + 27)
BOM_CYC_A = str(SEED + 28)
BOM_CYC_B = str(SEED + 29)
BOM_UNIT = str(SEED + 30)
# 明细
D1, D2, D3, D4, D5 = str(SEED + 41), str(SEED + 42), str(SEED + 43), str(SEED + 44), str(SEED + 45)
D6, D7, D8, D9, D10 = str(SEED + 46), str(SEED + 47), str(SEED + 48), str(SEED + 49), str(SEED + 50)
D11, D12, D13, D14 = str(SEED + 51), str(SEED + 52), str(SEED + 53), str(SEED + 54)
# 销售订单
SO = str(SEED + 61)
SOL = str(SEED + 62)
SOL2 = str(SEED + 63)
# 库存
ST_OK = str(SEED + 71)
ST_FROZEN = str(SEED + 72)
ST_EXPIRED = str(SEED + 73)
# 单位
UOM = str(SEED + 81)
REQ_H2 = str(SEED + 91)

PLAN_A_NO = f"P34PLAN-A-{SUF}"
PLAN_H_NO = f"P34PLAN-H-{SUF}"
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
    """把数量文本转成 float 便于比较。"""
    try:
        return float(str(text))
    except Exception:
        return None


def plan_id(no):
    return psql(f"SELECT plan_id FROM prd_production_plan WHERE tenant_id='000000' AND plan_no='{no}' AND del_flag='0'")


def add_plan(no, name, **kw):
    body = {"planName": name, "totalQuantity": 10, "remark": "P34-" + name}
    if no:
        body["planNo"] = no
    body.update(kw)
    st, r = call("/erp/prd/plan", "POST", body, ADMIN)
    pid = psql(f"SELECT plan_id FROM prd_production_plan WHERE tenant_id='000000' AND plan_name='{name}' AND del_flag='0' ORDER BY plan_id DESC LIMIT 1")
    return st, r, pid


def cleanup():
    psql(
        "DELETE FROM prd_work_order WHERE tenant_id='000000' AND (material_code LIKE 'P34-%' OR plan_id IN (SELECT plan_id FROM prd_production_plan WHERE tenant_id='000000' AND (plan_name LIKE 'P34%' OR plan_no LIKE 'P34%')));"
        "DELETE FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id IN (SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND (plan_no LIKE 'P34%' OR requirement_no LIKE 'P34%' OR material_code LIKE 'P34-%'));"
        "DELETE FROM prd_material_requirement WHERE tenant_id='000000' AND (plan_no LIKE 'P34%' OR requirement_no LIKE 'P34%' OR material_code LIKE 'P34-%');"
        "DELETE FROM prd_production_plan WHERE tenant_id='000000' AND (plan_name LIKE 'P34%' OR plan_no LIKE 'P34%' OR remark LIKE 'P34%');"
        "DELETE FROM wm_material_stock WHERE tenant_id='000000' AND material_code LIKE 'P34-%';"
        "DELETE FROM bd_bom_detail WHERE tenant_id='000000' AND bom_id IN (SELECT bom_id FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P34BOM-%');"
        "DELETE FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P34BOM-%';"
        "DELETE FROM so_sales_order_line WHERE tenant_id='000000' AND so_id IN (SELECT so_id FROM so_sales_order_header WHERE tenant_id='000000' AND so_no LIKE 'SO-P34-%');"
        "DELETE FROM so_sales_order_header WHERE tenant_id='000000' AND so_no LIKE 'SO-P34-%';"
        "DELETE FROM bd_unit_of_measure WHERE tenant_id='000000' AND uom_code LIKE 'P34U-%';"
        "DELETE FROM bd_material WHERE tenant_id='000000' AND material_code LIKE 'P34-%';"
    )


def main():
    global ADMIN
    admin = login("admin")
    ADMIN = admin
    keeper = login("keeper")
    buyer = login("buyer")
    t2admin = login("t2admin", tenant="100001")
    check("demo users login", all([admin, keeper, buyer, t2admin]))
    cleanup()

    print("== ① 夹具：12 物料 / 10 BOM / 14 明细 / 销售行 / 3 库存 / 专属单位 ==")
    psql(
        "INSERT INTO bd_unit_of_measure (uom_id, tenant_id, uom_code, uom_name, uom_symbol, category, is_base, primary_id, "
        "primary_name, conversion_rate, status, sort_order, quantity_scale, conversion_version, conversion_verified_at, del_flag, create_time) VALUES "
        f"({UOM}, '000000', 'P34U-{SUF}', 'P34单位', 'p34', '数量', 1, {UOM}, 'P34单位', 1, 1, 1, 0, 'Q-P34-{SUF}', now(), '0', now());"
        "INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, "
        "base_uom_id, status, is_serial_manage, inspection_required, source_type, is_phantom, safety_stock, del_flag, create_time) VALUES "
        f"({M_ROOT}, '000000', 'P34-ROOT-{SUF}', 'P34成品', 'P34-R', 1, 2, 26, 1, 0, 0, 'PROCESS', 0, 0, '0', now()),"
        f"({M_SUB}, '000000', 'P34-SUB-{SUF}', 'P34半成品', 'P34-S', 1, 2, 26, 1, 0, 0, 'PROCESS', 0, 0, '0', now()),"
        f"({M_RAW1}, '000000', 'P34-RAW1-{SUF}', 'P34原料1', 'P34-1', 1, 1, 26, 1, 0, 0, 'PROCUREMENT', 0, 5, '0', now()),"
        f"({M_RAW2}, '000000', 'P34-RAW2-{SUF}', 'P34原料2', 'P34-2', 1, 1, 26, 1, 0, 0, 'PROCUREMENT', 0, 0, '0', now()),"
        f"({M_PHANTOM}, '000000', 'P34-PHAN-{SUF}', 'P34虚拟件', 'P34-PH', 1, 2, 26, 1, 0, 0, 'PROCESS', 1, 0, '0', now()),"
        f"({M_PSUB}, '000000', 'P34-PSUB-{SUF}', 'P34虚拟下级件', 'P34-PS', 1, 2, 26, 1, 0, 0, 'PROCESS', 0, 0, '0', now()),"
        f"({M_RAW4}, '000000', 'P34-RAW4-{SUF}', 'P34原料4', 'P34-4', 1, 1, 26, 1, 0, 0, 'PROCUREMENT', 0, 0, '0', now()),"
        f"({M_ALT}, '000000', 'P34-ALT-{SUF}', 'P34替代料', 'P34-A', 1, 1, 26, 1, 0, 0, 'PROCUREMENT', 0, 0, '0', now()),"
        f"({M_CYC_A}, '000000', 'P34-CYCA-{SUF}', 'P34循环A', 'P34-CA', 1, 2, 26, 1, 0, 0, 'PROCESS', 0, 0, '0', now()),"
        f"({M_CYC_B}, '000000', 'P34-CYCB-{SUF}', 'P34循环B', 'P34-CB', 1, 2, 26, 1, 0, 0, 'PROCESS', 0, 0, '0', now()),"
        f"({M_UNIT}, '000000', 'P34-UNIT-{SUF}', 'P34单位测试件', 'P34-U', 1, 2, {UOM}, 1, 0, 0, 'PROCESS', 0, 0, '0', now()),"
        f"({M_EMPTY}, '000000', 'P34-EMPTY-{SUF}', 'P34空BOM件', 'P34-E', 1, 2, 26, 1, 0, 0, 'PROCESS', 0, 0, '0', now());"
        "INSERT INTO bd_bom (bom_id, tenant_id, parent_material_id, bom_version, bom_name, source_type, bom_type, is_current, status, "
        "effective_date, expiry_date, del_flag, create_time) VALUES "
        f"({BOM_ROOT}, '000000', {M_ROOT}, 'V1', 'P34BOM-ROOT-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_SUB}, '000000', {M_SUB}, 'V2', 'P34BOM-SUB-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_PHANTOM}, '000000', {M_PHANTOM}, 'V1', 'P34BOM-PHAN-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_PSUB}, '000000', {M_PSUB}, 'V1', 'P34BOM-PSUB-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_EMPTY}, '000000', {M_EMPTY}, 'V1', 'P34BOM-EMPTY-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_INACTIVE}, '000000', {M_ROOT}, 'V0', 'P34BOM-INACTIVE-{SUF}', 'PROCESS', 'MBOM', 0, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_EXPIRED}, '000000', {M_ROOT}, 'V0E', 'P34BOM-EXPIRED-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{PAST}', '0', now()),"
        f"({BOM_CYC_A}, '000000', {M_CYC_A}, 'V1', 'P34BOM-CYCA-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_CYC_B}, '000000', {M_CYC_B}, 'V1', 'P34BOM-CYCB-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now()),"
        f"({BOM_UNIT}, '000000', {M_UNIT}, 'V1', 'P34BOM-UNIT-{SUF}', 'PROCESS', 'MBOM', 1, 1, '{PAST}', '{FUTURE}', '0', now());"
        "INSERT INTO bd_bom_detail (detail_id, tenant_id, bom_id, child_material_id, quantity_per_parent, source_type, loss_rate, "
        "operation_step, lead_time, sort_order, status, expiry_date, supply_type, del_flag) VALUES "
        f"({D1}, '000000', {BOM_ROOT}, {M_RAW1}, 2, 'PURCHASE', 0, 10, 24, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D2}, '000000', {BOM_ROOT}, {M_SUB}, 1, 'PURCHASE', 10, 20, 0, 2, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D3}, '000000', {BOM_ROOT}, {M_PHANTOM}, 1, 'PURCHASE', 0, 30, 0, 3, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D4}, '000000', {BOM_ROOT}, {M_RAW2}, 1, 'PURCHASE', 0, 40, 0, 4, 0, NULL, 'SELF_PROVIDED', '0'),"
        f"({D5}, '000000', {BOM_ROOT}, {M_ALT}, 1, 'PURCHASE', 0, 50, 0, 5, 1, '{PAST}', 'SELF_PROVIDED', '0'),"
        f"({D6}, '000000', {BOM_SUB}, {M_RAW2}, 3, 'PURCHASE', 0, 10, 12, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D7}, '000000', {BOM_PHANTOM}, {M_PSUB}, 2, 'PURCHASE', 0, 10, 0, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D8}, '000000', {BOM_PSUB}, {M_RAW4}, 5, 'PURCHASE', 0, 10, 0, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D9}, '000000', {BOM_EMPTY}, {M_RAW2}, 1, 'PURCHASE', 0, 10, 0, 1, 0, NULL, 'SELF_PROVIDED', '0'),"
        f"({D10}, '000000', {BOM_INACTIVE}, {M_RAW2}, 1, 'PURCHASE', 0, 10, 0, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D11}, '000000', {BOM_EXPIRED}, {M_RAW2}, 1, 'PURCHASE', 0, 10, 0, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D12}, '000000', {BOM_CYC_A}, {M_CYC_B}, 1, 'PURCHASE', 0, 10, 0, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D13}, '000000', {BOM_CYC_B}, {M_CYC_A}, 1, 'PURCHASE', 0, 10, 0, 1, 1, NULL, 'SELF_PROVIDED', '0'),"
        f"({D14}, '000000', {BOM_UNIT}, {M_RAW1}, 1, 'PURCHASE', 0, 10, 0, 1, 1, NULL, 'SELF_PROVIDED', '0');"
        "INSERT INTO so_sales_order_header (so_id, tenant_id, so_no, client_id, client_name, order_status, del_flag, create_time) VALUES "
        f"({SO}, '000000', 'SO-P34-{SUF}', 1, 'P34客户', 'CONFIRMED', '0', now());"
        "INSERT INTO so_sales_order_line (line_id, tenant_id, so_id, line_no, material_id, material_code, material_name, ordered_qty, "
        "delivered_qty, reserved_qty, line_status, unit, unit_price, customer_product_code, del_flag, create_time) VALUES "
        f"({SOL}, '000000', {SO}, '1', {M_ROOT}, 'P34-ROOT-{SUF}', 'P34成品', 10, 0, 0, 'CONFIRMED', '件', 100, 'CPC-P34-{SUF}', '0', now()),"
        f"({SOL2}, '000000', {SO}, '2', {M_RAW2}, 'P34-RAW2-{SUF}', 'P34原料2', 5, 0, 0, 'CONFIRMED', '件', 10, NULL, '0', now());"
        "INSERT INTO wm_material_stock (stock_id, tenant_id, material_id, material_code, material_name, material_spec, base_uom_id, "
        "base_uom_name, batch_id, batch_code, warehouse_id, warehouse_code, warehouse_name, stock_quantity, reserved_quantity, unit_cost, "
        "total_cost, frozen_flag, version, tracking_version, recpt_date, expire_date, del_flag, create_time) VALUES "
        f"({ST_OK}, '000000', {M_RAW1}, 'P34-RAW1-{SUF}', 'P34原料1', 'P34-1', '26', '件', NULL, NULL, 1, 'WH001', '原料仓库', 12, 2, 10, 120, 0, 1, 1, '2026-12-01', '2027-06-30', '0', now()),"
        f"({ST_FROZEN}, '000000', {M_RAW1}, 'P34-RAW1-{SUF}', 'P34原料1', 'P34-1', '26', '件', NULL, NULL, 1, 'WH001', '原料仓库', 100, 0, 10, 1000, 1, 1, 1, '2026-12-01', '2027-06-30', '0', now()),"
        f"({ST_EXPIRED}, '000000', {M_RAW1}, 'P34-RAW1-{SUF}', 'P34原料1', 'P34-1', '26', '件', NULL, NULL, 1, 'WH001', '原料仓库', 50, 0, 10, 500, 0, 1, 1, '2026-12-01', '2020-01-01', '0', now());"
    )
    check("fixture materials/boms/details/so/stock/uom inserted",
          psql(f"SELECT COUNT(*) FROM bd_material WHERE tenant_id='000000' AND material_code LIKE 'P34-%'") == "12"
          and psql(f"SELECT COUNT(*) FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P34BOM-%'") == "10"
          and psql(f"SELECT COUNT(*) FROM bd_bom_detail WHERE tenant_id='000000' AND bom_id IN (SELECT bom_id FROM bd_bom WHERE tenant_id='000000' AND bom_name LIKE 'P34BOM-%')") == "14"
          and psql(f"SELECT COUNT(*) FROM wm_material_stock WHERE tenant_id='000000' AND stock_id IN ({ST_OK},{ST_FROZEN},{ST_EXPIRED})") == "3"
          and psql(f"SELECT COUNT(*) FROM so_sales_order_line WHERE tenant_id='000000' AND line_id IN ({SOL},{SOL2})") == "2")

    try:
        print("== ② 权限与租户隔离 ==")
        st, r = call("/erp/prd/plan/list", token=buyer)
        check("buyer denied plan list 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/plan", "POST", {"planName": "P34-buyer"}, buyer)
        check("buyer denied plan add 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/requirement/list", token=buyer)
        check("buyer denied requirement list 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"materialId": int(M_RAW1)}, buyer)
        check("buyer denied requirement add 403", st == 403, (st, msg(r)))
        st, r = call("/erp/prd/plan/list", token=keeper)
        check("keeper allowed plan list", st == 200 and isinstance(r.get("rows"), list), (st, msg(r)))
        st, r = call("/erp/prd/requirement/list", token=keeper)
        check("keeper allowed requirement list", st == 200 and isinstance(r.get("rows"), list), (st, msg(r)))
        st, r = call("/erp/prd/plan/list", token=t2admin)
        check("t2admin plan list empty (tenant isolation)", st == 200 and (r.get("rows") or []) == [], (st, r.get("total")))
        st, r = call("/erp/prd/requirement/list", token=t2admin)
        check("t2admin requirement list empty (tenant isolation)", st == 200 and (r.get("rows") or []) == [], (st, r.get("total")))

        print("== ③ 生产计划：新增 / 列表 / 详情 / 导出 ==")
        st, r = call("/erp/prd/plan", "POST", {"totalQuantity": 1}, admin)
        check("plan add missing planName rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/plan", "POST", {"planName": "P34非草稿", "status": "CONFIRMED"}, admin)
        check("plan add non-DRAFT rejected 400", st == 400, (st, msg(r)))

        st, r = call("/erp/prd/plan", "POST", {
            "planNo": PLAN_A_NO, "planName": "P34主计划", "planType": "MPS", "priority": 1,
            "plannerId": 1, "plannerName": "计划员甲", "deptId": 103, "deptName": "生产部",
            "totalQuantity": 10, "bomId": int(BOM_ROOT), "bomVersion": "V1", "bomName": f"P34BOM-ROOT-{SUF}",
            "planDate": TODAY, "startDate": TODAY, "endDate": END_ISO,
            "orderLineId": int(SOL), "orderLineNo": "1", "remark": "P34-planA",
        }, admin)
        pidA = plan_id(PLAN_A_NO)
        check("plan add draft with defaults (plan_id/plan_no/DRAFT/version 1/current)",
              st == 200 and pidA.isdigit()
              and psql(f"SELECT status||'|'||version||'|'||is_current||'|'||total_quantity::text||'|'||tenant_id||'|'||del_flag FROM prd_production_plan WHERE plan_id={pidA}")
              == "DRAFT|1|1|10.0000|000000|0", (st, pidA, msg(r)))

        st, r, pidAuto = add_plan(None, "P34自动单号计划")
        auto_no = psql(f"SELECT plan_no FROM prd_production_plan WHERE plan_id={pidAuto}")
        check("plan add auto plan_no PL+date+seq", st == 200 and re.match(r"^PL\d{8}\d{4}$", auto_no) is not None, (st, auto_no))

        st, r = call(f"/erp/prd/plan/list?pageNum=1&pageSize=10&planNo={PLAN_A_NO}", token=admin)
        rows = r.get("rows") or []
        check("plan list filter planNo + delete_allowed false for sales-sourced draft",
              st == 200 and r.get("total") == 1 and str(rows[0].get("plan_id")) == pidA
              and rows[0].get("delete_allowed") is False and bool(rows[0].get("delete_block_reason")), (st, r.get("total"), rows[:1]))
        for label, qs in [
            ("planName", "planName=P34%E4%B8%BB%E8%AE%A1%E5%88%92"),
            ("status", "status=DRAFT"),
            ("planType", "planType=MPS"),
            ("priority", "priority=1"),
            ("plannerName", "plannerName=%E8%AE%A1%E5%88%92%E5%91%98%E7%94%B2"),
            ("deptName", "deptName=%E7%94%9F%E4%BA%A7%E9%83%A8"),
            ("isCurrent", "isCurrent=1"),
            ("bomId", f"bomId={BOM_ROOT}"),
            ("orderLineId", f"orderLineId={SOL}"),
        ]:
            st, r = call(f"/erp/prd/plan/list?{qs}", token=admin)
            check(f"plan list filter {label}", st == 200 and any(str(x.get("plan_id")) == pidA for x in (r.get("rows") or [])), (st, r.get("total")))
        st, r = call("/erp/prd/plan/list?pageNum=1&pageSize=1", token=admin)
        check("plan list paging size=1", st == 200 and len(r.get("rows") or []) == 1 and (r.get("total") or 0) >= 2, (st, r.get("total")))

        st, r = call(f"/erp/prd/plan/{pidA}", token=admin)
        d = data(r) or {}
        check("plan get returns fields + delete flags",
              st == 200 and d.get("plan_no") == PLAN_A_NO and q(d.get("total_quantity")) == 10.0
              and d.get("delete_allowed") is False and bool(d.get("delete_block_reason")), (st, d))
        st, r = call("/erp/prd/plan/999999999", token=admin)
        check("plan get unknown returns null data", st == 200 and data(r) is None, (st, data(r)))
        st, raw = call(f"/erp/prd/plan/export?planNo={PLAN_A_NO}", "POST", {}, admin, raw=True)
        check("plan export xlsx stream", st == 200 and raw[:2] == b"PK" and len(raw) > 500, (st, len(raw)))

        print("== ④ 生产计划：编辑 / 版本 / 确认 / 下达 ==")
        st, r = call("/erp/prd/plan", "PUT", {"planId": int(pidA), "planName": "P34主计划-改", "remark": "P34-planA-edit"}, admin)
        check("plan edit draft non-locked field ok",
              st == 200 and psql(f"SELECT plan_name||'|'||remark FROM prd_production_plan WHERE plan_id={pidA}") == "P34主计划-改|P34-planA-edit", (st, msg(r)))
        st, r = call("/erp/prd/plan", "PUT", {"planId": int(pidA), "totalQuantity": 12}, admin)
        check("plan edit referenced (sales source) qty change rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/plan", "PUT", {"planId": int(pidA), "status": "CONFIRMED"}, admin)
        check("plan edit status change rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/plan", "PUT", {"planId": 999999999, "planName": "x"}, admin)
        check("plan edit unknown 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/plan", "PUT", {"planId": int(pidAuto), "planName": "P34自动单号计划-改", "totalQuantity": 7, "remark": "P34-auto-edit"}, admin)
        check("plan edit unreferenced draft qty ok",
              st == 200 and psql(f"SELECT plan_name||'|'||total_quantity::text FROM prd_production_plan WHERE plan_id={pidAuto}") == "P34自动单号计划-改|7.0000", (st, msg(r)))

        st, r = call("/erp/prd/plan/updateVersion", "PUT", {"planId": int(pidAuto), "planName": "P34自动单号计划-v2", "totalQuantity": 8}, admin)
        check("plan updateVersion increments version & keeps plan_no",
              st == 200 and psql(f"SELECT version||'|'||total_quantity::text||'|'||is_current||'|'||plan_no FROM prd_production_plan WHERE plan_id={pidAuto}") == f"2|8.0000|1|{auto_no}", (st, msg(r)))
        st, r = call("/erp/prd/plan/updateVersion", "PUT", {"planId": 999999999, "planName": "x"}, admin)
        check("plan updateVersion unknown 404", st == 404, (st, msg(r)))

        print("== ⑤ calculateBom 根 BOM 校验 ==")
        st, r = call(f"/erp/prd/plan/calculateBom/{pidA}", token=admin)
        bom_rows = data(r) or []
        check("calculateBom returns 3 active details in sort order (inactive & expired excluded)",
              st == 200 and len(bom_rows) == 3
              and [str(x.get("child_material_id")) for x in bom_rows] == [M_RAW1, M_SUB, M_PHANTOM]
              and all(x.get("child_material_code") for x in bom_rows), (st, [x.get("child_material_id") for x in bom_rows], msg(r)))

        st, r, pidC1 = add_plan(f"P34PLAN-C1-{SUF}", "P34无BOM计划")
        st, r = call(f"/erp/prd/plan/calculateBom/{pidC1}", token=admin)
        check("calculateBom without bom rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidC1}", "POST", {}, admin)
        check("generateRequirements without bom rejected 409", st == 409, (st, msg(r)))

        st, r, pidC2 = add_plan(f"P34PLAN-C2-{SUF}", "P34版本不符计划", bomId=int(BOM_ROOT), bomVersion="V9")
        st, r = call(f"/erp/prd/plan/calculateBom/{pidC2}", token=admin)
        check("calculateBom bom_version mismatch rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidC2}", "POST", {}, admin)
        check("generateRequirements bom_version mismatch rejected 409", st == 409, (st, msg(r)))

        st, r, pidC3 = add_plan(f"P34PLAN-C3-{SUF}", "P34空BOM计划", bomId=int(BOM_EMPTY), bomVersion="V1")
        st, r = call(f"/erp/prd/plan/calculateBom/{pidC3}", token=admin)
        check("calculateBom empty active details rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidC3}", "POST", {}, admin)
        check("generateRequirements empty active details rejected 409", st == 409, (st, msg(r)))

        st, r, pidC4 = add_plan(f"P34PLAN-C4-{SUF}", "P34失效BOM计划", bomId=int(BOM_INACTIVE), bomVersion="V0")
        st, r = call(f"/erp/prd/plan/calculateBom/{pidC4}", token=admin)
        check("calculateBom non-current BOM rejected 409", st == 409, (st, msg(r)))
        st, r, pidC5 = add_plan(f"P34PLAN-C5-{SUF}", "P34过期BOM计划", bomId=int(BOM_EXPIRED), bomVersion="V0E")
        st, r = call(f"/erp/prd/plan/calculateBom/{pidC5}", token=admin)
        check("calculateBom expired BOM rejected 409", st == 409, (st, msg(r)))

        st, r, pidC6 = add_plan(f"P34PLAN-C6-{SUF}", "P34销售行物料不符计划", bomId=int(BOM_ROOT), bomVersion="V1", orderLineId=int(SOL2))
        st, r = call(f"/erp/prd/plan/calculateBom/{pidC6}", token=admin)
        check("calculateBom sales line material mismatch rejected 409", st == 409, (st, msg(r)))
        st, r, pidC7 = add_plan(f"P34PLAN-C7-{SUF}", "P34销售行缺失计划", bomId=int(BOM_ROOT), bomVersion="V1", orderLineId=999999999)
        st, r = call(f"/erp/prd/plan/calculateBom/{pidC7}", token=admin)
        check("calculateBom sales line missing rejected 409", st == 409, (st, msg(r)))

        print("== ⑥ generateMaterialRequirementsWithDetails 展开 / 净需求 / 幂等 ==")
        st, r, pidC9 = add_plan(f"P34PLAN-C9-{SUF}", "P34循环BOM计划", bomId=int(BOM_CYC_A), bomVersion="V1", totalQuantity=1)
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidC9}", "POST", {}, admin)
        check("generateRequirements BOM cycle rejected 409 & rolled back",
              st == 409 and psql(f"SELECT COUNT(*) FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidC9}") == "0", (st, msg(r)))

        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidA}", "POST", {}, admin)
        check("generateRequirements plan A generates 3 records", st == 200 and "共生成3条记录" in msg(r), (st, msg(r)))
        rows = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidA} AND del_flag='0' ORDER BY requirement_id").splitlines()
        req_root = rows[0] if len(rows) > 0 else "0"
        req_sub = rows[1] if len(rows) > 1 else "0"
        req_psub = rows[2] if len(rows) > 2 else "0"
        root_no = psql(f"SELECT requirement_no FROM prd_material_requirement WHERE requirement_id={req_root}")
        check("3 requirement heads: root + sub + phantom-child attached to root",
              len(rows) == 3
              and root_no.startswith("REQ")
              and psql(f"SELECT material_id||'|'||COALESCE(parent_requirement_id::text,'NULL')||'|'||bom_id||'|'||total_material_types||'|'||total_required_quantity::text||'|'||status||'|'||source_type||'|'||planner_name||'|'||dept_name||'|'||plan_no FROM prd_material_requirement WHERE requirement_id={req_root}")
              == f"{M_ROOT}|NULL|{BOM_ROOT}|2|31.0000|DRAFT|PROCESS|计划员甲|生产部|{PLAN_A_NO}"
              and psql(f"SELECT material_id||'|'||parent_requirement_id||'|'||bom_id||'|'||total_required_quantity::text FROM prd_material_requirement WHERE requirement_id={req_sub}")
              == f"{M_SUB}|{req_root}|{BOM_SUB}|33.0000"
              and psql(f"SELECT material_id||'|'||parent_requirement_id||'|'||bom_id||'|'||total_required_quantity::text FROM prd_material_requirement WHERE requirement_id={req_psub}")
              == f"{M_PSUB}|{req_root}|{BOM_PSUB}|100.0000"
              and psql(f"SELECT COUNT(*) FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidA} AND material_id={M_PHANTOM}") == "0",
              (rows, psql(f"SELECT material_id||'|'||COALESCE(parent_requirement_id::text,'NULL')||'|'||bom_id||'|'||total_material_types||'|'||total_required_quantity::text||'|'||status||'|'||source_type FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidA} ORDER BY requirement_id")))

        det_root = psql(
            "SELECT string_agg(material_id||'|'||required_quantity::text||'|'||stock_quantity::text||'|'||shortage_quantity::text||'|'||bom_quantity::text||'|'||loss_rate::text||'|'||lead_time||'|'||unit||'|'||source_type, E'\\n' ORDER BY detail_id) "
            f"FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id={req_root} AND del_flag='0'")
        check("root details: loss 10% ceil -> SUB 11, RAW1 required 20 stock 10 shortage 15 (frozen/expired excluded, safety 5)",
              det_root == f"{M_RAW1}|20.0000|10.0000|15.0000|2.0000|0.000000|24|26|PROCUREMENT\n{M_SUB}|11.0000|0.0000|11.0000|1.0000|10.000000|0|26|PROCESS",
              det_root)
        det_sub = psql(
            "SELECT material_id||'|'||required_quantity::text||'|'||shortage_quantity::text||'|'||lead_time||'|'||unit||'|'||source_type "
            f"FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id={req_sub} AND del_flag='0'")
        check("sub details: RAW2 33 shortage 33", det_sub == f"{M_RAW2}|33.0000|33.0000|12|26|PROCUREMENT", det_sub)
        det_psub = psql(
            "SELECT material_id||'|'||required_quantity::text||'|'||shortage_quantity::text||'|'||lead_time||'|'||unit||'|'||source_type "
            f"FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id={req_psub} AND del_flag='0'")
        check("phantom skipped: PSUB(20)*5 -> RAW4 100", det_psub == f"{M_RAW4}|100.0000|100.0000|0|26|PROCUREMENT", det_psub)
        check("required_date back-scheduled by lead hours (24h / 12h / 0h)",
              psql(f"SELECT (d.required_date = (p.end_date - interval '24 hours'))::text FROM prd_material_requirement_detail d, prd_production_plan p WHERE d.requirement_id={req_root} AND d.material_id={M_RAW1} AND p.plan_id={pidA}") == "true"
              and psql(f"SELECT (d.required_date = (p.end_date - interval '12 hours'))::text FROM prd_material_requirement_detail d, prd_production_plan p WHERE d.requirement_id={req_sub} AND d.material_id={M_RAW2} AND p.plan_id={pidA}") == "true"
              and psql(f"SELECT (d.required_date = p.end_date)::text FROM prd_material_requirement_detail d, prd_production_plan p WHERE d.requirement_id={req_psub} AND d.material_id={M_RAW4} AND p.plan_id={pidA}") == "true",
              psql(f"SELECT required_date::text FROM prd_material_requirement_detail WHERE requirement_id={req_root} ORDER BY detail_id"))
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidA}", "POST", {}, admin)
        check("generateRequirements idempotent returns existing count & no duplicates",
              st == 200 and "共生成3条记录" in msg(r)
              and psql(f"SELECT COUNT(*) FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidA} AND del_flag='0'") == "3", (st, msg(r)))
        psql(f"UPDATE prd_material_requirement SET material_id={M_RAW2} WHERE requirement_id={req_root}")
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidA}", "POST", {}, admin)
        check("existing root material mismatch rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE prd_material_requirement SET material_id={M_ROOT} WHERE requirement_id={req_root}")

        print("== ⑦ generateWorkOrders 校验 / 生成 / 幂等 / 提示 ==")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidA}", "POST", [], admin)
        check("generateWorkOrders empty ids rejected 400", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidA}", "POST", [999999999], admin)
        check("generateWorkOrders unknown requirement rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidA}", "POST", [int(req_sub)], admin)
        check("generateWorkOrders non-root requirement rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/plan/generateWorkOrders/999999999", "POST", [int(req_root)], admin)
        check("generateWorkOrders unknown plan 404", st == 404, (st, msg(r)))

        st, r, pidH = add_plan(PLAN_H_NO, "P34混合工单计划", bomId=int(BOM_SUB), bomVersion="V2", totalQuantity=5)
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidH}", "POST", {}, admin)
        check("plan H (BOM_SUB) generates 1 requirement", st == 200 and "共生成1条记录" in msg(r), (st, msg(r)))
        req_h = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidH} AND del_flag='0'")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidA}", "POST", [int(req_h)], admin)
        check("generateWorkOrders cross-plan requirement rejected 409", st == 409, (st, msg(r)))

        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidA}", "POST", [int(req_root)], admin)
        check("generateWorkOrders creates 1 WO for root requirement",
              st == 200 and str(data(r)) == "1" and "已生成 1 张工单" in msg(r), (st, data(r), msg(r)))
        wo = psql(
            "SELECT wo_no||'|'||source_type||'|'||source_id||'|'||source_no||'|'||source_line_id||'|'||material_id||'|'||material_code||'|'||"
            "unit_id||'|'||unit_name||'|'||planned_qty::text||'|'||wo_status||'|'||bom_id||'|'||bom_version||'|'||client_id||'|'||client_name||'|'||"
            "customer_product_code||'|'||plan_id||'|'||plan_name||'|'||tenant_id "
            f"FROM prd_work_order WHERE tenant_id='000000' AND source_type='MATERIAL_REQUIREMENT' AND source_id={req_root}")
        check("WO snapshot: number/plan/sales source/material/unit/bom/status",
              wo.startswith("WO") and wo.endswith(f"|MATERIAL_REQUIREMENT|{req_root}|{root_no}|{SOL}|{M_ROOT}|P34-ROOT-{SUF}|26|件|10.0000|CREATED|{BOM_ROOT}|V1|1|P34客户|CPC-P34-{SUF}|{pidA}|P34主计划-改|000000"), wo)
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidA}", "POST", [int(req_root)], admin)
        check("generateWorkOrders second call returns 0 existing hint",
              st == 200 and str(data(r)) == "0" and "所选需求均已有工单" in msg(r), (st, data(r), msg(r)))

        st, r, pidD = add_plan(f"P34PLAN-D-{SUF}", "P34零数量计划", bomId=int(BOM_ROOT), bomVersion="V1", totalQuantity=0)
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidD}", "POST", {}, admin)
        req_d = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidD} AND parent_requirement_id IS NULL AND del_flag='0'")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidD}", "POST", [int(req_d)], admin)
        check("generateWorkOrders zero plan qty rejected 409", st == 409, (st, msg(r)))

        st, r, pidE = add_plan(f"P34PLAN-E-{SUF}", "P34小数精度计划", bomId=int(BOM_ROOT), bomVersion="V1", totalQuantity=2.5)
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidE}", "POST", {}, admin)
        req_e = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidE} AND parent_requirement_id IS NULL AND del_flag='0'")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidE}", "POST", [int(req_e)], admin)
        check("generateWorkOrders qty exceeds unit quantity_scale rejected 409", st == 409, (st, msg(r)))

        st, r, pidF = add_plan(f"P34PLAN-F-{SUF}", "P34停用物料计划", bomId=int(BOM_ROOT), bomVersion="V1", totalQuantity=3)
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidF}", "POST", {}, admin)
        req_f = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidF} AND parent_requirement_id IS NULL AND del_flag='0'")
        psql(f"UPDATE bd_material SET status=0 WHERE material_id={M_ROOT}")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidF}", "POST", [int(req_f)], admin)
        check("generateWorkOrders disabled root material rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE bd_material SET status=1 WHERE material_id={M_ROOT}")

        st, r, pidG = add_plan(f"P34PLAN-G-{SUF}", "P34单位校验计划", bomId=int(BOM_UNIT), bomVersion="V1", totalQuantity=2)
        st, r = call(f"/erp/prd/plan/generateMaterialRequirementsWithDetails/{pidG}", "POST", {}, admin)
        req_g = psql(f"SELECT requirement_id FROM prd_material_requirement WHERE tenant_id='000000' AND plan_id={pidG} AND parent_requirement_id IS NULL AND del_flag='0'")
        psql(f"UPDATE bd_unit_of_measure SET conversion_verified_at=NULL WHERE uom_id={UOM}")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidG}", "POST", [int(req_g)], admin)
        check("generateWorkOrders unverified unit rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE bd_unit_of_measure SET conversion_verified_at=now(), quantity_scale=9 WHERE uom_id={UOM}")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidG}", "POST", [int(req_g)], admin)
        check("generateWorkOrders unit scale out of range rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE bd_unit_of_measure SET quantity_scale=0, is_base=0 WHERE uom_id={UOM}")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidG}", "POST", [int(req_g)], admin)
        check("generateWorkOrders non-base unit rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE bd_unit_of_measure SET is_base=1 WHERE uom_id={UOM}")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidG}", "POST", [int(req_g)], admin)
        check("generateWorkOrders dedicated unit ok",
              st == 200 and str(data(r)) == "1"
              and psql(f"SELECT unit_id||'|'||unit_name||'|'||planned_qty::text FROM prd_work_order WHERE tenant_id='000000' AND source_type='MATERIAL_REQUIREMENT' AND source_id={req_g}") == f"{UOM}|P34单位|2.0000", (st, data(r), msg(r)))

        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidH}", "POST", [int(req_h)], admin)
        check("plan H first WO created", st == 200 and str(data(r)) == "1", (st, data(r), msg(r)))
        psql(
            "INSERT INTO prd_material_requirement (requirement_id, tenant_id, requirement_no, plan_id, plan_no, bom_id, requirement_date, "
            "total_material_types, total_required_quantity, source_type, status, material_id, material_code, material_name, material_spec, del_flag, create_time) VALUES "
            f"({REQ_H2}, '000000', 'P34REQ-H2-{SUF}', {pidH}, '{PLAN_H_NO}', {BOM_SUB}, now(), 1, 5, 'PROCESS', 'DRAFT', {M_SUB}, "
            f"'P34-SUB-{SUF}', 'P34半成品', 'P34-S', '0', now());"
        )
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidH}", "POST", [int(req_h), int(REQ_H2)], admin)
        check("generateWorkOrders mixed existing hint & creates the remaining one",
              st == 200 and str(data(r)) == "1" and "另有 1 张需求单已有工单" in msg(r)
              and psql(f"SELECT COUNT(*) FROM prd_work_order WHERE tenant_id='000000' AND source_type='MATERIAL_REQUIREMENT' AND source_id={REQ_H2}") == "1",
              (st, data(r), msg(r)))
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidH}", "POST", [int(req_h), int(REQ_H2)], admin)
        check("generateWorkOrders all existing returns 0", st == 200 and str(data(r)) == "0", (st, data(r), msg(r)))
        psql(f"UPDATE prd_production_plan SET status='CLOSED' WHERE plan_id={pidH}")
        st, r = call(f"/erp/prd/plan/generateWorkOrders/{pidH}", "POST", [int(REQ_H2)], admin)
        check("generateWorkOrders closed plan rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE prd_production_plan SET status='DRAFT' WHERE plan_id={pidH}")

        print("== ⑧ 生产计划：确认 / 下达 / 删除 ==")
        st, r = call(f"/erp/prd/plan/confirm/{pidA}", "PUT", {}, admin)
        check("plan confirm DRAFT -> CONFIRMED with confirmed_time",
              st == 200 and psql(f"SELECT (status='CONFIRMED' AND confirmed_time IS NOT NULL)::text FROM prd_production_plan WHERE plan_id={pidA}") == "true", (st, msg(r)))
        st, r = call(f"/erp/prd/plan/confirm/{pidA}", "PUT", {}, admin)
        check("plan confirm again rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/plan/confirm/999999999", "PUT", {}, admin)
        check("plan confirm unknown 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/plan", "PUT", {"planId": int(pidA), "planName": "locked"}, admin)
        check("plan edit after confirm rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/release/{pidA}", "PUT", {}, admin)
        check("plan release CONFIRMED -> RELEASED with released_time",
              st == 200 and psql(f"SELECT (status='RELEASED' AND released_time IS NOT NULL)::text FROM prd_production_plan WHERE plan_id={pidA}") == "true", (st, msg(r)))
        st, r = call(f"/erp/prd/plan/release/{pidA}", "PUT", {}, admin)
        check("plan release again rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/plan/updateVersion", "PUT", {"planId": int(pidA), "planName": "x"}, admin)
        check("plan updateVersion after release rejected 409", st == 409, (st, msg(r)))

        st, r = call(f"/erp/prd/plan/list?planNo={PLAN_A_NO}", token=admin)
        rows = r.get("rows") or []
        check("plan list after WO shows referenced delete block (sales/demand/work)",
              st == 200 and rows and rows[0].get("delete_allowed") is False and "工单" in str(rows[0].get("delete_block_reason") or ""), rows[:1])
        st, r = call(f"/erp/prd/plan/{pidA}", "DELETE", token=admin)
        check("plan remove released & referenced rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/{pidC6}", "DELETE", token=admin)
        check("plan remove draft with sales reference rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/plan/{pidD}", "DELETE", token=admin)
        check("plan remove draft with requirement reference rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/plan/999999999", "DELETE", token=admin)
        check("plan remove unknown 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/plan/abc", "DELETE", token=admin)
        check("plan remove invalid ids rejected 400", st == 400, (st, msg(r)))

        st, r, pidDel1 = add_plan(None, "P34待删计划1")
        st2, r2, pidDel2 = add_plan(None, "P34待删计划2")
        st, r = call(f"/erp/prd/plan/{pidDel1},{pidDel2}", "DELETE", token=admin)
        check("plan remove batch deletes both drafts",
              st == 200 and (data(r) or {}).get("deleted") == 2
              and psql(f"SELECT COUNT(*) FROM prd_production_plan WHERE plan_id IN ({pidDel1},{pidDel2}) AND del_flag='1'") == "2", (st, data(r), msg(r)))
        st, r = call(f"/erp/prd/plan/{pidDel1}", token=admin)
        check("deleted plan hidden from get", st == 200 and data(r) is None, (st, data(r)))

        print("== ⑨ 物料需求：列表 / 详情 / 导出 ==")
        st, r = call(f"/erp/prd/requirement/list?planId={pidA}", token=admin)
        rows = r.get("rows") or []
        by_id = {str(x.get("requirement_id")): x for x in rows}
        check("requirement list by planId returns 3 with structure flags",
              st == 200 and r.get("total") == 3
              and by_id.get(req_root, {}).get("structure_editable") is False
              and by_id.get(req_root, {}).get("delete_allowed") is False
              and bool(by_id.get(req_root, {}).get("structure_block_reason"))
              and by_id.get(req_sub, {}).get("structure_editable") is True
              and by_id.get(req_sub, {}).get("delete_allowed") is True
              and by_id.get(req_sub, {}).get("structure_block_reason") is None,
              (st, r.get("total"), rows[:1]))
        for label, qs, exact in [
            ("planNo", f"planNo={PLAN_A_NO}", 3),
            ("requirementNo", f"requirementNo={root_no}", 1),
            ("bomId", f"bomId={BOM_ROOT}", None),
            ("status", "status=DRAFT", None),
            ("plannerId", "plannerId=1", 3),
            ("plannerName", "plannerName=%E8%AE%A1%E5%88%92%E5%91%98%E7%94%B2", 3),
            ("deptId", "deptId=103", 3),
            ("deptName", "deptName=%E7%94%9F%E4%BA%A7%E9%83%A8", 3),
        ]:
            st, r = call(f"/erp/prd/requirement/list?{qs}&pageSize=100", token=admin)
            rows = r.get("rows") or []
            ok = st == 200 and any(str(x.get("requirement_id")) == req_root for x in rows)
            if exact is not None:
                ok = ok and r.get("total") == exact
            if label == "bomId":
                ok = ok and all(str(x.get("bom_id")) == BOM_ROOT for x in rows)
            if label == "status":
                ok = ok and all(x.get("status") == "DRAFT" for x in rows)
            check(f"requirement list filter {label}", ok, (st, r.get("total"), label))
        st, r = call("/erp/prd/requirement/list?pageNum=1&pageSize=1", token=admin)
        check("requirement list paging size=1", st == 200 and len(r.get("rows") or []) == 1, (st, r.get("total")))
        st, raw = call(f"/erp/prd/requirement/export?planNo={PLAN_A_NO}", "POST", {}, admin, raw=True)
        check("requirement export xlsx stream", st == 200 and raw[:2] == b"PK" and len(raw) > 500, (st, len(raw)))

        st, r = call(f"/erp/prd/requirement/{req_root}", token=admin)
        d = data(r) or {}
        check("requirement get root includes 2 details",
              st == 200 and str(d.get("requirement_id")) == req_root and len(d.get("prdMaterialRequirementDetailList") or []) == 2, (st, d))
        st, r = call(f"/erp/prd/requirement/{req_sub}", token=admin)
        check("requirement get sub includes 1 detail", st == 200 and len((data(r) or {}).get("prdMaterialRequirementDetailList") or []) == 1, (st, data(r)))
        st, r = call("/erp/prd/requirement/999999999", token=admin)
        check("requirement get unknown returns null", st == 200 and data(r) is None, (st, data(r)))
        st, r = call(f"/erp/prd/requirement/{req_root}", token=t2admin)
        check("t2admin requirement get other tenant null", st == 200 and data(r) is None, (st, data(r)))

        print("== ⑩ 物料需求：新增 / 编辑（结构锁 / 引用锁） ==")
        st, r = call("/erp/prd/requirement", "POST", {"remark": "P34-noroot"}, admin)
        check("requirement add without root rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"bomId": 999999999}, admin)
        check("requirement add invalid BOM rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"bomId": int(BOM_SUB), "materialId": int(M_RAW1)}, admin)
        check("requirement add root mismatch rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"bomId": int(BOM_SUB), "status": "CONFIRMED"}, admin)
        check("requirement add non-DRAFT rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"bomId": int(BOM_SUB), "planId": 999999999}, admin)
        check("requirement add invalid plan rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"bomId": int(BOM_SUB), "prdMaterialRequirementDetailList": [{"detailId": 1, "materialId": int(M_RAW2)}]}, admin)
        check("requirement add detail with existing id rejected 400", st == 400, (st, msg(r)))
        psql(f"UPDATE prd_production_plan SET status='CLOSED' WHERE plan_id={pidH}")
        st, r = call("/erp/prd/requirement", "POST", {"bomId": int(BOM_SUB), "planId": int(pidH)}, admin)
        check("requirement add closed plan rejected 400", st == 400, (st, msg(r)))
        psql(f"UPDATE prd_production_plan SET status='DRAFT' WHERE plan_id={pidH}")

        st, r = call("/erp/prd/requirement", "POST", {
            "planId": int(pidA), "bomId": int(BOM_SUB), "remark": "P34-reqA-sub",
            "prdMaterialRequirementDetailList": [{"materialId": int(M_RAW2), "bomQuantity": 3, "requiredQuantity": 5, "unit": "26", "sourceType": "PROCUREMENT"}],
        }, admin)
        rid1 = str((data(r) or {}).get("requirement_id") or "")
        check("requirement add binds root from BOM & fills plan_no/material snapshot",
              st == 200 and rid1.isdigit()
              and psql(f"SELECT material_id||'|'||material_code||'|'||material_name||'|'||plan_no||'|'||bom_id||'|'||status||'|'||tenant_id FROM prd_material_requirement WHERE requirement_id={rid1}")
              == f"{M_SUB}|P34-SUB-{SUF}|P34半成品|{PLAN_A_NO}|{BOM_SUB}|DRAFT|000000"
              and psql(f"SELECT COUNT(*)||'|'||MIN(required_quantity::text)||'|'||MIN(issued_quantity::text)||'|'||MIN(actual_consumed_qty::text)||'|'||MIN(del_flag) FROM prd_material_requirement_detail WHERE requirement_id={rid1}") == "1|5.0000|0.0000|0.0000|0",
              (st, rid1, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"materialId": int(M_RAW1), "requirementNo": f"P34REQ-MAN-{SUF}", "remark": "P34-manual"}, admin)
        rid_man = str((data(r) or {}).get("requirement_id") or "")
        check("requirement add by materialId only & explicit requirementNo",
              st == 200 and rid_man.isdigit()
              and psql(f"SELECT material_code||'|'||requirement_no FROM prd_material_requirement WHERE requirement_id={rid_man}") == f"P34-RAW1-{SUF}|P34REQ-MAN-{SUF}", (st, msg(r)))

        d1 = psql(f"SELECT detail_id FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id={rid1} AND del_flag='0' ORDER BY detail_id LIMIT 1")
        st, r = call("/erp/prd/requirement", "PUT", {
            "requirementId": int(rid1), "remark": "P34-reqA-sub-edit", "totalRequiredQuantity": 8,
            "prdMaterialRequirementDetailList": [
                {"detailId": int(d1), "materialId": int(M_RAW2), "requiredQuantity": 8, "remark": "d1-edit"},
                {"materialId": int(M_ALT), "requiredQuantity": 4, "bomQuantity": 1, "unit": "26"},
            ],
        }, admin)
        check("requirement edit saves head & detail diff (update d1, insert new)",
              st == 200
              and psql(f"SELECT remark||'|'||total_required_quantity::text FROM prd_material_requirement WHERE requirement_id={rid1}") == "P34-reqA-sub-edit|8.0000"
              and psql(f"SELECT required_quantity::text||'|'||remark FROM prd_material_requirement_detail WHERE detail_id={d1}") == "8.0000|d1-edit"
              and psql(f"SELECT COUNT(*) FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id={rid1} AND del_flag='0' AND material_id={M_ALT}") == "1",
              (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(rid1), "prdMaterialRequirementDetailList": [{"detailId": int(d1)}, {"detailId": int(d1)}]}, admin)
        check("requirement edit duplicate detail ids rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(rid1), "prdMaterialRequirementDetailList": [{"detailId": 999999999}]}, admin)
        check("requirement edit unknown detail id rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(rid1), "planId": int(pidD)}, admin)
        check("requirement edit cannot rebind plan 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(rid1), "bomId": 999999999}, admin)
        check("requirement edit invalid BOM rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": 999999999, "remark": "x"}, admin)
        check("requirement edit unknown 404", st == 404, (st, msg(r)))

        root_d1 = psql(f"SELECT detail_id FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id={req_root} AND del_flag='0' ORDER BY detail_id LIMIT 1")
        root_d2 = psql(f"SELECT detail_id FROM prd_material_requirement_detail WHERE tenant_id='000000' AND requirement_id={req_root} AND del_flag='0' ORDER BY detail_id DESC LIMIT 1")
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(req_root), "remark": "P34-root-remark"}, admin)
        check("referenced requirement remark-only edit ok",
              st == 200 and psql(f"SELECT remark FROM prd_material_requirement WHERE requirement_id={req_root}") == "P34-root-remark", (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(req_root), "totalRequiredQuantity": 40}, admin)
        check("referenced requirement structure change rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(req_root), "prdMaterialRequirementDetailList": [{"detailId": int(root_d1), "requiredQuantity": 99}]}, admin)
        check("referenced requirement detail usage change rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(req_root), "prdMaterialRequirementDetailList": [{"detailId": int(root_d1)}]}, admin)
        check("referenced requirement detail removal rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(req_root), "prdMaterialRequirementDetailList": [{"detailId": int(root_d1), "remark": "d-root-remark"}, {"detailId": int(root_d2)}]}, admin)
        check("referenced requirement detail remark-only edit ok",
              st == 200 and psql(f"SELECT remark FROM prd_material_requirement_detail WHERE detail_id={root_d1}") == "d-root-remark", (st, msg(r)))

        psql(f"UPDATE prd_material_requirement SET status='CONFIRMED' WHERE requirement_id={rid1}")
        st, r = call(f"/erp/prd/requirement/{rid1}", token=admin)
        check("non-draft requirement get shows structure block reason",
              st == 200 and (data(r) or {}).get("structure_editable") is False and bool((data(r) or {}).get("structure_block_reason")), (st, data(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(rid1), "remark": "P34-nondraft-remark"}, admin)
        check("non-draft requirement remark edit ok", st == 200 and psql(f"SELECT remark FROM prd_material_requirement WHERE requirement_id={rid1}") == "P34-nondraft-remark", (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(rid1), "totalRequiredQuantity": 99}, admin)
        check("non-draft requirement structure edit rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "PUT", {"requirementId": int(rid1), "prdMaterialRequirementDetailList": [{"materialId": int(M_RAW1), "requiredQuantity": 1}]}, admin)
        check("non-draft requirement detail insert rejected 409", st == 409, (st, msg(r)))
        st, r = call(f"/erp/prd/requirement/{rid1}", "DELETE", token=admin)
        check("non-draft requirement remove rejected 409", st == 409, (st, msg(r)))
        psql(f"UPDATE prd_material_requirement SET status='DRAFT' WHERE requirement_id={rid1}")

        print("== ⑪ 物料需求：删除 / 按计划查询 / 树 / BOM 导入 ==")
        st, r = call(f"/erp/prd/requirement/{rid1}", "DELETE", token=admin)
        check("requirement remove draft soft deletes head & details",
              st == 200 and (data(r) or {}).get("deleted") == 1
              and psql(f"SELECT del_flag FROM prd_material_requirement WHERE requirement_id={rid1}") == "1"
              and psql(f"SELECT COUNT(*) FROM prd_material_requirement_detail WHERE requirement_id={rid1} AND del_flag='0'") == "0", (st, msg(r)))
        st, r = call(f"/erp/prd/requirement/{rid1}", token=admin)
        check("removed requirement hidden from get", st == 200 and data(r) is None, (st, data(r)))
        st, r = call(f"/erp/prd/requirement/{req_root}", "DELETE", token=admin)
        check("requirement remove referenced rejected 409", st == 409, (st, msg(r)))
        st, r = call("/erp/prd/requirement/999999999", "DELETE", token=admin)
        check("requirement remove unknown 404", st == 404, (st, msg(r)))
        st, r = call("/erp/prd/requirement/abc", "DELETE", token=admin)
        check("requirement remove invalid ids rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement", "POST", {"materialId": int(M_RAW1), "requirementNo": f"P34REQ-B1-{SUF}"}, admin)
        rid_b1 = str((data(r) or {}).get("requirement_id") or "")
        st, r = call("/erp/prd/requirement", "POST", {"materialId": int(M_RAW1), "requirementNo": f"P34REQ-B2-{SUF}"}, admin)
        rid_b2 = str((data(r) or {}).get("requirement_id") or "")
        st, r = call(f"/erp/prd/requirement/{rid_b1},{rid_b2}", "DELETE", token=admin)
        check("requirement remove batch deletes both",
              st == 200 and (data(r) or {}).get("deleted") == 2
              and psql(f"SELECT COUNT(*) FROM prd_material_requirement WHERE requirement_id IN ({rid_b1},{rid_b2}) AND del_flag='1'") == "2", (st, data(r), msg(r)))

        st, r = call(f"/erp/prd/requirement/listDetailsByPlanNo/{PLAN_A_NO}", token=admin)
        lst = data(r) or []
        check("listDetailsByPlanNo returns 3 heads with details ordered by bom_id",
              st == 200 and len(lst) == 3
              and [str(x.get("requirement_id")) for x in lst] == [req_root, req_sub, req_psub]
              and len(lst[0].get("prdMaterialRequirementDetailList") or []) == 2
              and len(lst[1].get("prdMaterialRequirementDetailList") or []) == 1, (st, [(x.get("requirement_id"), len(x.get("prdMaterialRequirementDetailList") or [])) for x in lst]))
        st, r = call("/erp/prd/requirement/listDetailsByPlanNo/P34-NO-SUCH-PLAN", token=admin)
        check("listDetailsByPlanNo unknown plan returns empty", st == 200 and data(r) == [], (st, data(r)))

        st, r = call(f"/erp/prd/requirement/treeByPlanNo/{PLAN_A_NO}", token=admin)
        tree = data(r) or []
        kids = (tree[0].get("children") or []) if tree else []
        check("treeByPlanNo nests sub & phantom-child under root",
              st == 200 and len(tree) == 1 and str(tree[0].get("requirement_id")) == req_root
              and [str(x.get("requirement_id")) for x in kids] == [req_sub, req_psub]
              and all((x.get("children") or []) == [] for x in kids)
              and len(tree[0].get("prdMaterialRequirementDetailList") or []) == 2, (st, tree[:1]))
        st, r = call("/erp/prd/requirement/treeByPlanNo/P34-NO-SUCH-PLAN", token=admin)
        check("treeByPlanNo unknown plan returns empty", st == 200 and data(r) == [], (st, data(r)))

        st, r = call(f"/erp/prd/requirement/importBomDetails?bomId={BOM_ROOT}&totalRequiredQuantity=10", token=admin)
        imp = data(r) or []
        by_mat = {str(x.get("material_id")): x for x in imp}
        check("importBomDetails expands 4 non-phantom lines (inactive/expired kept, phantom skipped)",
              st == 200 and len(imp) == 4 and M_PHANTOM not in by_mat
              and set(by_mat.keys()) == {M_RAW1, M_SUB, M_RAW2, M_ALT}, (st, list(by_mat.keys())))
        raw1 = by_mat.get(M_RAW1, {})
        sub = by_mat.get(M_SUB, {})
        check("importBomDetails net shortage: RAW1 20 vs eligible 10 - safety 5 -> 15; SUB 11*1.1=11",
              q(raw1.get("required_quantity")) == 20.0 and q(raw1.get("stock_quantity")) == 10.0 and q(raw1.get("shortage_quantity")) == 15.0
              and q(sub.get("required_quantity")) == 11.0 and q(sub.get("shortage_quantity")) == 11.0
              and str(raw1.get("unit")) == "26" and raw1.get("lead_time") == 24
              and raw1.get("source_type") == "PROCUREMENT" and raw1.get("required_date") is not None, (raw1, sub))
        st, r = call(f"/erp/prd/requirement/importBomDetails?totalRequiredQuantity=10", token=admin)
        check("importBomDetails missing bomId rejected 400", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/requirement/importBomDetails?bomId={BOM_ROOT}&totalRequiredQuantity=0", token=admin)
        check("importBomDetails zero qty rejected 400", st == 400, (st, msg(r)))
        st, r = call(f"/erp/prd/requirement/importBomDetails?bomId={BOM_ROOT}", token=admin)
        check("importBomDetails missing qty rejected 400", st == 400, (st, msg(r)))
        st, r = call("/erp/prd/requirement/importBomDetails?bomId=999999999&totalRequiredQuantity=5", token=admin)
        check("importBomDetails unknown bom returns empty", st == 200 and data(r) == [], (st, data(r)))

        print("== ⑫ 多语言 ==")
        st, r = call("/erp/prd/plan/list?lang=en", token=admin)
        check("en plan list ok", st == 200 and isinstance(r.get("rows"), list), (st, msg(r)))
        st, r = call("/erp/prd/plan/confirm/999999999?lang=en", "PUT", {}, admin)
        check("en error message non-empty", st == 404 and len(msg(r)) > 0, (st, msg(r)))
    finally:
        cleanup()

    print(f"\nRESULT: PASS={P} FAIL={F}")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
