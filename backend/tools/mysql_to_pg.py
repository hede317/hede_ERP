#!/usr/bin/env python3
"""把原版 NexusERP 的 MySQL DDL 批量转换为 PostgreSQL DDL。

只做表结构转换：列类型、默认值、主键、唯一索引、普通索引、CHECK 约束。
不迁移：外键、字符集/排序规则、ON UPDATE CURRENT_TIMESTAMP、生成列表达式
（生成列退化为普通列）、MySQL 表选项、INSERT 数据。
"""

import hashlib
import re
import sys
from pathlib import Path

SQL_FILES = ["ry-vue.sql", "ry-erp.sql", "ry-mes.sql", "ry-iot.sql"]
SKIP_TABLES = {"bd_material", "so_sales_order_header", "so_sales_order_line"}


def find_matching_paren(s: str, start: int) -> int:
    i = start
    depth = 0
    in_sq = False
    in_bt = False
    esc = False
    while i < len(s):
        c = s[i]
        if in_sq:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == "'":
                if i + 1 < len(s) and s[i + 1] == "'":
                    i += 1
                else:
                    in_sq = False
        elif in_bt:
            if c == "`":
                if i + 1 < len(s) and s[i + 1] == "`":
                    i += 1
                else:
                    in_bt = False
        else:
            if c == "'":
                in_sq = True
            elif c == "`":
                in_bt = True
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if depth == 0:
                    return i
        i += 1
    return -1


def split_top(s: str):
    out = []
    start = 0
    depth = 0
    in_sq = False
    in_bt = False
    esc = False
    i = 0
    while i < len(s):
        c = s[i]
        if in_sq:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == "'":
                if i + 1 < len(s) and s[i + 1] == "'":
                    i += 1
                else:
                    in_sq = False
        elif in_bt:
            if c == "`":
                if i + 1 < len(s) and s[i + 1] == "`":
                    i += 1
                else:
                    in_bt = False
        else:
            if c == "'":
                in_sq = True
            elif c == "`":
                in_bt = True
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            elif c == "," and depth == 0:
                out.append(s[start:i])
                start = i + 1
        i += 1
    out.append(s[start:])
    return out


def pg_ident(name: str) -> str:
    """全部转小写并加双引号；超过 63 字节时截断并加哈希。"""
    name = name.lower()
    raw = name.encode("utf-8")
    if len(raw) > 63:
        digest = hashlib.sha1(raw).hexdigest()[:8]
        name = raw[:54].decode("utf-8", "ignore") + "_" + digest
    return '"' + name.replace('"', '""') + '"'


def pg_name(name: str) -> str:
    name = re.sub(r"[^a-z0-9_]", "_", name.lower())
    raw = name.encode("utf-8")
    if len(raw) > 63:
        digest = hashlib.sha1(raw).hexdigest()[:8]
        name = raw[:54].decode("utf-8", "ignore") + "_" + digest
    return name


def strip_comment(text: str) -> str:
    return re.sub(r"\bCOMMENT\s+'(?:[^'\\]|\\.|'')*'", " ", text, flags=re.I | re.S)


def strip_generated(text: str) -> str:
    m = re.search(r"\bGENERATED\s+ALWAYS\s+AS\s*\(", text, flags=re.I)
    if not m:
        return text
    open_idx = text.find("(", m.start())
    close_idx = find_matching_paren(text, open_idx)
    if close_idx < 0:
        return text
    tail = text[close_idx + 1 :]
    tail = re.sub(r"^\s*(STORED|VIRTUAL)\b", "", tail, flags=re.I)
    return text[: m.start()] + " " + tail


def convert_check_expr(expr: str) -> str:
    expr = re.sub(r"_utf8mb4'", "'", expr)
    expr = re.sub(r"`([^`]+)`", lambda m: '"' + m.group(1).lower().replace('"', '""') + '"', expr)
    return re.sub(r"\s+", " ", expr).strip()


def convert_column(part: str, table: str, warnings: list):
    text = part.strip()
    if text.startswith("`"):
        end = text.find("`", 1)
        name = text[1:end]
        rest = text[end + 1 :].strip()
    else:
        m = re.match(r"^([A-Za-z0-9_]+)\s+(.*)$", text, flags=re.S)
        if not m:
            warnings.append(f"{table}: 无法解析列定义: {text[:80]}")
            return None
        name, rest = m.group(1), m.group(2).strip()

    rest = strip_comment(rest)
    rest = strip_generated(rest)
    rest = re.sub(r"\bCHARACTER\s+SET\s+\w+", " ", rest, flags=re.I)
    rest = re.sub(r"\bCOLLATE\s+\w+", " ", rest, flags=re.I)
    rest = re.sub(r"\b(UNSIGNED|ZEROFILL|INVISIBLE|VISIBLE)\b", " ", rest, flags=re.I)
    rest = re.sub(r"\bON\s+UPDATE\s+CURRENT_TIMESTAMP(?:\(\d*\))?", " ", rest, flags=re.I)
    is_auto = bool(re.search(r"\bAUTO_INCREMENT\b", rest, flags=re.I))
    rest = re.sub(r"\bAUTO_INCREMENT\b", " ", rest, flags=re.I)

    m = re.match(r"^([A-Za-z]+)(?:\s*\(([^)]*)\))?(.*)$", rest.strip(), flags=re.S)
    if not m:
        warnings.append(f"{table}.{name}: 无法解析类型: {rest[:80]}")
        return None
    base = m.group(1).lower()
    args = m.group(2)
    tail = m.group(3).strip()

    if base in ("tinyint", "smallint", "year"):
        pg_type = "SMALLINT"
    elif base == "mediumint":
        pg_type = "INTEGER"
    elif base in ("int", "integer"):
        pg_type = "INTEGER"
    elif base == "bigint":
        pg_type = "BIGINT"
    elif base in ("decimal", "numeric"):
        pg_type = f"NUMERIC({args})" if args else "NUMERIC"
    elif base in ("double", "real"):
        pg_type = f"NUMERIC({args})" if args else "DOUBLE PRECISION"
    elif base == "float":
        pg_type = "REAL"
    elif base in ("datetime", "timestamp"):
        pg_type = "TIMESTAMPTZ"
    elif base == "date":
        pg_type = "DATE"
    elif base == "time":
        pg_type = "TIME"
    elif base == "char":
        pg_type = f"CHAR({args})" if args else "CHAR(1)"
    elif base == "varchar":
        pg_type = f"VARCHAR({args})" if args else "TEXT"
    elif base in ("tinytext", "text", "mediumtext", "longtext"):
        pg_type = "TEXT"
    elif base in ("blob", "tinyblob", "mediumblob", "longblob", "binary", "varbinary"):
        pg_type = "BYTEA"
    elif base == "json":
        pg_type = "JSONB"
    elif base == "bit":
        pg_type = "BOOLEAN" if args == "1" else "BYTEA"
    elif base in ("enum", "set"):
        pg_type = "TEXT"
    else:
        pg_type = "TEXT"
        warnings.append(f"{table}.{name}: 未识别类型 {base}({args})，降级为 TEXT")

    tail = re.sub(r"\bDEFAULT\s+CURRENT_TIMESTAMP(?:\(\d*\))?", "DEFAULT CURRENT_TIMESTAMP", tail, flags=re.I)
    tail = re.sub(r"\bDEFAULT\s+current_timestamp\(\)", "DEFAULT CURRENT_TIMESTAMP", tail, flags=re.I)
    tail = re.sub(r"\bDEFAULT\s+b'0'", "DEFAULT FALSE" if pg_type == "BOOLEAN" else "DEFAULT 0", tail, flags=re.I)
    tail = re.sub(r"\bDEFAULT\s+b'1'", "DEFAULT TRUE" if pg_type == "BOOLEAN" else "DEFAULT 1", tail, flags=re.I)
    tail = re.sub(r"\bDEFAULT\s+'(0000-00-00[^']*)'", "DEFAULT NULL", tail, flags=re.I)
    tail = re.sub(r"\s+", " ", tail).strip()

    if is_auto:
        tail = re.sub(r"\bNOT\s+NULL\b", " ", tail, flags=re.I)
        tail = re.sub(r"\bDEFAULT\s+\S+", " ", tail, flags=re.I)
        tail = re.sub(r"\s+", " ", tail).strip()
        pg_type = f"{pg_type} GENERATED BY DEFAULT AS IDENTITY"

    definition = f"{pg_ident(name)} {pg_type}"
    if tail:
        definition += " " + tail
    return definition


def parse_key_columns(cols_text: str) -> str:
    cols = []
    for raw in split_top(cols_text):
        c = raw.strip()
        c = re.sub(r"\bUSING\s+\w+", " ", c, flags=re.I)
        c = re.sub(r"\s+(ASC|DESC)\b", " ", c, flags=re.I)
        c = c.strip()
        m = re.match(r"^`([^`]+)`\s*(?:\(\d+\))?$", c)
        if m:
            cols.append(pg_ident(m.group(1)))
            continue
        m = re.match(r"^([A-Za-z0-9_]+)\s*(?:\(\d+\))?$", c)
        if m:
            cols.append(pg_ident(m.group(1)))
            continue
        # 表达式索引：PostgreSQL 需要额外括号，原样转换
        c = re.sub(r"`([^`]+)`", lambda mm: pg_ident(mm.group(1)), c)
        cols.append(c)
    return ", ".join(cols)


def convert_table(table: str, body: str, warnings: list):
    inline = []
    post = []
    for part in split_top(body):
        t = part.strip()
        if not t:
            continue
        upper = t.upper()
        if upper.startswith("PRIMARY KEY"):
            m = re.match(r"^PRIMARY\s+KEY\s*\((.*)\)", t, flags=re.I | re.S)
            if m:
                inline.append(f"PRIMARY KEY ({parse_key_columns(m.group(1))})")
            continue
        m = re.match(r"^(UNIQUE\s+KEY|KEY|INDEX|FULLTEXT\s+KEY|SPATIAL\s+KEY)\s+`?([^`\s(]+)`?\s*\((.*)\)", t, flags=re.I | re.S)
        if m:
            kind = re.sub(r"\s+", " ", m.group(1).lower())
            key_name = m.group(2)
            cols = parse_key_columns(m.group(3))
            if kind.startswith("fulltext") or kind.startswith("spatial"):
                warnings.append(f"{table}: 跳过 {kind} 索引 {key_name}")
                continue
            if kind.startswith("unique"):
                idx = pg_name(f"uq_{table}_{key_name}")
                post.append(f'CREATE UNIQUE INDEX IF NOT EXISTS "{idx}" ON {pg_ident(table)} ({cols});')
            else:
                idx = pg_name(f"idx_{table}_{key_name}")
                post.append(f'CREATE INDEX IF NOT EXISTS "{idx}" ON {pg_ident(table)} ({cols});')
            continue
        if upper.startswith("CONSTRAINT"):
            if re.search(r"\bCHECK\b", t, flags=re.I):
                m = re.match(r"^CONSTRAINT\s+`?([^`\s]+)`?\s+CHECK\s*\((.*)\)\s*$", t, flags=re.I | re.S)
                if m:
                    cname = pg_name(f"ck_{table}_{m.group(1)}")
                    expr = convert_check_expr(m.group(2))
                    inline.append(f'CONSTRAINT "{cname}" CHECK ({expr})')
                else:
                    warnings.append(f"{table}: 无法解析 CHECK 约束: {t[:80]}")
            elif re.search(r"\bFOREIGN\s+KEY\b", t, flags=re.I):
                # 外键留到后续阶段，避免表创建顺序与类型不一致导致整库失败
                continue
            else:
                warnings.append(f"{table}: 跳过约束: {t[:80]}")
            continue
        if upper.startswith(("FOREIGN KEY", "CHECK", "INDEX", "FULLTEXT", "SPATIAL")):
            if upper.startswith("CHECK"):
                m = re.match(r"^CHECK\s*\((.*)\)\s*$", t, flags=re.I | re.S)
                if m:
                    inline.append(f"CHECK ({convert_check_expr(m.group(1))})")
            continue
        col = convert_column(t, table, warnings)
        if col:
            inline.append(col)

    ddl = f"CREATE TABLE IF NOT EXISTS {pg_ident(table)} (\n    " + ",\n    ".join(inline) + "\n);"
    return ddl + "\n" + "\n".join(post)


def main():
    sql_dir = Path(sys.argv[1])
    out_path = Path(sys.argv[2])
    tables = {}
    duplicates = []
    for fname in SQL_FILES:
        s = (sql_dir / fname).read_text(encoding="utf-8", errors="ignore")
        for m in re.finditer(r"CREATE TABLE (?:IF NOT EXISTS )?`?([A-Za-z0-9_]+)`?\s*\(", s):
            name = m.group(1).lower()
            open_idx = m.end() - 1
            close_idx = find_matching_paren(s, open_idx)
            if close_idx < 0:
                continue
            if name in tables:
                duplicates.append((name, fname))
            else:
                tables[name] = (fname, s[open_idx + 1 : close_idx])

    warnings = []
    chunks = [
        "-- 003: 全库 MySQL -> PostgreSQL 表结构转换（自动生成，勿手改）。",
        "-- 转换范围：列类型/默认值/主键/唯一索引/普通索引/CHECK 约束。",
        "-- 未迁移：外键、字符集与排序规则、ON UPDATE CURRENT_TIMESTAMP、生成列表达式（退化为普通列）。",
        "",
    ]
    count = 0
    for table in sorted(tables):
        if table in SKIP_TABLES:
            continue
        fname, body = tables[table]
        chunks.append(f"-- source: {fname}")
        chunks.append(convert_table(table, body, warnings))
        chunks.append("")
        count += 1

    out_path.write_text("\n".join(chunks) + "\n", encoding="utf-8")
    print(f"tables parsed: {len(tables)}, generated: {count}, skipped existing: {len(SKIP_TABLES)}, duplicates: {duplicates}")
    print(f"warnings: {len(warnings)}")
    for w in warnings[:40]:
        print("  -", w)


if __name__ == "__main__":
    main()
