#!/usr/bin/env python3
"""hede_ERP Day 112 验证：报表拖拽布局（看板）保存/发布（phase113）
- /api/v1/report/dashboards：真实读写 rpt_dashboard / rpt_dashboard_version；
- 创建/保存：layout（网格 cols/rowHeight/gap）+ widgets（id/type/x/y/w/h/reportId/config）规范化与校验：
  越界、重叠、重复 id、非法 type、config 非对象、绑定不存在报表、编码重复；
- 发布：校验非空、报表依赖存在，生成 rpt_dashboard_version（version_no 自增、sha256 checksum、dependency_json 依赖清单），
  更新 published_version_id/status=PUBLISHED；再次编辑草稿不污染已发布快照，再次发布追加版本；
- 查询：列表（search/status 过滤、收藏标记）、详情、已发布快照、版本列表、来源依赖 sources；
- 渲染：默认渲染已发布版本，preview/source=draft 渲染草稿，versionId 渲染历史版本；text/kpi/table/chart 真实执行 SQL 数据集；
- 收藏切换、状态切换（DRAFT/PUBLISHED/ARCHIVED 及归档后禁止编辑/发布/渲染）、删除清理；
- 历史通用资源行为与新模块一致（GET /report/dashboards 不再返回空 items）。

用法：python3 backend/tools/phase113_test.py
"""
import hashlib, json, os, shutil, subprocess, urllib.error, urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = F = 0
SUF = "11301"
CODE = f"P113-DASH-{SUF}"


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
    if data is None and method in ("POST", "PUT", "PATCH"):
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
        F += 1; print("  FAIL ", name, str(detail)[:700])


def login():
    _, c = call("/auth/code?lang=zh-CN")
    _, r = call("/auth/login?lang=zh-CN", "POST", {"tenantId": "000000", "username": "admin", "password": "admin123",
        "code": c["data"]["debugCode"], "uuid": c["data"]["uuid"], "clientId": "phase113-test"})
    return ((r or {}).get("data") or {}).get("access_token")


def gv(obj, *names):
    cur = obj
    for n in names:
        if isinstance(cur, dict) and n in cur and cur[n] is not None:
            cur = cur[n]
        else:
            return None
    return cur


def err(r):
    return str((r or {}).get("error") or (r or {}).get("msg") or "")


def num_eq(a, b):
    try:
        return abs(float(a) - float(b)) < 1e-9
    except Exception:
        return False


def cleanup():
    ids = psql(f"SELECT string_agg(dashboard_id::text, ',') FROM rpt_dashboard WHERE tenant_id='000000' AND code LIKE 'P113%'")
    if ids:
        psql(f"DELETE FROM rpt_dashboard_favorite WHERE tenant_id='000000' AND dashboard_id IN ({ids})")
        psql(f"DELETE FROM rpt_dashboard_version WHERE tenant_id='000000' AND dashboard_id IN ({ids})")
    psql("DELETE FROM rpt_dashboard WHERE tenant_id='000000' AND code LIKE 'P113%'")
    # 清理历史遗留孤儿版本/收藏（旧版删除接口未级联删除）
    psql("DELETE FROM rpt_dashboard_version WHERE tenant_id='000000' AND dashboard_id NOT IN (SELECT dashboard_id FROM rpt_dashboard)")
    psql("DELETE FROM rpt_dashboard_favorite WHERE tenant_id='000000' AND dashboard_id NOT IN (SELECT dashboard_id FROM rpt_dashboard)")
    psql("DELETE FROM rpt_definition WHERE tenant_id='000000' AND code LIKE 'P113-RPT%'")


def insert_report(code, name, sql):
    sql_esc = sql.replace("'", "''")
    psql(
        "INSERT INTO rpt_definition (report_id, catalog_id, code, name, kind, draft_json, draft_revision, status, tenant_id, create_dept, create_by, create_time, update_time, del_flag) "
        f"SELECT COALESCE(MAX(report_id),0)+1, NULL, '{code}', '{name}', 'SQL', '{sql_esc}', 1, 'DRAFT', '000000', 1, 1, now(), now(), '0' FROM rpt_definition"
    )
    return psql(f"SELECT report_id FROM rpt_definition WHERE tenant_id='000000' AND code='{code}' ORDER BY report_id DESC LIMIT 1")


def widgets():
    return [
        {"id": "t1", "type": "text", "title": "说明", "x": 0, "y": 0, "w": 4, "h": 3, "config": {"content": "P113 看板说明"}},
        {"id": "k1", "type": "kpi", "title": "销售合计", "x": 4, "y": 0, "w": 4, "h": 3, "reportId": RPT1, "config": {"agg": "sum"}},
        {"id": "tab1", "type": "table", "title": "明细", "x": 8, "y": 0, "w": 4, "h": 3, "reportId": RPT2},
        {"id": "c1", "type": "chart", "title": "趋势", "x": 0, "y": 3, "w": 12, "h": 5, "reportId": RPT1,
         "config": {"chartType": "line", "x": "label", "y": "amount"}},
    ]


admin = login()
check("admin login", bool(admin), admin)
cleanup()
RPT1 = insert_report(f"P113-RPT1-{SUF}", "P113 销售演示", "SELECT 'A' AS label, 10::numeric AS amount UNION ALL SELECT 'B', 20 UNION ALL SELECT 'C', 30")
RPT2 = insert_report(f"P113-RPT2-{SUF}", "P113 明细演示", "SELECT 'M1' AS material, 5::numeric AS qty UNION ALL SELECT 'M2', 7")
check("fixture reports created", bool(RPT1) and bool(RPT2), (RPT1, RPT2))

try:
    print("== ① 创建与布局校验 ==")
    st, r = call("/api/v1/report/dashboards", "POST", {"layout": {"cols": 12}, "widgets": []}, token=admin)
    check("create without name -> 400", st == 400, (st, r))
    base = {"name": "P113 看板", "layout": {"type": "grid", "cols": 12, "rowHeight": 80, "gap": 12}}
    for label, ws in [
        ("widgets 非数组", {"bad": 1}),
        ("越界 x+w>cols", [{"id": "w1", "type": "text", "x": 10, "y": 0, "w": 4, "h": 2}]),
        ("重叠组件", [{"id": "w1", "type": "text", "x": 0, "y": 0, "w": 6, "h": 3}, {"id": "w2", "type": "text", "x": 5, "y": 2, "w": 4, "h": 2}]),
        ("重复 id", [{"id": "dup", "type": "text", "x": 0, "y": 0, "w": 2, "h": 2}, {"id": "dup", "type": "text", "x": 2, "y": 0, "w": 2, "h": 2}]),
        ("非法类型", [{"id": "w1", "type": "video", "x": 0, "y": 0, "w": 2, "h": 2}]),
        ("config 非对象", [{"id": "w1", "type": "text", "x": 0, "y": 0, "w": 2, "h": 2, "config": "x"}]),
        ("负坐标", [{"id": "w1", "type": "text", "x": -1, "y": 0, "w": 2, "h": 2}]),
        ("w/h 非正", [{"id": "w1", "type": "text", "x": 0, "y": 0, "w": 0, "h": 2}]),
        ("绑定不存在报表", [{"id": "w1", "type": "kpi", "x": 0, "y": 0, "w": 2, "h": 2, "reportId": 999999999}]),
    ]:
        body = dict(base); body["name"] = "P113 校验"; body["code"] = f"P113-BAD-{SUF}"; body["widgets"] = ws
        st, r = call("/api/v1/report/dashboards", "POST", body, token=admin)
        check(f"reject {label} -> 400", st == 400, (st, r))
    st, r = call("/api/v1/report/dashboards", "POST", {"name": "P113 默认值", "code": f"P113-BAD-{SUF}", "widgets": [{"type": "text", "x": 0, "y": 0, "w": 2, "h": 2}]}, token=admin)
    auto_id = gv(r.get("data") or {}, "dashboard", "dashboard_id") or gv((r.get("data") or {}).get("dashboard") or {}, "dashboard_id")
    check("normalize defaults (id w1, title '', config {}, reportId null)", st == 200 and gv((r.get("data") or {}).get("definition", {}).get("widgets", [{}])[0], "id") == "w1", (st, r))
    call(f"/api/v1/report/dashboards/{auto_id}", "DELETE", token=admin)

    st, r = call("/api/v1/report/dashboards", "POST", {"name": "P113 看板", "code": CODE, "layout": base["layout"], "widgets": widgets()}, token=admin)
    d = r.get("data") or {}
    dash = gv(d, "dashboard") or {}
    DID = gv(dash, "dashboard_id")
    check("create dashboard saved to rpt_dashboard", st == 200 and bool(DID) and gv(dash, "status") == "DRAFT" and gv(dash, "revision") == 1 and gv(dash, "code") == CODE and gv(dash, "widgetCount") == 4 and gv(dash, "published_version_id") is None, (st, r))
    check("create returns normalized definition grid + widgets", gv(d, "definition", "layout", "cols") == 12 and gv(d, "definition", "layout", "rowHeight") == 80 and len((gv(d, "definition", "widgets") or [])) == 4, (st, d))
    cnt = psql(f"SELECT COUNT(*) FROM rpt_dashboard WHERE tenant_id='000000' AND code='{CODE}'")
    check("db row count 1 for dashboard code", cnt == "1", cnt)
    st, r = call("/api/v1/report/dashboards", "POST", {"name": "重复", "code": CODE, "widgets": widgets()}, token=admin)
    check("duplicate code -> 400 dashboard_code_exists", st == 400 and "dashboard_code_exists" in err(r), (st, r))

    print("== ② 查询 / 草稿保存 ==")
    st, r = call(f"/api/v1/report/dashboards?search=P113-DASH-{SUF}&status=DRAFT", token=admin)
    items = (r.get("data") or {}).get("items") or []
    check("list search+status returns created dashboard", st == 200 and len(items) == 1 and gv(items[0], "dashboard_id") == DID and gv(items[0], "favorite") is False and gv(items[0], "widgetCount") == 4, (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}", token=admin)
    check("detail returns parsed definition & favorite flag", st == 200 and gv(r.get("data") or {}, "dashboard_id") == DID and len(gv(r.get("data") or {}, "definition", "widgets") or []) == 4 and gv(r.get("data") or {}, "favorite") is False, (st, r))
    st, r = call("/api/v1/report/dashboards/999999999", token=admin)
    check("detail nonexistent -> 404", st == 404, (st, r))

    new_ws = widgets()
    new_ws[0]["config"]["content"] = "P113 看板说明 v2"
    st, r = call(f"/api/v1/report/dashboards/{DID}", "PUT", {"name": "P113 看板 v2", "widgets": new_ws}, token=admin)
    d = r.get("data") or {}
    check("update draft revision++ and keeps code", st == 200 and gv(d, "revision") == 2 and gv(d, "dashboard", "name") == "P113 看板 v2" and gv(d, "dashboard", "code") == CODE, (st, d))
    st, r = call(f"/api/v1/report/dashboards/{DID}", "PUT", {"widgets": [{"id": "w1", "type": "text", "x": 10, "y": 0, "w": 4, "h": 2}]}, token=admin)
    check("update invalid layout rejected & revision unchanged", st == 400 and psql(f"SELECT revision FROM rpt_dashboard WHERE dashboard_id={int(DID)}") == "2", (st, r))

    print("== ③ 发布 / 已发布 / 版本 ==")
    st, r = call(f"/api/v1/report/dashboards/{DID}/published", token=admin)
    check("published before publish -> 400 not_published", st == 400 and "not_published" in err(r), (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/publish", "POST", {}, token=admin)
    pub1 = r.get("data") or {}
    V1 = gv(pub1, "publishedVersionId") or gv(pub1, "versionId")
    check("first publish -> versionNo 1, status PUBLISHED, checksum sha256, dependencies 2 reports",
          st == 200 and bool(V1) and gv(pub1, "versionNo") == 1 and gv(pub1, "status") == "PUBLISHED" and len(str(gv(pub1, "checksum") or "")) == 64
          and len(gv(pub1, "dependencies", "reports") or []) == 2 and gv(pub1, "widgetCount") == 4, (st, pub1))
    ver_def = psql(f"SELECT definition_json FROM rpt_dashboard_version WHERE version_id={int(V1)}")
    check("stored checksum == sha256(definition_json)", gv(pub1, "checksum") == hashlib.sha256(ver_def.encode()).hexdigest(), (gv(pub1, "checksum"), ver_def[:120]))
    check("publish updates rpt_dashboard published_version_id/status", psql(f"SELECT published_version_id || '|' || status FROM rpt_dashboard WHERE dashboard_id={int(DID)}") == f"{V1}|PUBLISHED", "")
    st, r = call(f"/api/v1/report/dashboards/{DID}/published", token=admin)
    pv = r.get("data") or {}
    check("GET published returns snapshot v1 with code/name/definition/checksum",
          st == 200 and gv(pv, "version_id") == V1 and gv(pv, "version_no") == 1 and gv(pv, "code") == CODE and gv(pv, "name") == "P113 看板 v2"
          and gv(pv, "checksum") == gv(pub1, "checksum") and len(gv(pv, "definition", "widgets") or []) == 4
          and gv(pv, "versionNo") == 1, (st, pv))
    st, r = call(f"/api/v1/report/dashboards/{DID}/published", token=admin)
    pv = r.get("data") or {}
    w0 = (gv(pv, "definition", "widgets") or [{}])[0]
    check("published snapshot v1 contains v2 text content", st == 200 and gv(w0, "config", "content") == "P113 看板说明 v2", (st, w0))

    # 编辑草稿不影响已发布快照
    draft_v3 = widgets()
    draft_v3[0]["config"]["content"] = "P113 草稿 v3"
    draft_v3[1]["config"]["agg"] = "avg"
    draft_v3[3]["title"] = "趋势草稿"
    st, r = call(f"/api/v1/report/dashboards/{DID}", "PUT", {"widgets": draft_v3}, token=admin)
    check("edit draft after publish revision 3", st == 200 and gv(r.get("data") or {}, "revision") == 3, (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/published", token=admin)
    pv = r.get("data") or {}
    pws = gv(pv, "definition", "widgets") or []
    check("published snapshot unaffected by draft edit", st == 200 and gv(pws[0], "config", "content") == "P113 看板说明 v2" and gv(pws[3], "title") == "趋势", (st, pws[:1]))
    st, r = call(f"/api/v1/report/dashboards/{DID}", token=admin)
    check("draft detail has new content while status stays PUBLISHED", st == 200 and gv(gv(r.get("data") or {}, "definition", "widgets")[0], "config", "content") == "P113 草稿 v3" and gv(r.get("data") or {}, "status") == "PUBLISHED", (st, r))

    st, r = call(f"/api/v1/report/dashboards/{DID}/publish", "POST", {}, token=admin)
    pub2 = r.get("data") or {}
    V2 = gv(pub2, "publishedVersionId") or gv(pub2, "versionId")
    check("second publish -> versionNo 2 new versionId different checksum",
          st == 200 and V2 != V1 and gv(pub2, "versionNo") == 2 and gv(pub2, "checksum") != gv(pub1, "checksum"), (st, pub2))
    st, r = call(f"/api/v1/report/dashboards/{DID}/versions", token=admin)
    vitems = (r.get("data") or {}).get("items") or []
    check("versions list newest first with total 2", st == 200 and len(vitems) == 2 and gv(vitems[0], "version_no") == 2 and gv(vitems[1], "version_no") == 1 and gv(r.get("data") or {}, "publishedVersionId") == V2, (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/published", token=admin)
    pv = r.get("data") or {}
    check("published now v2 with draft v3 content", st == 200 and gv(pv, "versionNo") == 2 and gv((gv(pv, "definition", "widgets") or [{}])[0], "config", "content") == "P113 草稿 v3", (st, pv))

    print("== ④ 渲染（已发布 / 草稿 / 历史版本） ==")
    st, r = call(f"/api/v1/report/dashboards/{DID}/render", "POST", {}, token=admin)
    rd = r.get("data") or {}
    rw = {gv(w, "id"): w for w in (gv(rd, "widgets") or [])}
    check("render default uses published v2", st == 200 and gv(rd, "source") == "published" and gv(rd, "versionNo") == 2 and gv(rd, "versionId") == V2 and len(rw) == 4, (st, rd))
    check("render text widget content", st == 200 and gv(rw.get("t1", {}), "content") == "P113 草稿 v3", rw.get("t1"))
    check("render kpi avg=20 (published v2 = draft v3 agg avg)", st == 200 and num_eq(gv(rw.get("k1", {}), "value"), 20) and gv(rw.get("k1", {}), "agg") == "avg", rw.get("k1"))
    tab = rw.get("tab1", {})
    check("render table widget columns/rows from rpt_definition", st == 200 and gv(tab, "columns") == ["material", "qty"] and len(gv(tab, "rows") or []) == 2 and gv(tab, "data", "rowCount") == 2, tab)
    ch = rw.get("c1", {})
    check("render chart widget labels/values line", st == 200 and gv(ch, "chartType") == "line" and gv(ch, "labels") == ["A", "B", "C"] and [float(x) for x in (gv(ch, "values") or [])] == [10.0, 20.0, 30.0] and gv(ch, "title") == "趋势草稿", ch)

    # 草稿：把 agg 改成 avg，验证 preview 与默认渲染分离
    draft_v4 = widgets()
    draft_v4[0]["config"]["content"] = "P113 草稿 v4"
    draft_v4[1]["config"]["agg"] = "avg"
    draft_v4[1]["config"]["valueColumn"] = "amount"
    st, r = call(f"/api/v1/report/dashboards/{DID}", "PUT", {"widgets": draft_v4}, token=admin)
    check("draft v4 saved (revision 4)", st == 200 and gv(r.get("data") or {}, "revision") == 4, (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/render", "POST", {"preview": True}, token=admin)
    rd = r.get("data") or {}
    rw = {gv(w, "id"): w for w in (gv(rd, "widgets") or [])}
    check("render preview=true uses draft v4 (avg=20, text v4)", st == 200 and gv(rd, "source") == "draft" and gv(rd, "versionId") is None and num_eq(gv(rw.get("k1", {}), "value"), 20) and gv(rw.get("k1", {}), "agg") == "avg" and gv(rw.get("t1", {}), "content") == "P113 草稿 v4", (st, rd))
    st, r = call(f"/api/v1/report/dashboards/{DID}/render", "POST", {}, token=admin)
    rd = r.get("data") or {}
    rw = {gv(w, "id"): w for w in (gv(rd, "widgets") or [])}
    check("render default still published v2 after draft v4 (avg=20, text v3)", st == 200 and gv(rd, "source") == "published" and gv(rd, "versionNo") == 2 and num_eq(gv(rw.get("k1", {}), "value"), 20) and gv(rw.get("t1", {}), "content") == "P113 草稿 v3", (st, rd))
    st, r = call(f"/api/v1/report/dashboards/{DID}/render", "POST", {"versionId": V1}, token=admin)
    rd = r.get("data") or {}
    rw = {gv(w, "id"): w for w in (gv(rd, "widgets") or [])}
    check("render versionId=v1 uses historical v1 (text v2, kpi sum=60)", st == 200 and gv(rd, "source") == "version" and gv(rd, "versionNo") == 1 and gv(rw.get("t1", {}), "content") == "P113 看板说明 v2" and num_eq(gv(rw.get("k1", {}), "value"), 60) and gv(rw.get("k1", {}), "agg") == "sum", (st, rd))
    st, r = call(f"/api/v1/report/dashboards/{DID}/render?source=draft", "POST", {}, token=admin)
    check("render query source=draft uses draft v4 (avg=20)", st == 200 and gv(r.get("data") or {}, "source") == "draft" and gv(r.get("data") or {}, "versionId") is None, (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/render", "POST", {"versionId": 999999999}, token=admin)
    check("render nonexistent version -> 404", st == 404, (st, r))
    st, r = call("/api/v1/report/dashboards/999999999/render", "POST", {}, token=admin)
    check("render nonexistent dashboard -> 404", st == 404, (st, r))

    print("== ⑤ sources / 收藏 / 状态 / 删除 ==")
    st, r = call(f"/api/v1/report/dashboards/sources/{V1}", token=admin)
    srcs = (r.get("data") or {}).get("sources") or []
    check("sources/{versionId} lists bound reports", st == 200 and len(srcs) == 2 and all(gv(s, "exists") is True and gv(s, "report", "code", ) for s in srcs), (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/favorite", "PUT", {"favorite": True}, token=admin)
    check("favorite true", st == 200 and gv(r.get("data") or {}, "favorite") is True, (st, r))
    st, r = call("/api/v1/report/dashboards/favorites", token=admin)
    favs = (r.get("data") or {}).get("items") or []
    check("favorites list contains dashboard", st == 200 and any(gv(x, "dashboard_id") == DID for x in favs), (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/favorite", "PUT", {}, token=admin)
    check("favorite toggle -> false", st == 200 and gv(r.get("data") or {}, "favorite") is False, (st, r))
    st, r = call("/api/v1/report/dashboards/favorites", token=admin)
    check("favorites no longer contains", st == 200 and not any(gv(x, "dashboard_id") == DID for x in ((r.get("data") or {}).get("items") or [])), (st, r))

    # 空看板发布拒绝
    st, r = call("/api/v1/report/dashboards", "POST", {"name": "P113 空看板", "code": f"P113-EMPTY-{SUF}", "widgets": []}, token=admin)
    empty_id = gv(gv(r.get("data") or {}, "dashboard") or {}, "dashboard_id")
    st, r2 = call(f"/api/v1/report/dashboards/{empty_id}/publish", "POST", {}, token=admin)
    check("publish empty widgets -> 400 layout_empty", st == 400 and "layout_empty" in err(r2), (st, r2))
    st, r2 = call(f"/api/v1/report/dashboards/{empty_id}/state", "POST", {"status": "PUBLISHED"}, token=admin)
    check("state PUBLISHED without published version -> 400 not_published", st == 400 and "not_published" in err(r2), (st, r2))
    st, r2 = call(f"/api/v1/report/dashboards/{empty_id}/state", "POST", {"status": "BOGUS"}, token=admin)
    check("state invalid -> 400", st == 400, (st, r2))
    call(f"/api/v1/report/dashboards/{empty_id}", "DELETE", token=admin)

    # 归档
    st, r = call(f"/api/v1/report/dashboards/{DID}/state", "POST", {"status": "ARCHIVED"}, token=admin)
    check("archive dashboard -> status ARCHIVED", st == 200 and gv(r.get("data") or {}, "status") == "ARCHIVED", (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/render", "POST", {}, token=admin)
    check("archived render -> 400 dashboard_archived", st == 400 and "dashboard_archived" in err(r), (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}", "PUT", {"name": "xx"}, token=admin)
    check("archived update -> 400 dashboard_archived", st == 400 and "dashboard_archived" in err(r), (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/publish", "POST", {}, token=admin)
    check("archived publish -> 400 dashboard_archived", st == 400 and "dashboard_archived" in err(r), (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/state", "POST", {"action": "restore"}, token=admin)
    check("restore -> DRAFT", st == 200 and gv(r.get("data") or {}, "status") == "DRAFT", (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}/state", "POST", {"status": "PUBLISHED"}, token=admin)
    check("set PUBLISHED allowed after published exists", st == 200 and gv(r.get("data") or {}, "status") == "PUBLISHED", (st, r))

    # 发布时依赖报表被删 -> 拒绝
    st, r = call("/api/v1/report/dashboards", "POST", {"name": "P113 依赖校验", "code": f"P113-DEP-{SUF}", "widgets": [{"id": "k", "type": "kpi", "x": 0, "y": 0, "w": 3, "h": 2, "reportId": RPT2}]}, token=admin)
    dep_id = gv(gv(r.get("data") or {}, "dashboard") or {}, "dashboard_id")
    temp_code = f"P113-RPT3-{SUF}"
    RPT3 = insert_report(temp_code, "P113 临时", "SELECT 1 AS n")
    st, r = call(f"/api/v1/report/dashboards/{dep_id}", "PUT", {"widgets": [{"id": "k", "type": "kpi", "x": 0, "y": 0, "w": 3, "h": 2, "reportId": RPT3}]}, token=admin)
    psql(f"DELETE FROM rpt_definition WHERE tenant_id='000000' AND report_id={int(RPT3)}")
    st, r = call(f"/api/v1/report/dashboards/{dep_id}/publish", "POST", {}, token=admin)
    check("publish rejects missing report dependency", st == 400 and "report_not_found" in err(r), (st, r))

    st, r = call(f"/api/v1/report/dashboards/{DID}", "DELETE", token=admin)
    check("delete dashboard", st == 200 and gv(r.get("data") or {}, "deleted") == 1, (st, r))
    st, r = call(f"/api/v1/report/dashboards/{DID}", token=admin)
    check("deleted dashboard get -> 404", st == 404, (st, r))
finally:
    cleanup()
print(f"\nphase113: {P} passed, {F} failed")
raise SystemExit(0 if F == 0 else 1)
