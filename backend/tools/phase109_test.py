#!/usr/bin/env python3
"""hede_ERP Day 108 验证：预留超时自动释放（phase109）
- 迁移 085：wm_stock_reservation 新增 expire_time / release_time / release_reason 与到期扫描索引；
- POST /api/v1/erp/wm/reservations 支持 ttlSeconds / expireTime / expiresAt / neverExpire / ttlSeconds=0，默认 24h 超时；
- POST /api/v1/erp/wm/reservations/expire 手动扫描到期 ACTIVE 预留：释放库存占用、置 EXPIRED + release_reason=TIMEOUT + release_time；
- 未到期 / neverExpire 预留不受影响；重复扫描幂等；EXPIRED 预留不可再执行 release 动作；
- 后台 worker 自动到期释放（ttlSeconds=1，等待 worker 轮询后 DB 状态 EXPIRED、reserved_quantity 归零）；
- 列表 status=EXPIRED 可过滤并返回 expire_time/release_time/release_reason。

用法：python3 backend/tools/phase109_test.py
"""
import json
import os
import shutil
import subprocess
import time
import urllib.error
import urllib.request
from datetime import datetime, timedelta, timezone

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
MATERIAL_ID = 3
WAREHOUSE_ID = 1
STOCK_ID = 99410801
CREATED = []
STOCK = {
    "stock_id": STOCK_ID, "material_id": MATERIAL_ID, "material_code": "IF20260914003",
    "material_name": "phase109-fixture", "material_spec": "fixture", "warehouse_id": WAREHOUSE_ID,
    "warehouse_code": "WH001", "warehouse_name": "原料仓库", "stock_quantity": "100", "reserved_quantity": "0",
}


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
            return resp.status, json.loads(resp.read().decode("utf-8", "replace"))
    except urllib.error.HTTPError as err:
        try:
            return err.code, json.loads(err.read().decode("utf-8", "replace"))
        except Exception:
            return err.code, {"error": err.reason}


def check(name, ok, detail=""):
    global P, F
    if ok:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:600])


def login():
    _, code = call("/auth/code?lang=zh-CN")
    _, resp = call("/auth/login?lang=zh-CN", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": code["data"]["debugCode"], "uuid": code["data"]["uuid"], "clientId": "phase109-test",
    })
    return ((resp or {}).get("data") or {}).get("access_token")


def reserved_for_fixture():
    return psql(f"SELECT COALESCE(reserved_quantity,0) FROM wm_material_stock WHERE stock_id = {STOCK_ID}").split(".")[0]


def create_reservation(token, extra):
    body = {"material_id": MATERIAL_ID, "warehouse_id": WAREHOUSE_ID, "quantity": 10}
    body.update(extra)
    st, resp = call("/api/v1/erp/wm/reservations", "POST", body, token=token)
    rid = ((resp or {}).get("data") or {}).get("reservation_id")
    if rid:
        CREATED.append(rid)
    return st, resp


def row(rid):
    return psql(f"SELECT status || '|' || COALESCE(release_reason,'') || '|' || COALESCE(extract(epoch from expire_time)::bigint::text,'') "
                f"FROM wm_stock_reservation WHERE reservation_id = {rid}")


def parse_iso(text):
    return datetime.fromisoformat(text.replace("Z", "+00:00"))


admin = login()
check("admin login", bool(admin))

# 环境夹具：material 3 + warehouse 1 独立库存行
psql(f"DELETE FROM wm_stock_reservation WHERE material_id = {MATERIAL_ID} AND warehouse_id = {WAREHOUSE_ID} AND del_flag = '0' AND source_doc_type = 'MANUAL'")
psql(f"INSERT INTO wm_material_stock (stock_id, material_id, material_code, material_name, warehouse_id, warehouse_code, warehouse_name, stock_quantity, reserved_quantity, del_flag, tenant_id, create_time, update_time) "
     f"VALUES ({STOCK_ID}, {MATERIAL_ID}, 'IF20260914003', 'phase109-fixture', {WAREHOUSE_ID}, 'WH001', '原料仓库', 100, 0, '0', '000000', now(), now()) "
     f"ON CONFLICT (stock_id) DO UPDATE SET stock_quantity = 100, reserved_quantity = 0, del_flag = '0'")
base_reserved = reserved_for_fixture()
check("fixture stock baseline reserved 0", base_reserved == "0", base_reserved)

# 迁移列与索引
cols = set(psql("SELECT column_name FROM information_schema.columns WHERE table_name = 'wm_stock_reservation'").split())
check("migration columns exist", {"expire_time", "release_time", "release_reason"} <= cols, sorted(cols)[:5])
idx = psql("SELECT indexname FROM pg_indexes WHERE tablename = 'wm_stock_reservation' AND indexname = 'idx_wm_stock_reservation_due'")
check("expiry index exists", idx == "idx_wm_stock_reservation_due", idx)

try:
    # ① 创建：ttlSeconds
    now = datetime.now(timezone.utc)
    st, r1 = create_reservation(admin, {"ttlSeconds": 1})
    d1 = (r1 or {}).get("data") or {}
    rid1 = d1.get("reservation_id")
    check("create ttlSeconds=1 -> 200 ok", st == 200 and r1.get("ok") is True and bool(rid1), r1)
    exp1 = parse_iso(d1.get("expire_time")) if d1.get("expire_time") else None
    check("expire_time ~ now+1s", exp1 is not None and -1 <= (exp1 - now).total_seconds() <= 8,
          (d1.get("expire_time"), now.isoformat()))
    check("reserved_quantity locked 10", reserved_for_fixture() == "10", reserved_for_fixture())
    # 清理 ttl=1 夹具（DELETE 对 ACTIVE 自动释放，若已被 worker 释放则仅软删）
    st_del, resp_del = call(f"/api/v1/erp/wm/reservations/{rid1}", "DELETE", token=admin)
    check("cleanup ttl fixture releases stock", st_del == 200 and resp_del.get("ok") is True and reserved_for_fixture() == "0",
          (st_del, resp_del.get("error"), reserved_for_fixture()))

    # ② 参数校验
    st, bad1 = call("/api/v1/erp/wm/reservations", "POST", {"material_id": MATERIAL_ID, "warehouse_id": WAREHOUSE_ID, "quantity": 1, "ttlSeconds": -5}, token=admin)
    check("negative ttlSeconds rejected", 400 <= st < 500 and not bad1.get("ok"), (st, bad1.get("error")))
    st, bad2 = call("/api/v1/erp/wm/reservations", "POST", {"material_id": MATERIAL_ID, "warehouse_id": WAREHOUSE_ID, "quantity": 1, "expireTime": "not-a-date"}, token=admin)
    check("invalid expireTime rejected", 400 <= st < 500 and not bad2.get("ok"), (st, bad2.get("error")))

    # ③ 默认 24h / neverExpire / ttl=0 / epoch 秒
    st, rdef = create_reservation(admin, {})
    ddef = (rdef or {}).get("data") or {}
    exp_def = parse_iso(ddef["expire_time"]) if ddef.get("expire_time") else None
    check("default expire_time ~ now+86400s", st == 200 and exp_def is not None and 86000 <= (exp_def - datetime.now(timezone.utc)).total_seconds() <= 86500, ddef.get("expire_time"))
    rid_def = ddef.get("reservation_id")
    st_rel, rel = call(f"/api/v1/erp/wm/reservations/{rid_def}/actions/release", "POST", {}, token=admin)
    check("manual release default reservation", st_rel == 200 and (rel.get("data") or {}).get("status") == "RELEASED", rel)
    check("reserved back to 0 after release", reserved_for_fixture() == "0", reserved_for_fixture())

    st, rnever = create_reservation(admin, {"neverExpire": True})
    dnever = (rnever or {}).get("data") or {}
    check("neverExpire -> expire_time null", st == 200 and dnever.get("expire_time") is None, dnever.get("expire_time"))
    st, rzero = create_reservation(admin, {"ttlSeconds": 0})
    dzero = (rzero or {}).get("data") or {}
    check("ttlSeconds=0 -> expire_time null", st == 200 and dzero.get("expire_time") is None, dzero.get("expire_time"))
    epoch = int((datetime.now(timezone.utc) + timedelta(hours=2)).timestamp())
    st, repoch = create_reservation(admin, {"expireTime": epoch})
    depoch = (repoch or {}).get("data") or {}
    exp_epoch = parse_iso(depoch["expire_time"]) if depoch.get("expire_time") else None
    check("epoch seconds expireTime accepted (~+2h)", st == 200 and exp_epoch is not None and 7100 <= (exp_epoch - datetime.now(timezone.utc)).total_seconds() <= 7300, depoch.get("expire_time"))
    for rid in [dnever.get("reservation_id"), dzero.get("reservation_id"), depoch.get("reservation_id")]:
        call(f"/api/v1/erp/wm/reservations/{rid}/actions/release", "POST", {}, token=admin)
    check("all cleanup reservations released", reserved_for_fixture() == "0", reserved_for_fixture())

    # ④ 手动到期扫描：过去时间立即到期
    st, rpast = create_reservation(admin, {"expireTime": "2020-01-01T00:00:00Z", "quantity": 10})
    dpast = (rpast or {}).get("data") or {}
    rid_past = dpast.get("reservation_id")
    check("past expireTime stored", st == 200 and dpast.get("expire_time") is not None and dpast["expire_time"].startswith("2020-01-01"), dpast.get("expire_time"))
    st_exp, resp_exp = call("/api/v1/erp/wm/reservations/expire", "POST", {}, token=admin)
    dexp = (resp_exp or {}).get("data") or {}
    ids = [x.get("reservationId") for x in dexp.get("expired", [])]
    check("expire endpoint 200 ok", st_exp == 200 and resp_exp.get("ok") is True, (st_exp, resp_exp.get("error")))
    check("expired list contains past reservation", rid_past in ids, (rid_past, ids))
    check("expiredCount >= 1", dexp.get("expiredCount", 0) >= 1, dexp.get("expiredCount"))
    check("DB status EXPIRED/TIMEOUT/release_time", psql(
        f"SELECT status || '|' || release_reason || '|' || (release_time IS NOT NULL)::text FROM wm_stock_reservation WHERE reservation_id = {rid_past}"
    ) == "EXPIRED|TIMEOUT|true", row(rid_past))
    check("stock reserved released back to 0", reserved_for_fixture() == "0", reserved_for_fixture())

    # ⑤ 幂等与状态机
    st_exp2, resp_exp2 = call("/api/v1/erp/wm/reservations/expire", "POST", {}, token=admin)
    dexp2 = (resp_exp2 or {}).get("data") or {}
    ids2 = [x.get("reservationId") for x in dexp2.get("expired", [])]
    check("re-scan does not expire again", st_exp2 == 200 and rid_past not in ids2, (rid_past, ids2))
    st_act, resp_act = call(f"/api/v1/erp/wm/reservations/{rid_past}/actions/release", "POST", {}, token=admin)
    check("EXPIRED reservation release action rejected", 400 <= st_act < 500 and not resp_act.get("ok"), (st_act, resp_act))

    # ⑥ 未到期不受影响 + 批量扫描
    st, rfut = create_reservation(admin, {"ttlSeconds": 3600, "quantity": 7})
    rid_fut = ((rfut or {}).get("data") or {}).get("reservation_id")
    st, rp2 = create_reservation(admin, {"expireTime": "2020-01-02T00:00:00Z", "quantity": 11})
    rid_p2 = ((rp2 or {}).get("data") or {}).get("reservation_id")
    st, rp3 = create_reservation(admin, {"expireTime": "2020-01-03T00:00:00Z", "quantity": 13})
    rid_p3 = ((rp3 or {}).get("data") or {}).get("reservation_id")
    check("3 active reservations reserved 7+11+13", reserved_for_fixture() == "31", reserved_for_fixture())
    st_b, resp_b = call("/api/v1/erp/wm/reservations/expire", "POST", {"limit": 200}, token=admin)
    db = (resp_b or {}).get("data") or {}
    idsb = [x.get("reservationId") for x in db.get("expired", [])]
    check("batch expire picks both due", rid_p2 in idsb and rid_p3 in idsb and rid_fut not in idsb, (rid_p2, rid_p3, rid_fut, idsb))
    check("releasedQuantity 24.000000", str(db.get("releasedQuantity")).startswith("24"), db.get("releasedQuantity"))
    check("future reservation still ACTIVE", psql(f"SELECT status FROM wm_stock_reservation WHERE reservation_id = {rid_fut}") == "ACTIVE")
    check("reserved only future 7 remains", reserved_for_fixture() == "7", reserved_for_fixture())
    st_rel, _ = call(f"/api/v1/erp/wm/reservations/{rid_fut}/actions/release", "POST", {}, token=admin)
    check("release future cleanup -> reserved 0", st_rel == 200 and reserved_for_fixture() == "0", reserved_for_fixture())

    # ⑦ 列表过滤 EXPIRED 包含新增字段
    st_list, lst = call("/api/v1/erp/wm/reservations?status=EXPIRED&page=1&pageSize=100&keyword=" + str(dpast.get("reservation_no", "")), token=admin)
    items = ((lst or {}).get("data") or {}).get("items") or []
    hit = next((x for x in items if x.get("reservation_id") == rid_past), None)
    check("list status=EXPIRED returns expired reservation", st_list == 200 and hit is not None, len(items))
    check("list row includes expire_time/release_time/release_reason",
          hit is not None and hit.get("release_reason") == "TIMEOUT" and hit.get("release_time") and hit.get("expire_time"),
          hit and {k: hit.get(k) for k in ("expire_time", "release_time", "release_reason")})

    # ⑧ 后台 worker 自动释放（等待 5s 轮询）
    st, rw = create_reservation(admin, {"ttlSeconds": 1, "quantity": 9})
    rid_w = ((rw or {}).get("data") or {}).get("reservation_id")
    check("worker fixture created ACTIVE reserved 9", st == 200 and reserved_for_fixture() == "9", reserved_for_fixture())
    deadline = time.time() + 15
    status_w = ""
    waited = 0.0
    t0 = time.time()
    while time.time() < deadline:
        status_w = psql(f"SELECT status || '|' || COALESCE(release_reason,'') FROM wm_stock_reservation WHERE reservation_id = {rid_w}")
        if status_w == "EXPIRED|TIMEOUT":
            break
        time.sleep(0.5)
    waited = time.time() - t0
    check("background worker auto-expired reservation", status_w == "EXPIRED|TIMEOUT", (status_w, waited))
    check("background worker released stock reservation", reserved_for_fixture() == "0", reserved_for_fixture())

    # ⑨ 创建接口不传 limit 等边界：expire 空扫描返回结构
    st_empty, resp_empty = call("/api/v1/erp/wm/reservations/expire", "POST", {}, token=admin)
    de = (resp_empty or {}).get("data") or {}
    check("expire response has stable envelope", st_empty == 200 and all(k in de for k in ("checked", "expiredCount", "expired", "releasedQuantity")), de)
finally:
    psql(f"DELETE FROM wm_stock_reservation WHERE reservation_id IN ({','.join(str(x) for x in CREATED) or '0'})")
    psql(f"DELETE FROM wm_material_stock WHERE stock_id = {STOCK_ID}")

print(f"\nDay 108 phase109 result: PASS {P} / FAIL {F}")
raise SystemExit(1 if F else 0)