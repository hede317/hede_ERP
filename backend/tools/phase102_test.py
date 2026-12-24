#!/usr/bin/env python3
"""hede_ERP Day 101 深化验证：
AQL 抽样 × IQC 检验联动：
- IQC 创建未显式给 sampleQty 时按 materialId+quantity 匹配 IQC/ALL ACTIVE 抽样方案，自动带入 sampleQty/acceptQty/rejectQty/samplingPlanId/samplingPlanCode/aql；
- 物料专属方案优先于通用方案；超区间/无匹配不阻断创建；显式 sampleQty 或 autoAql=false 不自动带入；
- POST /api/v1/erp/qc/iqcs/{id}/judge 按阈值判定 PASS/FAIL（defect<=accept PASS；accept<defect<reject 或 >=reject FAIL），仅 PENDING 可判，缺阈值报错，defect>sample 报错；历史 actions pass/fail 回归。

前置：后端 127.0.0.1:8082（迁移 001~082）。
用法：python3 backend/tools/phase102_test.py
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


def err(r):
    return r.get("error") or r.get("msg") or ""


def login(username, password="admin123"):
    _, code = call("/auth/code?lang=zh-CN")
    data = code["data"]
    _, resp = call(
        "/auth/login?lang=zh-CN",
        "POST",
        {"tenantId": "000000", "username": username, "password": password,
         "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase102-test"},
    )
    return ((resp or {}).get("data") or {}).get("access_token")


def gv(obj, *names):
    for name in names:
        if name in obj and obj[name] is not None:
            return obj[name]
    return None


def num_eq(actual, expect):
    try:
        return float(actual) == float(expect)
    except Exception:
        return False


PLAN_A = f"P102A_{SUF}"
PLAN_B = f"P102B_{SUF}"
created_ids = []
admin = login("admin")
check("admin login", bool(admin))
mat1 = psql("SELECT material_id FROM bd_material WHERE tenant_id='000000' ORDER BY material_id LIMIT 1").strip()
mat2 = psql("SELECT material_id FROM bd_material WHERE tenant_id='000000' ORDER BY material_id OFFSET 1 LIMIT 1").strip()
vendor1 = psql("SELECT COALESCE(MAX(vendor_id), 0) FROM bd_vendor").strip()
check("fixture material ids", bool(mat1) and bool(mat2), f"{mat1},{mat2}")
M1, M2 = int(mat1), int(mat2)

def create_plan(code, material_id, itype, aql, lot_min, lot_max, sample, accept, reject):
    mid_sql = "NULL" if material_id is None else str(int(material_id))
    sql = (
        "INSERT INTO ext_qc_sampling_plan (plan_id, tenant_id, plan_code, plan_name, material_id, inspection_type, aql, lot_min, lot_max, sample_size, accept_qty, reject_qty, status) "
        f"SELECT COALESCE(MAX(plan_id), 0) + 1, '000000', '{code}', '{code}', {mid_sql}, '{itype}', '{aql}', {lot_min}, {lot_max}, {sample}, {accept}, {reject}, 'ACTIVE' "
        "FROM ext_qc_sampling_plan RETURNING plan_id"
    )
    return psql(sql).strip()

def create_iqc(quantity, material_id, extra=None):
    body = {"materialId": material_id, "quantity": quantity}
    if vendor1 and int(vendor1) > 0:
        body["vendorId"] = int(vendor1)
    if extra:
        body.update(extra)
    status, resp = call("/api/v1/erp/qc/iqcs", "POST", body, admin)
    data = (resp or {}).get("data") or {}
    iid = gv(data, "iqc_id", "iqcId")
    if iid:
        created_ids.append(int(iid))
    return status, data

try:
    # 使用 5000~6000 的独立批量区间，避开历史种子抽样方案（1~1000）
    plan_a_id = create_plan(PLAN_A, M1, "IQC", "2.5", 5000, 5600, 5, 0, 1)
    plan_b_id = create_plan(PLAN_B, None, "ALL", "1.0", 5000, 6000, 20, 1, 3)
    check("fixture plans inserted", bool(plan_a_id) and bool(plan_b_id), f"{plan_a_id},{plan_b_id}")

    # 1) 物料专属方案优先：qty 50 ∈ [1,100]，M1 专属 A vs 通用 B → 取 A
    r1, d1 = create_iqc(5500, M1)
    iqc1 = gv(d1, "iqc_id", "iqcId")
    check("IQC1 create ok", r1 == 200 and bool(iqc1), f"{r1} {d1}")
    check("IQC1 auto sampleQty=5", num_eq(gv(d1, "sample_qty", "sampleQty"), 5), d1)
    check("IQC1 auto accept=0 reject=1", num_eq(gv(d1, "accept_qty", "acceptQty"), 0) and num_eq(gv(d1, "reject_qty", "rejectQty"), 1), d1)
    check("IQC1 plan link = A", gv(d1, "sampling_plan_code", "samplingPlanCode") == PLAN_A and str(gv(d1, "sampling_plan_id", "samplingPlanId")) == str(plan_a_id), d1)
    check("IQC1 aql = 2.5", str(gv(d1, "aql")) == "2.5", d1)
    check("IQC1 default status PENDING", gv(d1, "status") == "PENDING", d1)

    # 2) 物料专属区间未命中（qty 500 > 100）→ 回退通用方案 B（sample 20 accept 1 reject 3）
    r2, d2 = create_iqc(5800, M1)
    iqc2 = gv(d2, "iqc_id", "iqcId")
    check("IQC2 create ok (fallback B)", r2 == 200 and bool(iqc2), f"{r2} {d2}")
    check("IQC2 sampleQty=20 accept=1 reject=3 plan=B",
          num_eq(gv(d2, "sample_qty", "sampleQty"), 20) and num_eq(gv(d2, "accept_qty", "acceptQty"), 1)
          and num_eq(gv(d2, "reject_qty", "rejectQty"), 3) and gv(d2, "sampling_plan_code", "samplingPlanCode") == PLAN_B, d2)

    # 3) 其它物料（无专属方案）→ 通用方案 B
    r3, d3 = create_iqc(5800, M2)
    iqc3 = gv(d3, "iqc_id", "iqcId")
    check("IQC3 general material fallback B",
          r3 == 200 and num_eq(gv(d3, "sample_qty", "sampleQty"), 20) and gv(d3, "sampling_plan_code", "samplingPlanCode") == PLAN_B, f"{r3} {d3}")

    # 4) 无匹配区间（qty 99999）→ 不阻断创建，sample 为空、无方案关联
    r4, d4 = create_iqc(99999, M1)
    iqc4 = gv(d4, "iqc_id", "iqcId")
    check("IQC4 no plan still creates, no thresholds",
          r4 == 200 and bool(iqc4) and gv(d4, "sample_qty", "sampleQty") is None and gv(d4, "sampling_plan_code", "samplingPlanCode") is None, f"{r4} {d4}")

    # 5) 显式 sampleQty → 不自动带入
    r5, d5 = create_iqc(5500, M1, {"sampleQty": 3})
    iqc5 = gv(d5, "iqc_id", "iqcId")
    check("IQC5 explicit sampleQty preserved, no auto plan",
          r5 == 200 and num_eq(gv(d5, "sample_qty", "sampleQty"), 3) and gv(d5, "sampling_plan_code", "samplingPlanCode") is None
          and gv(d5, "accept_qty", "acceptQty") is None, f"{r5} {d5}")

    # 6) autoAql=false → 不自动带入
    r6, d6 = create_iqc(5500, M1, {"autoAql": False})
    iqc6 = gv(d6, "iqc_id", "iqcId")
    check("IQC6 autoAql=false disables linkage",
          r6 == 200 and gv(d6, "sample_qty", "sampleQty") is None and gv(d6, "sampling_plan_code", "samplingPlanCode") is None, f"{r6} {d6}")

    # 7) get/list 暴露新字段
    _, g1 = call(f"/api/v1/erp/qc/iqcs/{iqc1}", "GET", None, admin)
    gd = (g1 or {}).get("data") or {}
    check("IQC get exposes plan link & thresholds",
          gv(gd, "sampling_plan_code", "samplingPlanCode") == PLAN_A and num_eq(gv(gd, "accept_qty", "acceptQty"), 0), gd)

    # 8) judge：A 方案 defect 0 → PASS
    jr1, jd1 = call(f"/api/v1/erp/qc/iqcs/{iqc1}/judge", "POST", {"defectQty": 0, "inspectorName": "P102"}, admin)
    jdata1 = (jd1 or {}).get("data") or {}
    check("IQC1 judge defect=0 -> PASS",
          jr1 == 200 and gv(jdata1, "status") == "PASS" and gv(jdata1, "inspect_result", "inspectResult") == "PASS"
          and gv(jdata1, "inspector_name", "inspectorName") == "P102", f"{jr1} {jd1}")
    check("IQC1 judge persisted inspect_time", bool(gv(jdata1, "inspect_time", "inspectTime")), jdata1)

    # 9) A 方案 defect 1 == reject → FAIL
    r7, d7 = create_iqc(5500, M1)
    iqc7 = gv(d7, "iqc_id", "iqcId")
    jr2, jd2 = call(f"/api/v1/erp/qc/iqcs/{iqc7}/judge", "POST", {"defectQty": 1}, admin)
    jdata2 = (jd2 or {}).get("data") or {}
    check("A-plan defect=1 -> FAIL + default inspector AQL-AUTO",
          jr2 == 200 and gv(jdata2, "status") == "FAIL" and gv(jdata2, "inspect_result", "inspectResult") == "FAIL"
          and gv(jdata2, "inspector_name", "inspectorName") == "AQL-AUTO", f"{jr2} {jd2}")

    # 10) B 方案 defect == accept (1) → PASS
    jr3, jd3 = call(f"/api/v1/erp/qc/iqcs/{iqc2}/judge", "POST", {"defectQty": 1}, admin)
    jdata3 = (jd3 or {}).get("data") or {}
    check("B-plan defect=1 (==accept) -> PASS", jr3 == 200 and gv(jdata3, "status") == "PASS", f"{jr3} {jd3}")

    # 11) B 方案 defect 2（accept<defect<reject）→ FAIL
    jr4, jd4 = call(f"/api/v1/erp/qc/iqcs/{iqc3}/judge", "POST", {"defectQty": 2}, admin)
    jdata4 = (jd4 or {}).get("data") or {}
    check("B-plan defect=2 (between accept/reject) -> FAIL", jr4 == 200 and gv(jdata4, "status") == "FAIL", f"{jr4} {jd4}")

    # 12) B 方案 defect == reject (3) → FAIL
    r8, d8 = create_iqc(5800, M1)
    iqc8 = gv(d8, "iqc_id", "iqcId")
    jr5, jd5 = call(f"/api/v1/erp/qc/iqcs/{iqc8}/judge", "POST", {"defectQty": 3}, admin)
    check("B-plan defect=3 (==reject) -> FAIL", jr5 == 200 and gv((jd5 or {}).get("data") or {}, "status") == "FAIL", f"{jr5} {jd5}")

    # 13) defect > sample → 400 且状态保持 PENDING
    r9, d9 = create_iqc(5800, M1)
    iqc9 = gv(d9, "iqc_id", "iqcId")
    jr6, jd6 = call(f"/api/v1/erp/qc/iqcs/{iqc9}/judge", "POST", {"defectQty": 21}, admin)
    check("defect > sample rejected 400", jr6 == 400, f"{jr6} {jd6}")
    st9 = psql(f"SELECT status FROM qc_iqc WHERE iqc_id={int(iqc9)}")
    check("rejected judge leaves status PENDING", st9 == "PENDING", st9)

    # 14) 非 PENDING 重复判定 → 400
    jr7, jd7 = call(f"/api/v1/erp/qc/iqcs/{iqc1}/judge", "POST", {"defectQty": 0}, admin)
    check("judge non-PENDING rejected 400", jr7 == 400, f"{jr7} {jd7}")

    # 15) 缺阈值（显式 sampleQty 无 accept/reject）→ 400 且含 AQL 提示
    jr8, jd8 = call(f"/api/v1/erp/qc/iqcs/{iqc5}/judge", "POST", {"defectQty": 0}, admin)
    check("judge missing basis -> 400 with AQL error", jr8 == 400 and ("AQL" in err(jd8) or "抽样" in err(jd8)), f"{jr8} {jd8}")

    # 16) 无方案 IQC 判定 → 400
    jr9, jd9 = call(f"/api/v1/erp/qc/iqcs/{iqc4}/judge", "POST", {"defectQty": 0}, admin)
    check("judge no-plan IQC -> 400", jr9 == 400, f"{jr9} {jd9}")

    # 17) autoAql=false IQC 判定 → 400
    jr10, jd10 = call(f"/api/v1/erp/qc/iqcs/{iqc6}/judge", "POST", {"defectQty": 0}, admin)
    check("judge autoAql=false IQC -> 400", jr10 == 400, f"{jr10} {jd10}")

    # 18) 不存在的 IQC → 404
    jr11, jd11 = call("/api/v1/erp/qc/iqcs/999999999/judge", "POST", {"defectQty": 0}, admin)
    check("judge nonexistent -> 404", jr11 == 404, f"{jr11} {jd11}")

    # 19) 历史 actions/pass 回归（新增抽样方案后，actions 仍可用）
    r10, d10 = create_iqc(99999, M1)  # 无匹配方案，避免自动阈值干扰
    iqc10 = gv(d10, "iqc_id", "iqcId")
    _, ar = call(f"/api/v1/erp/qc/iqcs/{iqc10}/actions/pass", "POST", {}, admin)
    st10 = psql(f"SELECT status FROM qc_iqc WHERE iqc_id={int(iqc10)}")
    check("legacy iqc action pass still works", (ar or {}).get("code") in (0, 200, None) and st10 == "PASS", f"{ar} {st10}")

    # 20) 未显式 defectQty 时回落到记录已有 defect_qty（默认 0）→ PASS
    r11, d11 = create_iqc(5500, M1)
    iqc11 = gv(d11, "iqc_id", "iqcId")
    jr12, jd12 = call(f"/api/v1/erp/qc/iqcs/{iqc11}/judge", "POST", {}, admin)
    check("judge without defectQty uses stored defect 0 -> PASS", jr12 == 200 and gv((jd12 or {}).get("data") or {}, "status") == "PASS", f"{jr12} {jd12}")
finally:
    for iid in created_ids:
        psql(f"DELETE FROM qc_iqc WHERE iqc_id={int(iid)}")
    psql(f"DELETE FROM ext_qc_sampling_plan WHERE plan_code IN ('{PLAN_A}','{PLAN_B}')")

print(f"Day 100 phase102 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
