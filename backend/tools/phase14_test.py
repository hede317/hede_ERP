#!/usr/bin/env python3
"""hede_ERP Day 9 系统与安全收尾接口验证：
验证码/登录限流/在线会话 Redis 存储（HEDE_ERP_REDIS_URL）、在线用户与强制下线、缓存监控与清理、
租户隔离（第二租户 100001、单据引擎/通用数据/系统用户/选项/OSS）、字段级权限（HIDDEN/READONLY）、
OSS 本地二进制上传/下载/删除、新菜单与六语言词条。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~019，已导入迁移数据），
并以 HEDE_ERP_REDIS_URL=redis://:ruoyi123@127.0.0.1:6379/0 启动（本地 Redis 可用）。
用法：python3 backend/tools/phase14_test.py
"""
import json
import socket
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
REDIS_HOST = "127.0.0.1"
REDIS_PORT = 6379
REDIS_PASSWORD = "ruoyi123"
P = 0
F = 0
TODAY = time.strftime("%Y%m%d", time.gmtime())
SUF = str(int(time.time()) % 100000)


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


def call_raw(path, method="POST", data=b"", token=None, content_type="application/octet-stream", lang=None):
    h = {"Content-Type": content_type}
    if token:
        h["Authorization"] = "Bearer " + token
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(BASE + path, data=data, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, dict(r.headers), r.read()
    except urllib.error.HTTPError as e:
        return e.code, dict(e.headers), e.read()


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


def redis_cmd(*args):
    parts = [b"*2\r\n$4\r\nAUTH\r\n$%d\r\n%s\r\n" % (len(REDIS_PASSWORD), REDIS_PASSWORD.encode())]
    payload = b"*%d\r\n" % len(args)
    for arg in args:
        b = str(arg).encode()
        payload += b"$%d\r\n%s\r\n" % (len(b), b)
    try:
        sock = socket.create_connection((REDIS_HOST, REDIS_PORT), timeout=2)
    except OSError:
        return b""
    try:
        sock.sendall(parts[0] + payload)
        chunks = []
        sock.settimeout(1.0)
        while True:
            try:
                chunk = sock.recv(65536)
            except socket.timeout:
                break
            if not chunk:
                break
            chunks.append(chunk)
            if len(chunk) < 65536:
                break
        return b"".join(chunks)
    finally:
        sock.close()


def redis_get(key):
    raw = redis_cmd("GET", key)
    idx = raw.find(b"$")
    if idx < 0:
        return None
    try:
        header, rest = raw[idx:].split(b"\r\n", 1)
        length = int(header[1:])
        if length < 0:
            return None
        return rest[:length].decode()
    except Exception:
        return None


def redis_exists(key):
    raw = redis_cmd("EXISTS", key)
    return raw.strip().endswith(b":1")


def get_captcha():
    _, c = call("/auth/code")
    data = c.get("data") or {}
    return data.get("uuid"), data.get("debugCode")


def login_raw(tenant, username, password, code, uuid, lang=None):
    return call("/auth/login", "POST", {"tenantId": tenant, "username": username, "password": password, "code": code, "uuid": uuid}, lang=lang)


def login(u, tenant="000000", password="admin123"):
    uuid, code = get_captcha()
    _, r = login_raw(tenant, u, password, code, uuid)
    return (r.get("data") or {}).get("access_token")


admin = login("admin")
finance = login("finance")
keeper = login("keeper")
buyer = login("buyer")
t2admin = login("t2admin", tenant="100001")

# ============ ① Redis 缓存与验证码 ============
print("== 缓存后端（Redis）与验证码 ==")
st, r = call("/api/v1/system/cache", token=admin)
cache_data = r.get("data") or {}
check("cache monitor 200 & backend redis or memory fallback", st == 200 and cache_data.get("backend") in ("redis", "memory"), cache_data)
uuid1, code1 = get_captcha()
check("captcha stored in Redis (or memory fallback) with debug code", cache_data.get("backend") == "memory" or redis_get("hederp:captcha:" + uuid1) == code1, (cache_data.get("backend"), uuid1, code1, redis_get("hederp:captcha:" + uuid1)))
wrong = "9999" if code1 != "9999" else "8888"
st, r = login_raw("000000", "admin", "admin123", wrong, uuid1, lang="zh")
check("captcha wrong rejected localized & key consumed", (r.get("data") is None) and ("验证码" in err(r)) and (cache_data.get("backend") == "memory" or redis_get("hederp:captcha:" + uuid1) is None), (r, err(r)))

st, r = call("/api/v1/system/online-users?page=1&pageSize=100", token=admin)
online = (r.get("data") or {}).get("items") or []
admin_session = next((x for x in online if x.get("user_name") == "admin"), None)
check("online users lists admin session (session_id + tenant 000000)", st == 200 and admin_session is not None and admin_session.get("tenant_id") == "000000" and bool(admin_session.get("login_time")), online[:1])
check("session stored in Redis (or memory fallback) (hederp:session:<jti>)", admin_session is not None and (cache_data.get("backend") == "memory" or redis_exists("hederp:session:" + str(admin_session.get("session_id")))), admin_session)

# 登录失败限流（Redis）与清理
for _ in range(5):
    u, c = get_captcha()
    login_raw("000000", "buyer", "wrong-pass", c, u)
u, c = get_captcha()
st, r = login_raw("000000", "buyer", "admin123", c, u, lang="zh")
check("5 wrong passwords lock buyer account (localized too-many-attempts)", "锁定" in err(r) or "失败次数" in err(r), err(r))
st, r = call("/api/v1/system/cache", token=admin)
guard_count = ((r.get("data") or {}).get("counts") or {}).get("loginGuard", 0)
check("cache stats shows loginGuard key in redis", st == 200 and guard_count >= 1, r.get("data"))
st, r = call("/api/v1/system/cache/clear?scope=guard", "POST", token=admin)
check("cache clear guard 200 cleared>=1", st == 200 and (r.get("data") or {}).get("cleared", 0) >= 1, r)
buyer = login("buyer")
check("after clearing guard buyer can login again", bool(buyer), buyer)

# 在线会话、强制下线、登出吊销
st, r = call("/api/v1/system/online-users?page=1&pageSize=100&keyword=finance", token=admin)
fin_sessions = (r.get("data") or {}).get("items") or []
fin_sid = fin_sessions[0].get("session_id") if fin_sessions else None
check("online users keyword filter finds finance session", st == 200 and len(fin_sessions) >= 1 and fin_sessions[0].get("user_name") == "finance", fin_sessions[:1])
st, r = call(f"/api/v1/system/online-users/{fin_sid}", "DELETE", token=admin)
check("force logout finance session 200 kicked=1", st == 200 and (r.get("data") or {}).get("kicked") == 1, r)
st, r = call("/api/v1/erp/fin/period-closes", token=finance)
check("kicked finance token rejected 401 (revoked in Redis)", st == 401, st)
check("revoked key present in Redis (or memory fallback)", fin_sid is not None and (cache_data.get("backend") == "memory" or redis_exists("hederp:revoked:" + str(fin_sid))), fin_sid)
st, r = call(f"/api/v1/system/online-users/{fin_sid}", "DELETE", token=admin)
check("force logout same session again -> 404", st == 404, st)
st, r = call("/getRouters?lang=zh", token=admin)
check("admin token still valid after kicking another session", st == 200, st)
# logout revokes token
uuid_k, code_k = get_captcha()
_, rk = login_raw("000000", "keeper", "admin123", code_k, uuid_k)
keeper_tok = (rk.get("data") or {}).get("access_token")
st, r = call("/auth/logout", "POST", token=keeper_tok)
check("logout 200", st == 200, r)
st, r = call("/api/v1/erp/wm/stock?page=1&pageSize=1", token=keeper_tok)
check("logged-out token rejected 401", st == 401, st)

# 缓存监控统计与清理验证码
uuid2, code2 = get_captcha()
st, r = call("/api/v1/system/cache", token=admin)
stats = r.get("data") or {}
check("cache stats counts captcha / sessions / revoked", st == 200 and (stats.get("counts") or {}).get("captcha", 0) >= 1 and (stats.get("counts") or {}).get("sessions", 0) >= 1 and (stats.get("counts") or {}).get("revoked", 0) >= 1, stats)
st, r = call("/api/v1/system/cache/clear?scope=captcha", "POST", token=admin)
check("cache clear captcha 200 & cleared>=1", st == 200 and (r.get("data") or {}).get("cleared", 0) >= 1, r)
check("captcha key removed from Redis (or memory fallback) after clear", cache_data.get("backend") == "memory" or redis_get("hederp:captcha:" + uuid2) is None, uuid2)
st, r = call("/api/v1/system/cache", token=buyer)
check("non-admin read cache monitor -> 403", st == 403, st)
st, r = call("/api/v1/system/cache/clear?scope=captcha", "POST", token=buyer)
check("non-admin clear cache -> 403", st == 403, st)
st, r = call("/api/v1/system/online-users", token=buyer)
check("non-admin read online users -> 403", st == 403, st)

# ============ ② 租户隔离 ============
print("== 租户隔离（租户 100001） ==")
check("t2admin login works (tenant 100001)", bool(t2admin), t2admin)
st, r = call("/system/user/getInfo", token=t2admin)
info = r.get("data") or {}
check("t2admin getInfo tenantId=100001 & admin perms", st == 200 and (info.get("user") or {}).get("tenantId") == "100001" and "*:*:*" in (info.get("permissions") or []), info.get("user"))
st, r = call("/api/v1/system/users?page=1&pageSize=50", token=admin)
admin_users = ((r.get("data") or {}).get("items") or [])
check("admin users list only tenant 000000 (no t2admin)", st == 200 and any(x.get("user_name") == "admin" for x in admin_users) and all(x.get("tenant_id") == "000000" for x in admin_users), [x.get("user_name") for x in admin_users])
st, r = call("/api/v1/system/users?page=1&pageSize=50", token=t2admin)
t2_users = ((r.get("data") or {}).get("items") or [])
check("t2admin users list only tenant 100001 (total 1)", st == 200 and len(t2_users) == 1 and t2_users[0].get("user_name") == "t2admin", t2_users)
st, r = call("/api/v1/system/users", "POST", {"userName": "t2staff" + SUF, "nickName": "租户二员工", "password": "admin123", "roleIds": ["6"]}, token=t2admin)
created_staff = r.get("data") or {}
check("t2admin creates user -> tenant_id 100001", st == 200 and created_staff.get("tenant_id") == "100001", r)
st, r = call(f"/api/v1/system/users/{created_staff.get('user_id')}", "PUT", {"nickName": "越权"}, token=admin)
check("admin cannot update tenant 100001 user -> 404", st == 404, st)
st, r = call("/api/v1/system/users?page=1&pageSize=50", token=t2admin)
check("t2admin users list now 2 (own tenant only)", st == 200 and (r.get("data") or {}).get("total") == 2, (r.get("data") or {}).get("total"))
st, r = call(f"/api/v1/system/users/{created_staff.get('user_id')}", "DELETE", token=t2admin)
check("t2admin deletes own staff user 200", st == 200, r)

# 单据引擎（采购合同）租户隔离
contract_body = {
    "vendorId": "1", "contractType": "FRAMEWORK", "signDate": "2026-12-19", "currency": "CNY",
    "lines": [{"materialId": "1", "quantity": "1", "unitPrice": "10"}],
}
name_a = "T14合同A-" + SUF
name_b = "T14合同B-" + SUF
st, ra = call("/api/v1/erp/pu/contracts", "POST", {**contract_body, "contractName": name_a}, token=admin)
ca_id = (ra.get("data") or {}).get("contract_id")
check("admin creates contract A (tenant 000000) 200", st == 200 and ca_id is not None, ra)
st, rb = call("/api/v1/erp/pu/contracts", "POST", {**contract_body, "contractName": name_b}, token=t2admin)
cb_id = (rb.get("data") or {}).get("contract_id")
check("t2admin creates contract B (tenant 100001) 200", st == 200 and cb_id is not None, rb)
st, r = call("/api/v1/erp/pu/contracts?page=1&pageSize=20&keyword=T14", token=admin)
a_items = (r.get("data") or {}).get("items") or []
check("admin contract list sees A only (not B)", st == 200 and any(x.get("contract_id") == ca_id for x in a_items) and all(x.get("contract_id") != cb_id for x in a_items), [x.get("contract_no") for x in a_items])
st, r = call("/api/v1/erp/pu/contracts?page=1&pageSize=20&keyword=T14", token=t2admin)
b_items = (r.get("data") or {}).get("items") or []
check("t2admin contract list sees B only (not A)", st == 200 and any(x.get("contract_id") == cb_id for x in b_items) and all(x.get("contract_id") != ca_id for x in b_items), [x.get("contract_no") for x in b_items])
st, r = call(f"/api/v1/erp/pu/contracts/{ca_id}", token=t2admin)
check("t2admin GET tenant 000000 contract -> 404", st == 404, st)
st, r = call(f"/api/v1/erp/pu/contracts/{cb_id}", token=admin)
check("admin GET tenant 100001 contract -> 404", st == 404, st)
st, r = call(f"/api/v1/erp/pu/contracts/{ca_id}", "PUT", {**contract_body, "contractName": "HACK"}, token=t2admin)
check("t2admin PUT tenant 000000 contract -> 404", st == 404, st)
st, r = call(f"/api/v1/erp/pu/contracts/{ca_id}", "DELETE", token=t2admin)
check("t2admin DELETE tenant 000000 contract -> 404", st == 404, st)

# 通用数据接口租户隔离（wm_batch 同编码跨租户）
batch_code = "T14BATCH" + SUF
st, r = call("/api/v1/generic/wm_batch", "POST", {"batch_code": batch_code, "material_id": "1", "tenant_id": "100001"}, token=admin)
batch_a = r.get("data") or {}
check("generic create admin ignores supplied tenant_id (stays 000000)", st == 200 and batch_a.get("tenant_id") == "000000", batch_a)
st, r = call("/api/v1/generic/wm_batch", "POST", {"batch_code": batch_code, "material_id": "1"}, token=t2admin)
batch_b = r.get("data") or {}
check("generic create t2admin same batch_code allowed in own tenant 100001", st == 200 and batch_b.get("tenant_id") == "100001" and batch_b.get("batch_id") != batch_a.get("batch_id"), batch_b)
st, r = call(f"/api/v1/generic/wm_batch?page=1&pageSize=20&keyword={urllib.parse.quote(batch_code)}", token=admin)
items = (r.get("data") or {}).get("items") or []
check("generic list admin shows own batch only", st == 200 and any(x.get("batch_id") == batch_a.get("batch_id") for x in items) and all(x.get("batch_id") != batch_b.get("batch_id") for x in items), items)
st, r = call(f"/api/v1/generic/wm_batch?page=1&pageSize=20&keyword={urllib.parse.quote(batch_code)}", token=t2admin)
items = (r.get("data") or {}).get("items") or []
check("generic list t2admin shows own batch only", st == 200 and any(x.get("batch_id") == batch_b.get("batch_id") for x in items) and all(x.get("batch_id") != batch_a.get("batch_id") for x in items), items)
st, r = call(f"/api/v1/generic/wm_batch/{batch_a.get('batch_id')}", token=t2admin)
check("generic GET cross-tenant record -> 404", st == 404, st)
st, r = call(f"/api/v1/generic/wm_batch/{batch_a.get('batch_id')}", "DELETE", token=t2admin)
check("generic DELETE cross-tenant record -> 404", st == 404, st)

# 下拉选项租户隔离
st, r = call("/api/v1/erp/common/options", token=admin)
opt_a = r.get("data") or {}
st, r = call("/api/v1/erp/common/options", token=t2admin)
opt_b = r.get("data") or {}
check("options admin has 321 materials; t2admin sees 0", st == 200 and len(opt_a.get("materials") or []) == 321 and len(opt_b.get("materials") or []) == 0 and len(opt_b.get("vendors") or []) == 0, (len(opt_a.get("materials") or []), len(opt_b.get("materials") or [])))

# ============ ③ 字段级权限 ============
print("== 字段级权限（HIDDEN / READONLY） ==")
st, r = call("/api/v1/generic/bd_material?page=1&pageSize=1&orderBy=material_id&orderDir=asc", token=admin)
mat = ((r.get("data") or {}).get("items") or [{}])[0]
mat_id = mat.get("material_id")
orig_cost = mat.get("standard_cost")
orig_name = mat.get("material_name")
orig_remark = mat.get("remark")
check("admin generic bd_material exposes standard_cost", st == 200 and "standard_cost" in mat, list(mat.keys())[:10])
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "standard_cost", "permType": "HIDDEN", "remark": "T14隐藏成本"}, token=admin)
fp1 = r.get("data") or {}
check("field perm create HIDDEN (buyer/bd_material/standard_cost) 200", st == 200 and fp1.get("perm_id") is not None and fp1.get("perm_type") == "HIDDEN", r)
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "standard_cost", "permType": "HIDDEN"}, token=admin)
check("duplicate field perm -> 400", st == 400, st)
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "no_such_table", "fieldName": "x"}, token=admin, lang="zh")
check("invalid table/field -> 400 localized", st == 400 and "字段权限" in err(r), (st, err(r)))
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "standard_cost"}, token=keeper)
check("keeper create field perm -> 403", st == 403, st)
st, r = call("/api/v1/system/field-perms", token=keeper)
check("keeper list field perms -> 403", st == 403, st)
st, r = call("/api/v1/system/field-perms?page=1&pageSize=20", token=admin)
check("field perm list admin contains created rule", st == 200 and any(x.get("perm_id") == fp1.get("perm_id") for x in (r.get("data") or {}).get("items", [])), r)
st, r = call("/api/v1/system/field-perms?page=1&pageSize=20", token=t2admin)
check("field perm list t2admin isolated (no tenant 000000 rules)", st == 200 and all(x.get("perm_id") != fp1.get("perm_id") for x in (r.get("data") or {}).get("items", [])), r)

st, r = call("/api/v1/generic/bd_material?page=1&pageSize=1&orderBy=material_id&orderDir=asc", token=buyer)
bmat = ((r.get("data") or {}).get("items") or [{}])[0]
check("buyer generic list hides standard_cost field", st == 200 and "standard_cost" not in bmat and "material_name" in bmat, list(bmat.keys())[:12])
st, r = call(f"/api/v1/generic/bd_material/{mat_id}", token=buyer)
brow = r.get("data") or {}
check("buyer generic get hides standard_cost field", st == 200 and "standard_cost" not in brow, list(brow.keys())[:12])
st, r = call(f"/api/v1/generic/bd_material/{mat_id}", "PUT", {"standard_cost": "999999", "remark": "T14FIELD-" + SUF}, token=buyer)
check("buyer update ignores hidden field (remark written, standard_cost stripped)", st == 200 and "standard_cost" not in (r.get("data") or {}) and (r.get("data") or {}).get("remark") == "T14FIELD-" + SUF, r)
st, r = call(f"/api/v1/generic/bd_material/{mat_id}", token=admin)
arow = r.get("data") or {}
check("admin confirms standard_cost unchanged after buyer hidden write & remark updated", st == 200 and near(arow.get("standard_cost"), orig_cost) and arow.get("remark") == "T14FIELD-" + SUF, (arow.get("standard_cost"), orig_cost, arow.get("remark")))

st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "material_name", "permType": "READONLY"}, token=admin)
fp2 = r.get("data") or {}
check("field perm create READONLY (material_name) 200", st == 200 and fp2.get("perm_id") is not None, r)
st, r = call(f"/api/v1/generic/bd_material/{mat_id}", "PUT", {"material_name": "HACKNAME", "remark": "T14FIELD2-" + SUF}, token=buyer)
bupd = r.get("data") or {}
check("buyer readonly field visible but write ignored", st == 200 and bupd.get("material_name") == orig_name and bupd.get("remark") == "T14FIELD2-" + SUF, bupd)
st, r = call(f"/api/v1/generic/bd_material/{mat_id}", token=admin)
check("admin confirms material_name unchanged", st == 200 and (r.get("data") or {}).get("material_name") == orig_name, (r.get("data") or {}).get("material_name"))
st, r = call(f"/api/v1/system/field-perms/{fp1.get('perm_id')}", "DELETE", token=admin)
st2, r2 = call(f"/api/v1/system/field-perms/{fp2.get('perm_id')}", "DELETE", token=admin)
check("field perm delete both 200", st == 200 and st2 == 200, (st, st2))
st, r = call("/api/v1/generic/bd_material?page=1&pageSize=1&orderBy=material_id&orderDir=asc", token=buyer)
restored = ((r.get("data") or {}).get("items") or [{}])[0]
check("after rule removal buyer sees standard_cost again", st == 200 and "standard_cost" in restored, list(restored.keys())[:12])
call(f"/api/v1/generic/bd_material/{mat_id}", "PUT", {"remark": orig_remark}, token=admin)

# 字段权限跨租户隔离（t2admin 可管理本租户规则，但不影响 000000）
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "buyer", "tableName": "bd_material", "fieldName": "reference_price", "permType": "HIDDEN"}, token=t2admin)
fp_t2 = r.get("data") or {}
st, r = call("/api/v1/system/field-perms?page=1&pageSize=20", token=admin)
check("t2admin field perm not visible in tenant 000000 list", st == 200 and all(x.get("perm_id") != fp_t2.get("perm_id") for x in (r.get("data") or {}).get("items", [])), r)
call(f"/api/v1/system/field-perms/{fp_t2.get('perm_id')}", "DELETE", token=t2admin)

# ============ ④ OSS 二进制上传/下载/删除 ============
print("== OSS 本地二进制上传/下载 ==")
payload = ("hello hede_ERP Day9 " + SUF).encode()
upload_path = "/api/v1/system/oss-files/upload?fileName=" + urllib.parse.quote("t14-" + SUF + ".txt") + "&originalName=" + urllib.parse.quote("T14测试文件" + SUF + ".txt")
st, _, raw = call_raw(upload_path, "POST", payload, token=admin)
try:
    up = json.loads(raw.decode())
except Exception:
    up = {}
oss = up.get("data") or {}
files = oss.get("file_size") if False else None
check("OSS upload 200 (binary stored, local service, suffix txt, size)",
      st == 200 and oss.get("oss_id") is not None and oss.get("service") == "local" and oss.get("file_suffix") == "txt"
      and oss.get("url") == f"/api/v1/system/oss-files/download/{oss.get('oss_id')}" and oss.get("file_size") == len(payload), oss)
st, _, raw = call_raw("/api/v1/system/oss-files/upload?fileName=empty.txt", "POST", b"", token=admin)
check("OSS upload empty body -> 400", st == 400, st)
st, _, raw = call_raw("/api/v1/system/oss-files/upload?fileName=x.txt", "POST", payload, token=keeper)
check("OSS upload non-admin -> 403", st == 403, st)
st, r = call("/api/v1/system/oss-files?page=1&pageSize=20&keyword=" + urllib.parse.quote("T14测试文件" + SUF), token=admin)
check("OSS list finds uploaded metadata", st == 200 and any(x.get("oss_id") == oss.get("oss_id") for x in (r.get("data") or {}).get("items", [])), r)
st, hdrs, body = call_raw(oss.get("url", "/none"), "GET", b"", token=admin)
check("OSS download returns identical bytes & attachment header",
      st == 200 and body == payload and "attachment" in (hdrs.get("Content-Disposition") or hdrs.get("content-disposition") or ""), (st, body[:30], hdrs.get("Content-Disposition")))
st, _, _ = call_raw(oss.get("url", "/none"), "GET", b"", token=None)
check("OSS download without token -> 401", st == 401, st)
st, _, _ = call_raw(oss.get("url", "/none"), "GET", b"", token=t2admin)
check("OSS download cross-tenant -> 404", st == 404, st)
st, r = call("/api/v1/system/oss-files?page=1&pageSize=20&keyword=T14", token=t2admin)
check("OSS list t2admin cannot see tenant 000000 files", st == 200 and all(x.get("oss_id") != oss.get("oss_id") for x in (r.get("data") or {}).get("items", [])), r)
st, r = call(f"/api/v1/system/oss-files/{oss.get('oss_id')}", "DELETE", token=t2admin)
check("OSS delete cross-tenant -> 404", st == 404, st)
st, r = call(f"/api/v1/system/oss-files/{oss.get('oss_id')}", "DELETE", token=admin)
check("OSS delete own file 200", st == 200, r)
st, _, _ = call_raw(oss.get("url", "/none"), "GET", b"", token=admin)
check("OSS download after delete -> 404", st == 404, st)

# ============ ⑤ 菜单、权限与六语言 ============
print("== 菜单、权限与六语言 ==")
st, r = call("/getRouters", token=admin, lang="zh")
ztxt = json.dumps(r.get("data"), ensure_ascii=False)
check("admin routers zh include 字段权限 / 在线用户 / 缓存监控", all(x in ztxt for x in ["字段权限", "在线用户", "缓存监控"]), ztxt[:160])
st, ra = call("/getRouters", token=admin, lang="en")
data = ra.get("data") or []
leaf = sum(len(t.get("children", [])) if t.get("children") else 1 for t in data)
check("admin routers 47 groups / 748 pages", st == 200 and len(data) == 47 and leaf == 748, (len(data), leaf))
atxt = json.dumps(data, ensure_ascii=False)
check("admin routers en localized (Field Permissions / Online Users / Cache Monitor)", all(x in atxt for x in ["Field Permissions", "Online Users", "Cache Monitor"]), atxt[:160])
st, r = call("/getRouters", token=finance, lang="zh")
ftxt = json.dumps(r.get("data"), ensure_ascii=False)
check("finance routers exclude admin-only Day 9 pages", all(x not in ftxt for x in ["字段权限", "在线用户", "缓存监控"]), "")
st, cov = call("/api/v1/system/i18n/coverage", token=admin)
d = cov.get("data") or {}
ns = {n.get("namespace"): n for n in (d.get("namespaces") or [])}
check("i18n coverage: 1048 keys / 6288 entries x 6 zero missing", st == 200 and d.get("keyCount", 0) >= 1048 and d.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in d.get("missing", {}).values()), (d.get("keyCount"), d.get("entriesTotal"), d.get("missing")))
check("i18n coverage: menu 417 / status 171 / table 114 / column>=293",
      ns.get("menu", {}).get("keys", 0) >= 417 and ns.get("status", {}).get("keys") == 171 and ns.get("table", {}).get("keys") >= 114 and ns.get("column", {}).get("keys", 0) >= 293,
      {k: v.get("keys") for k, v in ns.items()})
st, me = call("/api/v1/i18n/entries?namespace=menu&locale=en-US")
ment = ((me.get("data") or {}).get("entries") or {})
check("menu entries en include Day 9 pages & buttons (421/422/423/824/825)",
      ment.get("421") == "Field Permissions" and ment.get("422") == "Online Users" and ment.get("423") == "Cache Monitor"
      and ment.get("824") == "Force Logout" and ment.get("825") == "Clear Cache", {k: ment.get(k) for k in ["421", "422", "423", "824", "825"]})
st, te = call("/api/v1/i18n/entries?namespace=table&locale=zh-CN")
tent = ((te.get("data") or {}).get("entries") or {})
check("table entries include sys_field_perm localized", tent.get("sys_field_perm") == "字段级权限", tent.get("sys_field_perm"))

# 清理测试数据（合同 / 批次）
call(f"/api/v1/erp/pu/contracts/{ca_id}", "DELETE", token=admin)
call(f"/api/v1/erp/pu/contracts/{cb_id}", "DELETE", token=t2admin)
call(f"/api/v1/generic/wm_batch/{batch_a.get('batch_id')}", "DELETE", token=admin)
call(f"/api/v1/generic/wm_batch/{batch_b.get('batch_id')}", "DELETE", token=t2admin)

print(f"\nRESULT: {P} passed, {F} failed")
sys.exit(0 if F == 0 else 1)
