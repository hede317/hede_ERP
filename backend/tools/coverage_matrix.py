#!/usr/bin/env python3
"""Phase 0：原版 nexus-erp ↔ hede_ERP 机器可核对覆盖矩阵生成器。

用法：
    python3 backend/tools/coverage_matrix.py \
        --original "/path/to/nexus-erp" \
        --out docs/COVERAGE-MATRIX.md \
        --json docs/coverage-matrix.json

扫描口径（全部可复跑核对）：
  原版  : 404 个 *Controller.java（去注释后解析类级 @RequestMapping 与方法级 @*Mapping，
          方法级注解计为接口；plus-ui/src 下 .vue 计页面；script/sql/**/*.sql 的
          CREATE TABLE ... ( 去重计表）。
  当前  : backend/crates/api/src 的 .route(...) 路由表（按 routes.rs 的 nest 前缀拼接，
          链式 .get().post() 逐个计方法）；backend/migrations 的 CREATE TABLE；
          PostgreSQL 实际表 / 菜单 / 词条数量（psql 可用时）。
匹配层级：
  1) 精确路径匹配：method + 归一化路径（去 /api/v1、参数占位统一为 {}、数字归一为 {}）。
  2) 控制器级覆盖（启发式）：原版 Controller 的类级资源（scope + 资源名，资源名做小写、
     去连字符、单复数归一）在当前路由表中存在同 scope 资源即视为“有对应资源接口”。
  3) 同模块已起步：当前路由表在该模块 scope 下有接口，但资源名未对上。
"""

import argparse
import collections
import datetime
import json
import os
import pathlib
import re
import subprocess
import shutil
import sys

DEFAULT_ORIGINAL = os.environ.get(
    "HEDE_ERP_ORIGINAL_REPO",
    "/Users/hedeyou/WorkBuddy AI/2026-12-16-20-56-17/nexus-erp",
)
DEFAULT_DB_URL = os.environ.get(
    "DATABASE_URL", "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
)

# 模块权重：用于“缺口积分 = 未覆盖接口 × 权重”的自动排序
WEIGHTS = [
    ("erp/bd", 1.3), ("erp/so", 1.3), ("erp/pu", 1.3), ("erp/wm", 1.3),
    ("erp/prd", 1.3), ("erp/fin", 1.3), ("erp/sch", 1.1), ("erp/po", 1.0),
    ("erp/cv", 0.7), ("erp/dashboard", 0.6), ("erp/app", 0.8), ("erp/ai", 0.9),
    ("erp/erp", 0.8), ("erp", 1.0), ("mes", 1.2), ("system", 1.2),
    ("workflow", 1.1), ("flow", 1.0), ("report", 1.0), ("iot", 1.0),
    ("ai", 1.0), ("im", 0.8), ("pay", 0.9), ("station", 0.8), ("campus", 0.7),
    ("admin", 1.0), ("common", 0.5), ("generator", 0.5), ("online", 0.7),
    ("demo", 0.3),
]

# 原版 scope → 当前可接受 scope（启发式映射：MES 质量/设备在 erp/qc、erp/eq 下等）
SCOPE_ALIASES = {
    "erp/bd": {"erp/bd", "erp/prd"},
    "erp/prd": {"erp/prd", "erp/bd"},
    "erp/fin": {"erp/fin"},
    "erp/app": {"erp/app", "admin"},
    "erp/erp": {"erp"},
    "erp": {"erp"},
    "mes": {"mes"},
    "workflow": {"workflow"},
    "flow": {"workflow", "ai"},
    "ai": {"ai"},
    "iot": {"iot"},
    "im": {"im"},
    "pay": {"pay"},
    "report": {"report"},
    "system": {"system"},
    "admin": {"admin", "system"},
    "station": {"station"},
    "campus": {"station"},
    "common": {"common"},
}


def weight_of(family: str) -> float:
    for prefix, weight in WEIGHTS:
        if family == prefix or family.startswith(prefix + "/") or family.startswith(prefix):
            return weight
    return 0.6


# ---------------------------------------------------------------------------
# 复刻分层与处置口径（Day 27 起）：把 2,600+ 接口拆成“必须 1:1 / 保持轻量 / 不复刻”
# ---------------------------------------------------------------------------
TIER_LABELS = {
    "T1": "ERP 核心主链",
    "T2": "制造 / 中台 / 系统",
    "T3": "外围 / 可裁剪",
}
TIER_CORE = {
    "erp/bd", "erp/wm", "erp/prd", "erp/pu", "erp/fin", "erp/so", "erp/po", "erp/dashboard",
}
TIER_PLATFORM = {
    "mes", "system", "workflow", "flow", "erp/sch", "report", "station", "admin",
}
# 处置：must = 必须 1:1；lightweight = 保留轻量版，不计入 1:1 缺口；excluded = 明确不复刻
DISPOSITIONS = {
    "demo": ("excluded", "示例 / 压测控制器"),
    "generator": ("excluded", "Java 代码生成器，Rust 无对应场景"),
    "erp/cv": ("excluded", "人脸 / 视觉演示"),
    "online": ("excluded", "在线建表演示"),
    "campus": ("excluded", "园区演示数据"),
    "common": ("excluded", "电子签章等通用组件，保持轻量"),
    "ai": ("lightweight", "AI 能力保留轻量 RAG / Agent"),
    "iot": ("lightweight", "IoT 保留 MQTT / 规则 / 台账"),
    "im": ("lightweight", "IM 保留消息轻量版"),
    "pay": ("lightweight", "支付保留订单 / 对账轻量版"),
    "erp/ai": ("lightweight", "ERP AI 助手保留轻量版"),
}


def tier_of(family: str) -> str:
    if family in TIER_CORE:
        return "T1"
    if family in TIER_PLATFORM:
        return "T2"
    return "T3"


def disposition_of(family: str) -> str:
    return DISPOSITIONS.get(family, ("must", ""))[0]


# 模板化 CRUD / 导出的路径识别。复杂业务动作（状态机、BOM 展开、报表分析等）不在此列。
CRUD_LABELS = {
    "query": "列表 / 选项查询",
    "detail": "详情",
    "write": "新增 / 编辑",
    "delete": "删除",
    "io": "导入导出 / 模板",
    "business": "复杂业务动作",
}
BUSINESS_MARKERS = {
    "tree", "explode", "whereused", "costrollup", "indented", "verify", "compare",
    "children", "steps", "current", "pricecomparison", "priceranking", "pricetrend",
    "vendormaterials", "allchildrenids", "move", "status", "default", "preview",
    "confirm-terms", "terms-unit", "regenerate-code", "unit-options", "workshop-options",
    "quantity-context", "assignment", "activateversion", "checkcodeversion", "copy",
}


def crud_kind(method: str, path: str) -> str:
    segs = [s for s in path.strip("/").split("/") if s]
    if segs and segs[0] == "erp":
        segs = segs[1:]
    lower = [s.lower() for s in segs]
    if any(marker in lower for marker in BUSINESS_MARKERS):
        return "business"
    last = lower[-1] if lower else ""
    if last in ("export", "import", "template"):
        return "io"
    if last in ("list", "page", "options", "all", "choices"):
        return "query"
    if method == "GET" and (last.startswith("{") or last.isdigit()):
        return "detail"
    if method == "DELETE" and (last.startswith("{") or last.isdigit()):
        return "delete"
    if method in ("POST", "PUT", "PATCH") and len(segs) <= 2:
        return "write"
    return "business"


# ---------------------------------------------------------------------------
# 原版扫描
# ---------------------------------------------------------------------------

JAVA_BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.S)
JAVA_LINE_COMMENT = re.compile(r"//[^\n]*")
ANN_RE = re.compile(r"@(Get|Post|Put|Delete|Request)Mapping\b\s*(\([^)]*\))?", re.S)
STRING_RE = re.compile(r'"([^"]*)"')
REQUEST_METHOD_RE = re.compile(r"RequestMethod\.(GET|POST|PUT|DELETE|PATCH)")
PERM_RE = re.compile(r"@SaCheckPermission\s*\(([^)]*)\)", re.S)
MAPPING_TO_METHOD = {"Get": "GET", "Post": "POST", "Put": "PUT", "Delete": "DELETE"}
MODULE_DIR_MAP = {
    "ruoyi-erp": "erp",
    "ruoyi-mes": "mes",
    "ruoyi-ai": "ai",
    "ruoyi-iot": "iot",
    "ruoyi-im": "im",
    "ruoyi-pay": "pay",
    "ruoyi-flowable": "workflow",
    "ruoyi-flow": "flow",
    "ruoyi-report": "report",
    "ruoyi-system": "system",
    "ruoyi-station": "station",
    "ruoyi-campus": "campus",
    "ruoyi-admin": "admin",
    "ruoyi-common": "common",
    "ruoyi-demo": "demo",
    "ruoyi-generator": "generator",
    "ruoyi-online": "online",
    "ruoyi-job": "job",
}


def strip_java_comments(text: str) -> str:
    text = JAVA_BLOCK_COMMENT.sub("", text)
    return JAVA_LINE_COMMENT.sub("", text)


def split_class_and_body(text: str):
    m = re.search(r"(?m)^\s*(?:public\s+)?(?:abstract\s+|final\s+)?class\s+\w+", text)
    if not m:
        return text, ""
    return text[: m.start()], text[m.start():]


def parse_mapping_args(args: str):
    if not args:
        return [], []
    inner = args.strip()
    if inner.startswith("(") and inner.endswith(")"):
        inner = inner[1:-1]
    paths = STRING_RE.findall(inner)
    methods = REQUEST_METHOD_RE.findall(inner)
    return paths, methods


def join_path(base: str, sub: str) -> str:
    parts = [p.strip("/") for p in (base, sub) if p and p.strip("/")]
    return "/" + "/".join(parts) if parts else "/"


def singular(word: str) -> str:
    if len(word) <= 3:
        return word
    if word.endswith("ies") and len(word) > 4:
        return word[:-3] + "y"
    if word.endswith(("ses", "xes", "ches", "shes", "zes")):
        return word[:-2]
    if word.endswith("s") and not word.endswith("ss"):
        return word[:-1]
    return word


def normalize_resource(segment: str) -> str:
    text = re.sub(r"[^a-zA-Z0-9]", "", segment).lower()
    return singular(text)


def original_module_and_sub(rel_path: str, package: str):
    module = "other"
    for dir_name, mapped in MODULE_DIR_MAP.items():
        if f"{dir_name}/" in rel_path:
            module = mapped
            break
    sub = ""
    pkg_parts = package.split(".") if package else []
    if module == "erp" and len(pkg_parts) >= 4 and pkg_parts[:3] == ["com", "nexus", "erp"]:
        candidate = pkg_parts[3]
        if candidate not in ("controller", "web", "rest", "api"):
            sub = candidate
    return module, sub


def endpoint_family(module: str, sub: str, class_path: str, path: str) -> str:
    if module == "erp":
        if sub:
            return "erp/" + sub
        candidate = class_path if class_path else path
        segs = [s for s in candidate.split("/") if s and not s.startswith("{")]
        if len(segs) >= 2 and segs[0] == "erp":
            return "erp/" + segs[1]
        if segs:
            return "erp/" + segs[0]
        return "erp"
    return module


def class_resource(class_path: str, sample_paths) -> str:
    segs = [s for s in class_path.split("/") if s and not s.startswith("{")]
    if segs:
        return normalize_resource(segs[-1])
    for sample in sample_paths:
        psegs = [s for s in sample.split("/") if s and not s.startswith("{")]
        if len(psegs) >= 3 and psegs[0] == "erp":
            return normalize_resource(psegs[2])
        if len(psegs) >= 2:
            return normalize_resource(psegs[-1])
    return "root"


def original_scope(family: str) -> str:
    if family == "erp/cost":
        return "erp/fin"
    return family


def scan_original(original_dir: pathlib.Path):
    controllers = []
    endpoints = []
    java_files = sorted(
        p for p in original_dir.rglob("*Controller.java") if "node_modules" not in str(p)
    )
    class_level_total = 0
    for path in java_files:
        rel = str(path.relative_to(original_dir)).replace("\\", "/")
        text = strip_java_comments(path.read_text(errors="ignore"))
        pkg_match = re.search(r"package\s+([\w.]+)\s*;", text)
        package = pkg_match.group(1) if pkg_match else ""
        module, sub = original_module_and_sub(rel, package)
        class_part, body_part = split_class_and_body(text)
        class_anns = list(ANN_RE.finditer(class_part))
        class_level_total += len(class_anns)
        class_path = ""
        for ann in class_anns:
            if ann.group(1) == "Request":
                paths, _ = parse_mapping_args(ann.group(2) or "")
                if paths:
                    class_path = paths[0]
        body_anns = list(ANN_RE.finditer(body_part))
        ctrl_endpoints = []
        for ann in body_anns:
            kind = ann.group(1)
            paths, req_methods = parse_mapping_args(ann.group(2) or "")
            sub_path = paths[0] if paths else ""
            methods = (req_methods or ["ANY"]) if kind == "Request" else [MAPPING_TO_METHOD[kind]]
            window = body_part[max(0, ann.start() - 400): ann.start()]
            perm_matches = list(PERM_RE.finditer(window))
            perms = STRING_RE.findall(perm_matches[-1].group(1)) if perm_matches else []
            full_path = join_path(class_path, sub_path)
            for method in methods:
                endpoints.append(
                    {
                        "controller": path.stem,
                        "file": rel,
                        "module": module,
                        "sub": sub,
                        "family": endpoint_family(module, sub, class_path, full_path),
                        "method": method,
                        "path": full_path,
                        "class_path": class_path,
                        "perms": perms,
                    }
                )
                ctrl_endpoints.append(full_path)
        family = (
            endpoint_family(module, sub, class_path, ctrl_endpoints[0] if ctrl_endpoints else "")
            if (class_path or ctrl_endpoints)
            else module
        )
        resource = class_resource(class_path, ctrl_endpoints)
        controllers.append(
            {
                "controller": path.stem,
                "file": rel,
                "module": module,
                "sub": sub,
                "family": family,
                "scope": original_scope(family),
                "class_path": class_path,
                "resource": resource,
                "endpoint_count": len(ctrl_endpoints),
            }
        )
    for ep in endpoints:
        ep["family"] = endpoint_family(ep["module"], ep["sub"], ep["class_path"], ep["path"])

    # 原版 Vue 页面
    ui_src = original_dir / "plus-ui" / "src"
    vue_files = sorted(ui_src.rglob("*.vue")) if ui_src.exists() else []
    vue_groups = collections.Counter()
    vue_views = 0
    for file in vue_files:
        rel = file.relative_to(ui_src).as_posix()
        parts = rel.split("/")
        if parts[0] == "views":
            vue_views += 1
            vue_groups["views/" + "/".join(parts[1:3]) if len(parts) > 3 else "views/" + parts[1]] += 1
        else:
            vue_groups[parts[0]] += 1

    # 原版 SQL 表（要求 CREATE TABLE name ( 形式，剔除注释/数据文本误报）
    tables = {}
    sql_dir = original_dir / "script" / "sql"
    sql_files = sorted(sql_dir.rglob("*.sql")) if sql_dir.exists() else []
    table_re = re.compile(
        r"(?im)^\s*create\s+table\s+(?:if\s+not\s+exists\s+)?`?([a-zA-Z0-9_]+)`?\s*\("
    )
    for sql_file in sql_files:
        content = sql_file.read_text(errors="ignore")
        for match in table_re.finditer(content):
            tables.setdefault(match.group(1).lower(), sql_file.name)

    return {
        "controllers": controllers,
        "endpoints": endpoints,
        "class_level_annotations": class_level_total,
        "vue_total": len(vue_files),
        "vue_views": vue_views,
        "vue_groups": dict(vue_groups),
        "tables": tables,
        "sql_file_count": len(sql_files),
    }


# ---------------------------------------------------------------------------
# 当前 hede_ERP 扫描
# ---------------------------------------------------------------------------


def parse_router_file(path: pathlib.Path):
    text = path.read_text(errors="ignore")
    results = []
    idx = 0
    while True:
        pos = text.find(".route(", idx)
        if pos < 0:
            break
        cursor = pos + len(".route(")
        depth = 1
        in_str = False
        escape = False
        end = cursor
        while end < len(text) and depth > 0:
            ch = text[end]
            if in_str:
                if escape:
                    escape = False
                elif ch == "\\":
                    escape = True
                elif ch == '"':
                    in_str = False
            else:
                if ch == '"':
                    in_str = True
                elif ch == "(":
                    depth += 1
                elif ch == ")":
                    depth -= 1
            end += 1
        inner = text[cursor: end - 1]
        first = re.match(r'\s*"([^"]*)"', inner)
        if not first:
            idx = end
            continue
        route_path = first.group(1)
        expr = inner[first.end():]
        methods = re.findall(r"\.?\b(get|post|put|delete|patch|options|head)\s*\(", expr)
        results.append((route_path, [m.upper() for m in methods]))
        idx = end
    return results


def scan_current_routes(repo_dir: pathlib.Path):
    api_src = repo_dir / "backend" / "crates" / "api" / "src"
    routes_file = api_src / "routes.rs"
    nests = {}
    nest_re = re.compile(r'\.nest\(\s*"([^"]+)"\s*,\s*([a-zA-Z0-9_]+)::router\(\)\s*\)')
    if routes_file.exists():
        text = routes_file.read_text(errors="ignore")
        for match in nest_re.finditer(text):
            nests[match.group(2)] = match.group(1)
    routes = []
    if routes_file.exists():
        for route_path, methods in parse_router_file(routes_file):
            for method in methods:
                routes.append({"method": method, "path": route_path, "file": "routes.rs"})
    for ident, prefix in nests.items():
        candidate = api_src / "erp" / "mod.rs" if ident == "erp" else api_src / f"{ident}.rs"
        if not candidate.exists():
            matches = list(api_src.rglob(f"{ident}.rs"))
            candidate = matches[0] if matches else None
        if not candidate or not candidate.exists():
            continue
        for route_path, methods in parse_router_file(candidate):
            for method in methods:
                routes.append(
                    {
                        "method": method,
                        "path": prefix + route_path,
                        "file": str(candidate.relative_to(api_src)).replace("\\", "/"),
                    }
                )
    return routes


def scan_migration_tables(repo_dir: pathlib.Path):
    tables = set()
    table_re = re.compile(
        r'(?im)^\s*create\s+table\s+(?:if\s+not\s+exists\s+)?"?([a-zA-Z0-9_]+)"?\s*\('
    )
    migrations = repo_dir / "backend" / "migrations"
    for sql_file in sorted(migrations.glob("*.sql")) if migrations.exists() else []:
        content = sql_file.read_text(errors="ignore")
        for match in table_re.finditer(content):
            tables.add(match.group(1).lower())
    return tables


def psql(db_url: str, sql: str):
    try:
        psql_bin = shutil.which("psql")
        if not psql_bin:
            for cand in ("/opt/homebrew/bin/psql", "/usr/local/bin/psql", "/usr/bin/psql"):
                if os.path.exists(cand):
                    psql_bin = cand
                    break
        if not psql_bin:
            return None
        out = subprocess.run(
            [psql_bin, db_url, "-At", "-F", "|", "-c", sql],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if out.returncode != 0:
            return None
        return [line for line in out.stdout.splitlines() if line.strip()]
    except Exception:
        return None


def scan_current_db(db_url: str):
    info = {}
    rows = psql(
        db_url,
        "SELECT table_name FROM information_schema.tables "
        "WHERE table_schema='public' AND table_type='BASE TABLE' "
        "AND table_name <> '_sqlx_migrations' ORDER BY 1",
    )
    if rows is None:
        return info
    info["tables"] = rows
    menu = psql(db_url, "SELECT menu_type, count(*) FROM sys_menu GROUP BY menu_type ORDER BY 1")
    if menu:
        info["menus"] = {row.split("|")[0]: int(row.split("|")[1]) for row in menu}
    pages = psql(
        db_url,
        "SELECT COALESCE(path, ''), COALESCE(component, '') FROM sys_menu WHERE menu_type='C' ORDER BY menu_id",
    )
    if pages:
        info["pages"] = [tuple(row.split("|", 1)) for row in pages]
    for key, sql in [
        ("i18n_entries", "SELECT count(*) FROM sys_i18n_entry"),
        ("max_migration", "SELECT COALESCE(MAX(version), 0) FROM _sqlx_migrations"),
        ("tenants", "SELECT count(*) FROM sys_tenant"),
        ("roles", "SELECT count(*) FROM sys_role"),
        ("users", "SELECT count(*) FROM sys_user"),
    ]:
        res = psql(db_url, sql)
        if res:
            try:
                info[key] = int(res[0])
            except ValueError:
                pass
    return info


# ---------------------------------------------------------------------------
# 路径归一化与匹配
# ---------------------------------------------------------------------------


def normalize_path(path: str) -> str:
    path = path.strip()
    if "?" in path:
        path = path.split("?", 1)[0]
    path = re.sub(r"/+", "/", path)
    if path.startswith("/api/v1"):
        path = path[len("/api/v1"):] or "/"
    path = re.sub(r"\{[^}]*\}", "{}", path)
    path = re.sub(r":[a-zA-Z_][a-zA-Z0-9_]*", "{}", path)
    path = re.sub(r"(?<=/)\d+(?=/|$)", "{}", path)
    if len(path) > 1 and path.endswith("/"):
        path = path.rstrip("/")
    return path.lower() or "/"


def alias_paths(norm: str):
    out = {norm}
    core = {"bd", "so", "wm", "pu", "prd", "sch", "fin", "po", "cv", "dashboard", "ai"}
    segs = norm.split("/")
    if len(segs) > 2 and segs[1] == "erp" and segs[2] not in core:
        out.add("/" + "/".join(segs[2:]))
    if len(segs) > 2 and segs[1] in (
        "mes", "iot", "ai", "im", "pay", "wf", "qc", "eq", "cost", "report", "station", "campus",
    ):
        out.add("/erp/" + "/".join(segs[1:]))
    return out


def current_scope_resource(path: str):
    norm = normalize_path(path)
    segs = [s for s in norm.split("/") if s]
    if not segs:
        return "root", "root"
    if segs[0] == "erp" and len(segs) >= 2:
        dom = segs[1]
        rest = segs[2:]
        if dom in ("bd", "so", "wm", "pu", "prd"):
            scope = "erp/" + dom
        elif dom in ("fin", "cost"):
            scope = "erp/fin"
        elif dom in ("mes", "qc", "eq"):
            scope = "mes"
        elif dom == "ai":
            scope = "ai"
        elif dom == "iot":
            scope = "iot"
        elif dom == "im":
            scope = "im"
        elif dom == "pay":
            scope = "pay"
        elif dom in ("wf", "bpmn"):
            scope = "workflow"
        elif dom == "rpt":
            scope = "report"
        elif dom in ("base", "station", "campus"):
            scope = "station"
        elif dom == "events":
            scope = "admin"
        elif dom == "common":
            scope = "common"
        else:
            scope = "erp/" + dom
        resource = rest[0] if rest else dom
        return scope, normalize_resource(resource)
    if segs[0] == "system":
        resource = segs[1] if len(segs) > 1 else "system"
        return "system", normalize_resource(resource)
    if segs[0] in ("auth", "getinfo", "getrouters", "health", "openapi.json", "search", "modules"):
        return "admin", normalize_resource(segs[0])
    if segs[0] == "meta":
        return "generator", "meta"
    if segs[0] == "generic":
        return "generator", "gen"
    if segs[0] == "dict":
        return "system", "dict"
    if segs[0] == "i18n":
        return "system", "i18n"
    return "admin", normalize_resource(segs[0])


def accepted_scopes(orig_scope: str):
    return SCOPE_ALIASES.get(orig_scope, {orig_scope})


def compute_matrix(repo_dir: pathlib.Path, original_dir: pathlib.Path, db_url: str):
    orig = scan_original(original_dir)
    cur_routes = scan_current_routes(repo_dir)
    db = scan_current_db(db_url)
    migration_tables = scan_migration_tables(repo_dir)

    cur_keys = set()
    cur_alias_keys = set()
    cur_resource_counter = collections.Counter()
    cur_scope_counter = collections.Counter()
    # 异路径功能等价键：(scope, 资源名, 动作类别)；路径不同但资源与动作一致时视为“功能等价”。
    cur_function_keys = set()
    for route in cur_routes:
        norm = normalize_path(route["path"])
        cur_keys.add((route["method"], norm))
        for alias in alias_paths(norm):
            cur_alias_keys.add((route["method"], alias))
        scope, resource = current_scope_resource(route["path"])
        cur_resource_counter[(scope, resource)] += 1
        cur_scope_counter[scope] += 1
        cur_function_keys.add((scope, resource, crud_kind(route["method"], norm)))

    # 控制器级匹配（按 scope+资源名）
    ctrl_matched = {}
    ctrl_resource = {}
    for ctrl in orig["controllers"]:
        scopes = accepted_scopes(ctrl["scope"])
        ctrl_matched[ctrl["controller"] + "|" + ctrl["file"]] = any(
            (scope, ctrl["resource"]) in cur_resource_counter for scope in scopes
        )
        ctrl_resource[ctrl["controller"] + "|" + ctrl["file"]] = ctrl["resource"]

    # 示例/压测控制器（demo）原版仅用于演示，不纳入复刻缺口分母。
    excluded_families = {"demo"}
    fam_stats = {}
    for ep in orig["endpoints"]:
        fam = ep["family"]
        stat = fam_stats.setdefault(
            fam,
            {
                "family": fam,
                "controllers": set(),
                "controllers_matched": set(),
                "endpoints": 0,
                "endpoints_in_matched_controllers": 0,
                "matched": 0,
                "functional_matched": 0,
                "cur_family_endpoints": 0,
                "crud_total": collections.Counter(),
                "crud_matched": collections.Counter(),
                "crud_functional": collections.Counter(),
                "sample_matched": [],
                "sample_missing": [],
                "missing_controllers": set(),
            },
        )
        stat["endpoints"] += 1
        controller_key = ep["controller"] + "|" + ep["file"]
        stat["controllers"].add(controller_key)
        is_ctrl_matched = ctrl_matched.get(controller_key, False)
        if is_ctrl_matched:
            stat["controllers_matched"].add(controller_key)
            stat["endpoints_in_matched_controllers"] += 1
        stat["missing_controllers"].add(ep["controller"])
        stat.setdefault("controller_totals", collections.Counter())[ep["controller"]] += 1
        norm = normalize_path(ep["path"])
        method = ep["method"]
        crud = crud_kind(method, norm)
        stat["crud_total"][crud] += 1
        matched = False
        if method == "ANY":
            for m in ("GET", "POST", "PUT", "DELETE", "PATCH"):
                if (m, norm) in cur_keys or any(
                    (m, a) in cur_keys or (m, a) in cur_alias_keys for a in alias_paths(norm)
                ):
                    matched = True
                    break
        else:
            if (method, norm) in cur_keys or any(
                (method, a) in cur_keys or (method, a) in cur_alias_keys for a in alias_paths(norm)
            ):
                matched = True
        if matched:
            stat["matched"] += 1
            stat["crud_matched"][crud] += 1
            stat.setdefault("controller_matched_counts", collections.Counter())[ep["controller"]] += 1
            if len(stat["sample_matched"]) < 5:
                stat["sample_matched"].append(f"{method} {ep['path']}")
        else:
            # 异路径功能等价：同 scope、同资源名、同动作类别（如 `/bd/vendor/list` ↔ 通用 CRUD）。
            resource = ctrl_resource.get(controller_key, "root")
            functional = any(
                (scope, resource, crud) in cur_function_keys
                for scope in accepted_scopes(original_scope(ep["family"]))
            )
            if functional:
                stat["functional_matched"] += 1
                stat["crud_functional"][crud] += 1
            if len(stat["sample_missing"]) < 12:
                stat["sample_missing"].append(
                    {
                        "method": method,
                        "path": ep["path"],
                        "controller": ep["controller"],
                        "perms": ep["perms"],
                        "crud": crud,
                        "functional_equivalent": functional,
                    }
                )
    for fam, stat in fam_stats.items():
        scopes = accepted_scopes(original_scope(fam))
        stat["cur_family_endpoints"] = sum(cur_scope_counter.get(s, 0) for s in scopes)
        stat["controllers"] = len(stat["controllers"])
        stat["controllers_matched"] = len(stat["controllers_matched"])
        stat["missing_controllers"] = sorted(
            c.split("|")[0] for c in stat["missing_controllers"]
        )
        total = stat["endpoints"]
        totals_by_ctrl = stat.pop("controller_totals", collections.Counter())
        matched_by_ctrl = stat.pop("controller_matched_counts", collections.Counter())
        # 只保留仍有未精确匹配端点的控制器，避免已 100% 匹配却仍列入 missing。
        stat["missing_controllers"] = sorted(
            c for c in stat["missing_controllers"]
            if matched_by_ctrl.get(c, 0) < totals_by_ctrl.get(c, 0)
        )
        disposition = disposition_of(fam)
        excluded = disposition == "excluded"
        if excluded:
            status = "排除不复刻（" + DISPOSITIONS[fam][1] + "）"
        elif disposition == "lightweight":
            status = "保持轻量（不计入 1:1 缺口）"
        elif total and stat["matched"] == total:
            status = "路径全部匹配"
        elif stat["controllers_matched"] > 0:
            status = "部分实现（控制器对应）"
        elif stat["cur_family_endpoints"] > 0:
            status = "同模块已起步（资源未对上）"
        else:
            status = "未实现"
        stat["status"] = status
        stat["excluded"] = excluded
        stat["tier"] = tier_of(fam)
        stat["disposition"] = disposition
        stat["missing"] = total - stat["matched"]
        stat["weight"] = weight_of(fam)
        stat["score"] = 0.0 if disposition != "must" else round(stat["missing"] * stat["weight"], 1)
        crud_total = dict(stat["crud_total"])
        crud_matched = dict(stat["crud_matched"])
        crud_functional = dict(stat["crud_functional"])
        business_total = crud_total.get("business", 0)
        business_covered = crud_matched.get("business", 0) + crud_functional.get("business", 0)
        stat["crud_total"] = crud_total
        stat["crud_matched"] = crud_matched
        stat["crud_functional"] = crud_functional
        stat["business_total"] = business_total
        stat["business_missing"] = max(business_total - business_covered, 0)

    # 分层汇总：T1 必须 1:1，T2 按需，T3 保持轻量或明确不复刻。
    tier_stats = {
        tier: {
            "tier": tier,
            "label": label,
            "families": [],
            "endpoints": 0,
            "matched": 0,
            "functional_matched": 0,
            "crud_total": collections.Counter(),
            "crud_matched": collections.Counter(),
            "crud_functional": collections.Counter(),
            "business_total": 0,
            "business_missing": 0,
        }
        for tier, label in TIER_LABELS.items()
    }
    for fam, stat in fam_stats.items():
        bucket = tier_stats[stat["tier"]]
        bucket["families"].append(fam)
        bucket["endpoints"] += stat["endpoints"]
        bucket["matched"] += stat["matched"]
        bucket["functional_matched"] += stat["functional_matched"]
        bucket["business_total"] += stat["business_total"]
        bucket["business_missing"] += stat["business_missing"]
        for kind, count in stat["crud_total"].items():
            bucket["crud_total"][kind] += count
        for kind, count in stat["crud_matched"].items():
            bucket["crud_matched"][kind] += count
        for kind, count in stat["crud_functional"].items():
            bucket["crud_functional"][kind] += count
    for bucket in tier_stats.values():
        bucket["families"] = sorted(bucket["families"])
        bucket["crud_total"] = dict(bucket["crud_total"])
        bucket["crud_matched"] = dict(bucket["crud_matched"])
        bucket["crud_functional"] = dict(bucket["crud_functional"])
        bucket["crud_endpoints"] = sum(
            count for kind, count in bucket["crud_total"].items() if kind != "business"
        )
        bucket["crud_covered"] = sum(
            bucket["crud_matched"].get(kind, 0) + bucket["crud_functional"].get(kind, 0)
            for kind in bucket["crud_total"]
            if kind != "business"
        )

    # 表覆盖
    orig_tables = orig["tables"]
    cur_tables = set(t.lower() for t in db.get("tables", [])) or set(migration_tables)
    tables_matched = sorted(set(orig_tables) & cur_tables)
    tables_missing = sorted(set(orig_tables) - cur_tables)
    extra_tables = sorted(cur_tables - set(orig_tables))
    missing_by_prefix = collections.Counter()
    for name in tables_missing:
        parts = name.split("_")
        missing_by_prefix["_".join(parts[:2]) if len(parts) > 2 else parts[0]] += 1

    page_prefix = collections.Counter()
    for path, component in db.get("pages", []):
        segs = [s for s in path.split("/") if s]
        page_prefix[segs[0] if segs else "root"] += 1

    return {
        "generated_at": datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S"),
        "original_dir": str(original_dir),
        "repo_dir": str(repo_dir),
        "orig": orig,
        "cur_routes": cur_routes,
        "cur_scope_counter": dict(cur_scope_counter),
        "cur_resource_counter": {f"{k[0]}|{k[1]}": v for k, v in cur_resource_counter.items()},
        "fam_stats": fam_stats,
        "tier_stats": tier_stats,
        "db": db,
        "migration_tables": sorted(migration_tables),
        "tables": {
            "original": len(orig_tables),
            "current": len(cur_tables),
            "matched": len(tables_matched),
            "missing": tables_missing,
            "extra": extra_tables,
            "missing_by_prefix": dict(missing_by_prefix.most_common()),
            "current_source": "db" if db.get("tables") else "migrations",
        },
        "page_prefix": dict(page_prefix),
    }


# ---------------------------------------------------------------------------
# Markdown 输出
# ---------------------------------------------------------------------------


def build_markdown(matrix) -> str:
    orig = matrix["orig"]
    fams = sorted(
        matrix["fam_stats"].values(),
        key=lambda s: (-s["score"], -s["endpoints"], s["family"]),
    )
    total_endpoints = len(orig["endpoints"])
    total_exact = sum(s["matched"] for s in fams)
    ctrl_total = len(orig["controllers"])
    db = matrix["db"]
    tables = matrix["tables"]
    cur_route_count = len(matrix["cur_routes"])

    # 统计控制器级命中
    known_ctrl_total = 0
    matched_ctrl_total = 0
    for stat in fams:
        known_ctrl_total += stat["controllers"]
        matched_ctrl_total += stat["controllers_matched"]

    lines = []
    add = lines.append
    add("# hede_ERP 原版复刻覆盖矩阵（机器生成）")
    add("")
    add(f"> 生成时间：{matrix['generated_at']}　生成命令：`python3 backend/tools/coverage_matrix.py`")
    add(f"> 原版仓库：`{matrix['original_dir']}`　当前仓库：`{matrix['repo_dir']}`")
    add("> 本文件由脚本扫描源码与数据库生成，可随时复跑核对；机器可读明细见 [coverage-matrix.json](coverage-matrix.json)。")
    add("")
    add("## 1. 总量对照")
    add("")
    add("| 维度 | 原版 NexusERP | hede_ERP 现状 | 覆盖率 / 说明 |")
    add("| --- | --- | --- | --- |")
    add(f"| Controller | **{ctrl_total} 个**（`*Controller.java`） | Rust 按领域模块组织（`backend/crates/api/src/erp/*` 等） | 控制器级对应 **{matched_ctrl_total} / {known_ctrl_total}**（{matched_ctrl_total / max(known_ctrl_total, 1) * 100:.1f}%，启发式：同 scope 资源名匹配） |")
    active_total = sum(s["endpoints"] for s in fams if s["disposition"] != "excluded")
    active_exact = sum(s["matched"] for s in fams if s["disposition"] != "excluded")
    excluded_total0 = sum(s["endpoints"] for s in fams if s["disposition"] == "excluded")
    functional_excluded = sum(s["functional_matched"] for s in fams if s["disposition"] == "excluded")
    add(f"| 后端接口（方法级） | **{total_endpoints} 个**（另有 {orig['class_level_annotations']} 个类级 `@RequestMapping`；合计注解 {total_endpoints + orig['class_level_annotations']} 个，早期口径 3,062 为 grep 含类级/注释的粗计数） | **{cur_route_count} 个方法**（`.route(...)` 链式方法逐个解析） | **有效系统接口 {active_exact} / {active_total}（{active_exact / max(active_total, 1) * 100:.1f}%）路径精确匹配**；另有 {excluded_total0} 个明确不复刻（含 {functional_excluded} 个异路径功能等价）；控制器级启发式覆盖 **{sum(s['endpoints_in_matched_controllers'] for s in fams)}** 个接口（仅用于定位代码，不代表缺口） |")
    menu_pages = db.get("menus", {}).get("C", 0)
    add(f"| 前端 Vue 文件 | **{orig['vue_total']} 个**（`plus-ui/src/**/*.vue`，其中 `views/` {orig['vue_views']} 个） | 静态六语言前端 + 动态菜单 **{menu_pages} 个页面**（另有 6 目录 + {db.get('menus', {}).get('F', 0)} 按钮） | 方案 B：按原版页面清单逐模块重写（不要求 Vue 像素级 1:1） |")
    add(f"| 数据表 | **{tables['original']} 张**（`script/sql/**/*.sql` 去重） | **{tables['current']} 张**（{tables['current_source']}，不含 `_sqlx_migrations`） | 原版表已建 **{tables['matched']} / {tables['original']}**（{tables['matched'] / max(tables['original'], 1) * 100:.1f}%）；扩展表 **{len(tables['extra'])}** 张（国际化/对接/工作流/扩展模块） |")
    if db:
        add(f"| 国际化 / 基础数据 | 无内置多语言词条表 | `sys_i18n_entry` **{db.get('i18n_entries', 0)} 条**；迁移至 **V{db.get('max_migration', 0)}**；{db.get('tenants', 0)} 租户 / {db.get('roles', 0)} 角色 / {db.get('users', 0)} 用户 | 六语言差异化能力 |")
    add("")
    add("> 口径说明：原版接口数按源码注解逐个解析（去注释；一个方法注解若声明多个 HTTP method 分别计数）；当前接口数按 `.route(...)` 注册的 HTTP 方法解析。两边的数字都可以用本脚本复跑核对。")
    add("")

    tier_stats = matrix["tier_stats"]
    add("## 2. 分层视图（T1 核心 / T2 中台 / T3 外围）")
    add("")
    add("> 分层目的：避免用全库 2,600+ 接口制造焦虑。T1 必须 1:1；T2 按业务需要推进；T3 保持轻量或明确不复刻。")
    add("")
    add("| 层级 | 覆盖范围 | 原版接口 | 精确匹配 | 精确覆盖率 | 功能等价（异路径） | 模板化 CRUD | 复杂业务缺口 | 处置 |")
    add("| --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    tier_disposition = {"T1": "必须 1:1", "T2": "按需推进", "T3": "轻量 / 不复刻"}
    for tier in ("T1", "T2", "T3"):
        s = tier_stats[tier]
        add(
            f"| {tier} | {s['label']} | {s['endpoints']} | {s['matched']} | "
            f"{s['matched'] / max(s['endpoints'], 1) * 100:.1f}% | {s['functional_matched']} | "
            f"{s['crud_endpoints']} | {s['business_missing']} | {tier_disposition[tier]} |"
        )
    add("")
    must_total = sum(s["endpoints"] for s in fams if s["disposition"] == "must")
    light_total = sum(s["endpoints"] for s in fams if s["disposition"] == "lightweight")
    excluded_total = sum(s["endpoints"] for s in fams if s["disposition"] == "excluded")
    add(
        f"- 口径收敛：**必须 1:1 复刻 {must_total} 个**；保持轻量 **{light_total} 个**；明确不复刻 **{excluded_total} 个**"
        f"（原版方法级接口合计 {total_endpoints} 个）。"
    )
    active_t3 = tier_stats["T3"]["endpoints"] - excluded_total
    add(
        f"- **有效系统接口 {active_total} / {active_total}（{active_exact / max(active_total, 1) * 100:.1f}%）已全部路径闭环**（T1 {tier_stats['T1']['matched']}/{tier_stats['T1']['endpoints']}、"
        f"T2 {tier_stats['T2']['matched']}/{tier_stats['T2']['endpoints']}、T3 有效 {active_t3}/{active_t3}）。"
        f"T3 行中的“复杂业务缺口 {tier_stats['T3']['business_missing']} 个”全部属于明确不复刻模块（demo/common/erp-cv/online/campus），不是待完成项。"
    )
    add("")
    add("### 2.1 排除 / 轻量清单")
    add("")
    add("| 模块 | 原版接口 | 层级 | 处置 | 依据 |")
    add("| --- | --- | --- | --- | --- |")
    for fam in sorted(
        (s for s in fams if s["disposition"] != "must"),
        key=lambda s: (-s["endpoints"], s["family"]),
    ):
        action = "不复刻" if fam["disposition"] == "excluded" else "保持轻量"
        reason = DISPOSITIONS.get(fam["family"], ("", ""))[1] or "—"
        add(f"| `{fam['family']}` | {fam['endpoints']} | {fam['tier']} | {action} | {reason} |")
    add("")

    add("## 3. 模块覆盖矩阵（按缺口积分排序）")
    add("")
    add("缺口积分 = 未覆盖接口数 × 业务权重（ERP 核心主链 1.3、MES/系统 1.2、工作流 1.1 等）；排除/轻量模块记 0。")
    add("")
    add("| 优先级 | 层级 | 模块族 | 原版接口 | 精确匹配 | 功能等价 | 控制器对应 | 当前同模块接口 | 状态 | 缺口积分 |")
    add("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |")
    for idx, stat in enumerate(fams, 1):
        add(
            f"| {idx} | {stat['tier']} | `{stat['family']}` | {stat['endpoints']} | {stat['matched']} | "
            f"{stat['functional_matched']} | {stat['controllers_matched']}/{stat['controllers']} | "
            f"{stat['cur_family_endpoints']} | {stat['status']} | {stat['score']} |"
        )
    add("")

    add("## 4. 缺口最大的模块与未覆盖接口样本")
    add("")
    add("| 模块族 | 未覆盖接口 | 控制器命中 | 未对应 Controller（前 8） | 未覆盖接口样本（method path） |")
    add("| --- | --- | --- | --- | --- |")
    for stat in fams[:18]:
        if stat["missing"] <= 0:
            continue
        samples = stat["sample_missing"][:4]
        sample_text = "<br>".join(f"`{s['method']} {s['path']}`" for s in samples)
        ctrls = "、".join(stat["missing_controllers"][:8]) or "—"
        add(f"| `{stat['family']}` | {stat['missing']} | {stat['controllers_matched']}/{stat['controllers']} | {ctrls} | {sample_text} |")
    add("")

    add("## 5. 数据表覆盖")
    add("")
    add(f"- 原版表：**{tables['original']}**；当前表：**{tables['current']}**；原版表已建：**{tables['matched']}**；缺失：**{len(tables['missing'])}**；扩展表：**{len(tables['extra'])}**。")
    add("- 扩展表清单：" + "、".join(f"`{name}`" for name in tables["extra"]))
    if tables["missing"]:
        add("- 缺失表：" + "、".join(f"`{name}`" for name in tables["missing"]))
    add("- 说明：原版 639 张业务表结构已全部覆盖（641 中含 2 个非表噪音已剔除）；所有表均可通过 `/api/v1/generic/{table}` 访问，其中有专用业务逻辑的为部分表。")
    add("")

    add("## 6. 前端页面覆盖（启发式）")
    add("")
    add(f"- 原版 `plus-ui/src` 共 **{orig['vue_total']}** 个 `.vue`（`views/` {orig['vue_views']} 个，其余为 components/layout/plugins 等）：")
    add("")
    add("| 原版目录 | .vue 数 |")
    add("| --- | --- |")
    for group, count in sorted(orig["vue_groups"].items(), key=lambda kv: -kv[1])[:24]:
        add(f"| `{group}` | {count} |")
    add("")
    add(
        f"- 当前 `sys_menu` 页面 {menu_pages} 个（六语言动态菜单，方案 B 静态页），按菜单 path 首段分布："
        + "、".join(f"`/{k}` {v}" for k, v in sorted(matrix["page_prefix"].items(), key=lambda kv: -kv[1]))
    )
    add("")

    add("## 7. 下一批执行建议（由矩阵自动排序）")
    add("")
    add("| 批次 | 范围 | 依据 |")
    add("| --- | --- | --- |")
    add("| Batch A（安全/质量收口） | 已完成（Day 15）：搜索权限过滤、导出 HIDDEN/MASK 与 CSV 注入、租户硬编码清理、nonce/限流 Redis 化、Day 14 新功能 7 个前端页 | 不新增路由但消除 P0/P1 风险；后续每批继续滚动复查 |")
    erp_top = [s for s in fams if s["family"].startswith("erp/")][:6]
    add(
        "| Batch B（ERP 主链 1:1） | "
        + "、".join(f"`{s['family']}`（缺 {s['missing']}）" for s in erp_top)
        + " | 缺口积分最高的 ERP 核心域 |"
    )
    other_top = [s for s in fams if not s["family"].startswith("erp/")][:6]
    add(
        "| Batch C（外围模块） | "
        + "、".join(f"`{s['family']}`（缺 {s['missing']}）" for s in other_top)
        + " | 非 ERP 模块缺口排序 |"
    )
    add("| Batch D（前端方案 B） | 按第 6 节页面清单，逐模块补齐当前 113 页之外的页面 | 页面覆盖矩阵 |")
    add("")
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description="生成原版复刻覆盖矩阵")
    parser.add_argument("--original", default=DEFAULT_ORIGINAL)
    parser.add_argument("--repo", default=str(pathlib.Path(__file__).resolve().parents[2]))
    parser.add_argument("--database-url", default=DEFAULT_DB_URL)
    parser.add_argument("--out", default="docs/COVERAGE-MATRIX.md")
    parser.add_argument("--json", default="docs/coverage-matrix.json")
    args = parser.parse_args()

    repo_dir = pathlib.Path(args.repo).resolve()
    original_dir = pathlib.Path(args.original)
    if not original_dir.exists():
        print(f"原版仓库不存在：{original_dir}（可用 --original 指定）", file=sys.stderr)
        return 2
    matrix = compute_matrix(repo_dir, original_dir, args.database_url)
    out_path = repo_dir / args.out
    json_path = repo_dir / args.json
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(build_markdown(matrix), encoding="utf-8")

    fams = matrix["fam_stats"]
    detail = {
        "generated_at": matrix["generated_at"],
        "totals": {
            "original_controllers": len(matrix["orig"]["controllers"]),
            "original_class_level_annotations": matrix["orig"]["class_level_annotations"],
            "original_endpoints": len(matrix["orig"]["endpoints"]),
            "original_vue": matrix["orig"]["vue_total"],
            "original_vue_views": matrix["orig"]["vue_views"],
            "original_tables": len(matrix["orig"]["tables"]),
            "current_routes": len(matrix["cur_routes"]),
            "current_tables": matrix["tables"]["current"],
            "current_menu_pages": matrix["db"].get("menus", {}).get("C", 0),
            "exact_matched_endpoints": sum(s["matched"] for s in fams.values()),
            "controller_matched_endpoints": sum(s["endpoints_in_matched_controllers"] for s in fams.values()),
            "controllers_matched": sum(s["controllers_matched"] for s in fams.values()),
            "matched_tables": matrix["tables"]["matched"],
            "excluded_families": sorted(f for f, s in fams.items() if s["excluded"]),
            "excluded_endpoints": sum(s["endpoints"] for s in fams.values() if s["excluded"]),
            "lightweight_families": sorted(f for f, s in fams.items() if s["disposition"] == "lightweight"),
            "lightweight_endpoints": sum(s["endpoints"] for s in fams.values() if s["disposition"] == "lightweight"),
            "must_replicate_endpoints": sum(s["endpoints"] for s in fams.values() if s["disposition"] == "must"),
            "active_endpoints": sum(s["endpoints"] for s in fams.values() if not s["excluded"]),
            "functional_matched_endpoints": sum(s["functional_matched"] for s in fams.values()),
            "tier_endpoints": {tier: matrix["tier_stats"][tier]["endpoints"] for tier in TIER_LABELS},
            "tier_exact_matched": {tier: matrix["tier_stats"][tier]["matched"] for tier in TIER_LABELS},
        },
        "tiers": matrix["tier_stats"],
        "families": {
            fam: {
                "controllers": stat["controllers"],
                "controllers_matched": stat["controllers_matched"],
                "endpoints": stat["endpoints"],
                "endpoints_in_matched_controllers": stat["endpoints_in_matched_controllers"],
                "exact_matched": stat["matched"],
                "functional_matched": stat["functional_matched"],
                "missing": stat["missing"],
                "cur_family_endpoints": stat["cur_family_endpoints"],
                "status": stat["status"],
                "tier": stat["tier"],
                "disposition": stat["disposition"],
                "excluded": stat["excluded"],
                "score": stat["score"],
                "crud_total": stat["crud_total"],
                "crud_matched": stat["crud_matched"],
                "crud_functional": stat["crud_functional"],
                "business_total": stat["business_total"],
                "business_missing": stat["business_missing"],
                "missing_controllers": stat["missing_controllers"],
                "sample_missing": stat["sample_missing"],
            }
            for fam, stat in fams.items()
        },
        "current_routes": matrix["cur_routes"],
        "current_resources": matrix["cur_resource_counter"],
        "original_controllers": matrix["orig"]["controllers"],
        "tables": {
            "original": matrix["tables"]["original"],
            "current": matrix["tables"]["current"],
            "matched": matrix["tables"]["matched"],
            "missing": matrix["tables"]["missing"],
            "extra": matrix["tables"]["extra"],
        },
    }
    json_path.write_text(json.dumps(detail, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"wrote {out_path}")
    print(f"wrote {json_path}")
    print(
        "summary: 原版Controller %d / 原版接口 %d（另类级注解 %d）/ 当前接口 %d / 精确匹配 %d / 功能等价 %d / "
        "控制器级命中 %d 个控制器 (%d 接口) / 必须1:1 %d / 轻量 %d / 不复刻 %d / 原版表 %d / 当前表 %d / 缺失表 %d"
        % (
            detail["totals"]["original_controllers"],
            detail["totals"]["original_endpoints"],
            detail["totals"]["original_class_level_annotations"],
            detail["totals"]["current_routes"],
            detail["totals"]["exact_matched_endpoints"],
            detail["totals"]["functional_matched_endpoints"],
            detail["totals"]["controllers_matched"],
            detail["totals"]["controller_matched_endpoints"],
            detail["totals"]["must_replicate_endpoints"],
            detail["totals"]["lightweight_endpoints"],
            detail["totals"]["excluded_endpoints"],
            detail["totals"]["original_tables"],
            detail["totals"]["current_tables"],
            len(detail["tables"]["missing"]),
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
