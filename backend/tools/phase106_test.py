#!/usr/bin/env python3
"""hede_ERP Day 105 验证：报表 PDF 导出（phase106）
- 运行时导出 POST /report/runtime/runs/{id}/exports 支持 format=pdf：持久化 rpt_export_job/rpt_export_file，
  文件头 %PDF-1.4、含 STSong-Light 预定义中文 CID 字体与 UniGB-UCS2-H 编码；
- 80 行数据自动分页（每页重复表头/标题）、页脚页码；
- GET /report/runtime/exports/{id}/file 返回 base64 可下载且大小一致；retry 保持 pdf 格式；
- GET /report/batches/{id}/pdf 合并批次内报表导出（rpt_batch + rpt_batch_item + rpt_version），
  空批次给出兜底页；不存在批次返回 404；
- ERP 报表运行 GET /api/v1/erp/rpt/definitions/{id}/run?format=pdf 返回 PDF base64。

用法：python3 backend/tools/phase106_test.py
"""
import base64
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request

BASE = "http://127.0.0.1:8082"
DB = "postgres://hede_ERP:hede_ERP_dev@127.0.0.1:5432/hede_ERP"
P = 0
F = 0
SUF = str(int(time.time()) % 100000)
REPORT_ID = 9931060
VERSION_ID = 99310601
BATCH_ID = 9931060
BATCH_EMPTY = 9931061
REPORT_CODE = "P106_PDF_" + SUF
JOB_IDS = []
RUN_IDS = []


def psql(sql):
    psql_bin = "/opt/homebrew/bin/psql" if os.path.exists("/opt/homebrew/bin/psql") else (shutil.which("psql") or "psql")
    proc = subprocess.run([psql_bin, DB, "-At", "-q", "-c", sql], capture_output=True, text=True, timeout=30)
    if proc.returncode != 0:
        print("  PSQL_ERR", proc.stderr.strip()[:300])
    return proc.stdout.strip()


def call(path, method="GET", body=None, token=None, raw=False):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode() if body is not None else None, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            data = resp.read()
            if raw:
                return resp.status, data, dict(resp.headers)
            try:
                return resp.status, json.loads(data.decode("utf-8", "replace"))
            except Exception:
                return resp.status, {"raw": data.decode("utf-8", "replace")[:200]}
    except urllib.error.HTTPError as err:
        data = err.read()
        try:
            return (err.code, json.loads(data.decode()), {}) if raw else (err.code, json.loads(data.decode()))
        except Exception:
            return (err.code, {"error": data.decode("utf-8", "replace")}, {}) if raw else (err.code, {"error": data.decode("utf-8", "replace")})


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
    data = code["data"]
    _, resp = call("/auth/login?lang=zh-CN", "POST", {
        "tenantId": "000000", "username": "admin", "password": "admin123",
        "code": data["debugCode"], "uuid": data["uuid"], "clientId": "phase106-test",
    })
    return ((resp or {}).get("data") or {}).get("access_token")


def pdf_structure_ok(raw):
    text = raw.decode("latin-1")
    ok = raw.startswith(b"%PDF-1.4") and text.rstrip().endswith("%%EOF") and "/STSong-Light" in text and "/UniGB-UCS2-H" in text
    # 校验 startxref 指向真实 xref
    if "startxref" in text:
        off = int(text.rsplit("startxref", 1)[1].strip().split()[0])
        ok = ok and text[off:off + 4] == "xref"
    ok = ok and "/Root 1 0 R" in text and "trailer" in text
    return ok


admin = login()
check("admin login", bool(admin))

try:
    psql(f"DELETE FROM rpt_batch_item WHERE batch_id IN ({BATCH_ID},{BATCH_EMPTY});"
         f"DELETE FROM rpt_batch WHERE batch_id IN ({BATCH_ID},{BATCH_EMPTY});"
         f"DELETE FROM rpt_version WHERE version_id={VERSION_ID};"
         f"DELETE FROM rpt_definition WHERE report_id={REPORT_ID};")
    sql = "SELECT g AS seq, 'Row-' || g::text AS label, '数据-' || (g % 7)::text AS note FROM generate_series(1,80) AS g"
    sql_literal = sql.replace("'", "''")
    psql(f"INSERT INTO rpt_definition (report_id, catalog_id, code, name, kind, draft_json, draft_revision, status, tenant_id, create_dept, create_by) "
         f"VALUES ({REPORT_ID}, NULL, '{REPORT_CODE}', 'Phase106 PDF 测试报表', 'TABLE', '{sql_literal}', 1, 'DRAFT', '000000', 103, 1);"
         f"INSERT INTO rpt_version (version_id, report_id, version_no, schema_version, engine_version, dsl_json, checksum, dataset_version_id, tenant_id, create_dept, create_by) "
         f"VALUES ({VERSION_ID}, {REPORT_ID}, 1, 1, 'v1', '{{}}', 'p106', 1, '000000', 103, 1);"
         f"INSERT INTO rpt_batch (batch_id, tenant_id, code, name, definition_json, revision, status, create_dept, create_by) "
         f"VALUES ({BATCH_ID}, '000000', 'P106BATCH_{SUF}', 'Phase106 批次', '{{}}', 1, 'DRAFT', 103, 1), "
         f"({BATCH_EMPTY}, '000000', 'P106EMPTY_{SUF}', 'Phase106 空批次', '{{}}', 1, 'DRAFT', 103, 1);"
         f"INSERT INTO rpt_batch_item (batch_id, tenant_id, item_no, report_version_id, parameters_json, state) "
         f"VALUES ({BATCH_ID}, '000000', 1, {VERSION_ID}, '{{}}', 'PENDING');")

    # ① 运行时 PDF 导出
    print("== ① runtime export format=pdf ==")
    st, run_resp = call("/api/v1/report/runtime/runs", "POST", {"reportId": REPORT_ID, "parameters": {"k": "v"}}, token=admin)
    run = run_resp.get("data") or {}
    run_id = run.get("runId")
    if run_id:
        RUN_IDS.append(run_id)
    check("runtime run executes 80-row dataset", st == 200 and run.get("rowCount") == 80 and len(run.get("columns") or []) == 3, run_resp)
    st, exp = call(f"/api/v1/report/runtime/runs/{run_id}/exports", "POST", {"format": "pdf"}, token=admin)
    ed = exp.get("data") or {}
    job_id = ed.get("jobId")
    if job_id:
        JOB_IDS.append(job_id)
    check("runtime export pdf creates persisted job",
          st == 200 and ed.get("state") == "SUCCEEDED" and ed.get("format") == "pdf" and job_id and ed.get("fileSize", 0) > 1000
          and str(ed.get("fileName", "")).endswith(".pdf") and ed.get("contentType") == "application/pdf",
          exp)
    job_row = psql(f"SELECT state||':'||format||':'||file_size FROM rpt_export_job WHERE job_id={int(job_id or 0)}")
    check("rpt_export_job pdf persisted SUCCEEDED", job_row.startswith("SUCCEEDED:pdf:"), job_row)
    st, file_resp = call(f"/api/v1/report/runtime/exports/{job_id}/file", token=admin)
    fd = file_resp.get("data") or {}
    raw = base64.b64decode(fd.get("contentBase64") or "")
    check("export pdf file downloadable with matching size", st == 200 and len(raw) == ed.get("fileSize"), {"st": st, "len": len(raw), "size": ed.get("fileSize")})
    check("pdf header/structure/font valid", pdf_structure_ok(raw), raw[:20])
    text = raw.decode("latin-1")
    page_count = text.count("/Type /Page ")
    check("80 rows paginated across multiple pages (>=3)", page_count >= 3, page_count)
    check("pdf has MediaBox A4 per page and page count in Pages", text.count("/MediaBox [0 0 595.0 842.0]") == page_count and f"/Count {page_count}" in text, page_count)
    fname = fd.get("file", {}).get("file_name") or ""
    ctype = fd.get("file", {}).get("content_type") or ""
    check("file metadata name/contentType pdf", fname.endswith(".pdf") and ctype == "application/pdf", {"fname": fname, "ctype": ctype})
    # 标题/表头 UTF-16BE：报表编码与列名 label 应出现
    title_hex = "".join(f"{ord(c):04X}" for c in REPORT_CODE)
    label_hex = "".join(f"{ord(c):04X}" for c in "label")
    check("pdf streams contain UTF-16BE title and column label", title_hex in text and label_hex in text and ("".join(f"{ord(c):04X}" for c in "数据-1") in text), {"title": title_hex in text, "label": label_hex in text})
    # 重试保持 pdf
    st, retry = call(f"/api/v1/report/runtime/exports/{job_id}/retry", "POST", {}, token=admin)
    rd = retry.get("data") or {}
    if rd.get("jobId") and rd.get("jobId") not in JOB_IDS:
        JOB_IDS.append(rd.get("jobId"))
    check("retry export keeps pdf format and SUCCEEDED", st == 200 and rd.get("format") == "pdf" and rd.get("state") == "SUCCEEDED", retry)

    # ② 批次 PDF 导出
    print("== ② batch PDF export ==")
    st, bp = call(f"/api/v1/report/batches/{BATCH_ID}/pdf", token=admin)
    bd = bp.get("data") or {}
    braw = base64.b64decode(bd.get("contentBase64") or "")
    check("batch pdf returns envelope with pdf metadata",
          st == 200 and bd.get("batchId") == BATCH_ID and bd.get("contentType") == "application/pdf"
          and str(bd.get("fileName", "")).endswith(".pdf") and bd.get("fileSize") == len(braw) and bd.get("sectionCount") == 1
          and bd.get("pageCount", 0) >= 3,
          {k: v for k, v in bd.items() if k != "contentBase64"})
    check("batch pdf content valid with STSong-Light and pagination", pdf_structure_ok(braw) and braw.decode("latin-1").count("/Type /Page ") >= 3, len(braw))
    btext = braw.decode("latin-1")
    batch_name_hex = "".join(f"{ord(c):04X}" for c in "Phase106 批次")
    check("batch pdf titled with batch name and includes fact rows", batch_name_hex in btext and "".join(f"{ord(c):04X}" for c in "Row-80") in btext, "title/row check")

    st, bp_empty = call(f"/api/v1/report/batches/{BATCH_EMPTY}/pdf", token=admin)
    ed2 = bp_empty.get("data") or {}
    eraw = base64.b64decode(ed2.get("contentBase64") or "")
    check("empty batch pdf returns fallback single-section pdf",
          st == 200 and ed2.get("sectionCount") == 1 and ed2.get("pageCount") == 1 and pdf_structure_ok(eraw),
          {k: v for k, v in ed2.items() if k != "contentBase64"})
    st, missing = call("/api/v1/report/batches/999999999/pdf", token=admin)
    check("nonexistent batch pdf returns 404", st == 404, {"st": st, "missing": missing})

    # ③ ERP 报表运行 PDF 导出
    print("== ③ ERP report run format=pdf ==")
    st, rpdf = call(f"/api/v1/erp/rpt/definitions/{REPORT_ID}/run?format=pdf", token=admin)
    rpd = rpdf.get("data") or {}
    rp_raw = base64.b64decode(rpd.get("contentBase64") or "")
    check("erp report run format=pdf returns valid pdf base64",
          st == 200 and rpd.get("contentType") == "application/pdf" and str(rpd.get("fileName", "")).endswith(".pdf")
          and rpd.get("rowCount") == 80 and rpd.get("fileSize") == len(rp_raw) and pdf_structure_ok(rp_raw),
          {"st": st, "keys": list(rpd.keys()), "size": len(rp_raw)})

finally:
    for jid in set(JOB_IDS):
        if jid:
            psql(f"DELETE FROM rpt_export_file WHERE job_id={int(jid)}; DELETE FROM rpt_export_job WHERE job_id={int(jid)};")
    for rid in set(RUN_IDS):
        if rid:
            psql(f"DELETE FROM rpt_run_result WHERE run_id={int(rid)}; DELETE FROM rpt_run WHERE run_id={int(rid)};")
    psql(f"DELETE FROM rpt_batch_item WHERE batch_id IN ({BATCH_ID},{BATCH_EMPTY});"
         f"DELETE FROM rpt_batch WHERE batch_id IN ({BATCH_ID},{BATCH_EMPTY});"
         f"DELETE FROM rpt_version WHERE version_id={VERSION_ID};"
         f"DELETE FROM rpt_definition WHERE report_id={REPORT_ID};")

print(f"Day 105 phase106 result: PASS {P} / FAIL {F}")
sys.exit(1 if F else 0)
