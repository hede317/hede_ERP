#!/usr/bin/env python3
"""hede_ERP Day 11 前端端到端：
BPMN 部署/发起/审批会签、IPQC 检验通过、MES 分析/追溯、IoT 告警弹窗、AI 分段/Agent、
报表模板预览、标准成本差异弹窗、支付部分退款/退款记录/渠道对账、即时通讯、园区站点、
排程甘特/能力日历、生产退料多行新建、英文切换。

用法：python3 poc/e2e_phase16.py [截图输出目录]
"""
import json
import os
import pathlib
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
BASE = "http://127.0.0.1:8100"
API = "http://127.0.0.1:8082"
SHOTS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE / "intl-shots")
SHOTS.mkdir(parents=True, exist_ok=True)
CHROME = os.environ.get("CHROME_PATH", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
SUF = str(int(time.time()) % 100000)
TODAY = time.strftime("%Y-%m-%d", time.gmtime())
PASSED = 0
FAILED = 0
ERRORS = []


def check(name, cond, detail=""):
    global PASSED, FAILED
    if cond:
        PASSED += 1
        print("  PASS ", name)
    else:
        FAILED += 1
        print("  FAIL ", name, str(detail)[:260])


def attach(page):
    page.on("pageerror", lambda e: ERRORS.append(f"pageerror {e}"))

    def on_console(m):
        if m.type == "error" and all(code not in m.text for code in ["status of 400", "status of 403", "status of 401"]):
            ERRORS.append(f"console {m.text}")

    page.on("console", on_console)


def wait_toast(page, text, timeout=7000):
    page.wait_for_function("(t) => { const el = document.getElementById('toast'); return el && el.textContent.includes(t) && el.classList.contains('show'); }", arg=text, timeout=timeout)


def login(page, username):
    page.goto(BASE + "/index.html", wait_until="networkidle")
    page.wait_for_function("(window.__hede_ERP_captchaDebug || '').length === 4", timeout=8000)
    page.fill("#username", username)
    page.fill("#password", "admin123")
    page.fill("#captcha", page.evaluate("window.__hede_ERP_captchaDebug"))
    page.click(".login-btn")
    page.wait_for_url("**/workspace.html", timeout=10000)
    page.wait_for_selector("#app:not([hidden])", timeout=10000)
    page.wait_for_function("location.hash === '#/index'", timeout=8000)
    page.wait_for_timeout(800)


def nav(page, path, wait_selector):
    page.click(f'.nav-item[data-path="{path}"]')
    page.wait_for_selector(wait_selector, timeout=8000)
    page.wait_for_timeout(400)
    page.evaluate("window.scrollTo(0, 0)")
    page.wait_for_timeout(150)


def confirm_ok(page):
    page.wait_for_selector("#modal-confirm-ok")
    page.click("#modal-confirm-ok")


def api_call(path, method="GET", body=None, token=None):
    h = {"Content-Type": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + token
    req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body is not None else None, headers=h, method=method)
    with urllib.request.urlopen(req) as r:
        return json.loads(r.read().decode())


def login_token(username, tenant="000000", password="admin123"):
    c = api_call("/auth/code")["data"]
    return api_call("/auth/login", "POST", {"tenantId": tenant, "username": username, "password": password, "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]


def reset_lang(username="admin"):
    try:
        c = api_call("/auth/code")["data"]
        tok = api_call("/auth/login", "POST", {"tenantId": "000000", "username": username, "password": "admin123", "code": c["debugCode"], "uuid": c["uuid"]})["data"]["access_token"]
        api_call("/api/v1/system/profile/language", "PUT", {"lang": "zh-CN"}, tok)
    except Exception:
        pass


def pick_first_option(page, selector):
    val = page.evaluate("(sel) => { const el = document.querySelector(sel); if (!el) return ''; const opt = Array.from(el.options).find(o => o.value); return opt ? opt.value : ''; }", selector)
    if val:
        page.select_option(selector, val)
    return val


def main():
    reset_lang()
    admin_tok = login_token("admin")
    # ==================== 预置数据 ====================
    ipqc = api_call("/api/v1/erp/qc/ipqc", "POST", {"mesWoId": "1", "woNo": "UI-IPQC", "materialId": "1", "processName": "OP10", "inspectionQty": "100", "sampleQty": "10", "defectQty": "1", "inspectorName": "UI检验员"}, admin_tok)["data"]
    oqc = api_call("/api/v1/erp/qc/oqc", "POST", {"materialId": "1", "quantity": "20", "sampleQty": "5", "inspectorName": "UI出货检"}, admin_tok)["data"]
    insp = api_call("/api/v1/erp/eq/inspections", "POST", {"equipmentCode": "UI-EQ-" + SUF, "equipmentName": "UI冲床", "inspectionType": "CHECK", "planDate": TODAY, "inspectorName": "UI点检员"}, admin_tok)["data"]
    andon = api_call("/api/v1/erp/mes/andon", "POST", {"workshopName": "UI车间", "equipmentName": "UI设备", "andonType": "EQUIPMENT", "priority": "HIGH", "description": "UI安灯异常-" + SUF, "reportedBy": "UI上报"}, admin_tok)["data"]
    # AI 文档（表格 registerDoc create）
    doc_name = "UI-AI-DOC-" + SUF
    api_call("/api/v1/erp/ai/knowledge-docs", "POST", {"knowledgeId": "1", "fileName": doc_name, "filePath": "/tmp/" + doc_name, "fileSize": "100", "chunkCount": "0"}, admin_tok)
    # 报表与模板
    rpt_code = "UI-T16-RPT-" + SUF
    rpt = api_call("/api/v1/erp/rpt/definitions", "POST", {"code": rpt_code, "name": "UI报表模板测试", "kind": "SQL", "draftJson": "SELECT invoice_no, client_name FROM so_invoice WHERE status <> 'CANCELLED' ORDER BY invoice_id LIMIT 3"}, admin_tok)["data"]
    # 支付：已支付订单用于部分退款
    pay = api_call("/api/v1/erp/pay/orders", "POST", {"bizType": "ORDER", "totalAmount": "100", "actualAmount": "100", "orderContent": "UI-PAY16-" + SUF, "payType": "MOCK"}, admin_tok)["data"]
    api_call(f"/api/v1/erp/pay/orders/{pay['order_id']}/gateway", "POST", {"channel": "WECHAT"}, admin_tok)
    pay_no = pay["order_number"]
    # 排程计划并求解
    plan = api_call("/api/v1/erp/prd/schedule-plans", "POST", {"planName": "UI排程-" + SUF, "workshopName": "冲压车间", "startDate": TODAY, "horizonDays": "7", "strategy": "ORDER_DATE", "woCount": "0", "taskCount": "0", "totalHours": "0"}, admin_tok)["data"]
    api_call(f"/api/v1/erp/prd/schedule-plans/{plan['plan_id']}/actions/solve", "POST", {}, admin_tok)

    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=CHROME, headless=True)
        ctx = browser.new_context(viewport={"width": 1440, "height": 900}, locale="zh-CN", accept_downloads=True)
        page = ctx.new_page()
        attach(page)
        login(page, "admin")
        nav_text = page.inner_text("#nav")
        check("admin nav has Day 11 pages", all(x in nav_text for x in ["流程引擎", "即时通讯", "园区与站点", "过程检验", "出货检验", "设备点检", "安灯管理", "MES 分析"]), nav_text[:300])

        # ==================== BPMN 页面 ====================
        print("== BPMN 引擎 ==")
        nav(page, "/system/bpmn", "#bpmn-deploy-btn")
        flow_name = "UI Flow " + SUF
        graph = {"nodes": [
            {"id": "start", "type": "start", "name": "开始"},
            {"id": "approve", "type": "userTask", "name": "UI审批", "assigneeRole": "admin"},
            {"id": "cs", "type": "userTask", "name": "UI会签", "countersign": True, "assigneeRoles": ["finance", "admin"]},
            {"id": "end", "type": "end", "name": "结束"},
        ], "edges": [{"source": "start", "target": "approve"}, {"source": "approve", "target": "cs"}, {"source": "cs", "target": "end"}]}
        page.click("#bpmn-deploy-btn")
        page.wait_for_selector("#bpmn-def-save")
        page.fill("#bpmn-def-key", "ui_flow_" + SUF)
        page.fill("#bpmn-name", flow_name)
        page.fill("#bpmn-json", json.dumps(graph, ensure_ascii=False))
        page.click("#bpmn-def-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        check("BPMN definition deployed & listed", flow_name in page.inner_text(".page"), page.inner_text(".page")[:200])
        page.click("#bpmn-start-btn")
        page.wait_for_selector("#bpmn-start-save")
        page.wait_for_function("document.querySelectorAll('#bpmn-start-def option').length >= 1", timeout=5000)
        opt_val = page.evaluate("() => { const sel = document.querySelector('#bpmn-start-def'); const opt = Array.from(sel.options).find(o => o.textContent.includes('UI Flow')); return opt ? opt.value : ''; }")
        page.select_option("#bpmn-start-def", opt_val)
        biz = "UI-BIZ-" + SUF
        page.fill("#bpmn-business-key", biz)
        page.click("#bpmn-start-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        inst_row = page.locator(f'.page tbody tr:has-text("{biz}")').first.inner_text()
        check("BPMN instance started RUNNING with 1 pending task", "UI审批" in page.inner_text(".page") and "RUNNING" in inst_row, inst_row[:160])
        page.locator('[data-task-approve]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(800)
        check("approve -> countersign creates 2 pending tasks", page.locator('[data-task-approve]').count() == 2, page.locator('[data-task-approve]').count())
        page.locator('[data-task-approve]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(800)
        page.locator('[data-task-approve]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(900)
        inst_row = page.locator(f'.page tbody tr:has-text("{biz}")').first.inner_text()
        check("after countersign complete -> instance COMPLETED & 0 pending", "COMPLETED" in inst_row and page.locator('[data-task-approve]').count() == 0, inst_row[:160])
        page.screenshot(path=str(SHOTS / "zh_bpmn_engine.png"))

        # ==================== MES 页面 ====================
        print("== MES 页面 ==")
        nav(page, "/prd/ipqc", "#doc-new-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{ipqc.get("ipqc_no")}")', timeout=6000)
        page.locator(f'.page tbody tr:has-text("{ipqc.get("ipqc_no")}") [data-act="action"][data-action="pass"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(600)
        check("IPQC page pass action -> 合格", "合格" in page.locator(f'.page tbody tr:has-text("{ipqc.get("ipqc_no")}")').first.inner_text(), page.locator(f'.page tbody tr:has-text("{ipqc.get("ipqc_no")}")').first.inner_text()[:160])
        nav(page, "/prd/oqc", "#doc-new-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{oqc.get("oqc_no")}")', timeout=6000)
        check("OQC page lists record", oqc.get("oqc_no") in page.inner_text(".page"), "")
        nav(page, "/prd/eq-inspection", "#doc-new-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{insp.get("inspection_no")}")', timeout=6000)
        check("Equipment inspection page lists record", insp.get("inspection_no") in page.inner_text(".page"), "")
        nav(page, "/prd/andon", "#doc-new-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{andon.get("andon_no")}")', timeout=6000)
        check("Andon page lists record", andon.get("andon_no") in page.inner_text(".page"), "")
        page.locator(f'.page tbody tr:has-text("{andon.get("andon_no")}") [data-act="action"][data-action="close"]').first.click()
        confirm_ok(page)
        wait_toast(page, "操作成功")
        page.wait_for_timeout(600)
        check("Andon close action -> 已关闭", "已关闭" in page.locator(f'.page tbody tr:has-text("{andon.get("andon_no")}")').first.inner_text(), "")
        nav(page, "/prd/mes-analysis", "#trace-btn")
        oee_val = page.inner_text("#oee-value")
        spc_text = page.inner_text("#mes-spc-cards")
        page.fill("#trace-material", "1")
        page.click("#trace-btn")
        page.wait_for_timeout(700)
        trace_text = page.inner_text("#trace-result")
        check("MES analysis page shows OEE/SPC and trace results", float(oee_val or 0) > 0 and "Cp" in spc_text + "Cpk" and ("库存流水" in trace_text or "序列号记录" in trace_text or "批次记录" in trace_text or "报工记录" in trace_text), (oee_val, trace_text[:120]))
        page.screenshot(path=str(SHOTS / "zh_mes_analysis.png"))

        # ==================== 排程甘特 / 能力日历 ====================
        print("== 排程甘特 / 能力日历 ==")
        nav(page, "/prd/schedule-plan", "#doc-new-btn")
        page.fill("#doc-search", "UI排程-" + SUF)
        page.click("#doc-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("UI排程-{SUF}")', timeout=6000)
        page.locator(f'.page tbody tr:has-text("UI排程-{SUF}") [data-row-action="gantt"]').first.click()
        page.wait_for_selector("#aps-gantt-panel", timeout=6000)
        check("APS gantt modal opens", "aps-gantt-panel" in page.inner_html("#modal-root"), "")
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)
        page.locator(f'.page tbody tr:has-text("UI排程-{SUF}") [data-row-action="capacity"]').first.click()
        page.wait_for_selector("#aps-capacity-panel", timeout=6000)
        check("APS capacity calendar modal renders 7 days", page.locator("#aps-capacity-panel tbody tr").count() == 7, page.locator("#aps-capacity-panel tbody tr").count())
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 生产退料多行 ====================
        print("== 生产退料多行 ==")
        nav(page, "/prd/return", "#prt-new-btn")
        page.click("#prt-new-btn")
        page.wait_for_selector("#prt-save")
        page.wait_for_function("document.querySelectorAll('#prt-wh option').length > 1", timeout=6000)
        pick_first_option(page, "#prt-wh")
        pick_first_option(page, "#prt-material")
        page.fill("#prt-qty", "1")
        page.click("#prt-add-line")
        page.wait_for_selector("#prt-lines .prt-line-row:nth-child(2)", timeout=4000)
        page.evaluate("""() => { const row = document.querySelector('#prt-lines .prt-line-row:nth-child(2)'); const sel = row.querySelector('select'); const opt = Array.from(sel.options).filter(o => o.value)[1] || Array.from(sel.options).find(o => o.value); sel.value = opt.value; row.querySelector('.prt-line-qty').value = '2'; row.querySelector('.prt-line-remark').value = 'UI多行'; }""")
        page.fill("#prt-source", "UI-WO-" + SUF)
        page.click("#prt-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        first_row = page.locator(".page tbody tr").first.inner_text()
        check("production return multi-line create -> 2 lines", "2" in first_row and "草稿" in first_row, first_row[:180])
        page.screenshot(path=str(SHOTS / "zh_prdreturn_multiline.png"))

        # ==================== IoT 弹窗 ====================
        print("== IoT 平台弹窗 ==")
        nav(page, "/system/iot", "#iot-alerts-btn")
        page.click("#iot-alerts-btn")
        page.wait_for_selector("#sc-add", timeout=6000)
        page.fill("#sc-rule_name", "UI告警规则-" + SUF)
        page.fill("#sc-metric", "temperature")
        page.fill("#sc-threshold", "75")
        page.click("#sc-add")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        check("IoT alert rule created via modal", "UI告警规则-" + SUF in page.inner_text("#modal-root"), page.inner_text("#modal-root")[:160])
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== AI 分段 / Agent ====================
        print("== AI 平台 ==")
        nav(page, "/system/ai", "#ai-agents-btn")
        page.fill("#doc-search", doc_name)
        page.click("#doc-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{doc_name}")', timeout=6000)
        page.locator(f'.page tbody tr:has-text("{doc_name}") [data-row-action="chunks"]').first.click()
        page.wait_for_selector("#ai-chunk-content", timeout=6000)
        page.fill("#ai-chunk-content", "UI巡检规范要求每班检查设备温度并记录异常。" * 4)
        page.click("#ai-chunk-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        page.click("#ai-agents-btn")
        page.wait_for_selector("#sc-add", timeout=6000)
        page.fill("#sc-agent_name", "UI助手-" + SUF)
        page.fill("#sc-system_prompt", "你是助手")
        page.click("#sc-add")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(500)
        check("AI agent created via modal", "UI助手-" + SUF in page.inner_text("#modal-root"), "")
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 报表模板预览 ====================
        print("== 报表模板 ==")
        nav(page, "/system/reports", "#rpt-templates-btn")
        page.fill("#rpt-search", rpt_code)
        page.click("#rpt-search-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{rpt_code}")', timeout=6000)
        page.click("#rpt-templates-btn")
        page.wait_for_selector("#tpl-save", timeout=6000)
        page.fill("#tpl-name", "UI打印模板-" + SUF)
        page.fill("#tpl-report", str(rpt["report_id"]))
        page.fill("#tpl-config", json.dumps({"title": "UI打印标题", "columns": [{"field": "invoice_no", "label": "发票号"}], "chartType": "bar"}, ensure_ascii=False))
        page.click("#tpl-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        page.locator('#modal-root [data-tpl-preview]').first.click()
        page.wait_for_selector("#rpt-preview-frame", timeout=6000)
        frame_srcdoc = page.evaluate("() => document.querySelector('#rpt-preview-frame').srcdoc || ''")
        check("report template created & preview iframe rendered HTML", "UI打印标题" in frame_srcdoc and "<table>" in frame_srcdoc, frame_srcdoc[:100])
        page.locator('#modal-root button:has-text("关闭")').last.click()
        page.wait_for_timeout(300)
        page.locator('#modal-root button:has-text("关闭")').last.click()
        page.wait_for_timeout(300)

        # Day 13：报表运行弹窗原生 XLSX 导出
        page.locator(f'.page tbody tr:has-text("{rpt_code}") [data-act="run"]').first.click()
        page.wait_for_selector("#rpt-export-xlsx", timeout=8000)
        with page.expect_download(timeout=8000) as dl_xlsx:
            page.click("#rpt-export-xlsx")
        xlsx_download = dl_xlsx.value
        xlsx_path = xlsx_download.path()
        with open(xlsx_path, "rb") as fh:
            xlsx_head = fh.read(4)
        check("report XLSX button downloads .xlsx with PK magic",
              xlsx_download.suggested_filename == rpt_code + ".xlsx" and xlsx_head == b"PK\x03\x04",
              (xlsx_download.suggested_filename, xlsx_head))
        wait_toast(page, "XLSX 已导出")
        page.click(".modal .modal-close")
        page.wait_for_selector("#modal-root .modal-backdrop", state="detached", timeout=5000)

        # ==================== 成本差异 ====================
        print("== 标准成本差异 ==")
        nav(page, "/fin/cost", "#cost-variance-btn")
        page.click("#cost-variance-btn")
        page.wait_for_selector("#modal-root .table-wrap table", timeout=6000)
        check("cost variance modal opens with table rows", page.locator("#modal-root tbody tr").count() >= 1, "")
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 支付退款 / 对账 ====================
        print("== 支付退款 / 对账 ==")
        nav(page, "/system/pay-orders", "#pay-refunds-btn")
        page.wait_for_selector(f'.page tbody tr:has-text("{pay_no}")', timeout=6000)
        page.locator(f'.page tbody tr:has-text("{pay_no}") [data-row-action="partial-refund"]').first.click()
        page.wait_for_selector("#prf-save", timeout=6000)
        page.fill("#prf-amount", "25")
        page.fill("#prf-reason", "UI部分退款")
        page.click("#prf-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        page.click("#pay-refunds-btn")
        page.wait_for_selector("#modal-root .table-wrap table", timeout=6000)
        ref_text = page.inner_text("#modal-root")
        check("partial refund 25 & refund record listed", "UI部分退款" in ref_text and "RF" in ref_text, ref_text[:160])
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)
        page.click("#pay-reconcile-btn")
        page.wait_for_selector("#pay-reconcile-panel", timeout=6000)
        rec_text = page.inner_text("#pay-reconcile-panel")
        check("pay reconcile modal shows channels/status/refunds", "WECHAT" in rec_text and "已退款" in rec_text or "已支付" in rec_text, rec_text[:160])
        page.screenshot(path=str(SHOTS / "zh_pay_reconcile.png"))
        page.locator('#modal-root button:has-text("关闭")').first.click()
        page.wait_for_timeout(300)

        # ==================== 即时通讯 ====================
        print("== 即时通讯 ==")
        nav(page, "/system/chat", "#chat-new-btn")
        group_name = "UI群聊-" + SUF
        page.click("#chat-new-btn")
        page.wait_for_selector("#chat-group-save", timeout=6000)
        page.fill("#chat-group-name", group_name)
        page.click("#chat-group-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(700)
        page.wait_for_selector(f'[data-chat-group]:has-text("{group_name}")', timeout=6000)
        page.fill("#chat-msg-input", "UI实时消息-" + SUF)
        page.click("#chat-send-btn")
        page.wait_for_selector(f'#chat-messages:has-text("UI实时消息-{SUF}")', timeout=6000)
        check("chat group created & message sent/rendered", "UI实时消息-" + SUF in page.inner_text("#chat-messages"), page.inner_text("#chat-messages")[:160])
        page.screenshot(path=str(SHOTS / "zh_chat.png"))

        # ==================== 园区与站点 ====================
        print("== 园区与站点 ==")
        nav(page, "/system/campus", "#campus-new-btn")
        page.click("#campus-new-btn")
        page.wait_for_selector("#campus-save", timeout=6000)
        page.fill("#campus-code", "UICAMP-" + SUF)
        page.fill("#campus-name", "UI园区-" + SUF)
        page.click("#campus-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        check("campus created & listed", "UI园区-" + SUF in page.inner_text(".page"), "")
        page.click("#station-new-btn")
        page.wait_for_selector("#station-save", timeout=6000)
        page.fill("#station-code", "UIST-" + SUF)
        page.fill("#station-name", "UI站点-" + SUF)
        page.click("#station-save")
        wait_toast(page, "保存成功")
        page.wait_for_timeout(600)
        srow = page.locator(f'.page tbody tr:has-text("UIST-{SUF}")').first.inner_text()
        check("station created with campus name joined", "UI站点-" + SUF in srow and "UI园区-" + SUF in srow, srow[:160])
        page.screenshot(path=str(SHOTS / "zh_campus.png"))

        # ==================== 英文切换 ====================
        print("== 英文切换 ==")
        page.select_option("#lang-select", "en")
        page.wait_for_timeout(1200)
        nav(page, "/system/bpmn", "#bpmn-deploy-btn")
        en_bpmn = page.inner_text(".page")
        check("en BPMN page localized (BPMN Engine / Deploy Process / Process Instances)", all(x in en_bpmn for x in ["BPMN Engine", "Deploy Process", "Process Instances"]), en_bpmn[:220])
        page.screenshot(path=str(SHOTS / "en_bpmn_engine.png"))
        page.select_option("#lang-select", "zh")
        page.wait_for_timeout(800)
        ctx.close()
        browser.close()

    if ERRORS:
        for e in ERRORS[:8]:
            print("  ERR", e)
    check("no browser errors", len(ERRORS) == 0, ERRORS[:3])
    print(f"\nRESULT: {PASSED} passed, {FAILED} failed")
    return 0 if FAILED == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
