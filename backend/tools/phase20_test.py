#!/usr/bin/env python3
"""hede_ERP Day 15 安全收口与前端补齐验证：
- 全局搜索按模块权限与角色菜单过滤；
- 报表/导出复用字段 HIDDEN/MASK 脱敏 + CSV 公式注入转义（JSON/CSV/Excel/XLSX）；
- 多租户硬编码清理（legacy 物料接口按登录租户读写，跨租户互不可见）；
- 防重放 nonce 落 Redis（带 TTL，重放拒绝）；
- 新页面菜单/按钮/六语言词条与路由裁剪。

前置：后端 127.0.0.1:8082（HEDE_ERP_CAPTCHA_DEBUG=true，迁移 001~024，已导入迁移数据）。
用法：python3 backend/tools/phase20_test.py
"""
import io
import json
import socket
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

BASE = "http://127.0.0.1:8082"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)


def call(path, method="GET", body=None, token=None, lang=None, headers=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    if headers:
        h.update(headers)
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


def call_raw(path, method="GET", token=None, lang=None):
    h = {}
    if token:
        h["Authorization"] = "Bearer " + token
    if lang:
        path += ("&" if "?" in path else "?") + "lang=" + lang
    req = urllib.request.Request(BASE + path, headers=h, method=method)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, {k.lower(): v for k, v in dict(r.headers).items()}, r.read()
    except urllib.error.HTTPError as e:
        return e.code, {k.lower(): v for k, v in dict(e.headers).items()}, e.read()


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:300])


def err(r):
    return r.get("error") or r.get("msg") or ""


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return (r.get("data") or {}).get("access_token", "")


def redis_cmd(*args):
    """极简 RESP 客户端：用于核对 nonce/限流 key 是否真的落入 Redis（AUTH ruoyi123 / SELECT 0）。"""
    s = socket.create_connection(("127.0.0.1", 6379), timeout=2)
    f = s.makefile("rwb")

    def send(*parts):
        buf = b"*%d\r\n" % len(parts)
        for p in parts:
            b = p.encode() if isinstance(p, str) else p
            buf += b"$%d\r\n%s\r\n" % (len(b), b)
        f.write(buf)
        f.flush()

    def read():
        line = f.readline().decode().strip()
        if line.startswith("+"):
            return line[1:]
        if line.startswith(":"):
            return int(line[1:])
        if line.startswith("-"):
            raise RuntimeError(line[1:])
        if line.startswith("$"):
            n = int(line[1:])
            if n < 0:
                return None
            data = f.read(n + 2)[:-2]
            return data.decode(errors="replace")
        if line.startswith("*"):
            n = int(line[1:])
            return [read() for _ in range(n)]
        return None

    try:
        send("AUTH", "ruoyi123")
        read()
        send("SELECT", "0")
        read()
        send(*args)
        return read()
    finally:
        s.close()


def router_paths(routers):
    out = {}
    for top in routers:
        children = top.get("children") or []
        if children:
            for c in children:
                out[c.get("path")] = ((c.get("meta") or {}).get("title") or "")
        else:
            out[top.get("path")] = ((top.get("meta") or {}).get("title") or "")
    return out


admin = login("admin")
keeper = login("keeper")
finance = login("finance")
translator = login("translator")
t2admin = login("t2admin", tenant="100001")
check("demo users login (admin/keeper/finance/translator/t2admin)", all([admin, keeper, finance, translator, t2admin]))

print("== ① 全局搜索：模块权限 + 角色菜单过滤 ==")
st, r = call("/api/v1/search?keyword=IF20260914001", token=admin)
ad = r.get("data") or {}
check("admin search finds material", st == 200 and any(x.get("material_code") == "IF20260914001" for x in (ad.get("groups") or {}).get("materials") or []), ad)
st, r = call("/api/v1/search?keyword=IF20260914001", token=keeper)
kp = r.get("data") or {}
kg = kp.get("groups") or {}
check("keeper (erp:material:list) sees materials", st == 200 and len(kg.get("materials") or []) >= 1, kp)
check("keeper (no erp:client:) gets empty clients group", kg.get("clients") == [], kg.get("clients"))
st, r = call("/api/v1/search?keyword=IF20260914001", token=translator)
tp = r.get("data") or {}
tg = tp.get("groups") or {}
check("translator (dashboard+translation only) sees no business groups",
      st == 200 and tg.get("materials") == [] and tg.get("clients") == [] and tg.get("salesOrders") == [] and tg.get("workOrders") == [] and (tp.get("total") or 0) == 0, tp)
st, r = call("/getRouters", token=translator)
tr_paths = router_paths(r.get("data") or [])
st, r = call("/api/v1/search?keyword=" + urllib.parse.quote("系统"), token=translator)
tr_menus = ((r.get("data") or {}).get("groups") or {}).get("menus") or []
check("translator search menus only within granted routers (no admin-only menus)",
      st == 200 and all(m.get("path") in tr_paths or m.get("menu_type") == "M" or m.get("path") in tr_paths for m in tr_menus)
      and all(m.get("path") != "/system/users" for m in tr_menus), tr_menus)
st, r = call("/api/v1/search?keyword=IF20260914001&limit=1", token=admin)
lm = (r.get("data") or {}).get("groups") or {}
check("search limit=1 caps each group", st == 200 and all(len(lm.get(k) or []) <= 1 for k in ["materials", "clients", "salesOrders", "workOrders", "menus"]), {k: len(lm.get(k) or []) for k in lm})

print("== ② 报表导出脱敏（HIDDEN/MASK）+ CSV 公式注入转义 ==")
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "finance", "tableName": "bd_material", "fieldName": "material_spec", "permType": "MASK", "remark": "T20"}, token=admin)
fp_mask = (r.get("data") or {}).get("perm_id")
st, r = call("/api/v1/system/field-perms", "POST", {"roleKey": "finance", "tableName": "bd_material", "fieldName": "remark", "permType": "HIDDEN", "remark": "T20"}, token=admin)
fp_hide = (r.get("data") or {}).get("perm_id")
check("create finance MASK (material_spec) + HIDDEN (remark) field perms", st == 200 and fp_mask and fp_hide, (fp_mask, fp_hide, r))
rpt_sql = "SELECT '13800138000' AS material_spec, 'top-secret-value' AS remark, '=1+1' AS formula, 'plain-text' AS plain"
st, r = call("/api/v1/erp/rpt/definitions", "POST", {"code": "T20_MASK_" + SUF, "name": "T20 脱敏报表", "kind": "SQL", "draftJson": rpt_sql}, token=admin)
rpt_id = (r.get("data") or {}).get("report_id")
check("create report definition", st == 200 and rpt_id, r)

st, r = call(f"/api/v1/erp/rpt/definitions/{rpt_id}/run?format=csv", token=admin)
acsv = (r.get("data") or {}).get("csv") or ""
check("admin CSV: raw values visible + formula neutralized", st == 200 and "13800138000" in acsv and "top-secret-value" in acsv and "'=1+1" in acsv and ",=1+1" not in acsv, acsv)

st, r = call(f"/api/v1/erp/rpt/definitions/{rpt_id}/run", token=finance)
fj = (r.get("data") or {}).get("rows") or []
frow = fj[0] if fj else {}
check("finance JSON run: material_spec masked, remark hidden, plain intact",
      st == 200 and frow.get("material_spec") == "13****00" and "remark" not in frow and frow.get("plain") == "plain-text", frow)

st, r = call(f"/api/v1/erp/rpt/definitions/{rpt_id}/run?format=csv", token=finance)
fcsv = (r.get("data") or {}).get("csv") or ""
check("finance CSV: masked value, hidden column header removed, raw secrets absent, formula escaped",
      st == 200 and "13****00" in fcsv and "13800138000" not in fcsv and "top-secret-value" not in fcsv and "remark" not in fcsv and "'=1+1" in fcsv, fcsv)

st, r = call(f"/api/v1/erp/rpt/definitions/{rpt_id}/run?format=excel", token=finance)
fexcel = (r.get("data") or {}).get("excel") or ""
check("finance Excel XML: masked, raw secrets absent", st == 200 and "13****00" in fexcel and "13800138000" not in fexcel and "top-secret-value" not in fexcel, fexcel[:200])

st, hdrs, raw = call_raw(f"/api/v1/erp/rpt/definitions/{rpt_id}/export", token=finance)
xlsx_text = ""
try:
    with zipfile.ZipFile(io.BytesIO(raw)) as zf:
        xlsx_text = "\n".join(zf.read(n).decode("utf-8", errors="ignore") for n in zf.namelist() if n.endswith(".xml"))
except Exception as exc:
    xlsx_text = "ZIP_ERROR: " + str(exc)
check("finance XLSX export: masked value, raw secrets absent",
      st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and "13****00" in xlsx_text and "13800138000" not in xlsx_text and "top-secret-value" not in xlsx_text,
      (st, hdrs.get("content-type"), xlsx_text[:160]))

st, hdrs, raw = call_raw(f"/api/v1/erp/rpt/definitions/{rpt_id}/export", token=admin)
admin_xlsx = ""
with zipfile.ZipFile(io.BytesIO(raw)) as zf:
    admin_xlsx = "\n".join(zf.read(n).decode("utf-8", errors="ignore") for n in zf.namelist() if n.endswith(".xml"))
check("admin XLSX export still sees raw phone (masking is role-based)", st == 200 and "13800138000" in admin_xlsx, st)

st, r = call(f"/api/v1/erp/rpt/definitions/{rpt_id}/chart?x=plain&y=material_spec&type=bar", token=finance)
check("finance report chart still works on masked dataset", st == 200 and (r.get("data") or {}).get("rowCount") == 1, r)

st, r = call("/api/v1/system/oper-logs/export?format=csv&keyword=T20", token=admin)
ocsv = (r.get("data") or {}).get("csv") or ""
check("oper-log CSV export works with shared escaping", st == 200 and ocsv.startswith("oper_id,title,method"), ocsv[:120])

call(f"/api/v1/erp/rpt/definitions/{rpt_id}", "DELETE", token=admin)
call(f"/api/v1/system/field-perms/{fp_mask}", "DELETE", token=admin)
call(f"/api/v1/system/field-perms/{fp_hide}", "DELETE", token=admin)

print("== ③ 多租户硬编码清理：legacy 物料接口按登录租户读写 ==")
t2_code = "T20T2-" + SUF
st, r = call("/erp/bd/material", "POST", {"materialCode": t2_code, "materialName": "T20租户二物料", "categoryId": 1, "standardCost": "5"}, token=t2admin)
t2_mat = r.get("data") or {}
t2_id = t2_mat.get("materialId")
check("t2admin legacy create material -> tenant 100001 (code 200)", st == 200 and r.get("code") == 200 and t2_id and str(t2_mat.get("tenantId") or "100001") == "100001", r)

st, r = call("/erp/bd/material/list?pageNum=1&pageSize=10&keyword=" + t2_code, token=t2admin)
t2_total = (r.get("total") if isinstance(r, dict) else 0) or 0
check("t2admin legacy list sees own tenant material", st == 200 and t2_total >= 1, (st, t2_total))
st, r = call("/erp/bd/material/list?pageNum=1&pageSize=10&keyword=" + t2_code, token=admin)
admin_total = (r.get("total") if isinstance(r, dict) else 0) or 0
check("admin (tenant 000000) legacy list cannot see tenant 100001 material", st == 200 and admin_total == 0, (st, admin_total))
st, r = call("/api/v1/search?keyword=" + t2_code, token=t2admin)
t2_found = [x for x in ((r.get("data") or {}).get("groups") or {}).get("materials") or [] if x.get("material_code") == t2_code]
check("t2admin global search finds own tenant material", st == 200 and len(t2_found) == 1, t2_found)
st, r = call("/api/v1/search?keyword=" + t2_code, token=admin)
admin_found = [x for x in ((r.get("data") or {}).get("groups") or {}).get("materials") or [] if x.get("material_code") == t2_code]
check("admin global search does not see tenant 100001 material", st == 200 and admin_found == [], admin_found)
st, r = call(f"/erp/bd/material/{t2_id}", "DELETE", token=t2admin)
check("t2admin legacy delete own material", st == 200 and r.get("code") == 200, r)
st, r = call("/erp/bd/material/list?pageNum=1&pageSize=10&keyword=" + t2_code, token=t2admin)
check("t2admin legacy list empty after delete", st == 200 and ((r.get("total") if isinstance(r, dict) else 0) or 0) == 0, r)

print("== ④ 防重放 nonce 落 Redis ==")
nonce = "t20nonce" + SUF + "x9"
ts = str(int(time.time()))
rh = {"X-Request-Timestamp": ts, "X-Request-Nonce": nonce}
topic = "t20-nonce-" + SUF
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": topic, "payload": "nonce"}, token=admin, headers=rh)
check("write with valid timestamp+nonce succeeds", st == 200 and r.get("ok") is not False, (st, r))
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": topic, "payload": "nonce"}, token=admin, headers=rh, lang="en")
emsg = err(r).lower()
check("replayed nonce rejected 400 localized anti-replay", st == 400 and ("anti-replay" in emsg or "replay" in emsg or "重放" in emsg), (st, err(r)))
st, r = call("/api/v1/erp/events/publish", "POST", {"topic": topic, "payload": "stale"}, token=admin,
             headers={"X-Request-Timestamp": str(int(time.time()) - 1000), "X-Request-Nonce": "t20stale" + SUF}, lang="zh")
check("stale timestamp rejected 400", st == 400, st)

st, cache = call("/api/v1/system/cache", token=admin)
cache_data = cache.get("data") or {}
if cache_data.get("backend") == "redis":
    key = f"hederp:nonce:1:{nonce}"
    exists = redis_cmd("EXISTS", key)
    ttl = redis_cmd("TTL", key)
    check("nonce key persisted in Redis with TTL", exists == 1 and isinstance(ttl, int) and 0 < ttl <= 600, (exists, ttl))
else:
    print("  SKIP redis nonce key check (cache backend =", cache_data.get("backend"), ")")

print("== ⑤ 新菜单 / 路由裁剪 / 六语言词条 ==")
st, r = call("/getRouters?lang=zh", token=admin)
az = router_paths(r.get("data") or [])
check("admin routers include 3 new pages", all(p in az for p in ["/prd/sampling-plans", "/system/data-scopes", "/system/dead-letters"]), sorted(az.keys())[-6:])
check("admin zh page titles localized", az.get("/prd/sampling-plans") == "AQL 抽样计划" and az.get("/system/data-scopes") == "行级数据作用域" and az.get("/system/dead-letters") == "事件死信管理", az)
st, r = call("/getRouters?lang=en", token=admin)
ae = router_paths(r.get("data") or [])
check("admin en page titles localized", ae.get("/prd/sampling-plans") == "AQL Sampling Plans" and ae.get("/system/data-scopes") == "Row Data Scopes" and ae.get("/system/dead-letters") == "Dead Letter Events", ae)
st, r = call("/getRouters?lang=zh", token=keeper)
kr = router_paths(r.get("data") or [])
check("keeper sees sampling page, not admin-only scope/dead pages", "/prd/sampling-plans" in kr and "/system/data-scopes" not in kr and "/system/dead-letters" not in kr, kr)
st, r = call("/getRouters?lang=zh", token=translator)
tr2 = router_paths(r.get("data") or [])
check("translator routers exclude new pages", "/prd/sampling-plans" not in tr2 and "/system/data-scopes" not in tr2 and "/system/dead-letters" not in tr2, tr2)

st, r = call("/api/v1/system/i18n/coverage", token=admin)
cov = r.get("data") or {}
ns = {n.get("namespace"): n for n in (cov.get("namespaces") or [])}
check("i18n coverage 1048 keys / 6288 entries zero missing", st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in (cov.get("missing") or {}).values()), (cov.get("keyCount"), cov.get("entriesTotal"), cov.get("missing")))
check("menu namespace keys 417", (ns.get("menu") or {}).get("keys", 0) >= 417, {k: v.get("keys") for k, v in ns.items()})

print()
print("Day 15 phase20 result: PASS %d / FAIL %d" % (P, F))
raise SystemExit(0 if F == 0 else 1)
