#!/usr/bin/env python3
"""hede_ERP Day 183 验证：元数据六语言词条补全 + 元数据表格 / AI / 专用页国际化静态检查（phase184）。
前置：后端 8082 运行，已执行 088_day183_meta_i18n_seed.sql 迁移。
用法：python3 backend/tools/phase184_test.py
"""
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
APP = os.path.join(ROOT, "poc", "login-app")
LOCALES = ["zh-CN", "en-US", "pt-BR", "fr-FR", "ur-PK", "bn-BD"]
P = F = 0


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
        with urllib.request.urlopen(req, timeout=20) as resp:
            text = resp.read().decode()
            return resp.status, json.loads(text or "{}")
    except urllib.error.HTTPError as exc:
        text = exc.read().decode()
        try:
            return exc.code, json.loads(text)
        except Exception:
            return exc.code, {"raw": text[:400]}


def check(name, cond, detail=""):
    global P, F
    if cond:
        P += 1
        print("  PASS ", name)
    else:
        F += 1
        print("  FAIL ", name, str(detail)[:400])


def psql(sql):
    proc = subprocess.run(
        ["/opt/homebrew/bin/psql", DB, "-Atq", "-F", "|", "-c", sql],
        capture_output=True,
        text=True,
        timeout=30,
    )
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr.strip())
    return proc.stdout.strip()


def login():
    _, cap = call("/auth/code")
    data = cap.get("data") or {}
    _, res = call(
        "/auth/login", "POST",
        {"tenantId": "000000", "username": "admin", "password": "admin123",
         "code": data.get("debugCode"), "uuid": data.get("uuid")},
    )
    return (res.get("data") or {}).get("access_token", "")


def js_dict_keys(path, var_name):
    text = open(path, encoding="utf-8").read()
    block = re.search(var_name + r"\s*=\s*\{(.*?)\n  \};", text, re.S)
    if not block:
        return set()
    return set(re.findall(r"^\s{4}([A-Za-z0-9_]+):\s*\[", block.group(1), re.M))


def main():
    tok = login()
    check("admin 登录", bool(tok))

    mig = os.path.join(ROOT, "backend", "migrations", "088_day183_meta_i18n_seed.sql")
    check("088 迁移文件存在", os.path.exists(mig))

    # 1) 六语言词条覆盖：模块 / 表 / 高频列
    for loc in LOCALES:
        missing_tables = int(psql(f"""
            SELECT count(*) FROM information_schema.tables t
            WHERE t.table_schema='public' AND t.table_type='BASE TABLE' AND t.table_name NOT LIKE '\\_%'
              AND NOT EXISTS (SELECT 1 FROM sys_i18n_entry e
                              WHERE e.namespace='table' AND e.locale='{loc}' AND e.entity_key=t.table_name)
        """) or "0")
        check(f"{loc} 全部业务表有标签", missing_tables == 0, missing_tables)

        missing_modules = int(psql(f"""
            WITH prefixes AS (
              SELECT DISTINCT split_part(table_name, '_', 1) AS p
              FROM information_schema.tables
              WHERE table_schema='public' AND table_type='BASE TABLE' AND table_name NOT LIKE '\\_%'
            )
            SELECT count(*) FROM prefixes p
            WHERE NOT EXISTS (SELECT 1 FROM sys_i18n_entry e
                              WHERE e.namespace='module' AND e.locale='{loc}' AND e.entity_key=p.p)
        """) or "0")
        check(f"{loc} 全部模块前缀有标签", missing_modules == 0, missing_modules)

    col_keys = js_dict_keys(mig, "x")  # 迁移不是 JS 字典；改用 SQL 检查
    seed_keys = re.findall(r"VALUES \('column', '([^']+)'", open(mig, encoding="utf-8").read())
    unique_col_keys = sorted(set(seed_keys))
    check("088 高频列 key 数 115", len(unique_col_keys) == 115, len(unique_col_keys))
    per_loc = int(psql(f"""
        SELECT count(DISTINCT entity_key) FROM sys_i18n_entry
        WHERE namespace='column' AND entity_key IN ({','.join("'" + k + "'" for k in unique_col_keys)})
          AND locale='zh-CN'
    """) or "0")
    check("088 高频列 zh 词条齐全", per_loc == len(unique_col_keys), per_loc)
    for loc in LOCALES[1:]:
        cnt = int(psql(f"""
            SELECT count(DISTINCT entity_key) FROM sys_i18n_entry
            WHERE namespace='column' AND entity_key IN ({','.join("'" + k + "'" for k in unique_col_keys)})
              AND locale='{loc}'
        """) or "0")
        check(f"088 高频列 {loc} 词条齐全", cnt == len(unique_col_keys), cnt)

    total_slots = int(psql("""
        SELECT count(*) FROM information_schema.columns c
        LEFT JOIN sys_i18n_entry e ON e.namespace='column' AND e.locale='zh-CN' AND e.entity_key=c.column_name
        WHERE c.table_schema='public' AND e.entity_key IS NOT NULL
    """) or "0")
    check("列词条覆盖字段数 >= 6800", total_slots >= 6800, total_slots)

    # 2) 元数据 API 六语言
    st, body = call("/api/v1/meta/tables?lang=zh-CN", token=tok)
    items = (body.get("data") or []) if st == 200 else []
    check("meta/tables zh 200 且有 678 表", st == 200 and len(items) == 678, (st, len(items)))
    check("meta/tables 无未翻译表名", all(i.get("label") and i["label"] != i["table"] for i in items), [i for i in items if i.get("label") == i.get("table")][:3])

    st, body = call("/api/v1/meta/tables?lang=en-US", token=tok)
    en_items = {i["table"]: i for i in ((body.get("data") or []) if st == 200 else [])}
    check("rpt 模块 en 标签为 Report", en_items.get("rpt_definition", {}).get("moduleLabel") == "Report", en_items.get("rpt_definition"))
    check("ext 模块 en 标签为 Extension", en_items.get("ext_event_delivery", {}).get("moduleLabel") == "Extension", en_items.get("ext_event_delivery"))
    check("ext_event_delivery en 标签已翻译", en_items.get("ext_event_delivery", {}).get("label") == "Extension Event Delivery", en_items.get("ext_event_delivery"))

    labels = {}
    for loc in LOCALES:
        st, body = call("/api/v1/meta/tables/ext_event_delivery?lang=" + urllib.parse.quote(loc), token=tok)
        d = body.get("data") or {}
        labels[loc] = d.get("label")
        cols = {c["name"]: c["label"] for c in d.get("columns") or []}
        check(f"ext_event_delivery {loc} 列 tenant_id 有本地化标签",
              st == 200 and cols.get("tenant_id") and cols.get("tenant_id") != "tenant_id", cols.get("tenant_id"))
    check("表标签六语言两两不同", len(set(labels.values())) == 6, labels)
    check("ur-PK 表标签为乌尔都语", labels.get("ur-PK") == "ایکسٹینشن ایونٹ ڈیلیوری", labels.get("ur-PK"))
    check("bn-BD 表标签为孟加拉语", labels.get("bn-BD") == "এক্সটেনশন ইভেন্ট ডেলিভারি", labels.get("bn-BD"))

    st, body = call("/api/v1/meta/tables/pu_purchase_order?lang=fr-FR", token=tok)
    d = body.get("data") or {}
    cols = {c["name"]: c["label"] for c in d.get("columns") or []}
    check("既有表 fr 标签保持 Commandes d'achat", st == 200 and d.get("label") == "Commandes d'achat", d.get("label"))
    check("pu_purchase_order fr 列 tenant_id 已本地化", cols.get("tenant_id") == "ID locataire", cols.get("tenant_id"))

    # 3) 前端源码静态检查
    tables_js = open(os.path.join(APP, "tables.js"), encoding="utf-8").read()
    ai_js = open(os.path.join(APP, "ai.js"), encoding="utf-8").read()
    special_js = open(os.path.join(APP, "special.js"), encoding="utf-8").read()
    i18n_js = open(os.path.join(APP, "i18n.js"), encoding="utf-8").read()

    check("tables.js 已实现详情弹窗", "openDetailModal" in tables_js and 'data-act="detail"' in tables_js)
    check("tables.js 已实现列搜索/全选/清空", all(k in tables_js for k in ("col-search", "col-select-all", "col-clear-all")))
    check("tables.js 按 udt 渲染 date/datetime/number/json 控件",
          'type="date"' in tables_js and 'type="datetime-local"' in tables_js and 'type="number"' in tables_js and "isJsonColumn" in tables_js)
    check("tables.js 表单内错误提示使用独立 key", "tblNoWritableColumns" in tables_js and "noPrimaryKey" not in tables_js.split("function openRecordModal")[1].split("function openColumnsModal")[0])
    check("CSV 表头保留原始列名", "csvCell(c.name)" in tables_js)

    table_keys = js_dict_keys(os.path.join(APP, "tables.js"), "TABLE_TEXTS")
    used_t_keys = set(re.findall(r'\bt\("([A-Za-z0-9_]+)"', tables_js))
    i18n_keys = set(re.findall(r"^\s{6}([A-Za-z0-9_]+):\s*\"", re.search(r"zh:\s*\{(.*?)\n    \},", i18n_js, re.S).group(1), re.M))
    missing_t = sorted(k for k in used_t_keys if k not in table_keys and k not in i18n_keys)
    check("tables.js 所有 t() key 已定义", not missing_t, missing_t)

    ai_keys = js_dict_keys(os.path.join(APP, "ai.js"), "AI_TEXTS")
    used_ai = set(re.findall(r'\bt\("([A-Za-z0-9_]+)"', ai_js))
    missing_ai = sorted(k for k in used_ai if k not in ai_keys)
    check("ai.js 所有 t() key 已定义", not missing_ai, missing_ai)
    check("ai.js 已接入六语言扩展", "i18n.extend(dict)" in ai_js and "AI_TEXTS" in ai_js)

    sp_keys = js_dict_keys(os.path.join(APP, "special.js"), "SP_TEXTS")
    used_st = set(re.findall(r'\bst\("([A-Za-z0-9_]+)"', special_js))
    existing_common = {"cancel", "search", "reset", "detail", "close"}
    missing_st = sorted(k for k in used_st if k not in sp_keys and k not in existing_common)
    check("special.js 所有 st() key 已定义", not missing_st, missing_st)
    check("special.js 已接入六语言扩展", "i18n.extend(dict)" in special_js and "SP_TEXTS" in special_js)
    for key in ["spAiFlowTitle", "spWfTitle", "spReportTitle", "spSnTitle", "spSysTitle"]:
        check(f"special.js 含关键 key {key}", key in sp_keys)

    # 4) 六语言数组元素数量检查
    def check_dict_arrays(src, var_name, label):
        block = re.search(var_name + r"\s*=\s*\{(.*?)\n  \};", src, re.S).group(1)
        rows = re.findall(r"^\s{4}([A-Za-z0-9_]+):\s*\[(.*?)\],?\s*$", block, re.M)
        bad = []
        for key, rhs in rows:
            try:
                arr = json.loads("[" + rhs + "]")
            except Exception:
                bad.append((key, "parse"))
                continue
            if len(arr) != 6 or any(not str(x).strip() for x in arr):
                bad.append((key, len(arr)))
        check(f"{label} 所有词条为 6 语言非空数组", not bad, bad[:5])

    check_dict_arrays(tables_js, "TABLE_TEXTS", "tables.js")
    check_dict_arrays(ai_js, "AI_TEXTS", "ai.js")
    check_dict_arrays(special_js, "SP_TEXTS", "special.js")

    print(f"\nPHASE184 RESULT: {P} passed / {F} failed")
    return 0 if F == 0 else 1


if __name__ == "__main__":
    sys.exit(main())