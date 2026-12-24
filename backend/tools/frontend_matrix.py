#!/usr/bin/env python3
"""原版前端菜单页面 -> hede_ERP 页面映射核对。

输出 docs/FRONTEND-COVERAGE.md 与 docs/frontend-coverage.json。
不接数据库也可运行（读 docs/original-menus.json + docs/hede-pages-snapshot.json）；
设置 DATABASE_URL 时会刷新当前库 sys_menu 页面快照后再计算。
"""
import json
import os
import re
import subprocess
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
ORIG = DOCS / "original-menus.json"
HEDE = DOCS / "hede-pages-snapshot.json"

# 明确不复刻的原版页面（demo 演示、cv 人脸/视觉演示）
EXCLUDED_PREFIXES = ("demo/", "cv/")

# 菜单名称/权限/路径无法自动对齐的页面：按语义手工映射到当前页面。
# 目标可以是现成菜单路径，也可以是 /system/tables/<table> 通用真实表页面。
OVERRIDES = {
    "115": "/codegen/table",
    "116": "/codegen/table-column",
    "117": "/system/info",
    "120": "/scheduler/job",
    "122": "/system/tables/sys_tenant_package",
    "130": "/system/roles",
    "131": "/system/users",
    "500": "/system/logs",
    "501": "/system/logs",
    "1701": "/ai/session",
    "1770": "/ai/sql-example",
    "1780": "/ai/ab-test",
    "1790": "/ai/token-usage",
    "1800": "/ai/mcp",
    "1810": "/ai/image-gen",
    "1832": "/ai/flow",
    "1839": "/ai/flow-monitor",
    "1841": "/ai/config",
    "1852": "/ai/decision",
    "2035": "/sales-master/trace-number-default",
    "2050": "/sales-master/material-vendor",
    "2080": "/system/tables/pu_purchase_requisition",
    "2120": "/system/tables/wm_misc_issue",
    "2126": "/system/tables/wm_misc_recpt",
    "2132": "/system/tables/wm_stock_alert",
    "2150": "/planning-lot/rework-order",
    "2201": "/sales-master/customer-order",
    "2225": "/system/tables/so_price_list",
    "2325": "/system/tables/prd_material_requirement",
    "2530": "/purchase-collab/vendor-evaluation",
    "2700": "/planning-lot/capacity-calendar",
    "2810": "/system/tables/prd_work_order_resource",
    "2981": "/equipment/health-record",
    "3013": "/pay/orders",
    "4010": "/planning-lot/work-order",
    "4041": "/production-execution/flow-card",
    "4061": "/production-execution/dispatch",
    "4081": "/system/tables/pro_sn",
    "4161": "/planning-lot/wo-consumption",
    "4244": "/quality/rework-order",
    "4245": "/quality/report-8d",
    "4275": "/sop/document",
    "4296": "/mes/resource-pool",
    "4302": "/system/tables/mes_flash_type",
    "4311": "/mes/release-package",
    "4342": "/system/tables/pro_inspect_template",
    "4350": "/system/tables/sys_seal_grant",
    "4351": "/system/tables/sys_seal_sign_record",
    "4370": "/quality/dhr-record",
    "5020": "/system/tables/wm_trace_inbox",
    "6080": "/iot/forward-rule",
    "6123": "/system/tables/fin_arap_report",
    "6134": "/system/tables/fin_report_item_config",
    "6141": "/fin/period-close",
    "6142": "/system/tables/fin_year_close",
    "6181": "/fin/receipts",
    "11638": "/sch-attendance/leave-apply",
    "20003": "/workflow/definition",
    "20004": "/workflow/my-business",
    "20005": "/workflow/task",
    "20006": "/workflow/task",
    "20007": "/workflow/instance",
    "20026": "/system/tables/sys_auto_code_rule",
    "20031": "/system/tables/sys_dic_area",
    "20700": "/integration/dead-letter-record",
    "23001": "/report/definition",
    "23003": "/report/export-job",
    "23004": "/report/definition",
    "23005": "/report/run",
    "23006": "/report/version",
    "23030": "/report/query-definition",
    "23040": "/report/dashboard",
    "2026110501000": "/iot/industrial-event",
    "2026110602100": "/iot-control/simulation-workspace",
    "2026110602200": "/iot/video-device",
    "2045078110832984065": "/workflow/nform",
    "2045078330752925697": "/workflow/definition",
    "2045078556964323330": "/workflow/custom-form",
    "2053846181246812169": "/equipment/oee-record",
    "2053846181246812195": "/system/info",
    "2053846181246812196": "/system/tables/eq_repair",
    "2053846181246812200": "/mes/flash-record",
    "2053846181246812210": "/mes/test-item",
}


def load_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def load_hede_pages():
    """优先查询当前 PostgreSQL；失败则回退仓库快照。"""
    dsn = os.environ.get("DATABASE_URL", "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP")
    try:
        out = subprocess.check_output(
            [
                "psql", dsn, "-At", "-F", "\t", "-c",
                "SELECT menu_id,parent_id,menu_name,path,component,perms,menu_type,visible,status,order_num "
                "FROM sys_menu WHERE menu_type='C' ORDER BY menu_id",
            ],
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=10,
        )
        rows = []
        for line in out.splitlines():
            p = line.split("\t")
            if len(p) >= 10:
                rows.append({
                    "id": p[0], "parent_id": p[1], "name": p[2], "path": p[3], "component": p[4],
                    "perms": p[5], "type": p[6], "visible": p[7], "status": p[8], "order_num": p[9],
                })
        if rows:
            return rows, "postgres"
    except Exception:
        pass
    return load_json(HEDE), "snapshot"


def main():
    all_original = load_json(ORIG)
    original_by_id = {r["id"]: r for r in all_original}
    original = [r for r in all_original if r.get("type") == "C"]

    def original_full_path(r):
        parts = []
        cur = r
        while cur:
            seg = (cur.get("path") or "").strip("/")
            if seg and seg not in ("#", "/"):
                parts.append(seg)
            cur = original_by_id.get(cur.get("parent_id"))
        return "/".join(reversed(parts))

    hede, source = load_hede_pages()
    hede_by_path = {r["path"].strip("/"): r for r in hede}
    by_name = {}
    by_perm = {}
    by_component = {}
    by_last = {}
    for r in hede:
        by_name.setdefault(r["name"], []).append(r)
        if r.get("perms"):
            by_perm.setdefault(r["perms"], []).append(r)
        by_component.setdefault(r["component"], []).append(r)
        by_last.setdefault(r["path"].strip("/").split("/")[-1], []).append(r)

    mapped = []
    excluded = []
    unmapped = []
    for r in original:
        if r["component"].startswith(EXCLUDED_PREFIXES):
            excluded.append(r)
            continue
        target = None
        how = ""
        if r["id"] in OVERRIDES:
            target = OVERRIDES[r["id"]]
            how = "override"
        elif r["name"] in by_name:
            target = by_name[r["name"]][0]["path"]
            how = "menu_name"
        elif r.get("perms") and r["perms"] in by_perm:
            target = by_perm[r["perms"]][0]["path"]
            how = "perms"
        elif r["component"] in by_component:
            target = by_component[r["component"]][0]["path"]
            how = "component"
        elif r["path"].strip("/").split("/")[-1] in by_last:
            target = by_last[r["path"].strip("/").split("/")[-1]][0]["path"]
            how = "path_tail"
        if not target:
            unmapped.append(r)
            continue
        target_clean = target.strip("/") if not target.startswith("/") else target
        if target.startswith("/"):
            target_clean = target
        page = hede_by_path.get(target_clean.lstrip("/")) or hede_by_path.get(target_clean)
        mapped.append({
            "id": r["id"],
            "name": r["name"],
            "original_path": original_full_path(r),
            "component": r["component"],
            "target": "/" + target_clean.strip("/"),
            "how": how,
            "target_component": page["component"] if page else ("system/tables/<dynamic>" if "/system/tables/" in target else "custom-or-dynamic"),
            "target_kind": "generic-table" if (page and page["component"].startswith("generic/")) or "/system/tables/" in target else "custom",
        })

    counts = Counter(m["how"] for m in mapped)
    kind_counts = Counter(m["target_kind"] for m in mapped)
    data = {
        "original_pages": len(original),
        "mapped": len(mapped),
        "excluded": len(excluded),
        "unmapped": len(unmapped),
        "coverage_pct": round((len(mapped) + len(excluded)) / len(original) * 100, 1) if original else 0,
        "match_methods": dict(counts),
        "target_kinds": dict(kind_counts),
        "hede_page_source": source,
        "hede_pages": len(hede),
        "excluded_pages": [{"id": r["id"], "name": r["name"], "component": r["component"]} for r in excluded],
        "unmapped_pages": [{"id": r["id"], "name": r["name"], "path": original_full_path(r), "component": r["component"]} for r in unmapped],
        "pages": mapped,
    }
    (DOCS / "frontend-coverage.json").write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")

    lines = [
        "# 前端页面覆盖对照（原版 → hede_ERP）",
        "",
        f"- 原版菜单页面：**{len(original)}** 个（来自原版 `sys_menu` 快照 `docs/original-menus.json`）",
        f"- 已建立对应页面：**{len(mapped)}** 个",
        f"- 明确不复刻：**{len(excluded)}** 个（demo 演示 / cv 人脸视觉演示）",
        f"- 尚未对齐：**{len(unmapped)}** 个",
        f"- 总体去向覆盖：**{data['coverage_pct']}%**",
        f"- 当前复刻页面菜单：**{len(hede)}** 个（`{source}`）",
        f"- 对应方式：{dict(counts)}",
        f"- 目标类型：{dict(kind_counts)}（`generic-table` 走通用真实表页面，`custom` 为定制页/动态详情页）",
        "",
        "## 原版页面映射明细",
        "",
        "| 原版ID | 原版页面 | 原版组件 | hede 目标 | 类型 | 方式 |",
        "|---|---|---|---|---|---|",
    ]
    for m in mapped:
        lines.append(f"| {m['id']} | {m['name']} | `{m['component']}` | `{m['target']}` | {m['target_kind']} | {m['how']} |")
    if excluded:
        lines += ["", "## 明确不复刻页面", "", "| 原版ID | 页面 | 组件 |", "|---|---|---|"]
        for r in excluded:
            lines.append(f"| {r['id']} | {r['name']} | `{r['component']}` |")
    if unmapped:
        lines += ["", "## 尚未对齐页面", "", "| 原版ID | 页面 | 组件 |", "|---|---|---|"]
        for r in unmapped:
            lines.append(f"| {r['id']} | {r['name']} | `{r['component']}` |")
    (DOCS / "FRONTEND-COVERAGE.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"original pages: {len(original)}, mapped: {len(mapped)}, excluded: {len(excluded)}, unmapped: {len(unmapped)}")
    print("methods:", dict(counts))
    print("kinds:", dict(kind_counts))
    if unmapped:
        for r in unmapped:
            print("  UNMAPPED", r["id"], r["name"], r["component"])
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())