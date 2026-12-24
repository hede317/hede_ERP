#!/usr/bin/env python3
"""hede_ERP Day 111 验证：AQL 联动 IPQC/OQC（phase112）
- 迁移 087：qc_ipqc / qc_oqc 增加 sampling_plan_id/sampling_plan_code/aql/accept_qty/reject_qty；
- POST /qc/ipqc 自动匹配 IPQC/ALL 抽样方案（按 inspectionQty 批量），POST /qc/oqc 自动匹配 OQC/ALL（按 quantity 批量）；
  显式 sampleQty、autoAql=false 时跳过自动带入；无匹配方案原样创建；
- POST /qc/ipqc/{id}/judge 与 /qc/oqc/{id}/judge：仅 PENDING 可判，defect<=accept_qty → PASS，否则 FAIL；
  缺少阈值 400 qc.aql_basis_missing；defect<0 / defect>sample / 非数字 400；请求体缺 defectQty 用已存 defect_qty；
  写入 inspect_result / inspect_time / defect_qty，IPQC 同步计算 defect_rate；
- 历史 actions pass/fail 入口保持可用。

用法：python3 backend/tools/phase112_test.py
"""
import json, os, shutil, subprocess, urllib.error, urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = F = 0
SUF = "11201"
M1, M2, M3 = 1, 2, 3


def psql(sql):
    b = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    p = subprocess.run([b, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if p.returncode != 0:
        print("  PSQL_ERR", p.stderr.strip()[:300])
    return p.stdout.strip()


def call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    data = None if body is None else json.dumps(body).encode()
    if data is None and method in ("POST", "PUT"):
        data = b""
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, json.loads(r.read().decode("utf-8", "replace"))
    except urllib.error.HTTPError as e:
        try:
            return e.code, json.loads(e.read().decode("utf-8", "replace"))
        except Exception:
            return e.code, {"error": str(e.reason)}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1; print("  PASS ", name)
    else:
        F += 1; print("  FAIL ", name, str(detail)[:650])


def login():
    _, c = call("/auth/code?lang=zh-CN")
    _, r = call("/auth/login?lang=zh-CN", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123",
        "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"], "clientId": "phase112-test"})
    return ((r or {}).get("data") or {}).get("access_token")


def gv(obj, *names):
    for n in names:
        if n in obj and obj[n] is not None:
            return obj[n]
    return None


def err(r):
    return str((r or {}).get("error") or (r or {}).get("msg") or "")


def num_eq(a, b):
    try:
        return float(a) == float(b)
    except Exception:
        return False


def cleanup():
    psql("DELETE FROM qc_ipqc WHERE tenant_id='000000' AND remark LIKE 'P112%'")
    psql("DELETE FROM qc_oqc WHERE tenant_id='000000' AND remark LIKE 'P112%'")
    psql("DELETE FROM ext_qc_sampling_plan WHERE tenant_id='000000' AND plan_code LIKE 'P112%'")


def create_plan(tag, material_id, itype, aql, lot_min, lot_max, sample, accept, reject):
    code = f"P112{tag}_{SUF}"
    mid = "NULL" if material_id is None else str(int(material_id))
    psql(
        "INSERT INTO ext_qc_sampling_plan (plan_id, tenant_id, plan_code, plan_name, material_id, inspection_type, aql, lot_min, lot_max, sample_size, accept_qty, reject_qty, status, del_flag, create_time) "
        f"SELECT COALESCE(MAX(plan_id),0)+1, '000000', '{code}', '{code}', {mid}, '{itype}', '{aql}', {lot_min}, {lot_max}, {sample}, {accept}, {reject}, 'ACTIVE', '0', now() "
        "FROM ext_qc_sampling_plan"
    )
    pid = psql(f"SELECT plan_id FROM ext_qc_sampling_plan WHERE tenant_id='000000' AND plan_code='{code}' ORDER BY plan_id DESC LIMIT 1")
    return code, pid


def create_ipqc(body):
    st, r = call("/api/v1/erp/qc/ipqc", "POST", body, token=admin)
    d = r.get("data") or {}
    return st, d, r


def create_oqc(body):
    st, r = call("/api/v1/erp/qc/oqc", "POST", body, token=admin)
    d = r.get("data") or {}
    return st, d, r


admin = login()
check("admin login", bool(admin), admin)
cleanup()

# 迁移列检查
ipqc_cols = psql("SELECT string_agg(column_name, ',' ORDER BY column_name) FROM information_schema.columns WHERE table_name='qc_ipqc' AND column_name IN ('sampling_plan_id','sampling_plan_code','aql','accept_qty','reject_qty')")
oqc_cols = psql("SELECT string_agg(column_name, ',' ORDER BY column_name) FROM information_schema.columns WHERE table_name='qc_oqc' AND column_name IN ('sampling_plan_id','sampling_plan_code','aql','accept_qty','reject_qty')")
check("migration 087 adds AQL columns to qc_ipqc and qc_oqc",
      ipqc_cols == "accept_qty,aql,reject_qty,sampling_plan_code,sampling_plan_id" and oqc_cols == ipqc_cols, (ipqc_cols, oqc_cols))

try:
    code_ipqc, pid_ipqc = create_plan("IPQC", M1, "IPQC", "1.0", 5000, 6000, 20, 1, 3)
    code_oqc, pid_oqc = create_plan("OQC", M1, "OQC", "2.5", 100, 500, 50, 2, 5)
    code_all, pid_all = create_plan("ALL", M2, "ALL", "0.65", 10, 100, 8, 0, 2)
    code_gen, pid_gen = create_plan("GEN", None, "OQC", "1.5", 7000, 8000, 13, 1, 2)
    check("fixture sampling plans created", all([pid_ipqc, pid_oqc, pid_all, pid_gen]), (pid_ipqc, pid_oqc, pid_all, pid_gen))
    # 计算 OQC M1 无匹配方案的批量（超出所有适用 ACTIVE 方案 lot_max）
    max_lot = psql(f"SELECT GREATEST(COALESCE(MAX(COALESCE(lot_max, 0)),0), 1000)::text FROM ext_qc_sampling_plan WHERE tenant_id='000000' AND del_flag='0' AND status='ACTIVE' AND (material_id IS NULL OR material_id={M1}) AND inspection_type IN ('OQC','ALL') AND lot_max IS NOT NULL")
    any_unbounded = psql(f"SELECT COUNT(*) FROM ext_qc_sampling_plan WHERE tenant_id='000000' AND del_flag='0' AND status='ACTIVE' AND (material_id IS NULL OR material_id={M1}) AND inspection_type IN ('OQC','ALL') AND lot_max IS NULL")
    out_qty = int(float(max_lot or 1000)) + 500 if any_unbounded == "0" else None

    print("== ① IPQC 创建自动套用 AQL 方案 ==")
    st, d, r = create_ipqc({"mesWoId": "1", "woNo": "P112-WO", "materialId": M1, "processName": "P112", "inspectionQty": "5500", "remark": "P112-IPQC-A"})
    ip1 = gv(d, "ipqc_id", "ipqcId")
    check("IPQC create auto matches specific IPQC plan",
          st == 200 and bool(ip1) and gv(d, "status") == "PENDING" and num_eq(gv(d, "sample_qty", "sampleQty"), 20)
          and num_eq(gv(d, "accept_qty", "acceptQty"), 1) and num_eq(gv(d, "reject_qty", "rejectQty"), 3)
          and str(gv(d, "sampling_plan_id", "samplingPlanId")) == str(pid_ipqc) and gv(d, "sampling_plan_code", "samplingPlanCode") == code_ipqc
          and gv(d, "aql") == "1.0" and str(gv(d, "ipqc_no", "ipqcNo") or "").startswith("IPQC"), (st, d))
    st, d, r = create_ipqc({"mesWoId": "1", "materialId": M1, "inspectionQty": "100", "sampleQty": "7", "remark": "P112-IPQC-EXPLICIT"})
    ip_manual = gv(d, "ipqc_id", "ipqcId")
    check("IPQC explicit sampleQty skips auto plan (sample 7, no plan)",
          st == 200 and num_eq(gv(d, "sample_qty", "sampleQty"), 7) and gv(d, "sampling_plan_id", "samplingPlanId") is None
          and gv(d, "accept_qty", "acceptQty") is None, (st, d))
    st, d, r = create_ipqc({"mesWoId": "1", "materialId": M1, "inspectionQty": "100", "autoAql": False, "remark": "P112-IPQC-AUTOOFF"})
    ip_off = gv(d, "ipqc_id", "ipqcId")
    check("IPQC autoAql=false skips auto plan",
          st == 200 and gv(d, "sampling_plan_id", "samplingPlanId") is None and gv(d, "sample_qty", "sampleQty") is None, (st, d))
    st, d, r = create_ipqc({"mesWoId": "1", "materialId": M2, "inspectionQty": "50", "remark": "P112-IPQC-ALL"})
    ip_all = gv(d, "ipqc_id", "ipqcId")
    check("IPQC falls back to ALL plan",
          st == 200 and num_eq(gv(d, "sample_qty", "sampleQty"), 8) and num_eq(gv(d, "accept_qty", "acceptQty"), 0)
          and gv(d, "sampling_plan_code", "samplingPlanCode") == code_all and gv(d, "aql") == "0.65", (st, d))
    st, d, r = create_ipqc({"mesWoId": "1", "materialId": M1, "inspectionQty": "99999", "remark": "P112-IPQC-NOPLAN"})
    ip_none = gv(d, "ipqc_id", "ipqcId")
    ok_noplan = st == 200 and gv(d, "sampling_plan_id", "samplingPlanId") is None and gv(d, "sample_qty", "sampleQty") is None
    if any_unbounded == "0":
        check("IPQC no matching plan creates PENDING without AQL basis", ok_noplan, (st, d))
    else:
        check("IPQC no matching plan path executed", st == 200, (st, d))

    print("== ② IPQC AQL 判定 ==")
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip1}/judge", "POST", {"defectQty": 1, "inspectorName": "P112-judge"}, token=admin)
    d = r.get("data") or {}
    check("IPQC judge defect=1 accept=1 -> PASS with defect_rate 0.0500 & inspect_time",
          st == 200 and gv(d, "status") == "PASS" and gv(d, "inspect_result", "inspectResult") == "PASS"
          and num_eq(gv(d, "defect_qty", "defectQty"), 1) and num_eq(gv(d, "defect_rate", "defectRate"), 0.05)
          and gv(d, "inspector_name", "inspectorName") == "P112-judge" and bool(gv(d, "inspect_time", "inspectTime")), (st, d))
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip1}/judge", "POST", {"defectQty": 0}, token=admin)
    check("IPQC judge non-PENDING rejected 400", st == 400, (st, r))
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip_manual}/judge", "POST", {"defectQty": 0}, token=admin)
    check("IPQC judge missing AQL basis -> 400 qc.aql_basis_missing",
          st == 400 and ("AQL" in err(r) or "抽样" in err(r) or "aql" in err(r).lower()), (st, r))
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip_all}/judge", "POST", {"defectQty": 1}, token=admin)
    d = r.get("data") or {}
    check("IPQC ALL-plan judge defect=1 > accept=0 -> FAIL, defect_rate 0.13 (column 2dp)",
          st == 200 and gv(d, "status") == "FAIL" and gv(d, "inspect_result", "inspectResult") == "FAIL"
          and num_eq(gv(d, "defect_rate", "defectRate"), 0.13), (st, d))

    st, d2, r = create_ipqc({"mesWoId": "1", "materialId": M1, "inspectionQty": "5500", "remark": "P112-IPQC-B", "defectQty": "0"})
    ip2 = gv(d2, "ipqc_id", "ipqcId")
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip2}/judge", "POST", {"defectQty": 2}, token=admin)
    d = r.get("data") or {}
    check("IPQC judge defect=2 (accept=1, reject=3) -> FAIL", st == 200 and gv(d, "status") == "FAIL", (st, d, r))
    st, d3, r = create_ipqc({"mesWoId": "1", "materialId": M1, "inspectionQty": "5500", "remark": "P112-IPQC-C"})
    ip3 = gv(d3, "ipqc_id", "ipqcId")
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip3}/judge", "POST", {"defectQty": 21}, token=admin)
    check("IPQC judge defect > sample -> 400 and status stays PENDING",
          st == 400 and psql(f"SELECT status FROM qc_ipqc WHERE ipqc_id={int(ip3)}") == "PENDING", (st, r))
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip3}/judge", "POST", {"defectQty": -1}, token=admin)
    check("IPQC judge negative defect -> 400", st == 400, (st, r))
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip3}/judge", "POST", {"defectQty": "abc"}, token=admin)
    check("IPQC judge non-numeric defect -> 400", st == 400, (st, r))
    st, r = call(f"/api/v1/erp/qc/ipqc/{ip3}/judge", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("IPQC judge without defectQty uses stored defect 0 -> PASS", st == 200 and gv(d, "status") == "PASS", (st, d, r))
    st, r = call("/api/v1/erp/qc/ipqc/999999999999/judge", "POST", {"defectQty": 0}, token=admin)
    check("IPQC judge nonexistent -> 404", st == 404, (st, r))

    print("== ③ OQC 创建自动套用 AQL 方案 ==")
    st, d, r = create_oqc({"materialId": M1, "quantity": "200", "remark": "P112-OQC-A"})
    oq1 = gv(d, "oqc_id", "oqcId")
    check("OQC create auto matches specific OQC plan",
          st == 200 and bool(oq1) and gv(d, "status") == "PENDING" and num_eq(gv(d, "sample_qty", "sampleQty"), 50)
          and num_eq(gv(d, "accept_qty", "acceptQty"), 2) and num_eq(gv(d, "reject_qty", "rejectQty"), 5)
          and str(gv(d, "sampling_plan_id", "samplingPlanId")) == str(pid_oqc) and gv(d, "sampling_plan_code", "samplingPlanCode") == code_oqc
          and gv(d, "aql") == "2.5" and str(gv(d, "oqc_no", "oqcNo") or "").startswith("OQC"), (st, d))
    st, d, r = create_oqc({"materialId": M2, "quantity": "50", "remark": "P112-OQC-ALL"})
    oq_all = gv(d, "oqc_id", "oqcId")
    check("OQC falls back to ALL plan", st == 200 and num_eq(gv(d, "sample_qty", "sampleQty"), 8) and num_eq(gv(d, "accept_qty", "acceptQty"), 0) and gv(d, "sampling_plan_code", "samplingPlanCode") == code_all, (st, d))
    st, d, r = create_oqc({"materialId": M3, "quantity": "7500", "remark": "P112-OQC-GEN"})
    oq_gen = gv(d, "oqc_id", "oqcId")
    check("OQC falls back to general plan (material NULL, lot 7500)",
          st == 200 and num_eq(gv(d, "sample_qty", "sampleQty"), 13) and num_eq(gv(d, "accept_qty", "acceptQty"), 1)
          and str(gv(d, "sampling_plan_id", "samplingPlanId")) == str(pid_gen) and gv(d, "aql") == "1.5", (st, d))
    st, d, r = create_oqc({"materialId": M1, "quantity": "200", "sampleQty": "3", "remark": "P112-OQC-EXPLICIT"})
    oq_manual = gv(d, "oqc_id", "oqcId")
    check("OQC explicit sampleQty skips auto plan (sample 3, no plan)",
          st == 200 and num_eq(gv(d, "sample_qty", "sampleQty"), 3) and gv(d, "sampling_plan_id", "samplingPlanId") is None, (st, d))
    st, d, r = create_oqc({"materialId": M1, "quantity": "200", "autoAql": False, "remark": "P112-OQC-AUTOOFF"})
    oq_off = gv(d, "oqc_id", "oqcId")
    check("OQC autoAql=false skips auto plan", st == 200 and gv(d, "sampling_plan_id", "samplingPlanId") is None and gv(d, "sample_qty", "sampleQty") is None, (st, d))
    if out_qty:
        st, d, r = create_oqc({"materialId": M1, "quantity": str(out_qty), "remark": "P112-OQC-NOPLAN"})
        check("OQC out-of-range lot creates without AQL basis", st == 200 and gv(d, "sampling_plan_id", "samplingPlanId") is None and gv(d, "accept_qty", "acceptQty") is None, (st, d))

    print("== ④ OQC AQL 判定 ==")
    st, r = call(f"/api/v1/erp/qc/oqc/{oq1}/judge", "POST", {"defectQty": 2, "inspectorName": "P112-oqc"}, token=admin)
    d = r.get("data") or {}
    check("OQC judge defect=2 accept=2 -> PASS with inspector & inspect_time",
          st == 200 and gv(d, "status") == "PASS" and gv(d, "inspect_result", "inspectResult") == "PASS"
          and num_eq(gv(d, "defect_qty", "defectQty"), 2) and gv(d, "inspector_name", "inspectorName") == "P112-oqc"
          and bool(gv(d, "inspect_time", "inspectTime")), (st, d))
    st, r = call(f"/api/v1/erp/qc/oqc/{oq1}/judge", "POST", {"defectQty": 0}, token=admin)
    check("OQC judge non-PENDING rejected 400", st == 400, (st, r))
    st, d, r = create_oqc({"materialId": M1, "quantity": "200", "remark": "P112-OQC-B"})
    oq2 = gv(d, "oqc_id", "oqcId")
    st, r = call(f"/api/v1/erp/qc/oqc/{oq2}/judge", "POST", {"defectQty": 3}, token=admin)
    d = r.get("data") or {}
    check("OQC judge defect=3 > accept=2 -> FAIL", st == 200 and gv(d, "status") == "FAIL" and gv(d, "inspect_result", "inspectResult") == "FAIL", (st, d, r))
    st, r = call(f"/api/v1/erp/qc/oqc/{oq_manual}/judge", "POST", {"defectQty": 0}, token=admin)
    check("OQC judge missing AQL basis -> 400", st == 400 and ("AQL" in err(r) or "抽样" in err(r) or "aql" in err(r).lower()), (st, r))
    st, d, r = create_oqc({"materialId": M1, "quantity": "200", "remark": "P112-OQC-C"})
    oq3 = gv(d, "oqc_id", "oqcId")
    st, r = call(f"/api/v1/erp/qc/oqc/{oq3}/judge", "POST", {"defectQty": 51}, token=admin)
    check("OQC judge defect > sample -> 400 stays PENDING", st == 400 and psql(f"SELECT status FROM qc_oqc WHERE oqc_id={int(oq3)}") == "PENDING", (st, r))
    st, r = call(f"/api/v1/erp/qc/oqc/{oq3}/judge", "POST", {}, token=admin)
    d = r.get("data") or {}
    check("OQC judge without defectQty uses stored defect 0 -> PASS", st == 200 and gv(d, "status") == "PASS", (st, d, r))
    st, r = call("/api/v1/erp/qc/oqc/999999999999/judge", "POST", {"defectQty": 0}, token=admin)
    check("OQC judge nonexistent -> 404", st == 404, (st, r))

    print("== ⑤ 历史 actions pass/fail 保持可用 ==")
    st, d, r = create_ipqc({"mesWoId": "1", "materialId": M1, "inspectionQty": "100", "sampleQty": "5", "complaint": "x", "remark": "P112-IPQC-ACTION"})
    ipa = gv(d, "ipqc_id", "ipqcId")
    st, r = call(f"/api/v1/erp/qc/ipqc/{ipa}/actions/pass", "POST", {}, token=admin)
    check("IPQC legacy action pass still works", st == 200 and (r.get("data") or {}).get("status") == "PASS", (st, r))
    st, d, r = create_oqc({"materialId": M1, "quantity": "200", "sampleQty": "5", "remark": "P112-OQC-ACTION"})
    oqa = gv(d, "oqc_id", "oqcId")
    st, r = call(f"/api/v1/erp/qc/oqc/{oqa}/actions/fail", "POST", {}, token=admin)
    check("OQC legacy action fail still works", st == 200 and (r.get("data") or {}).get("status") == "FAIL", (st, r))
finally:
    cleanup()
print(f"\nphase112: {P} passed, {F} failed")
raise SystemExit(0 if F == 0 else 1)
