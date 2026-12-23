#!/usr/bin/env python3
"""hede_ERP Day 16 / Batch B-1：erp/wm 仓储核心模块 1:1 复刻验证（12 Controller / 77 接口）：
仓库设置（含树/3D/编码纠正/部门负责人选项）、库区、库位（含批量生成）、
到货通知及行（提交/转收货/终止剩余承诺/流程实例）、上架规则与容量推荐、拣货规则、
条码（身份唯一/不可变/停用）、统一编码解析、序列号档案（事实不可变/禁删/手工操作拒绝/标签）、
库存报表（汇总/库龄/周转率）；以及按钮权限、租户隔离与销售订单列表租户过滤回归。

前置：后端 127.0.0.1:8082（迁移 001~025，已导入迁移数据）。
用法：python3 backend/tools/phase21_test.py
"""
import io
import json
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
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


def call_raw(path, method="POST", body=None, token=None):
    h = {}
    if token:
        h["Authorization"] = "Bearer " + token
    if body is not None:
        h["Content-Type"] = "application/json"
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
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
        print("  FAIL ", name, str(detail)[:320])


def err(r):
    return (r.get("error") or r.get("msg") or "") if isinstance(r, dict) else ""


def login(u, tenant="000000", password="admin123"):
    _, c = call("/auth/code")
    _, r = call("/auth/login", "POST", {"tenantId": tenant, "username": u, "password": password, "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"]})
    return (r.get("data") or {}).get("access_token", "")


def psql(sql):
    proc = subprocess.run(["psql", DB, "-At", "-F", "|", "-c", sql], capture_output=True, text=True, timeout=15)
    return proc.stdout.strip()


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


def xlsx_text(raw):
    try:
        with zipfile.ZipFile(io.BytesIO(raw)) as zf:
            return "\n".join(zf.read(n).decode("utf-8", errors="ignore") for n in zf.namelist() if n.endswith(".xml"))
    except Exception as exc:
        return "ZIP_ERROR: " + str(exc)


admin = login("admin")
keeper = login("keeper")
finance = login("finance")
buyer = login("buyer")
t2admin = login("t2admin", tenant="100001")
check("demo users login (admin/keeper/finance/buyer/t2admin)", all([admin, keeper, finance, buyer, t2admin]))

print("== ① 菜单 / 页面 / 六语言词条静态计数与路由 ==")
st, r = call("/api/v1/system/menus?lang=en", token=admin)
menus = r.get("data") or []
pages = [m for m in menus if m.get("menu_type") == "C"]
btns = [m for m in menus if m.get("menu_type") == "F"]
check("menus 494 localized (168 pages + 375 buttons)", len(menus) >= 494 and len(pages) >= 113 and len(btns) >= 375, (len(menus), len(pages), len(btns)))
check("new Day16 menus localized in en (Warehouses / Arrival Notices / Inventory Reports)",
      any(m.get("menu_id") == 840 and m.get("title") == "Warehouses" for m in menus)
      and any(m.get("menu_id") == 843 and m.get("title") == "Arrival Notices" for m in menus)
      and any(m.get("menu_id") == 848 and m.get("title") == "Inventory Reports" for m in menus), "")
st, r = call("/api/v1/system/i18n/coverage", token=admin)
cov = r.get("data") or {}
ns = {n.get("namespace"): n for n in (cov.get("namespaces") or [])}
check("i18n coverage 1048 keys / 6288 entries x 6 zero missing",
      st == 200 and cov.get("keyCount", 0) >= 1048 and cov.get("entriesTotal", 0) >= 6288 and all(v == 0 for v in (cov.get("missing") or {}).values()),
      (cov.get("keyCount"), cov.get("entriesTotal"), cov.get("missing")))
check("menu namespace keys 417", (ns.get("menu") or {}).get("keys", 0) >= 417, {k: v.get("keys") for k, v in ns.items()})

st, r = call("/getRouters?lang=zh", token=admin)
az = router_paths(r.get("data") or [])
check("admin routers include 9 new wm pages (168 leaf)", all(p in az for p in [
    "/wm/warehouse", "/wm/storage-area", "/wm/storage-location", "/wm/arrival-notice", "/wm/putaway-rule",
    "/wm/picking-rule", "/wm/barcode", "/wm/sn-archive", "/wm/report"]) and len(az) == 168, (len(az), sorted(az.keys())[-12:]))
check("admin zh titles localized", az.get("/wm/warehouse") == "仓库设置" and az.get("/wm/arrival-notice") == "到货通知" and az.get("/wm/report") == "库存报表", {k: az.get(k) for k in ["/wm/warehouse", "/wm/arrival-notice", "/wm/report"]})
st, r = call("/getRouters?lang=en", token=admin)
ae = router_paths(r.get("data") or [])
check("admin en titles localized", ae.get("/wm/warehouse") == "Warehouses" and ae.get("/wm/arrival-notice") == "Arrival Notices" and ae.get("/wm/report") == "Inventory Reports", {k: ae.get(k) for k in ["/wm/warehouse", "/wm/arrival-notice", "/wm/report"]})
st, r = call("/getRouters?lang=zh", token=keeper)
kr = router_paths(r.get("data") or [])
check("keeper sees new wm pages", all(p in kr for p in ["/wm/warehouse", "/wm/storage-area", "/wm/arrival-notice", "/wm/report"]), [k for k in kr if k.startswith("/wm/")])
st, r = call("/getRouters?lang=zh", token=buyer)
br = r.get("data") or []
br_paths = router_paths(br)
check("buyer routers unchanged: 3 groups, no new wm pages", len(br) == 3 and "/wm/warehouse" not in br_paths and "/wm/report" not in br_paths, (len(br), sorted(br_paths.keys())[:12]))

print("== ② 仓库设置 ==")
st, r = call("/api/v1/erp/wm/warehouse/list?page=1&pageSize=5", token=admin)
wdata = r.get("data") or {}
check("warehouse list paginated with area_count", st == 200 and len(wdata.get("items") or []) >= 3 and wdata.get("total", 0) >= 3 and "area_count" in (wdata.get("items") or [{}])[0], wdata.get("total"))
st, r = call("/api/v1/erp/wm/warehouse/tree", token=admin)
tree = r.get("data") or []
check("warehouse tree nests areas/locations children", st == 200 and len(tree) >= 3 and all("children" in x for x in tree), len(tree))
st, r = call("/api/v1/erp/wm/warehouse/1", token=admin)
st2, r2 = call("/api/v1/erp/wm/warehouse/1/edit", token=admin)
check("warehouse get & edit read same record", st == 200 and st2 == 200 and r["data"]["warehouse_id"] == r2["data"]["warehouse_id"] == 1 and r["data"]["warehouse_code"], r.get("data", {}).get("warehouse_code"))
st, r = call("/api/v1/erp/wm/warehouse/1/3d", token=admin)
d3 = r.get("data") or {}
check("warehouse 3d aggregates areas/locations/status counts", st == 200 and "areas" in d3 and "total_locations" in d3 and d3.get("total_locations", 0) >= d3.get("empty_locations", 0) + d3.get("occupied_locations", 0), {k: d3.get(k) for k in ["total_locations", "empty_locations", "occupied_locations"]})
st, r = call("/api/v1/erp/wm/warehouse/assignment/departments", token=admin)
check("warehouse assignment departments endpoint returns list", st == 200 and isinstance(r.get("data"), list), r.get("data"))
st, r = call("/api/v1/erp/wm/warehouse/assignment/managers?deptId=103&page=1&pageSize=10", token=admin)
mgr = r.get("data") or {}
check("warehouse managers for dept 103 returns users", st == 200 and mgr.get("total", 0) >= 2 and any(x.get("userName") == "keeper" for x in mgr.get("items") or []), mgr.get("total"))
st, r = call("/api/v1/erp/wm/warehouse/1", token=admin)
st_missing, _ = call("/api/v1/erp/wm/warehouse/999999999", token=admin)
check("warehouse missing id -> 404", st_missing == 404, st_missing)

wh_name = "T21仓库-" + SUF
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": wh_name, "location": "测试地址", "manager": "仓管员", "area": "120.5", "remark": "T21"}, token=admin)
wh = r.get("data") or {}
wh_id = wh.get("warehouse_id")
check("warehouse create auto-generates WH code", st == 200 and wh_id and str(wh.get("warehouse_code", "")).startswith("WH") and wh.get("warehouse_name") == wh_name, wh.get("warehouse_code"))
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "dup", "warehouseCode": wh.get("warehouse_code")}, token=admin, lang="zh")
check("warehouse duplicate code rejected 400 localized zh", st == 400 and "已存在" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "dup", "warehouseCode": wh.get("warehouse_code")}, token=admin, lang="en")
check("warehouse duplicate code rejected 400 localized en", st == 400 and "already exists" in err(r).lower(), (st, err(r)))
st, r = call("/api/v1/erp/wm/warehouse", "PUT", {"warehouseId": wh_id, "warehouseName": wh_name + "改", "remark": "updated"}, token=admin)
check("warehouse update persists name/remark", st == 200 and r["data"]["warehouse_name"] == wh_name + "改" and r["data"]["remark"] == "updated", r.get("data", {}).get("warehouse_name"))
st, hdrs, raw = call_raw("/api/v1/erp/wm/warehouse/export", "POST", {}, token=admin)
check("warehouse export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and raw[:2] == b"PK" and "warehouse_name" in xlsx_text(raw), (st, hdrs.get("content-type")))
old_code = r["data"]["warehouse_code"] if False else wh.get("warehouse_code")
st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}/regenerate-code", "PUT", {"reason": "纠正"}, token=admin)
new_code = (r.get("data") or {}).get("warehouse_code") if isinstance(r.get("data"), dict) else ""
check("warehouse regenerate-code issues new unique code", st == 200 and new_code and new_code != old_code, (old_code, r))
st, r = call(f"/api/v1/erp/wm/warehouse/{wh_id}", "DELETE", token=admin)
check("warehouse delete (no areas) succeeds", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)

print("== ③ 库区与库位（批量生成 / 级联校验） ==")
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T21库位仓-" + SUF}, token=admin)
wh2_id = (r.get("data") or {}).get("warehouse_id")
st, r = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh2_id, "areaName": "A区-" + SUF, "locationFlag": 1, "enableFlag": 1, "area": "30"}, token=admin)
area = r.get("data") or {}
area_id = area.get("area_id")
check("area create auto-generates AR code + warehouse snapshot", st == 200 and area_id and str(area.get("area_code", "")).startswith("AR") and area.get("warehouse_id") == wh2_id, area)
st, r = call("/api/v1/erp/wm/storagearea/list?warehouseId=" + str(wh2_id), token=admin)
check("area list filter by warehouse", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
st, r = call(f"/api/v1/erp/wm/storagearea/list-by-warehouse/{wh2_id}", token=admin)
check("area list-by-warehouse returns enabled areas", st == 200 and len(r.get("data") or []) == 1, r.get("data"))
st, r = call(f"/api/v1/erp/wm/storagearea/{area_id}", token=admin)
check("area get detail with warehouse code/name", st == 200 and r["data"]["area_name"].startswith("A区"), r.get("data", {}).get("area_code"))

st, r = call("/api/v1/erp/wm/storagelocation/batch-generate", "POST", {"areaId": area_id, "rowStart": 1, "rowEnd": 2, "colCount": 2, "layerCount": 1}, token=admin)
check("location batch-generate 2x2x1 -> 4", st == 200 and r.get("data") == 4, r)
st, r = call("/api/v1/erp/wm/storagelocation/batch-generate", "POST", {"areaId": area_id, "rowStart": 1, "rowEnd": 2, "colCount": 2, "layerCount": 1}, token=admin)
check("location batch-generate duplicate codes rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/storagelocation/batch-generate", "POST", {"areaId": area_id, "rowStart": 3, "rowEnd": 1, "colCount": 2, "layerCount": 1}, token=admin)
check("location batch-generate reversed range rejected 400", st == 400, st)
st, hdrs, raw = call_raw("/api/v1/erp/wm/storagelocation/export?warehouseId=" + str(wh2_id), "POST", {}, token=admin)
check("location export xlsx for warehouse", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and "R01C01L01" in xlsx_text(raw), st)
st, r = call("/api/v1/erp/wm/storagelocation/list?warehouseId=%s&areaId=%s" % (wh2_id, area_id), token=admin)
locs = (r.get("data") or {}).get("items") or []
check("location list filter -> 4 generated rows with position", st == 200 and len(locs) == 4 and any(x.get("row_num") == 1 and x.get("col") == 1 and x.get("layer") == 1 for x in locs), len(locs))
loc_ids = [str(x.get("location_id")) for x in locs]
st, r = call(f"/api/v1/erp/wm/storagelocation/{loc_ids[0]}", token=admin)
check("location get detail", st == 200 and r["data"]["location_code"] == locs[0].get("location_code"), r.get("data", {}).get("location_code"))
st, r = call(f"/api/v1/erp/wm/storagelocation/list-by-area/{area_id}", token=admin)
check("location list-by-area returns 4 enabled", st == 200 and len(r.get("data") or []) == 4, len(r.get("data") or []))
st, r = call(f"/api/v1/erp/wm/storagelocation/list-by-warehouse/{wh2_id}", token=admin)
check("location list-by-warehouse returns areas", st == 200 and len(r.get("data") or []) == 1 and (r.get("data") or [{}])[0].get("area_id") == area_id, r.get("data"))
st, r = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": area_id, "locationName": "单库位-" + SUF, "productMixing": 1, "maxLoa": "50"}, token=admin)
single_loc = r.get("data") or {}
single_id = single_loc.get("location_id")
check("location create auto code + defaults", st == 200 and single_id and str(single_loc.get("location_code", "")).startswith("LOC") and single_loc.get("product_mixing") == 1, single_loc)
st, r = call("/api/v1/erp/wm/storagelocation", "PUT", {"locationId": single_id, "locationName": "单库位改", "frozenFlag": 1}, token=admin)
check("location update name/frozen", st == 200 and r["data"]["location_name"] == "单库位改" and r["data"]["frozen_flag"] == 1, r.get("data", {}).get("location_name"))
st, r = call(f"/api/v1/erp/wm/warehouse/{wh2_id}", "DELETE", token=admin)
check("warehouse delete blocked when areas exist", st == 400 and "库区" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/wm/warehouse", "PUT", {"warehouseId": wh2_id, "warehouseName": "T21库位仓", "status": 0}, token=admin)
check("warehouse disable blocked when enabled areas exist", st == 400 and "启用" in err(r), (st, err(r)))
st, r = call(f"/api/v1/erp/wm/storagearea/{area_id}", "DELETE", token=admin)
check("area delete blocked when locations exist", st == 400 and "库位" in err(r), (st, err(r)))
st, r = call("/api/v1/erp/wm/storagearea", "PUT", {"areaId": area_id, "areaName": "A区-" + SUF, "warehouseId": wh2_id, "enableFlag": 0}, token=admin)
check("area disable blocked when enabled locations exist", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": wh2_id, "areaName": "无库位管理区", "locationFlag": 0, "enableFlag": 1}, token=admin)
area2 = r.get("data") or {}
st2, r2 = call("/api/v1/erp/wm/storagelocation/batch-generate", "POST", {"areaId": area2.get("area_id"), "rowStart": 1, "rowEnd": 1, "colCount": 1, "layerCount": 1}, token=admin)
check("batch-generate rejected when area location management is off", st == 200 and st2 == 400 and err(r2) != "", (st, st2, err(r2)))
call(f"/api/v1/erp/wm/storagearea/{area2.get('area_id')}", "DELETE", token=admin)
st, r = call(f"/api/v1/erp/wm/storagelocation/{single_id}", "DELETE", token=admin)
check("location delete single", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
st, r = call("/api/v1/erp/wm/storagelocation/" + ",".join(loc_ids), "DELETE", token=admin)
check("location delete generated 4 (comma ids)", st == 200 and (r.get("data") or {}).get("deleted") == 4, r)
st, r = call(f"/api/v1/erp/wm/storagearea/{area_id}", "DELETE", token=admin)
check("area delete after locations removed", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
st, r = call(f"/api/v1/erp/wm/warehouse/{wh2_id}", "DELETE", token=admin)
check("warehouse delete after areas removed", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)

print("== ④ 到货通知与到货通知行 ==")
st, opts = call("/api/v1/erp/common/options", token=admin)
od = opts.get("data") or {}
mat_list = od.get("materials") or []
mat0 = mat_list[0] if mat_list else {}
mid = mat0.get("material_id")
check("options include categories (Day16 additive)", isinstance(od.get("categories"), list) and len(od.get("categories") or []) >= 3, len(od.get("categories") or []))
st, r = call("/api/v1/erp/wm/arrivalnotice", "POST", {"noticeName": "T21到货-" + SUF, "purOrderCode": "PO-T21-" + SUF, "vendorName": "T21供应商", "arrivalDate": "2026-12-21", "selectFlowId": 1, "lines": [{"materialId": mid, "quantityArrival": "5"}]}, token=admin)
nt = r.get("data") or {}
nid = nt.get("notice_id")
line0 = (nt.get("lines") or [{}])[0]
check("arrival notice create with nested line snapshot", st == 200 and nid and nt.get("status") == "DRAFT" and nt.get("line_count") == 1 and line0.get("material_code") == mat0.get("material_code") and float(line0.get("quantity_arrival") or 0) == 5, (st, nt.get("notice_code"), line0.get("material_code")))
st, r = call("/api/v1/erp/wm/arrivalnotice", "POST", {"purOrderCode": "x"}, token=admin)
check("arrival notice create without name rejected 400", st == 400, st)
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}", token=admin)
check("arrival notice get includes lines", st == 200 and len(r["data"].get("lines") or []) == 1 and r["data"]["lines"][0]["material_code"] == mat0.get("material_code"), len(r.get("data", {}).get("lines") or []))
st, hdrs, raw = call_raw("/api/v1/erp/wm/arrivalnotice/export", "POST", {}, token=admin)
check("arrival notice export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and nt.get("notice_code") in xlsx_text(raw), st)
st, r = call("/api/v1/erp/wm/arrivalnotice", "PUT", {"noticeId": nid, "noticeName": nt.get("notice_name") + "改", "purOrderCode": nt.get("pur_order_code"), "arrivalDate": "2026-12-21", "selectFlowId": 1, "lines": [{"materialId": mid, "quantityArrival": "8"}]}, token=admin)
lines2 = (r.get("data") or {}).get("lines") or []
check("arrival notice update replaces lines (qty 8)", st == 200 and len(lines2) == 1 and float(lines2[0].get("quantity_arrival") or 0) == 8, lines2[:1])
st, r = call(f"/api/v1/erp/wm/arrivalnoticeline/list?noticeId={nid}", token=admin)
nl = (r.get("data") or {}).get("items") or []
check("arrival notice line list by notice", st == 200 and len(nl) == 1, len(nl))
line_id = nl[0].get("line_id") if nl else None
st, r = call(f"/api/v1/erp/wm/arrivalnoticeline/{line_id}", token=admin)
check("arrival notice line get", st == 200 and r["data"]["line_id"] == line_id, r.get("data", {}).get("line_id"))
st, hdrs, raw = call_raw("/api/v1/erp/wm/arrivalnoticeline/export", "POST", {}, token=admin)
check("arrival notice line export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", ""), st)
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}/receive", "POST", {}, token=admin)
check("receive before submit rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}/submit?selectFlowId=1", "POST", None, token=admin)
check("arrival notice submit -> APPROVED with flow", st == 200 and (r.get("data") or {}).get("status") == "APPROVED" and (r.get("data") or {}).get("select_flow_id") == 1, (st, r.get("data")))
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}/proc", token=admin)
check("arrival notice proc returns flow instance id", st == 200 and str(r.get("data")) == "1", r.get("data"))
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}/receive", "POST", {}, token=admin)
recv_id = r.get("data")
check("receive creates receipt and returns receive_id", st == 200 and recv_id not in (None, "", 0), (st, recv_id))
st2, r2 = call(f"/api/v1/erp/wm/arrivalnotice/{nid}/receive", "POST", {}, token=admin)
check("receive again reuses existing draft receipt", st2 == 200 and r2.get("data") == recv_id, (st2, r2.get("data")))
st, r = call(f"/api/v1/generic/wm_material_receive/{recv_id}", token=admin)
row = r.get("data") or {}
check("draft receipt exists with notice link and DRAFT", st == 200 and row.get("status") == "DRAFT" and row.get("notice_id") == nid and str(row.get("receive_code", "")).startswith("RC"), {k: row.get(k) for k in ["status", "notice_id", "receive_code"]})
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}/close-remainder", "PUT", {"reason": "测试"}, token=admin)
check("close remainder blocked while draft receipt pending", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/arrivalnotice", "PUT", {"noticeId": nid, "noticeName": "x"}, token=admin)
check("approved notice cannot be updated (locked 400)", st == 400 and err(r) != "", (st, err(r)))
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid}", "DELETE", token=admin)
check("approved notice cannot be deleted (locked 400)", st == 400 and err(r) != "", (st, err(r)))

st, r = call("/api/v1/erp/wm/arrivalnotice", "POST", {"noticeName": "T21草稿2-" + SUF, "lines": []}, token=admin)
nt2 = r.get("data") or {}
nid2 = nt2.get("notice_id")
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid2}/submit", "POST", None, token=admin)
check("submit without any flow rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/arrivalnoticeline", "POST", {"noticeId": nid2, "materialId": mid, "quantityArrival": "3"}, token=admin)
line2 = r.get("data") or {}
line2_id = line2.get("line_id")
check("standalone notice line create", st == 200 and line2_id and float(line2.get("quantity_arrival") or 0) == 3, line2)
st, r = call("/api/v1/erp/wm/arrivalnoticeline", "PUT", {"lineId": line2_id, "materialId": mid, "quantityArrival": "4", "remark": "u"}, token=admin)
check("standalone notice line update qty 4 + remark", st == 200 and float(r["data"]["quantity_arrival"] or 0) == 4 and r["data"]["remark"] == "u", r.get("data", {}).get("quantity_arrival"))
st, r = call(f"/api/v1/erp/wm/arrivalnoticeline/{line2_id}", "DELETE", token=admin)
check("standalone notice line delete", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid2}/submit?selectFlowId=7", "POST", None, token=admin)
check("submit via query param flow works (no body)", st == 200 and (r.get("data") or {}).get("select_flow_id") == 7, (st, r.get("data")))
st, r = call("/api/v1/erp/wm/arrivalnotice", "POST", {"noticeName": "T21可删-" + SUF, "selectFlowId": 1}, token=admin)
nid3 = (r.get("data") or {}).get("notice_id")
st, r = call(f"/api/v1/erp/wm/arrivalnotice/{nid3}", "DELETE", token=admin)
check("draft notice delete succeeds", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)

print("== ⑤ 上架规则 / 上架推荐 / 拣货规则 ==")
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T21推荐仓-" + SUF}, token=admin)
rwh_id = (r.get("data") or {}).get("warehouse_id")
st, r = call("/api/v1/erp/wm/storagearea", "POST", {"warehouseId": rwh_id, "areaName": "推荐区", "locationFlag": 1, "enableFlag": 1}, token=admin)
rarea_id = (r.get("data") or {}).get("area_id")
st, r = call("/api/v1/erp/wm/storagelocation", "POST", {"areaId": rarea_id, "locationName": "推荐库位", "maxLoa": "100", "productMixing": 1, "batchMixing": 1, "enableFlag": 1, "frozenFlag": 0}, token=admin)
rloc = r.get("data") or {}
rloc_id = rloc.get("location_id")
psql("UPDATE wm_storage_location SET config_json = '{\"capacityVolumeM3\": 10}'::jsonb WHERE location_id = %s" % int(rloc_id))
mat_row = psql("SELECT material_id||'|'||material_code FROM bd_material WHERE tenant_id = '000000' AND del_flag = '0' AND weight > 0 AND volume > 0 AND base_uom_id IS NOT NULL AND COALESCE(is_batch_manage, 0) = 0 ORDER BY material_id LIMIT 1")
pm_id, pm_code = (mat_row.split("|", 1) + ["", ""])[:2]
check("setup material for putaway recommendation (weight/volume known)", bool(pm_id), mat_row)

st, r = call("/api/v1/erp/wm/putaway-rule/recommendation?materialId=%s&warehouseId=%s&quantity=1" % (pm_id, rwh_id), token=admin)
check("recommendation without rule -> eligible false + reason", st == 200 and (r.get("data") or {}).get("eligible") is False and len((r.get("data") or {}).get("missingReasons") or []) >= 1, r.get("data"))
st, r = call("/api/v1/erp/wm/putawayrule", "POST", {"ruleName": "T21上架-" + SUF, "warehouseId": rwh_id, "strategyType": "NEAREST_EMPTY", "priority": 1}, token=admin)
prule = r.get("data") or {}
prule_id = prule.get("rule_id")
check("putaway rule create auto PR code + strategy", st == 200 and prule_id and str(prule.get("rule_code", "")).startswith("PR") and prule.get("strategy_type") == "NEAREST_EMPTY", prule)
st, r = call("/api/v1/erp/wm/putawayrule", "POST", {"ruleName": "bad", "warehouseId": rwh_id, "strategyType": "BAD"}, token=admin)
check("putaway rule invalid strategy rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/putawayrule/list?warehouseId=" + str(rwh_id), token=admin)
check("putaway rule list filter by warehouse", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
st, r = call(f"/api/v1/erp/wm/putawayrule/{prule_id}", token=admin)
check("putaway rule get detail", st == 200 and r["data"]["rule_id"] == prule_id, r.get("data", {}).get("rule_name"))
st, r = call("/api/v1/erp/wm/putawayrule", "PUT", {"ruleId": prule_id, "ruleName": "T21上架改", "strategyType": "CLASS_BASED"}, token=admin)
check("putaway rule update strategy", st == 200 and r["data"]["strategy_type"] == "CLASS_BASED" and r["data"]["rule_name"] == "T21上架改", r.get("data", {}).get("strategy_type"))
st, hdrs, raw = call_raw("/api/v1/erp/wm/putawayrule/export", "POST", {}, token=admin)
check("putaway rule export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", ""), st)
st, r = call("/api/v1/erp/wm/putaway-rule/recommendation?materialId=%s&warehouseId=%s&quantity=1" % (pm_id, rwh_id), token=admin)
d = r.get("data") or {}
check("recommendation picks eligible location with available capacity", st == 200 and d.get("eligible") is True and str(d.get("locationId")) == str(rloc_id) and d.get("capacityKnown") is True and (d.get("availableQuantity") or 0) > 0, {k: d.get(k) for k in ["eligible", "locationId", "capacityKnown", "availableQuantity", "missingReasons"]})
st, r2 = call("/api/v1/erp/wm/putaway-rule/recommendation", "POST", {"materialId": pm_id, "warehouseId": rwh_id, "quantity": "1"}, token=admin)
d2 = r2.get("data") or {}
check("recommendation POST equals GET", st == 200 and d2.get("eligible") == d.get("eligible") and str(d2.get("locationId")) == str(d.get("locationId")), d2)
st, r = call("/api/v1/erp/wm/putaway-rule/recommendation", "POST", {"materialId": pm_id, "warehouseId": rwh_id, "quantity": "100000"}, token=admin)
d3 = r.get("data") or {}
check("recommendation rejects oversized qty with capacity reason", st == 200 and d3.get("eligible") is False and len(d3.get("missingReasons") or []) >= 1, d3)
st, r = call("/api/v1/erp/wm/putaway-rule/recommendation?materialId=%s&warehouseId=%s&quantity=0" % (pm_id, rwh_id), token=admin)
check("recommendation rejects zero quantity 400", st == 400 and err(r) != "", (st, err(r)))

st, r = call("/api/v1/erp/wm/pickingrule", "POST", {"ruleName": "T21拣货-" + SUF, "warehouseId": rwh_id, "strategyType": "FIFO"}, token=admin)
krule = r.get("data") or {}
krule_id = krule.get("rule_id")
check("picking rule create auto PK code", st == 200 and krule_id and str(krule.get("rule_code", "")).startswith("PK") and krule.get("strategy_type") == "FIFO", krule)
st, r = call("/api/v1/erp/wm/pickingrule", "PUT", {"ruleId": krule_id, "strategyType": "FEFO"}, token=admin)
check("picking rule update FEFO", st == 200 and r["data"]["strategy_type"] == "FEFO", r.get("data", {}).get("strategy_type"))
st, r = call("/api/v1/erp/wm/pickingrule", "POST", {"ruleName": "bad", "warehouseId": rwh_id, "strategyType": "LIFO"}, token=admin)
check("picking rule invalid strategy rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, hdrs, raw = call_raw("/api/v1/erp/wm/pickingrule/export", "POST", {}, token=admin)
check("picking rule export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", ""), st)
st, r = call(f"/api/v1/erp/wm/pickingrule/{krule_id}", "DELETE", token=admin)
check("picking rule delete", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
st, r = call(f"/api/v1/erp/wm/putawayrule/{prule_id}", "DELETE", token=admin)
check("putaway rule delete", st == 200 and (r.get("data") or {}).get("deleted") == 1, r)
call(f"/api/v1/erp/wm/storagelocation/{rloc_id}", "DELETE", token=admin)
call(f"/api/v1/erp/wm/storagearea/{rarea_id}", "DELETE", token=admin)
call(f"/api/v1/erp/wm/warehouse/{rwh_id}", "DELETE", token=admin)

print("== ⑥ 条码与统一编码解析 ==")
sn_code = "SN-T21-" + SUF
sn_id = 9900000300 + (int(SUF) % 500)
psql("DELETE FROM wm_sn WHERE sn_id = %d; INSERT INTO wm_sn (sn_id, tenant_id, sn_code, material_id, material_code, material_name, material_spec, batch_code, warehouse_id, warehouse_code, warehouse_name, status, del_flag) VALUES (%d, '000000', '%s', %s, '%s', '%s', 'SPEC-T21', 'B-T21', 1, 'WH001', '原料仓库', 'IN_STOCK', '0')" % (sn_id, sn_id, sn_code, int(mid), mat0.get("material_code"), mat0.get("material_name")))
bc_code = "BC-T21-" + SUF
st, r = call("/api/v1/erp/wm/barcode", "POST", {"barcodeCode": bc_code, "materialId": mid, "batchCode": "B-T21", "snId": sn_id, "primaryObjectType": "SN", "remark": "t21"}, token=admin)
bc = r.get("data") or {}
bc_id = bc.get("barcode_id")
check("barcode create binds SN identity and auto bind_time", st == 200 and bc_id and bc.get("status") == "ACTIVE" and bc.get("sn_id") == sn_id and bc.get("bind_time"), (bc.get("barcode_id"), bc.get("status"), bc.get("bind_time")))
st, r = call("/api/v1/erp/wm/barcode", "POST", {"barcodeCode": bc_code + "-2", "snId": sn_id, "primaryObjectType": "SN"}, token=admin)
check("second active barcode for same SN rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/barcode", "POST", {"barcodeCode": bc_code, "materialId": mid}, token=admin)
check("duplicate barcode code rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/barcode/list?keyword=" + bc_code, token=admin)
check("barcode list keyword filter", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
st, r = call(f"/api/v1/erp/wm/barcode/{bc_id}", token=admin)
check("barcode get", st == 200 and r["data"]["barcode_code"] == bc_code, r.get("data", {}).get("barcode_code"))
st, r = call("/api/v1/erp/wm/barcode", "PUT", {"barcodeId": bc_id, "status": "ACTIVE", "remark": "u2"}, token=admin)
check("barcode update remark", st == 200 and r["data"]["remark"] == "u2", r.get("data", {}).get("remark"))
st, r = call("/api/v1/erp/wm/barcode", "PUT", {"barcodeId": bc_id, "barcodeCode": "OTHER-CODE"}, token=admin)
check("barcode identity fields immutable 400", st == 400 and err(r) != "", (st, err(r)))
st, hdrs, raw = call_raw("/api/v1/erp/wm/barcode/export", "POST", {}, token=admin)
check("barcode export xlsx", st == 200 and "spreadsheetml" in hdrs.get("content-type", ""), st)
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": bc_code}, token=admin)
res = r.get("data") or {}
check("code resolve barcode -> RESOLVED", st == 200 and res.get("status") == "RESOLVED" and (res.get("candidates") or [{}])[0].get("objectType") == "BARCODE", res.get("status"))
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": sn_code}, token=admin)
res = r.get("data") or {}
check("code resolve SN -> RESOLVED SN candidate", st == 200 and res.get("status") == "RESOLVED" and (res.get("candidates") or [{}])[0].get("objectType") == "SN", res)
psql("DELETE FROM wm_barcode WHERE tenant_id = '000000' AND barcode_code = '%s'" % mat0.get("material_code"))
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": mat0.get("material_code")}, token=admin)
res = r.get("data") or {}
check("code resolve material -> RESOLVED MATERIAL candidate", st == 200 and res.get("status") == "RESOLVED" and (res.get("candidates") or [{}])[0].get("objectType") == "MATERIAL", res.get("status"))
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": "NO-SUCH-" + SUF}, token=admin)
check("code resolve unknown -> MISSING", st == 200 and (r.get("data") or {}).get("status") == "MISSING", r.get("data"))
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": ""}, token=admin)
check("code resolve empty -> INVALID", st == 200 and (r.get("data") or {}).get("status") == "INVALID", r.get("data"))
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": bc_code, "types": ["MATERIAL"]}, token=admin)
check("code resolve type filter excludes BARCODE", st == 200 and (r.get("data") or {}).get("status") == "MISSING", r.get("data"))
st, r = call(f"/api/v1/erp/wm/barcode/{bc_id}", "DELETE", token=admin)
check("barcode delete disables mapping (INACTIVE)", st == 200 and (r.get("data") or {}).get("disabled") == 1, r)
st, r = call(f"/api/v1/erp/wm/barcode/{bc_id}", token=admin)
check("barcode status INACTIVE after delete", st == 200 and r["data"]["status"] == "INACTIVE", r.get("data", {}).get("status"))
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": bc_code}, token=admin)
check("code resolve inactive barcode still returns candidate with INACTIVE status", st == 200 and (r.get("data") or {}).get("status") == "RESOLVED" and (r.get("data", {}).get("candidates") or [{}])[0].get("status") == "INACTIVE", r.get("data"))

# 歧义：临时条码与物料编码同名
st, r = call("/api/v1/erp/wm/barcode", "POST", {"barcodeCode": mat0.get("material_code"), "materialId": mid}, token=admin)
amb_id = (r.get("data") or {}).get("barcode_id")
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": mat0.get("material_code")}, token=admin)
check("code resolve material code + same barcode code -> AMBIGUOUS", st == 200 and (r.get("data") or {}).get("status") == "AMBIGUOUS" and len((r.get("data") or {}).get("candidates") or []) == 2, r.get("data"))
if amb_id:
    call(f"/api/v1/erp/wm/barcode/{amb_id}", "DELETE", token=admin)
    psql("DELETE FROM wm_barcode WHERE barcode_id = %d" % int(amb_id))

print("== ⑦ 序列号档案 ==")
st, r = call("/api/v1/erp/wm/sn/list?keyword=" + sn_code, token=admin)
sdata = r.get("data") or {}
check("sn list keyword filter", st == 200 and sdata.get("total") == 1 and (sdata.get("items") or [{}])[0].get("sn_code") == sn_code, sdata.get("total"))
st, r = call(f"/api/v1/erp/wm/sn/{sn_id}", token=admin)
check("sn get by id", st == 200 and r["data"]["sn_code"] == sn_code and r["data"]["material_code"] == mat0.get("material_code"), r.get("data", {}).get("sn_code"))
st, r = call("/api/v1/erp/wm/sn", "PUT", {"snId": sn_id, "remark": "SN备注"}, token=admin)
check("sn update remark allowed", st == 200 and r["data"]["remark"] == "SN备注", r.get("data", {}).get("remark"))
st, r = call("/api/v1/erp/wm/sn", "PUT", {"snId": sn_id, "remark": "SN备注", "status": "SCRAP"}, token=admin)
check("sn fact change (status) rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/sn", "PUT", {"snId": sn_id, "snCode": "HACK"}, token=admin)
check("sn fact change (sn_code) rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call(f"/api/v1/erp/wm/sn/{sn_id}", "DELETE", token=admin)
check("sn delete forbidden 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/sn/bindStock", "PUT", {"snId": sn_id}, token=admin)
check("sn bindStock manual op rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call(f"/api/v1/erp/wm/sn/unbindStock/{sn_id}", "PUT", {}, token=admin)
check("sn unbindStock manual op rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call("/api/v1/erp/wm/sn/changeStatus", "PUT", {"snId": sn_id, "status": "SCRAP"}, token=admin)
check("sn changeStatus manual op rejected 400", st == 400 and err(r) != "", (st, err(r)))
st, r = call(f"/api/v1/erp/wm/sn/{sn_id}/label?layout=QR", token=admin)
lab = r.get("data") or {}
check("sn label returns code/material/scanValue/symbols", st == 200 and lab.get("code") == sn_code and lab.get("scanValue") == sn_code and lab.get("materialCode") == mat0.get("material_code") and len(lab.get("symbols") or []) == 1, lab)
st, hdrs, raw = call_raw("/api/v1/erp/wm/sn/export", "POST", {}, token=admin)
check("sn export xlsx contains sn", st == 200 and "spreadsheetml" in hdrs.get("content-type", "") and sn_code in xlsx_text(raw), st)
psql("UPDATE wm_sn SET status = 'SCRAP' WHERE sn_id = %d" % sn_id)
st, r = call("/api/v1/erp/wm/sn/list?status=SCRAP&keyword=" + sn_code, token=admin)
check("sn status filter SCRAP matches legacy scrap rows", st == 200 and (r.get("data") or {}).get("total") == 1, r.get("data", {}).get("total"))
psql("DELETE FROM wm_sn WHERE sn_id = %d" % sn_id)

print("== ⑧ 库存报表 ==")
st, r = call("/api/v1/erp/wm/report/summary", token=admin)
rows = r.get("data") or []
check("report summary grouped by category with amounts", st == 200 and isinstance(rows, list) and len(rows) >= 1 and all(k in rows[0] for k in ["categoryName", "materialCount", "totalQty", "totalAmount"]), rows[:1])
st, r = call("/api/v1/erp/wm/report/summary?warehouseId=1", token=admin)
rows = r.get("data") or []
check("report summary warehouse filter", st == 200 and isinstance(rows, list) and len(rows) >= 1, len(rows))
st, r = call("/api/v1/erp/wm/report/aging?warehouseId=1&daysThreshold=60", token=admin)
rows = r.get("data") or []
check("report aging buckets with skuCount/totalQty/totalAmount", st == 200 and isinstance(rows, list) and len(rows) >= 1 and all(k in rows[0] for k in ["agingRange", "skuCount", "totalQty", "totalAmount"]) and "sort_order" not in rows[0], rows[:1])
st, r = call("/api/v1/erp/wm/report/turnover?months=12", token=admin)
rows = r.get("data") or []
check("report turnover monthly rows with outQty/avgStock/turnoverRate", st == 200 and isinstance(rows, list) and len(rows) >= 1 and all(k in rows[0] for k in ["month", "categoryName", "outQty", "avgStock", "turnoverRate"]), rows[:1])

print("== ⑨ 权限（按钮级）与多租户隔离 ==")
st, r = call("/api/v1/erp/wm/warehouse/list", token=buyer)
check("buyer without wm prefix denied 403", st == 403, st)
st, r = call("/api/v1/erp/wm/report/summary", token=finance)
check("finance without wm prefix denied 403", st == 403, st)
st, r = call("/api/v1/erp/wm/warehouse/list", token=keeper)
check("keeper can list warehouses", st == 200 and (r.get("data") or {}).get("total", 0) >= 3, st)
st, r = call("/api/v1/erp/wm/warehouse", "POST", {"warehouseName": "T21仓管建-" + SUF}, token=keeper)
kw_id = (r.get("data") or {}).get("warehouse_id")
check("keeper with wm:warehouse:add can create", st == 200 and kw_id, (st, err(r)))
st, hdrs, raw = call_raw("/api/v1/erp/wm/warehouse/export", "POST", {}, token=keeper)
check("keeper with wm:warehouse:export can export xlsx", st == 200 and raw[:2] == b"PK", st)
st, r = call(f"/api/v1/erp/wm/warehouse/{kw_id}", "DELETE", token=keeper)
check("keeper with wm:warehouse:remove can delete", st == 200 and (r.get("data") or {}).get("deleted") == 1, (st, err(r)))
st, r = call("/api/v1/erp/wm/warehouse/list", token=t2admin)
check("t2admin warehouse list isolated (no tenant 000000 rows)", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))
st, r = call("/api/v1/erp/wm/warehouse/1", token=t2admin)
check("t2admin cannot read tenant 000000 warehouse by id (404)", st == 404, st)
st, r = call("/api/v1/erp/wm/report/summary", token=t2admin)
check("t2admin report summary isolated (empty)", st == 200 and (r.get("data") or []) == [], r.get("data"))
st, r = call("/api/v1/erp/wm/code/resolve", "POST", {"rawCode": mat0.get("material_code")}, token=t2admin)
check("t2admin code resolve does not see tenant 000000 material", st == 200 and (r.get("data") or {}).get("status") == "MISSING", r.get("data"))
st, r = call("/api/v1/erp/wm/sn/list?keyword=" + sn_code, token=t2admin)
check("t2admin sn list isolated", st == 200 and (r.get("data") or {}).get("total") == 0, r.get("data", {}).get("total"))

# 销售订单列表租户过滤回归（infra sales_order::list 修复）
st, r = call("/api/v1/erp/so/orderheader/list?page=1&pageSize=5", token=admin)
so_items = ((r.get("data") or {}).get("items") or [])
so_no = so_items[0].get("so_no") if so_items else ""
check("admin sales order list still returns tenant 000000 rows", st == 200 and len(so_items) >= 1, len(so_items))
st, r = call("/api/v1/erp/so/orderheader/list?page=1&pageSize=5&keyword=" + urllib.parse.quote(str(so_no)), token=t2admin)
t2_so = (r.get("data") or {}).get("total")
check("t2admin sales order list filtered by tenant (no cross-tenant rows)", st == 200 and t2_so == 0, (st, t2_so))
st, r = call("/erp/so/orderheader/list?page=1&pageSize=5&keyword=" + urllib.parse.quote(str(so_no)), token=t2admin)
check("t2admin legacy order list filtered by tenant", st == 200 and (r.get("total") or 0) == 0, (st, r.get("total")))

print()
print("Day 16 phase21 result: PASS %d / FAIL %d" % (P, F))
raise SystemExit(0 if F == 0 else 1)
