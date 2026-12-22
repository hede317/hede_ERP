#!/usr/bin/env python3
"""hede_ERP Day 24 / Batch P-2：wm_trace_outbox 消费 worker（委外逐件发号异步闭环）。
覆盖：
- 逐件管理物料委外订单下达 → `ERP_SUBCONTRACT_SN_GENERATE` 发件箱事件；
- 后台 worker 轮询消费 → 按物料 PRODUCT_SN 规则生成正式 `wm_sn`（来源 SUBCONTRACT / 原委外订单）；
- 回写 `prd_subcontract.sn_generated_qty`，事件置 `APPLIED` 且带结果载荷（SN 编码）；
- 再次轮询不重复发号（幂等）；无规则错误事件进入重试直至 DEAD。

前置：后端 127.0.0.1:8082（含 outbox worker，默认 2s 轮询）。
"""
import json
import random
import subprocess
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone, timedelta

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SEED = random.randint(60_000_000_000_000, 79_999_999_999_999)
VENDOR = str(SEED + 1)
RULE = str(SEED + 2)
MAT = str(SEED + 3)
MAT2 = str(SEED + 4)
SUF = str(SEED)[-6:]
TODAY = (datetime.now(timezone.utc) + timedelta(hours=8)).strftime("%Y-%m-%d")


def call(path, method="GET", body=None, token=None):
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
            return r.status, json.loads(r.read().decode())
    except urllib.error.HTTPError as e:
        raw = e.read().decode()
        try:
            return e.code, json.loads(raw)
        except Exception:
            return e.code, {"raw": raw[:200]}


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


def wait_until(sql, expected, timeout=15.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if psql(sql) == expected:
            return True
        time.sleep(0.2)
    return False


def cleanup():
    psql(
        f"DELETE FROM wm_trace_outbox WHERE tenant_id='000000' AND (event_id LIKE 'SC-SN-%-{SUF}-DUP' OR event_id IN (SELECT 'SC-SN-' || subcontract_id FROM prd_subcontract WHERE material_code LIKE 'P32-%'));"
        "DELETE FROM wm_document_sn WHERE tenant_id='000000' AND identity_id IN (SELECT sn_id FROM wm_sn WHERE material_code LIKE 'P32-%');"
        "DELETE FROM wm_serial_reservation WHERE tenant_id='000000' AND (material_id IN (SELECT material_id FROM bd_material WHERE material_code LIKE 'P32-%') OR command_id LIKE 'SC-SN-GEN-%');"
        "DELETE FROM wm_sn WHERE tenant_id='000000' AND material_code LIKE 'P32-%';"
        "DELETE FROM wm_serial_lifecycle_command WHERE tenant_id='000000' AND identity_id IN (SELECT sn_id FROM wm_sn WHERE material_code LIKE 'P32-%');"
        "DELETE FROM prd_work_order WHERE tenant_id='000000' AND wo_no IN (SELECT 'WO-SC-' || subcontract_no FROM prd_subcontract WHERE material_code LIKE 'P32-%');"
        "DELETE FROM prd_subcontract WHERE tenant_id='000000' AND material_code LIKE 'P32-%';"
        "DELETE FROM bd_material WHERE tenant_id='000000' AND material_code LIKE 'P32-%';"
        "DELETE FROM bd_vendor WHERE tenant_id='000000' AND vendor_code LIKE 'P32V-%';"
        "DELETE FROM bd_serial_number_rule WHERE tenant_id='000000' AND rule_code LIKE 'P32SN-%';"
    )


def main():
    admin = login("admin")
    check("admin login", bool(admin))
    cleanup()

    print("== ① 夹具：逐件物料 + PRODUCT_SN 规则 + 无规则物料 ==")
    psql(
        "INSERT INTO bd_serial_number_rule (rule_id, tenant_id, rule_code, rule_name, rule_type, prefix, date_format, "
        "seq_length, seq_cycle, check_digit_rule, status, del_flag, rule_version, create_time) VALUES "
        f"({RULE}, '000000', 'P32SN-{SUF}', 'P32 SN Rule', 'PRODUCT_SN', 'P32S-', 'yyyyMMdd', 4, 'DAY', 'NONE', 'ACTIVE', '0', 1, now());"
        "INSERT INTO bd_vendor (vendor_id, tenant_id, vendor_code, vendor_name, status, del_flag, create_time) VALUES "
        f"({VENDOR}, '000000', 'P32V-{SUF}', 'P32委外供应商', 'ACTIVE', '0', now());"
        "INSERT INTO bd_material (material_id, tenant_id, material_code, material_name, material_spec, category_id, material_type, "
        "base_uom_id, status, is_serial_manage, inspection_required, sn_rule_id, del_flag, create_time) VALUES "
        f"({MAT}, '000000', 'P32-SN-{SUF}', 'P32逐件委外件', 'P32-S', 1, 2, 26, 1, 1, 0, {RULE}, '0', now()),"
        f"({MAT2}, '000000', 'P32-NORULE-{SUF}', 'P32无规则件', 'P32-N', 1, 2, 26, 1, 1, 0, NULL, '0', now());"
    )
    check("fixture rows inserted",
          psql(f"SELECT COUNT(*) FROM bd_material WHERE material_id IN ({MAT},{MAT2})") == "2"
          and psql(f"SELECT COUNT(*) FROM bd_serial_number_rule WHERE rule_id={RULE}") == "1")

    try:
        print("== ② 下达委外订单 → 发件箱事件 → worker 发号 ==")
        st, r = call("/erp/prd/subcontract", "POST", {
            "vendorId": int(VENDOR), "materialId": int(MAT), "plannedQty": 2,
            "unitPrice": 5, "planStartDate": TODAY, "remark": "P32-outbox"}, admin)
        order = (r.get("data") or {}) if isinstance(r.get("data"), dict) else {}
        oid = str(order.get("subcontract_id") or "")
        check("create serial-managed subcontract order", st == 200 and oid.isdigit(), (st, r))
        st, r = call(f"/erp/prd/subcontract/release/{oid}", "PUT", {}, admin)
        check("release succeeds & creates WO", st == 200 and psql(f"SELECT (wo_no LIKE 'WO-SC-%')::text FROM prd_subcontract WHERE subcontract_id={oid}") == "true", (st, r))
        check("outbox event ERP_SUBCONTRACT_SN_GENERATE enqueued",
              psql(f"SELECT event_type FROM wm_trace_outbox WHERE tenant_id='000000' AND event_id='SC-SN-{oid}'") == "ERP_SUBCONTRACT_SN_GENERATE",
              psql(f"SELECT event_type||'|'||status FROM wm_trace_outbox WHERE event_id='SC-SN-{oid}'"))
        applied = wait_until(
            f"SELECT status FROM wm_trace_outbox WHERE tenant_id='000000' AND event_id='SC-SN-{oid}'", "APPLIED", 20.0)
        check("worker marks outbox event APPLIED", applied,
              psql(f"SELECT status||'|'||COALESCE(last_error,'') FROM wm_trace_outbox WHERE event_id='SC-SN-{oid}'"))
        check("formal SN generated from SUBCONTRACT source",
              psql(f"SELECT COUNT(*) FROM wm_sn WHERE tenant_id='000000' AND source_doc_type='SUBCONTRACT' AND source_doc_id={oid} AND status='REGISTERED' AND sn_code LIKE 'P32S-%'") == "2",
              psql(f"SELECT COALESCE(string_agg(sn_code||':'||source_doc_type, ','), '') FROM wm_sn WHERE source_doc_id={oid}"))
        check("sn_generated_qty written back to 2",
              psql(f"SELECT sn_generated_qty FROM prd_subcontract WHERE subcontract_id={oid}") == "2")
        result_payload = psql(f"SELECT COALESCE(result_payload,'') FROM wm_trace_outbox WHERE event_id='SC-SN-{oid}'")
        check("outbox result payload carries SN codes",
              '"generated":2' in result_payload.replace(" ", "") and result_payload.count("P32S-") >= 2, result_payload[:200])

        print("== ③ 幂等与失败重试 ==")
        time.sleep(3.0)
        check("no duplicate SN after another worker poll",
              psql(f"SELECT COUNT(*) FROM wm_sn WHERE tenant_id='000000' AND source_doc_id={oid} AND source_doc_type='SUBCONTRACT'") == "2"
              and psql(f"SELECT attempts FROM wm_trace_outbox WHERE event_id='SC-SN-{oid}'") == "1")
        # 已发号数量达计划后再次释放同一事件不应重复发号
        psql(
            "INSERT INTO wm_trace_outbox (event_id, tenant_id, source_module, aggregate_type, aggregate_id, aggregate_version, "
            "event_type, schema_version, payload, content_hash, status, attempts, created_at, updated_at) VALUES "
            f"('SC-SN-{oid}-DUP-{SUF}', '000000', 'ERP', 'SUBCONTRACT_ORDER', {oid}, 2, 'ERP_SUBCONTRACT_SN_GENERATE', 1, "
            f"'{{\"subcontract_id\": {oid}, \"material_id\": {MAT}, \"quantity\": 2}}', 'x', 'PENDING', 0, now(), now())"
        )
        dup_applied = wait_until(
            f"SELECT status FROM wm_trace_outbox WHERE event_id='SC-SN-{oid}-DUP-{SUF}'", "APPLIED", 15.0)
        check("remaining=0 event acknowledged without extra SN",
              dup_applied and psql(f"SELECT COUNT(*) FROM wm_sn WHERE tenant_id='000000' AND source_doc_id={oid} AND source_doc_type='SUBCONTRACT'") == "2"
              and "skipped" in psql(f"SELECT COALESCE(result_payload,'') FROM wm_trace_outbox WHERE event_id='SC-SN-{oid}-DUP-{SUF}'"),
              psql(f"SELECT status||'|'||COALESCE(result_payload,'') FROM wm_trace_outbox WHERE event_id='SC-SN-{oid}-DUP-{SUF}'"))

        # 无 SN 规则物料：首次失败进入 PENDING + last_error，加速到最大次数后 DEAD
        st, r = call("/erp/prd/subcontract", "POST", {
            "vendorId": int(VENDOR), "materialId": int(MAT2), "plannedQty": 1,
            "unitPrice": 1, "remark": "P32-norule"}, admin)
        oid2 = str(((r.get("data") or {}) if isinstance(r.get("data"), dict) else {}).get("subcontract_id") or "")
        st, r = call(f"/erp/prd/subcontract/release/{oid2}", "PUT", {}, admin)
        first_err = wait_until(
            f"SELECT CASE WHEN status IN ('PENDING','DEAD') AND COALESCE(last_error,'') <> '' THEN 'ERR' ELSE 'WAIT' END FROM wm_trace_outbox WHERE event_id='SC-SN-{oid2}'", "ERR", 15.0)
        check("event without SN rule records error & retries",
              st == 200 and first_err,
              psql(f"SELECT status||'|'||attempts||'|'||COALESCE(last_error,'') FROM wm_trace_outbox WHERE event_id='SC-SN-{oid2}'"))
        psql(
            f"UPDATE wm_trace_outbox SET attempts = 4, next_attempt_at = now() - interval '1 second', status='PENDING' WHERE event_id='SC-SN-{oid2}';"
        )
        dead = wait_until(f"SELECT status FROM wm_trace_outbox WHERE event_id='SC-SN-{oid2}'", "DEAD", 15.0)
        check("event moves to DEAD after max attempts", dead,
              psql(f"SELECT status||'|'||attempts FROM wm_trace_outbox WHERE event_id='SC-SN-{oid2}'"))
    finally:
        cleanup()

    print(f"\nRESULT: PASS={P} FAIL={F}")
    if F:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
